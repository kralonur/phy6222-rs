//! Bluetooth Low Energy Link Layer AES-CCM encryption (Core Spec Vol 6, Part E, §1).
//!
//! Provides zero-allocation BLE Link Layer session key derivation (`SK = e(LTK, SKD)`)
//! and per-PDU AES-128-CCM encryption / decryption with 4-byte MIC authentication
//! and 39-bit TX/RX packet counters.
//!
//! Parameterized over [`Aes128Block`], which is implemented for the PHY6222 hardware
//! [`Aes`] engine as well as plain closures (for host unit tests).

use crate::aes::Aes;

/// Size of the BLE Link Layer AES-CCM Message Integrity Check (MIC) in bytes.
pub const MIC_LEN: usize = 4;
/// Maximum 39-bit BLE packet counter (`2^39 - 1`).
pub const MAX_PACKET_COUNTER: u64 = (1u64 << 39) - 1;

/// Error returned by BLE Link Layer AES-CCM operations.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum CcmError {
    /// Output buffer cannot hold the encrypted/decrypted payload (plus MIC for TX).
    BufferTooSmall,
    /// Received encrypted PDU is shorter than the 4-byte MIC (`1..=4` bytes).
    TooShort,
    /// MIC verification failed (tampered, corrupted, or wrong key/counter).
    MicMismatch,
    /// 39-bit BLE packet counter overflowed (connection must be rekeyed or terminated).
    CounterOverflow,
}

/// Single-block AES-128 ECB primitive (`e(key, plaintext)` in standard MSB-first byte order).
pub trait Aes128Block {
    /// Encrypts one 16-byte plaintext block with a 16-byte key (both MSB-first).
    fn encrypt_block(&mut self, key: &[u8; 16], plaintext: &[u8; 16]) -> [u8; 16];
}

impl Aes128Block for Aes<'_> {
    fn encrypt_block(&mut self, key: &[u8; 16], plaintext: &[u8; 16]) -> [u8; 16] {
        Aes::encrypt_block(self, key, plaintext)
    }
}

impl<F> Aes128Block for F
where
    F: FnMut(&[u8; 16], &[u8; 16]) -> [u8; 16],
{
    fn encrypt_block(&mut self, key: &[u8; 16], plaintext: &[u8; 16]) -> [u8; 16] {
        (self)(key, plaintext)
    }
}

/// Reverses a 16-byte array between BLE over-the-air/HCI LSB-first order and
/// standard AES MSB-first order.
pub const fn reverse_16(src: &[u8; 16]) -> [u8; 16] {
    let mut out = [0u8; 16];
    let mut i = 0;
    while i < 16 {
        out[i] = src[15 - i];
        i += 1;
    }
    out
}

/// Derives the 128-bit BLE Link Layer Session Key (`SK`) in standard AES
/// MSB-first order from:
/// - `ltk_le`: 16-byte Long Term Key in HCI/wire LSB-first order
/// - `skd_m`: 8-byte central diversifier (`SKDm`, LSB-first, from `LL_ENC_REQ`)
/// - `skd_s`: 8-byte peripheral diversifier (`SKDs`, LSB-first, from `LL_ENC_RSP`)
///
/// Computes `SK = e(reverse(LTK), reverse(SKDm || SKDs))` per Core Spec Vol 6 Part E §1.
pub fn derive_session_key<A: Aes128Block>(
    aes: &mut A,
    ltk_le: &[u8; 16],
    skd_m: &[u8; 8],
    skd_s: &[u8; 8],
) -> [u8; 16] {
    let mut skd_le = [0u8; 16];
    skd_le[..8].copy_from_slice(skd_m);
    skd_le[8..16].copy_from_slice(skd_s);
    let key_be = reverse_16(ltk_le);
    let skd_be = reverse_16(&skd_le);
    aes.encrypt_block(&key_be, &skd_be)
}

