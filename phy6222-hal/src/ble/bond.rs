//! Power-loss-safe, wear-leveled flash bond store for BLE pairing/bonding.
//!
//! Persists up to [`MAX_BONDS`] BLE peer bonds (identity address, LTK, optional
//! IRK, security level, EDIV/Rand) across two 4 KB NOR flash sectors using an
//! append-only, CRC-32-verified 64-byte log with atomic ping-pong compaction:
//!
//! - Updates append in slot order. The initial log has 64 slots.
//! - Compaction copies the live bonds to slots 1 onward of the other sector,
//!   then writes a CRC-protected commit marker in slot 0 **last**. Only then
//!   is the old sector erased. Recovery never merges the two snapshots.
//!
//! Generic over `embedded_storage::nor_flash::NorFlash`, working directly with
//! [`crate::flash::Flash`] on hardware and in-memory NOR mocks in host tests.

use crate::flash::SECTOR;
use embedded_storage::nor_flash::NorFlash;

/// Maximum number of bonded peers retained simultaneously.
pub const MAX_BONDS: usize = 8;
/// Fixed on-flash log entry size in bytes (64 slots per 4 KB flash sector).
pub const RECORD_SIZE: usize = 64;
/// Number of log slots in one 4 KB NOR flash sector.
pub const SLOTS_PER_SECTOR: usize = (SECTOR as usize) / RECORD_SIZE;

const MAGIC: [u8; 4] = *b"BOND";
const OP_UPSERT: u8 = 1;
const OP_REMOVE: u8 = 2;
// Distinguish uncommitted copies from the original, markerless log.
const OP_COPY: u8 = 3;

fn commit_marker(seq: u32) -> [u8; RECORD_SIZE] {
    let mut buf = [0u8; RECORD_SIZE];
    buf[..4].copy_from_slice(b"BCMT");
    buf[4..8].copy_from_slice(&seq.to_le_bytes());
    let crc = crc32(&buf[..60]);
    buf[60..].copy_from_slice(&crc.to_le_bytes());
    buf
}

/// Stored BLE bond record for a single peer device.
///
/// Maps directly to `trouble_host::BondInformation` (or any other BLE host's
/// Security Manager bond table).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct BondRecord {
    /// Peer identity address type (`0` = Public, `1` = Random).
    pub addr_kind: u8,
    /// Peer 6-byte Bluetooth identity address (LSB first).
    pub addr: [u8; 6],
    /// 128-bit Long Term Key (LSB first, matching `LongTermKey::to_le_bytes`).
    pub ltk: [u8; 16],
    /// Optional 128-bit peer Identity Resolving Key (LSB first).
    pub irk: Option<[u8; 16]>,
    /// Negotiated security level (`0` = none, `1` = encrypted, `2` = authenticated).
    pub security_level: u8,
    /// `true` if the pairing requested bonding persistence.
    pub is_bonded: bool,
    /// Encrypted Diversifier (`0` for LESC, non-zero for legacy pairing).
    pub ediv: u16,
    /// 64-bit random number (zeros for LESC, non-zero for legacy pairing).
    pub rand: [u8; 8],
    /// Negotiated encryption key length in bytes (`16` for LESC).
    pub enc_key_len: u8,
}

impl BondRecord {
    /// Creates a new LESC bond record (`ediv = 0`, `rand = [0; 8]`, `enc_key_len = 16`).
    pub const fn new_lesc(
        addr_kind: u8,
        addr: [u8; 6],
        ltk: [u8; 16],
        irk: Option<[u8; 16]>,
        security_level: u8,
    ) -> Self {
        Self {
            addr_kind: addr_kind & 1,
            addr,
            ltk,
            irk,
            security_level,
            is_bonded: true,
            ediv: 0,
            rand: [0; 8],
            enc_key_len: 16,
        }
    }

    /// Returns `true` if `addr_kind` (normalized to Public/Random) and `addr` match.
    pub const fn matches_addr(&self, addr_kind: u8, addr: &[u8; 6]) -> bool {
        (self.addr_kind & 1) == (addr_kind & 1)
            && self.addr[0] == addr[0]
            && self.addr[1] == addr[1]
            && self.addr[2] == addr[2]
            && self.addr[3] == addr[3]
            && self.addr[4] == addr[4]
            && self.addr[5] == addr[5]
    }
}