/// BLE Link Layer AES-CCM session state for one encrypted connection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BleCcm {
    /// 128-bit Session Key `SK` in standard AES MSB-first byte order.
    session_key_be: [u8; 16],
    /// 8-byte Initialization Vector `IV = IVm || IVs` (LSB-first).
    iv_le: [u8; 8],
    /// `true` when local role is Peripheral (TX `directionBit = 0`, RX `directionBit = 1`).
    is_peripheral: bool,
    /// 39-bit TX packet counter (incremented for each non-empty encrypted PDU).
    tx_counter: u64,
    /// 39-bit RX packet counter (incremented for each non-empty decrypted PDU).
    rx_counter: u64,
}

impl BleCcm {
    /// Creates a new Link Layer CCM session from HCI/wire-order `ltk_le`,
    /// `skd_m`/`iv_m` from `LL_ENC_REQ`, and `skd_s`/`iv_s` from `LL_ENC_RSP`.
    pub fn new<A: Aes128Block>(
        aes: &mut A,
        ltk_le: &[u8; 16],
        skd_m: &[u8; 8],
        skd_s: &[u8; 8],
        iv_m: &[u8; 4],
        iv_s: &[u8; 4],
        is_peripheral: bool,
    ) -> Self {
        let session_key_be = derive_session_key(aes, ltk_le, skd_m, skd_s);
        let mut iv_le = [0u8; 8];
        iv_le[..4].copy_from_slice(iv_m);
        iv_le[4..8].copy_from_slice(iv_s);
        Self {
            session_key_be,
            iv_le,
            is_peripheral,
            tx_counter: 0,
            rx_counter: 0,
        }
    }

    /// Creates a CCM session directly from a pre-derived MSB-first session key `SK`
    /// and 8-byte LSB-first `iv_le` (`IVm || IVs`).
    pub const fn from_session_key(session_key_be: [u8; 16], iv_le: [u8; 8], is_peripheral: bool) -> Self {
        Self {
            session_key_be,
            iv_le,
            is_peripheral,
            tx_counter: 0,
            rx_counter: 0,
        }
    }

    /// Returns the derived 128-bit session key `SK` (MSB-first).
    pub const fn session_key(&self) -> &[u8; 16] {
        &self.session_key_be
    }

    /// Returns the 8-byte Initialization Vector `IVm || IVs` (LSB-first).
    pub const fn iv(&self) -> &[u8; 8] {
        &self.iv_le
    }

    /// Current 39-bit TX packet counter.
    pub const fn tx_counter(&self) -> u64 {
        self.tx_counter
    }

    /// Current 39-bit RX packet counter.
    pub const fn rx_counter(&self) -> u64 {
        self.rx_counter
    }

    const fn tx_direction(&self) -> u8 {
        if self.is_peripheral { 0 } else { 1 }
    }

    const fn rx_direction(&self) -> u8 {
        if self.is_peripheral { 1 } else { 0 }
    }

    /// Encrypts a BLE Data Channel PDU payload and appends the 4-byte MIC.
    ///
    /// Per Bluetooth Core Spec Vol 6 Part E §1:
    /// - Empty PDUs (`plaintext.is_empty()`) are NOT encrypted, get no MIC,
    ///   and do NOT increment the TX packet counter.
    /// - `header0` is the first byte of the BLE Data Channel PDU header; NESN,
    ///   SN, and MD (bits 2..=4) are masked to zero in AAD (`header0 & 0xE3`).
    ///
    /// Returns the total written byte count (`0` if empty, else `plaintext.len() + 4`).
    pub fn encrypt_pdu<A: Aes128Block>(
        &mut self,
        aes: &mut A,
        header0: u8,
        plaintext: &[u8],
        out: &mut [u8],
    ) -> Result<usize, CcmError> {
        if plaintext.is_empty() {
            return Ok(0);
        }
        if self.tx_counter > MAX_PACKET_COUNTER {
            return Err(CcmError::CounterOverflow);
        }
        let total = plaintext.len() + MIC_LEN;
        if out.len() < total {
            return Err(CcmError::BufferTooSmall);
        }

        let nonce = build_nonce(self.tx_counter, self.tx_direction(), &self.iv_le);
        let aad = header0 & 0xE3;

        // CBC-MAC over B0, B1 (AAD), and plaintext blocks.
        let cbc = compute_cbc_mac(aes, &self.session_key_be, &nonce, aad, plaintext);

        // Encrypt MIC with keystream block S0 (counter = 0).
        let s0 = keystream_block(aes, &self.session_key_be, &nonce, 0);
        let mut mic = [0u8; MIC_LEN];
        for i in 0..MIC_LEN {
            mic[i] = cbc[i] ^ s0[i];
        }

        // CTR-mode encrypt payload starting at counter = 1.
        ctr_xor(
            aes,
            &self.session_key_be,
            &nonce,
            plaintext,
            &mut out[..plaintext.len()],
        );
        out[plaintext.len()..total].copy_from_slice(&mic);

        self.tx_counter += 1;
        Ok(total)
    }

    /// Decrypts a received BLE Data Channel PDU payload (ciphertext + 4-byte MIC)
    /// and verifies the MIC in constant time.
    ///
    /// Empty PDUs (`ciphertext_and_mic.is_empty()`) return `Ok(0)` without
    /// incrementing the RX packet counter. On [`CcmError::MicMismatch`], the RX
    /// packet counter is NOT advanced.
    pub fn decrypt_pdu<A: Aes128Block>(
        &mut self,
        aes: &mut A,
        header0: u8,
        ciphertext_and_mic: &[u8],
        out: &mut [u8],
    ) -> Result<usize, CcmError> {
        if ciphertext_and_mic.is_empty() {
            return Ok(0);
        }
        if ciphertext_and_mic.len() <= MIC_LEN {
            return Err(CcmError::TooShort);
        }
        if self.rx_counter > MAX_PACKET_COUNTER {
            return Err(CcmError::CounterOverflow);
        }
        let pt_len = ciphertext_and_mic.len() - MIC_LEN;
        if out.len() < pt_len {
            return Err(CcmError::BufferTooSmall);
        }

        let ct = &ciphertext_and_mic[..pt_len];
        let rx_mic = &ciphertext_and_mic[pt_len..];
        let nonce = build_nonce(self.rx_counter, self.rx_direction(), &self.iv_le);
        let aad = header0 & 0xE3;

        // Decrypt payload into `out[..pt_len]`.
        ctr_xor(aes, &self.session_key_be, &nonce, ct, &mut out[..pt_len]);

        // Recompute expected MIC over decrypted plaintext.
        let cbc = compute_cbc_mac(aes, &self.session_key_be, &nonce, aad, &out[..pt_len]);
        let s0 = keystream_block(aes, &self.session_key_be, &nonce, 0);
        let mut diff = 0u8;
        for i in 0..MIC_LEN {
            diff |= (cbc[i] ^ s0[i]) ^ rx_mic[i];
        }
        if diff != 0 {
            out[..pt_len].fill(0);
            return Err(CcmError::MicMismatch);
        }

        self.rx_counter += 1;
        Ok(pt_len)
    }
}

fn build_nonce(pkt_counter: u64, direction_bit: u8, iv_le: &[u8; 8]) -> [u8; 13] {
    let cnt = pkt_counter.to_le_bytes();
    let mut nonce = [0u8; 13];
    nonce[0..5].copy_from_slice(&cnt[0..5]);
    nonce[4] = (nonce[4] & 0x7F) | ((direction_bit & 0x01) << 7);
    nonce[5..13].copy_from_slice(iv_le);
    nonce
}