/// Error returned by [`BondStore`] operations.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BondError<E> {
    /// Sector offsets were unaligned, identical, or out of flash bounds.
    InvalidLayout,
    /// Both legacy sectors have records but neither has a committed snapshot.
    /// It is unsafe to infer which peers were deleted.
    AmbiguousLog,
    /// Bond table already holds [`MAX_BONDS`] distinct peers.
    StoreFull,
    /// Underlying NOR flash read/write/erase error.
    Flash(E),
}

impl<E> From<E> for BondError<E> {
    fn from(e: E) -> Self {
        Self::Flash(e)
    }
}

#[derive(Clone, Copy)]
struct LogEntry {
    seq: u32,
    op: u8,
    record: BondRecord,
}

impl LogEntry {
    fn encode(&self) -> [u8; RECORD_SIZE] {
        let mut buf = [0u8; RECORD_SIZE];
        buf[0..4].copy_from_slice(&MAGIC);
        buf[4..8].copy_from_slice(&self.seq.to_le_bytes());
        buf[8] = self.op;
        let flags = u8::from(self.record.is_bonded)
            | (u8::from(self.record.irk.is_some()) << 1)
            | ((self.record.security_level & 0x03) << 2)
            | ((self.record.addr_kind & 0x01) << 4);
        buf[9] = flags;
        buf[10] = self.record.enc_key_len;
        buf[11] = 0;
        buf[12..18].copy_from_slice(&self.record.addr);
        buf[18..20].copy_from_slice(&self.record.ediv.to_le_bytes());
        buf[20..28].copy_from_slice(&self.record.rand);
        buf[28..44].copy_from_slice(&self.record.ltk);
        if let Some(irk) = self.record.irk {
            buf[44..60].copy_from_slice(&irk);
        }
        let crc = crc32(&buf[..60]);
        buf[60..64].copy_from_slice(&crc.to_le_bytes());
        buf
    }

    fn decode(buf: &[u8; RECORD_SIZE]) -> Option<Self> {
        if buf[0..4] != MAGIC {
            return None;
        }
        let expected_crc = u32::from_le_bytes([buf[60], buf[61], buf[62], buf[63]]);
        if crc32(&buf[..60]) != expected_crc {
            return None;
        }
        let seq = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
        if seq == 0 {
            return None;
        }
        let op = buf[8];
        if !matches!(op, OP_UPSERT | OP_REMOVE | OP_COPY) {
            return None;
        }
        let flags = buf[9];
        let is_bonded = (flags & 0x01) != 0;
        let has_irk = (flags & 0x02) != 0;
        let security_level = (flags >> 2) & 0x03;
        let addr_kind = (flags >> 4) & 0x01;
        let enc_key_len = buf[10];
        let mut addr = [0u8; 6];
        addr.copy_from_slice(&buf[12..18]);
        let ediv = u16::from_le_bytes([buf[18], buf[19]]);
        let mut rand = [0u8; 8];
        rand.copy_from_slice(&buf[20..28]);
        let mut ltk = [0u8; 16];
        ltk.copy_from_slice(&buf[28..44]);
        let irk = if has_irk {
            let mut k = [0u8; 16];
            k.copy_from_slice(&buf[44..60]);
            Some(k)
        } else {
            None
        };
        Some(Self {
            seq,
            op,
            record: BondRecord {
                addr_kind,
                addr,
                ltk,
                irk,
                security_level,
                is_bonded,
                ediv,
                rand,
                enc_key_len,
            },
        })
    }
}

/// Dual-sector wear-leveled, power-loss-safe BLE bond store.
pub struct BondStore<F: NorFlash> {
    flash: F,
    sectors: [u32; 2],
    active: usize,
    next_slot: usize,
    last_seq: u32,
    bonds: [Option<BondRecord>; MAX_BONDS],
}