fn compute_cbc_mac<A: Aes128Block>(
    aes: &mut A,
    key_be: &[u8; 16],
    nonce: &[u8; 13],
    aad: u8,
    plaintext: &[u8],
) -> [u8; 16] {
    // B0: flags = 0x49 (Adata=1, M=4 -> (M-2)/2 = 1 << 3, L=2 -> L-1 = 1), nonce (13), len (2 BE).
    let mut b0 = [0u8; 16];
    b0[0] = 0x49;
    b0[1..14].copy_from_slice(nonce);
    b0[14..16].copy_from_slice(&(plaintext.len() as u16).to_be_bytes());
    let mut x = aes.encrypt_block(key_be, &b0);

    // B1: 2-byte AAD length (0x00, 0x01) + 1-byte AAD + 13 zero padding bytes.
    let mut b1 = [0u8; 16];
    b1[1] = 0x01;
    b1[2] = aad;
    for i in 0..16 {
        b1[i] ^= x[i];
    }
    x = aes.encrypt_block(key_be, &b1);

    // Payload blocks (zero-padded to 16 bytes).
    for chunk in plaintext.chunks(16) {
        let mut blk = x;
        for (i, &byte) in chunk.iter().enumerate() {
            blk[i] ^= byte;
        }
        x = aes.encrypt_block(key_be, &blk);
    }
    x
}

fn keystream_block<A: Aes128Block>(aes: &mut A, key_be: &[u8; 16], nonce: &[u8; 13], counter: u16) -> [u8; 16] {
    // Ai: flags = 0x01 (L-1 = 1), nonce (13), counter (2 BE).
    let mut ai = [0u8; 16];
    ai[0] = 0x01;
    ai[1..14].copy_from_slice(nonce);
    ai[14..16].copy_from_slice(&counter.to_be_bytes());
    aes.encrypt_block(key_be, &ai)
}

fn ctr_xor<A: Aes128Block>(aes: &mut A, key_be: &[u8; 16], nonce: &[u8; 13], input: &[u8], out: &mut [u8]) {
    for (idx, (in_chunk, out_chunk)) in input.chunks(16).zip(out.chunks_mut(16)).enumerate() {
        let si = keystream_block(aes, key_be, nonce, (idx + 1) as u16);
        for (dst, (&src, &ks)) in out_chunk.iter_mut().zip(in_chunk.iter().zip(si.iter())) {
            *dst = src ^ ks;
        }
    }
}

#[cfg(test)]
pub(crate) mod test_aes {
    //! Minimal software AES-128 ECB used strictly in host unit tests.

    const SBOX: [u8; 256] = [
        0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76, 0xca, 0x82,
        0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0, 0xb7, 0xfd, 0x93, 0x26,
        0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15, 0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96,
        0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75, 0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0,
        0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84, 0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb,
        0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf, 0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f,
        0x50, 0x3c, 0x9f, 0xa8, 0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff,
        0xf3, 0xd2, 0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
        0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb, 0xe0, 0x32,
        0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79, 0xe7, 0xc8, 0x37, 0x6d,
        0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08, 0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6,
        0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a, 0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e,
        0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e, 0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e,
        0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf, 0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f,
        0xb0, 0x54, 0xbb, 0x16,
    ];
    const RCON: [u8; 10] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x1b, 0x36];

    const fn xtime(a: u8) -> u8 {
        if (a & 0x80) != 0 { (a << 1) ^ 0x1b } else { a << 1 }
    }

    pub fn encrypt_block(key: &[u8; 16], pt: &[u8; 16]) -> [u8; 16] {
        let mut w = [[0u8; 4]; 44];
        for i in 0..4 {
            w[i].copy_from_slice(&key[i * 4..i * 4 + 4]);
        }
        for i in 4..44 {
            let mut t = w[i - 1];
            if i % 4 == 0 {
                t = [
                    SBOX[t[1] as usize] ^ RCON[i / 4 - 1],
                    SBOX[t[2] as usize],
                    SBOX[t[3] as usize],
                    SBOX[t[0] as usize],
                ];
            }
            for j in 0..4 {
                w[i][j] = w[i - 4][j] ^ t[j];
            }
        }
        let mut s = [0u8; 16];
        for i in 0..16 {
            s[i] = pt[i] ^ key[i];
        }
        for r in 1..=10 {
            for b in &mut s {
                *b = SBOX[*b as usize];
            }
            s = [
                s[0], s[5], s[10], s[15], s[4], s[9], s[14], s[3], s[8], s[13], s[2], s[7], s[12], s[1], s[6], s[11],
            ];
            if r < 10 {
                for c in 0..4 {
                    let (a, b, cc, d) = (s[4 * c], s[4 * c + 1], s[4 * c + 2], s[4 * c + 3]);
                    let t = a ^ b ^ cc ^ d;
                    s[4 * c] = a ^ t ^ xtime(a ^ b);
                    s[4 * c + 1] = b ^ t ^ xtime(b ^ cc);
                    s[4 * c + 2] = cc ^ t ^ xtime(cc ^ d);
                    s[4 * c + 3] = d ^ t ^ xtime(d ^ a);
                }
            }
            for c in 0..4 {
                for j in 0..4 {
                    s[4 * c + j] ^= w[4 * r + c][j];
                }
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fips_197_test_aes_sanity() {
        let key = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        let pt = [
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
        ];
        assert_eq!(
            test_aes::encrypt_block(&key, &pt),
            [
                0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4, 0xc5, 0x5a,
            ]
        );
    }

    #[test]
    fn core_spec_vol6_part_c_sample_data_1_matches_bit_for_bit() {
        // Bluetooth Core Spec Vol 6, Part C, Section 1 (Start Encryption & Data PDUs):
        // LTK (MSB first) = 4C68384139F574D836BCF34E9DFB01BF
        let ltk_be = [
            0x4C, 0x68, 0x38, 0x41, 0x39, 0xF5, 0x74, 0xD8, 0x36, 0xBC, 0xF3, 0x4E, 0x9D, 0xFB, 0x01, 0xBF,
        ];
        let ltk_le = reverse_16(&ltk_be);
        let skd_m = [0x13, 0x02, 0xF1, 0xE0, 0xDF, 0xCE, 0xBD, 0xAC];
        let skd_s = [0x79, 0x68, 0x57, 0x46, 0x35, 0x24, 0x13, 0x02];
        let iv_m = [0x24, 0xAB, 0xDC, 0xBA];
        let iv_s = [0xBE, 0xBA, 0xAF, 0xDE];

        let mut aes = test_aes::encrypt_block;
        let mut central = BleCcm::new(&mut aes, &ltk_le, &skd_m, &skd_s, &iv_m, &iv_s, false);
        let mut peripheral = BleCcm::new(&mut aes, &ltk_le, &skd_m, &skd_s, &iv_m, &iv_s, true);

        // Session key SK (MSB first) = 99AD1B5226A37E3E058E3B8E27C2C666
        assert_eq!(
            central.session_key(),
            &[
                0x99, 0xAD, 0x1B, 0x52, 0x26, 0xA3, 0x7E, 0x3E, 0x05, 0x8E, 0x3B, 0x8E, 0x27, 0xC2, 0xC6, 0x66
            ]
        );
        assert_eq!(central.session_key(), peripheral.session_key());

        // Packet 0 (Central -> Peripheral): LL_START_ENC_RSP (hdr0=0x03, payload=[0x06])
        // Expected wire ciphertext + MIC = 9F CD A7 F4 48
        let mut ct = [0u8; 64];
        let n = central.encrypt_pdu(&mut aes, 0x03, &[0x06], &mut ct).unwrap();
        assert_eq!(&ct[..n], &[0x9F, 0xCD, 0xA7, 0xF4, 0x48]);

        let mut pt = [0u8; 64];
        let pn = peripheral.decrypt_pdu(&mut aes, 0x03, &ct[..n], &mut pt).unwrap();
        assert_eq!(&pt[..pn], &[0x06]);

        // Packet 0 (Peripheral -> Central): LL_START_ENC_RSP (hdr0=0x0F, payload=[0x06])
        // Expected wire ciphertext + MIC = A3 4C 13 A4 15
        let n2 = peripheral.encrypt_pdu(&mut aes, 0x0F, &[0x06], &mut ct).unwrap();
        assert_eq!(&ct[..n2], &[0xA3, 0x4C, 0x13, 0xA4, 0x15]);

        let pn2 = central.decrypt_pdu(&mut aes, 0x0F, &ct[..n2], &mut pt).unwrap();
        assert_eq!(&pt[..pn2], &[0x06]);

        // Packet 1 (Central -> Peripheral): 27-byte Data PDU (hdr0=0x06)
        let data_pt = [
            0x17, 0x00, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x6B, 0x6C, 0x6D, 0x6E, 0x6F, 0x70, 0x71, 0x32,
            0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x30, 0x31,
        ];
        let n3 = central.encrypt_pdu(&mut aes, 0x06, &data_pt, &mut ct).unwrap();
        assert_eq!(n3, 31);
        assert_eq!(
            &ct[..n3],
            &[
                0x7A, 0x70, 0xD6, 0x64, 0x15, 0x22, 0x6D, 0xF2, 0x6B, 0x17, 0x83, 0x9A, 0x06, 0x04, 0x05, 0x59, 0x6B,
                0xD5, 0x57, 0x48, 0x78, 0x68, 0x5A, 0x93, 0xE7, 0xF6, 0x33, 0xA0, 0x0E, 0xEE, 0x41,
            ]
        );
        // Header bits NESN/SN/MD differ on wire (0x1E vs 0x06) -> AAD still matches!
        let pn3 = peripheral.decrypt_pdu(&mut aes, 0x1E, &ct[..n3], &mut pt).unwrap();
        assert_eq!(&pt[..pn3], &data_pt);
    }

    #[test]
    fn empty_pdus_do_not_encrypt_or_advance_counters_and_bad_mic_fails() {
        let mut aes = test_aes::encrypt_block;
        let mut a = BleCcm::from_session_key([0x11; 16], [0x22; 8], false);
        let mut b = BleCcm::from_session_key([0x11; 16], [0x22; 8], true);

        let mut buf = [0u8; 32];
        assert_eq!(a.encrypt_pdu(&mut aes, 0x01, &[], &mut buf), Ok(0));
        assert_eq!(b.decrypt_pdu(&mut aes, 0x01, &[], &mut buf), Ok(0));
        assert_eq!(a.tx_counter(), 0);
        assert_eq!(b.rx_counter(), 0);

        let n = a.encrypt_pdu(&mut aes, 0x02, b"hello ble", &mut buf).unwrap();
        assert_eq!(n, 9 + 4);
        assert_eq!(a.tx_counter(), 1);

        // Tamper 1 bit -> MicMismatch and rx_counter stays 0.
        buf[3] ^= 0x01;
        let mut out = [0xAAu8; 32];
        assert_eq!(
            b.decrypt_pdu(&mut aes, 0x02, &buf[..n], &mut out),
            Err(CcmError::MicMismatch)
        );
        assert_eq!(b.rx_counter(), 0);
        assert_eq!(&out[..9], &[0u8; 9]); // plaintext buffer zeroed on auth failure

        // Restore bit -> succeeds and advances rx_counter.
        buf[3] ^= 0x01;
        let pn = b.decrypt_pdu(&mut aes, 0x02, &buf[..n], &mut out).unwrap();
        assert_eq!(&out[..pn], b"hello ble");
        assert_eq!(b.rx_counter(), 1);
    }
}