impl<F: NorFlash> BondStore<F> {
    /// Opens an existing or blank dual-sector bond store at 4 KB-aligned NOR
    /// flash offsets `sector_a` and `sector_b`.
    ///
    /// Replays the newest committed sector, skipping torn writes. Before the
    /// first compaction, accepts a single unmarked log (including legacy data).
    /// Two unmarked logs with valid updates return [`BondError::AmbiguousLog`].
    pub fn open(mut flash: F, sector_a: u32, sector_b: u32) -> Result<Self, BondError<F::Error>> {
        let cap = flash.capacity() as u32;
        if sector_a == sector_b
            || !sector_a.is_multiple_of(SECTOR)
            || !sector_b.is_multiple_of(SECTOR)
            || sector_a.checked_add(SECTOR).is_none_or(|e| e > cap)
            || sector_b.checked_add(SECTOR).is_none_or(|e| e > cap)
        {
            return Err(BondError::InvalidLayout);
        }

        let sectors = [sector_a, sector_b];
        let mut buf = [0u8; RECORD_SIZE];
        let mut committed: Option<(usize, u32)> = None;
        for (idx, &base) in sectors.iter().enumerate() {
            flash.read(base, &mut buf)?;
            let seq = u32::from_le_bytes(buf[4..8].try_into().unwrap());
            // Two surviving commits are at most one sector of updates apart.
            if buf == commit_marker(seq) && committed.is_none_or(|(_, prev)| seq.wrapping_sub(prev) as i32 > 0) {
                committed = Some((idx, seq));
            }
        }

        let mut bonds = [None; MAX_BONDS];
        let mut next_erased = [0; 2];
        let (mut active, mut last_seq) = committed.unwrap_or((0, 0));
        for (idx, &base) in sectors.iter().enumerate() {
            if committed.is_some() && idx != active {
                continue;
            }
            // Append order is physical slot order, even across sequence wrap.
            for slot in 0..SLOTS_PER_SECTOR {
                flash.read(base + (slot * RECORD_SIZE) as u32, &mut buf)?;
                if is_erased(&buf) {
                    continue;
                }
                next_erased[idx] = slot + 1;
                let Some(entry) = LogEntry::decode(&buf) else {
                    continue;
                };
                if committed.is_none() {
                    if entry.op == OP_COPY {
                        continue;
                    }
                    if last_seq != 0 && active != idx {
                        return Err(BondError::AmbiguousLog);
                    }
                    active = idx;
                }
                last_seq = entry.seq;
                if entry.op == OP_REMOVE {
                    apply_remove(&mut bonds, entry.record.addr_kind, &entry.record.addr);
                } else {
                    apply_upsert(&mut bonds, entry.record);
                }
            }
        }

        let next_slot = next_erased[active];
        Ok(Self {
            flash,
            sectors,
            active,
            next_slot,
            last_seq,
            bonds,
        })
    }

    /// Returns the number of currently stored peer bonds.
    pub fn len(&self) -> usize {
        self.bonds.iter().filter(|b| b.is_some()).count()
    }

    /// Returns `true` if no bonds are stored.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Iterates over all live stored [`BondRecord`]s.
    pub fn iter(&self) -> impl Iterator<Item = &BondRecord> {
        self.bonds.iter().filter_map(|b| b.as_ref())
    }

    /// Looks up a bond by peer identity address.
    pub fn find(&self, addr_kind: u8, addr: &[u8; 6]) -> Option<&BondRecord> {
        self.iter().find(|b| b.matches_addr(addr_kind, addr))
    }

    /// Inserts or updates a bond record in flash and RAM.
    ///
    /// Automatically compacts to the backup sector when the active sector is full.
    pub fn upsert(&mut self, bond: BondRecord) -> Result<(), BondError<F::Error>> {
        let already_present = self.find(bond.addr_kind, &bond.addr).is_some();
        if !already_present && self.len() >= MAX_BONDS {
            return Err(BondError::StoreFull);
        }
        self.append_entry(OP_UPSERT, bond)?;
        apply_upsert(&mut self.bonds, bond);
        Ok(())
    }

    /// Removes the bond for `(addr_kind, addr)` if present. Returns `true` if removed.
    pub fn remove(&mut self, addr_kind: u8, addr: &[u8; 6]) -> Result<bool, BondError<F::Error>> {
        let Some(&existing) = self.find(addr_kind, addr) else {
            return Ok(false);
        };
        self.append_entry(OP_REMOVE, existing)?;
        apply_remove(&mut self.bonds, addr_kind, addr);
        Ok(true)
    }

    /// Commits an empty snapshot and erases the old bonds.
    pub fn clear(&mut self) -> Result<(), BondError<F::Error>> {
        self.replace_sector([None; MAX_BONDS])
    }

    /// Consumes the store and returns the underlying NOR flash driver.
    pub fn into_inner(self) -> F {
        self.flash
    }

    fn append_entry(&mut self, op: u8, record: BondRecord) -> Result<(), BondError<F::Error>> {
        if self.next_slot >= SLOTS_PER_SECTOR {
            self.replace_sector(self.bonds)?;
        }
        let seq = self.last_seq.wrapping_add(1).max(1);
        let entry = LogEntry { seq, op, record };
        let raw = entry.encode();
        let addr = self.sectors[self.active] + (self.next_slot * RECORD_SIZE) as u32;
        // A failed write can leave a dirty slot. Never program it twice.
        self.next_slot += 1;
        self.flash.write(addr, &raw)?;
        self.last_seq = seq;
        Ok(())
    }

    fn replace_sector(&mut self, bonds: [Option<BondRecord>; MAX_BONDS]) -> Result<(), BondError<F::Error>> {
        let old_base = self.sectors[self.active];
        let target = 1 - self.active;
        let base = self.sectors[target];
        self.flash.erase(base, base + SECTOR)?;

        let generation = self.last_seq.wrapping_add(1).max(1);
        let mut seq = generation;
        let mut slot = 1;
        for record in bonds.iter().flatten() {
            seq = seq.wrapping_add(1).max(1);
            let raw = LogEntry {
                seq,
                op: OP_COPY,
                record: *record,
            }
            .encode();
            self.flash.write(base + (slot * RECORD_SIZE) as u32, &raw)?;
            slot += 1;
        }

        // Publish only the complete snapshot. Even if cleanup fails, future
        // appends and a reboot must agree on which sector is authoritative.
        self.flash.write(base, &commit_marker(generation))?;
        self.active = target;
        self.next_slot = slot;
        self.last_seq = seq;
        self.bonds = bonds;
        self.flash.erase(old_base, old_base + SECTOR)?;
        Ok(())
    }
}

fn apply_upsert(bonds: &mut [Option<BondRecord>; MAX_BONDS], record: BondRecord) {
    if let Some(slot) = bonds
        .iter_mut()
        .find(|b| b.is_some_and(|x| x.matches_addr(record.addr_kind, &record.addr)))
    {
        *slot = Some(record);
        return;
    }
    if let Some(slot) = bonds.iter_mut().find(|b| b.is_none()) {
        *slot = Some(record);
    }
}

fn apply_remove(bonds: &mut [Option<BondRecord>; MAX_BONDS], addr_kind: u8, addr: &[u8; 6]) {
    for slot in bonds.iter_mut() {
        if slot.is_some_and(|x| x.matches_addr(addr_kind, addr)) {
            *slot = None;
        }
    }
}

fn is_erased(buf: &[u8]) -> bool {
    buf.iter().all(|&b| b == 0xFF)
}

/// Standard IEEE 802.3 CRC-32 (`0xEDB88320` reflected polynomial).
const fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    let mut i = 0;
    while i < data.len() {
        crc ^= data[i] as u32;
        let mut bit = 0;
        while bit < 8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            bit += 1;
        }
        i += 1;
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;
    use embedded_storage::nor_flash::{ErrorType, NorFlashError, NorFlashErrorKind, ReadNorFlash};

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    struct MockErr;

    impl NorFlashError for MockErr {
        fn kind(&self) -> NorFlashErrorKind {
            NorFlashErrorKind::Other
        }
    }

    struct MemFlash {
        data: [u8; (SECTOR as usize) * 2],
        write_budget: usize,
        interrupt_erase: Option<u32>,
    }

    impl MemFlash {
        fn new() -> Self {
            Self {
                data: [0xFF; (SECTOR as usize) * 2],
                write_budget: usize::MAX,
                interrupt_erase: None,
            }
        }
    }

    impl ErrorType for MemFlash {
        type Error = MockErr;
    }

    impl ReadNorFlash for MemFlash {
        const READ_SIZE: usize = 1;
        fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), Self::Error> {
            let off = offset as usize;
            bytes.copy_from_slice(&self.data[off..off + bytes.len()]);
            Ok(())
        }
        fn capacity(&self) -> usize {
            self.data.len()
        }
    }

    impl NorFlash for MemFlash {
        const WRITE_SIZE: usize = 4;
        const ERASE_SIZE: usize = SECTOR as usize;

        fn erase(&mut self, from: u32, to: u32) -> Result<(), Self::Error> {
            if self.interrupt_erase == Some(from) {
                // Power failed after erasing just the last record (possibly a tombstone).
                self.data[to as usize - RECORD_SIZE..to as usize].fill(0xFF);
                return Err(MockErr);
            }
            self.data[from as usize..to as usize].fill(0xFF);
            Ok(())
        }

        fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), Self::Error> {
            let off = offset as usize;
            let n = bytes.len().min(self.write_budget);
            self.write_budget -= n;
            for (dst, &src) in self.data[off..off + n].iter_mut().zip(bytes) {
                // NOR flash only clears 1 -> 0 bits.
                *dst &= src;
            }
            if n < bytes.len() { Err(MockErr) } else { Ok(()) }
        }
    }

    fn sample_bond(id: u8) -> BondRecord {
        BondRecord::new_lesc(
            1,
            [
                id,
                id.wrapping_add(1),
                id.wrapping_add(2),
                id.wrapping_add(3),
                id.wrapping_add(4),
                0xC0 | id,
            ],
            [id; 16],
            Some([0xA0u8.wrapping_add(id); 16]),
            1,
        )
    }

    #[test]
    fn upsert_find_update_remove_and_reopen() {
        let flash = MemFlash::new();
        let mut store = BondStore::open(flash, 0, SECTOR).unwrap();
        assert!(store.is_empty());

        let b1 = sample_bond(1);
        let mut b2 = sample_bond(2);
        store.upsert(b1).unwrap();
        store.upsert(b2).unwrap();
        assert_eq!(store.len(), 2);
        assert_eq!(store.find(1, &b1.addr), Some(&b1));

        // Update LTK for b2
        b2.ltk = [0x99; 16];
        store.upsert(b2).unwrap();
        assert_eq!(store.len(), 2);
        assert_eq!(store.find(1, &b2.addr).unwrap().ltk, [0x99; 16]);

        // Reopen from flash and verify persistence
        let flash = store.into_inner();
        let mut store2 = BondStore::open(flash, 0, SECTOR).unwrap();
        assert_eq!(store2.len(), 2);
        assert_eq!(store2.find(1, &b1.addr), Some(&b1));
        assert_eq!(store2.find(1, &b2.addr), Some(&b2));

        // Remove b1, reopen, verify gone
        assert!(store2.remove(1, &b1.addr).unwrap());
        assert!(!store2.remove(1, &b1.addr).unwrap());
        let flash = store2.into_inner();
        let store3 = BondStore::open(flash, 0, SECTOR).unwrap();
        assert_eq!(store3.len(), 1);
        assert_eq!(store3.find(1, &b1.addr), None);
        assert_eq!(store3.find(1, &b2.addr), Some(&b2));
    }

    #[test]
    fn compaction_across_sector_wraparound_preserves_all_live_bonds() {
        let flash = MemFlash::new();
        let mut store = BondStore::open(flash, 0, SECTOR).unwrap();

        let b1 = sample_bond(1);
        store.upsert(b1).unwrap();

        // Write 150 updates (> 2 full sectors) to trigger multiple ping-pong compactions.
        let mut b2 = sample_bond(2);
        for iter in 0..150u8 {
            b2.ltk[0] = iter;
            store.upsert(b2).unwrap();
        }
        assert_eq!(store.len(), 2);

        let flash = store.into_inner();
        let store2 = BondStore::open(flash, 0, SECTOR).unwrap();
        assert_eq!(store2.len(), 2);
        assert_eq!(store2.find(1, &b1.addr), Some(&b1));
        assert_eq!(store2.find(1, &b2.addr).unwrap().ltk[0], 149);
    }

    #[test]
    fn torn_write_and_bit_corruption_are_safely_ignored() {
        let flash = MemFlash::new();
        let mut store = BondStore::open(flash, 0, SECTOR).unwrap();
        let b1 = sample_bond(1);
        let b2 = sample_bond(2);
        store.upsert(b1).unwrap();
        store.upsert(b2).unwrap();
        let mut flash = store.into_inner();

        // Simulate power loss mid-write of a 3rd record (only first 20 bytes written, bad CRC).
        let mut partial = LogEntry {
            seq: 3,
            op: OP_REMOVE,
            record: b1,
        }
        .encode();
        partial[20..].fill(0xFF);
        flash.data[2 * RECORD_SIZE..3 * RECORD_SIZE].copy_from_slice(&partial);

        let mut store2 = BondStore::open(flash, 0, SECTOR).unwrap();
        assert_eq!(store2.len(), 2);
        assert_eq!(store2.find(1, &b1.addr), Some(&b1));
        assert_eq!(store2.find(1, &b2.addr), Some(&b2));

        // Subsequent writes skip past the torn slot rather than overwriting dirty NOR bytes.
        let b3 = sample_bond(3);
        store2.upsert(b3).unwrap();
        let flash = store2.into_inner();
        let store3 = BondStore::open(flash, 0, SECTOR).unwrap();
        assert_eq!(store3.len(), 3);
        assert_eq!(store3.find(1, &b3.addr), Some(&b3));
    }

    fn reopen(mut store: BondStore<MemFlash>) -> BondStore<MemFlash> {
        store.flash.write_budget = usize::MAX;
        store.flash.interrupt_erase = None;
        BondStore::open(store.into_inner(), 0, SECTOR).unwrap()
    }

    #[test]
    fn interrupted_copy_then_another_power_cut_preserves_both_peers() {
        let a = sample_bond(1);
        let b = sample_bond(2);
        let mut store = BondStore::open(MemFlash::new(), 0, SECTOR).unwrap();
        store.upsert(a).unwrap();
        while store.next_slot < SLOTS_PER_SECTOR {
            store.upsert(b).unwrap();
        }

        // Cut after copying A, during B, and during the final commit.
        for budget in [RECORD_SIZE, RECORD_SIZE + 20, 2 * RECORD_SIZE + 20] {
            store.flash.write_budget = budget;
            assert_eq!(store.upsert(a), Err(BondError::Flash(MockErr)));
            store = reopen(store);
            assert_eq!(store.find(1, &b.addr), Some(&b));

            // The next compaction loses power just after erasing its target.
            while store.next_slot < SLOTS_PER_SECTOR {
                store.upsert(a).unwrap();
            }
            store.flash.write_budget = 0;
            assert_eq!(store.upsert(a), Err(BondError::Flash(MockErr)));
            store = reopen(store);
            assert_eq!(store.find(1, &a.addr), Some(&a));
            assert_eq!(store.find(1, &b.addr), Some(&b));
        }
    }

    #[test]
    fn interrupted_old_sector_erase_cannot_revive_removed_peers() {
        let a = sample_bond(1);
        let b = sample_bond(2);
        let mut store = BondStore::open(MemFlash::new(), 0, SECTOR).unwrap();
        for old in [0, SECTOR, 0] {
            store.upsert(a).unwrap();
            while store.next_slot < SLOTS_PER_SECTOR - 1 {
                store.upsert(b).unwrap();
            }
            store.remove(1, &a.addr).unwrap();
            store.flash.interrupt_erase = Some(old);
            assert_eq!(store.upsert(b), Err(BondError::Flash(MockErr)));
            store = reopen(store);
            assert_eq!(store.find(1, &a.addr), None);
            assert_eq!(store.find(1, &b.addr), Some(&b));
        }
    }

    #[test]
    fn two_unmarked_legacy_logs_fail_closed() {
        let mut store = BondStore::open(MemFlash::new(), SECTOR, 0).unwrap();
        store.upsert(sample_bond(1)).unwrap();
        let mut store = reopen(store);
        assert_eq!(store.len(), 1);
        let record = LogEntry {
            seq: 2,
            op: OP_UPSERT,
            record: sample_bond(2),
        };
        store.flash.write(0, &record.encode()).unwrap();
        assert!(matches!(
            BondStore::open(store.into_inner(), 0, SECTOR),
            Err(BondError::AmbiguousLog)
        ));
    }

    #[test]
    fn clear_survives_generation_wrap_and_interrupted_cleanup() {
        let mut store = BondStore::open(MemFlash::new(), 0, SECTOR).unwrap();
        store.last_seq = u32::MAX - 2;
        store.clear().unwrap();
        store.upsert(sample_bond(1)).unwrap();

        // The new empty snapshot has generation 1. The old marker survives.
        store.flash.interrupt_erase = Some(SECTOR);
        assert_eq!(store.clear(), Err(BondError::Flash(MockErr)));
        assert!(store.is_empty());
        let mut store = reopen(store);
        assert!(store.is_empty());
        store.upsert(sample_bond(2)).unwrap();
        assert_eq!(reopen(store).len(), 1);
    }

    #[test]
    fn enforces_max_bonds_capacity() {
        let flash = MemFlash::new();
        let mut store = BondStore::open(flash, 0, SECTOR).unwrap();
        for i in 0..MAX_BONDS as u8 {
            store.upsert(sample_bond(i + 1)).unwrap();
        }
        assert_eq!(store.upsert(sample_bond(99)), Err(BondError::StoreFull));
        // Updating an existing peer still succeeds when full.
        let mut updated = sample_bond(1);
        updated.ltk[15] = 0xEE;
        store.upsert(updated).unwrap();
        assert_eq!(store.find(1, &updated.addr).unwrap().ltk[15], 0xEE);
    }
}
