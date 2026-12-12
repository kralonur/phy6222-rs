//! BLE 5.x Extended Advertising (`ADV_EXT_IND` + `AUX_ADV_IND`) PDU builder and
//! parser (Bluetooth Core Specification Vol 6, Part B, §2.3.1.5 & §2.3.4).
//!
//! Supports up to 255-byte advertising PDUs (~240 bytes of AD payload in a
//! single `AUX_ADV_IND` packet) across `LE 1M`, `LE 2M`, and `LE Coded`
//! (`S=2` / `S=8` Long Range) PHYs.

use super::{AdIter, BlePhy, Error, PduType};

/// Maximum BLE 5.x advertising PDU payload length (excluding the 2-byte header).
pub const MAX_EXT_PAYLOAD_LEN: usize = 255;
/// Maximum BLE 5.x advertising PDU wire length (`2` header + `255` payload).
pub const MAX_EXT_PDU_LEN: usize = 2 + MAX_EXT_PAYLOAD_LEN;

// Extended Header Flag bit positions (Vol 6, Part B, §2.3.4, Table 2.13).
const FLAG_ADVA: u8 = 1 << 0;
const FLAG_TARGETA: u8 = 1 << 1;
const FLAG_CTE_INFO: u8 = 1 << 2;
const FLAG_ADI: u8 = 1 << 3;
const FLAG_AUX_PTR: u8 = 1 << 4;
const FLAG_SYNC_INFO: u8 = 1 << 5;
const FLAG_TX_POWER: u8 = 1 << 6;

/// Advertising Mode (`AdvMode`) bits in the Common Extended Advertising Payload.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum AdvMode {
    /// Non-connectable and non-scannable undirected (`0b00`).
    #[default]
    NonConnNonScan = 0b00,
    /// Connectable undirected (`0b01`).
    Connectable = 0b01,
    /// Scannable undirected (`0b10`).
    Scannable = 0b10,
}

impl AdvMode {
    const fn from_bits(bits: u8) -> Option<Self> {
        match bits & 0b11 {
            0b00 => Some(Self::NonConnNonScan),
            0b01 => Some(Self::Connectable),
            0b10 => Some(Self::Scannable),
            _ => None,
        }
    }
}

/// 16-bit Advertising Data Info (`ADI`) field (`DID[11:0]` + `SID[15:12]`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct AdvDataInfo {
    /// 12-bit Advertising Data ID (`0..=0x0FFF`).
    pub did: u16,
    /// 4-bit Advertising Set ID (`0..=0x0F`).
    pub sid: u8,
}

impl AdvDataInfo {
    /// Encodes `ADI` into 2 little-endian wire bytes.
    pub const fn encode(self) -> [u8; 2] {
        let raw = (self.did & 0x0FFF) | (((self.sid as u16) & 0x0F) << 12);
        raw.to_le_bytes()
    }

    /// Decodes 2 little-endian wire bytes into `AdvDataInfo`.
    pub const fn decode(bytes: [u8; 2]) -> Self {
        let raw = u16::from_le_bytes(bytes);
        Self {
            did: raw & 0x0FFF,
            sid: ((raw >> 12) & 0x0F) as u8,
        }
    }
}

/// 24-bit Auxiliary Pointer (`AuxPtr`) pointing from `ADV_EXT_IND` to a
/// secondary `AUX_ADV_IND` packet (Vol 6, Part B, §2.3.4.5).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct AuxPtr {
    /// Secondary BLE data channel index (`0..=36`).
    pub channel: u8,
    /// Clock accuracy: `false` = 51–500 ppm, `true` = 0–50 ppm.
    pub ca_50ppm: bool,
    /// Offset from the start of the `ADV_EXT_IND` packet to the start of the
    /// `AUX_ADV_IND` packet in microseconds (quantized to 30 µs or 300 µs units).
    pub offset_us: u32,
    /// Secondary channel PHY (`Le1M`, `Le2M`, `LeCodedS2`, or `LeCodedS8`).
    pub phy: BlePhy,
}

impl AuxPtr {
    /// Encodes `AuxPtr` into 3 wire bytes.
    ///
    /// Automatically chooses 30 µs units for offsets up to `245_730 µs` and
    /// 300 µs units up to `2_457_300 µs`.
    pub const fn encode(self) -> [u8; 3] {
        let ch = if self.channel > 36 { 36u32 } else { self.channel as u32 };
        let ca = if self.ca_50ppm { 1u32 << 6 } else { 0 };
        let (unit_bit, raw_offset) = if self.offset_us <= 8191 * 30 {
            (0u32, self.offset_us / 30)
        } else {
            let steps = self.offset_us / 300;
            (1u32 << 7, if steps > 8191 { 8191 } else { steps })
        };
        let phy_code: u32 = match self.phy {
            BlePhy::Le1M => 0,
            BlePhy::Le2M => 1,
            BlePhy::LeCodedS2 | BlePhy::LeCodedS8 => 2,
        };
        let word = ch | ca | unit_bit | ((raw_offset & 0x1FFF) << 8) | ((phy_code & 0x07) << 21);
        [word as u8, (word >> 8) as u8, (word >> 16) as u8]
    }

    /// Decodes 3 wire bytes into [`AuxPtr`]. Returns `None` if the channel is
    /// `> 36` or the PHY code is reserved (`> 2`).
    pub const fn decode(bytes: [u8; 3]) -> Option<Self> {
        let word = (bytes[0] as u32) | ((bytes[1] as u32) << 8) | ((bytes[2] as u32) << 16);
        let channel = (word & 0x3F) as u8;
        if channel > 36 {
            return None;
        }
        let ca_50ppm = (word & (1 << 6)) != 0;
        let unit_us = if (word & (1 << 7)) != 0 { 300u32 } else { 30u32 };
        let offset_us = ((word >> 8) & 0x1FFF) * unit_us;
        let phy = match (word >> 21) & 0x07 {
            0 => BlePhy::Le1M,
            1 => BlePhy::Le2M,
            2 => BlePhy::LeCodedS8,
            _ => return None,
        };
        Some(Self {
            channel,
            ca_50ppm,
            offset_us,
            phy,
        })
    }
}

/// BLE 5.x Extended Advertising wire PDU (`ADV_EXT_IND` or `AUX_ADV_IND`),
/// up to 257 bytes (`2` header + `255` payload).
#[derive(Clone, Debug)]
pub struct ExtAdvPdu {
    buf: [u8; MAX_EXT_PDU_LEN],
    len: usize,
    adv_data_offset: usize,
}

impl ExtAdvPdu {
    /// Builds a primary-channel `ADV_EXT_IND` PDU pointing to a secondary
    /// `AUX_ADV_IND` via `aux_ptr` (Vol 6, Part B, §2.3.1.5).
    ///
    /// Carries `ADI`, `AuxPtr`, and optional `TxPower` (no `AdvA` or `AdvData`,
    /// keeping the primary channel packet compact as recommended by BLE 5.x).
    pub fn new_adv_ext_ind(mode: AdvMode, adi: AdvDataInfo, aux_ptr: AuxPtr, tx_power: Option<i8>) -> Self {
        let mut buf = [0u8; MAX_EXT_PDU_LEN];
        let mut flags = FLAG_ADI | FLAG_AUX_PTR;
        if tx_power.is_some() {
            flags |= FLAG_TX_POWER;
        }
        let mut pos = 3; // [0..2]=header, [2]=ext_hdr_len|adv_mode
        buf[pos] = flags;
        pos += 1;
        let adi_b = adi.encode();
        buf[pos..pos + 2].copy_from_slice(&adi_b);
        pos += 2;
        let aux_b = aux_ptr.encode();
        buf[pos..pos + 3].copy_from_slice(&aux_b);
        pos += 3;
        if let Some(p) = tx_power {
            buf[pos] = p as u8;
            pos += 1;
        }
        let ext_hdr_len = (pos - 3) as u8;
        buf[0] = PduType::AdvExtInd.raw();
        buf[1] = (pos - 2) as u8;
        buf[2] = (ext_hdr_len & 0x3F) | ((mode as u8) << 6);
        Self {
            buf,
            len: pos,
            adv_data_offset: pos,
        }
    }

    /// Builds a secondary-channel `AUX_ADV_IND` PDU carrying `AdvA`, `ADI`, and
    /// optional `TxPower`. Append AD structures with [`Self::add_ad`],
    /// [`Self::add_name`], [`Self::add_service_data_16`], etc. (up to ~240 bytes).
    pub fn new_aux_adv_ind(
        addr: [u8; 6],
        tx_random: bool,
        mode: AdvMode,
        adi: AdvDataInfo,
        tx_power: Option<i8>,
    ) -> Self {
        let mut buf = [0u8; MAX_EXT_PDU_LEN];
        let mut flags = FLAG_ADVA | FLAG_ADI;
        if tx_power.is_some() {
            flags |= FLAG_TX_POWER;
        }
        let mut pos = 3;
        buf[pos] = flags;
        pos += 1;
        buf[pos..pos + 6].copy_from_slice(&addr);
        pos += 6;
        let adi_b = adi.encode();
        buf[pos..pos + 2].copy_from_slice(&adi_b);
        pos += 2;
        if let Some(p) = tx_power {
            buf[pos] = p as u8;
            pos += 1;
        }
        let ext_hdr_len = (pos - 3) as u8;
        buf[0] = PduType::AdvExtInd.raw() | if tx_random { 1 << 6 } else { 0 };
        buf[1] = (pos - 2) as u8;
        buf[2] = (ext_hdr_len & 0x3F) | ((mode as u8) << 6);
        Self {
            buf,
            len: pos,
            adv_data_offset: pos,
        }
    }

    /// Raw wire bytes (`header[0..2]` + `payload[2..len]`, without CRC).
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    /// Total payload length (`header[1]`).
    pub const fn payload_len(&self) -> usize {
        self.len - 2
    }

    /// Length of the appended `AdvData` portion in bytes.
    pub const fn adv_data_len(&self) -> usize {
        self.len - self.adv_data_offset
    }

    /// Remaining byte capacity for additional AD structures in this PDU.
    pub const fn remaining_capacity(&self) -> usize {
        MAX_EXT_PDU_LEN - self.len
    }

    /// Appends one BLE AD structure (`[len = data.len() + 1, ad_type, data...]`).
    pub fn add_ad(&mut self, ad_type: u8, data: &[u8]) -> Result<(), Error> {
        let total = 2 + data.len();
        if data.len() > 253 || self.len + total > MAX_EXT_PDU_LEN {
            return Err(Error::PayloadTooLong);
        }
        self.buf[self.len] = (1 + data.len()) as u8;
        self.buf[self.len + 1] = ad_type;
        self.buf[self.len + 2..self.len + total].copy_from_slice(data);
        self.len += total;
        self.buf[1] = (self.len - 2) as u8;
        Ok(())
    }

    /// Appends a BLE Flags AD structure (`0x01`).
    pub fn add_flags(&mut self, flags: u8) -> Result<(), Error> {
        self.add_ad(0x01, &[flags])
    }

    /// Appends a Complete Local Name AD structure (`0x09`).
    pub fn add_name(&mut self, name: &str) -> Result<(), Error> {
        self.add_ad(0x09, name.as_bytes())
    }

    /// Appends a 16-bit Service Data AD structure (`0x16`).
    pub fn add_service_data_16(&mut self, uuid16: u16, payload: &[u8]) -> Result<(), Error> {
        let total = 4 + payload.len();
        if payload.len() > 251 || self.len + total > MAX_EXT_PDU_LEN {
            return Err(Error::PayloadTooLong);
        }
        self.buf[self.len] = (3 + payload.len()) as u8;
        self.buf[self.len + 1] = 0x16;
        self.buf[self.len + 2..self.len + 4].copy_from_slice(&uuid16.to_le_bytes());
        self.buf[self.len + 4..self.len + total].copy_from_slice(payload);
        self.len += total;
        self.buf[1] = (self.len - 2) as u8;
        Ok(())
    }

    /// Appends a Manufacturer Specific Data AD structure (`0xFF`).
    pub fn add_manufacturer_data(&mut self, company_id: u16, payload: &[u8]) -> Result<(), Error> {
        let total = 4 + payload.len();
        if payload.len() > 251 || self.len + total > MAX_EXT_PDU_LEN {
            return Err(Error::PayloadTooLong);
        }
        self.buf[self.len] = (3 + payload.len()) as u8;
        self.buf[self.len + 1] = 0xFF;
        self.buf[self.len + 2..self.len + 4].copy_from_slice(&company_id.to_le_bytes());
        self.buf[self.len + 4..self.len + total].copy_from_slice(payload);
        self.len += total;
        self.buf[1] = (self.len - 2) as u8;
        Ok(())
    }

    /// Appends a BTHome v2 unencrypted service data AD structure (`UUID 0xFCD2`).
    pub fn add_bthome_v2(&mut self, objects: &[u8]) -> Result<(), Error> {
        let total = 5 + objects.len();
        if objects.len() > 250 || self.len + total > MAX_EXT_PDU_LEN {
            return Err(Error::PayloadTooLong);
        }
        self.buf[self.len] = (4 + objects.len()) as u8;
        self.buf[self.len + 1] = 0x16;
        self.buf[self.len + 2..self.len + 4].copy_from_slice(&0xFCD2u16.to_le_bytes());
        self.buf[self.len + 4] = 0x40;
        self.buf[self.len + 5..self.len + total].copy_from_slice(objects);
        self.len += total;
        self.buf[1] = (self.len - 2) as u8;
        Ok(())
    }
}

/// Decoded Common Extended Advertising Payload (`ADV_EXT_IND` / `AUX_ADV_IND`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParsedExtAdv<'a> {
    /// `TxAdd` bit from PDU header byte 0.
    pub tx_random: bool,
    /// `RxAdd` bit from PDU header byte 0.
    pub rx_random: bool,
    /// `AdvMode` (non-connectable, connectable, or scannable).
    pub mode: AdvMode,
    /// Optional 6-byte Advertiser Address (`AdvA`).
    pub adv_addr: Option<[u8; 6]>,
    /// Optional 6-byte Target Address (`TargetA`).
    pub target_addr: Option<[u8; 6]>,
    /// Optional 1-byte Constant Tone Extension info (`CTEInfo`).
    pub cte_info: Option<u8>,
    /// Optional 16-bit Advertising Data Info (`ADI`).
    pub adi: Option<AdvDataInfo>,
    /// Optional 24-bit Auxiliary Pointer (`AuxPtr`).
    pub aux_ptr: Option<AuxPtr>,
    /// Optional signed TX power in dBm (`TxPower`).
    pub tx_power: Option<i8>,
    /// Trailing `AdvData` bytes (empty on typical primary `ADV_EXT_IND`).
    pub adv_data: &'a [u8],
}

impl<'a> ParsedExtAdv<'a> {
    /// Iterates over well-formed AD structures in [`Self::adv_data`].
    pub fn ad_structures(&self) -> AdIter<'a> {
        AdIter { rest: self.adv_data }
    }
}

/// Parses a raw BLE Extended Advertising PDU (`header[0..2]` + `payload`,
/// without CRC) with PDU type `0x07`. Returns `None` if malformed or truncated.
pub fn parse_ext_adv(raw: &[u8]) -> Option<ParsedExtAdv<'_>> {
    if raw.len() < 3 {
        return None;
    }
    if PduType::from_header(raw[0]) != PduType::AdvExtInd {
        return None;
    }
    let payload_len = usize::from(raw[1]);
    if payload_len == 0 || raw.len() < 2 + payload_len {
        return None;
    }
    let payload = &raw[2..2 + payload_len];
    let ext_hdr_len = usize::from(payload[0] & 0x3F);
    let mode = AdvMode::from_bits(payload[0] >> 6)?;
    if 1 + ext_hdr_len > payload.len() {
        return None;
    }

    let mut adv_addr = None;
    let mut target_addr = None;
    let mut cte_info = None;
    let mut adi = None;
    let mut aux_ptr = None;
    let mut tx_power = None;

    if ext_hdr_len > 0 {
        let ext_hdr = &payload[1..1 + ext_hdr_len];
        let flags = ext_hdr[0];
        let mut p = 1usize;

        if flags & FLAG_ADVA != 0 {
            if p + 6 > ext_hdr.len() {
                return None;
            }
            let mut a = [0u8; 6];
            a.copy_from_slice(&ext_hdr[p..p + 6]);
            adv_addr = Some(a);
            p += 6;
        }
        if flags & FLAG_TARGETA != 0 {
            if p + 6 > ext_hdr.len() {
                return None;
            }
            let mut a = [0u8; 6];
            a.copy_from_slice(&ext_hdr[p..p + 6]);
            target_addr = Some(a);
            p += 6;
        }
        if flags & FLAG_CTE_INFO != 0 {
            if p + 1 > ext_hdr.len() {
                return None;
            }
            cte_info = Some(ext_hdr[p]);
            p += 1;
        }
        if flags & FLAG_ADI != 0 {
            if p + 2 > ext_hdr.len() {
                return None;
            }
            adi = Some(AdvDataInfo::decode([ext_hdr[p], ext_hdr[p + 1]]));
            p += 2;
        }
        if flags & FLAG_AUX_PTR != 0 {
            if p + 3 > ext_hdr.len() {
                return None;
            }
            aux_ptr = Some(AuxPtr::decode([ext_hdr[p], ext_hdr[p + 1], ext_hdr[p + 2]])?);
            p += 3;
        }
        if flags & FLAG_SYNC_INFO != 0 {
            if p + 18 > ext_hdr.len() {
                return None;
            }
            p += 18;
        }
        if flags & FLAG_TX_POWER != 0 {
            if p + 1 > ext_hdr.len() {
                return None;
            }
            tx_power = Some(ext_hdr[p] as i8);
        }
    }

    Some(ParsedExtAdv {
        tx_random: (raw[0] & (1 << 6)) != 0,
        rx_random: (raw[0] & (1 << 7)) != 0,
        mode,
        adv_addr,
        target_addr,
        cte_info,
        adi,
        aux_ptr,
        tx_power,
        adv_data: &payload[1 + ext_hdr_len..],
    })
}

/// Check the secondary PDU against the primary that led us here.
pub(super) fn matches_aux(raw: &[u8], mode: AdvMode, adi: AdvDataInfo) -> bool {
    parse_ext_adv(raw).is_some_and(|p| p.mode == mode && p.adi == Some(adi))
}

/// Estimates primary `ADV_EXT_IND` packet airtime in microseconds for scheduling
/// `AuxPtr` offsets across Ch 37, 38, and 39.
pub(super) const fn primary_airtime_us(phy: BlePhy, pdu_wire_len: usize) -> u32 {
    let total_bytes = pdu_wire_len as u32 + 4 + 3; // AA(4) + PDU + CRC(3)
    match phy {
        BlePhy::Le1M => (1 + total_bytes) * 8,
        BlePhy::Le2M => (2 + total_bytes) * 4,
        // The access address is already in the fixed S=8 block.
        BlePhy::LeCodedS2 => 376 + (total_bytes - 4) * 16 + 6,
        BlePhy::LeCodedS8 => 376 + (total_bytes - 4) * 64 + 24,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn airtime_counts_access_address_once() {
        assert_eq!(primary_airtime_us(BlePhy::Le1M, 10), 144);
        assert_eq!(primary_airtime_us(BlePhy::Le2M, 10), 76);
        assert_eq!(primary_airtime_us(BlePhy::LeCodedS2, 10), 590);
        assert_eq!(primary_airtime_us(BlePhy::LeCodedS8, 10), 1232);
    }

    #[test]
    fn rejects_unrelated_secondary_packets() {
        let adi = AdvDataInfo { did: 3, sid: 2 };
        let mode = AdvMode::Connectable;
        let aux = ExtAdvPdu::new_aux_adv_ind([0; 6], false, mode, adi, None);
        assert!(matches_aux(aux.as_bytes(), mode, adi));
        assert!(!matches_aux(aux.as_bytes(), AdvMode::Scannable, adi));
        assert!(!matches_aux(aux.as_bytes(), mode, AdvDataInfo { did: 4, ..adi }));
        assert!(!matches_aux(&[0, 1, 0], mode, adi));
    }

    #[test]
    fn aux_ptr_encodes_and_decodes_30us_and_300us_units_across_phys() {
        let ptr_1m = AuxPtr {
            channel: 12,
            ca_50ppm: true,
            offset_us: 2_400,
            phy: BlePhy::Le1M,
        };
        assert_eq!(AuxPtr::decode(ptr_1m.encode()), Some(ptr_1m));

        let ptr_2m = AuxPtr {
            channel: 36,
            ca_50ppm: false,
            offset_us: 300_000, // forces 300 µs unit bit
            phy: BlePhy::Le2M,
        };
        let encoded = ptr_2m.encode();
        assert_ne!(encoded[0] & (1 << 7), 0); // offset_units = 1 (300 µs)
        assert_eq!(AuxPtr::decode(encoded), Some(ptr_2m));

        let ptr_coded = AuxPtr {
            channel: 0,
            ca_50ppm: true,
            offset_us: 6_000,
            phy: BlePhy::LeCodedS8,
        };
        assert_eq!(AuxPtr::decode(ptr_coded.encode()), Some(ptr_coded));

        // Reserved channel (>36) and reserved PHY (>2) rejected
        assert_eq!(AuxPtr::decode([37, 0, 0]), None);
        assert_eq!(AuxPtr::decode([0, 0, 3 << 5]), None);
    }

    #[test]
    fn adv_ext_ind_and_large_aux_adv_ind_roundtrip() {
        let adi = AdvDataInfo { did: 0x0A55, sid: 7 };
        let aux = AuxPtr {
            channel: 17,
            ca_50ppm: true,
            offset_us: 3_000,
            phy: BlePhy::Le2M,
        };
        let ext = ExtAdvPdu::new_adv_ext_ind(AdvMode::NonConnNonScan, adi, aux, Some(4));
        let parsed = parse_ext_adv(ext.as_bytes()).expect("valid ADV_EXT_IND");
        assert_eq!(parsed.mode, AdvMode::NonConnNonScan);
        assert_eq!(parsed.adi, Some(adi));
        assert_eq!(parsed.aux_ptr, Some(aux));
        assert_eq!(parsed.tx_power, Some(4));
        assert!(parsed.adv_addr.is_none());
        assert!(parsed.adv_data.is_empty());

        let mac = [0x11, 0x22, 0x33, 0x44, 0x55, 0xC6];
        let mut aux_pdu = ExtAdvPdu::new_aux_adv_ind(mac, true, AdvMode::NonConnNonScan, adi, Some(-2));
        aux_pdu.add_flags(0x06).unwrap();
        aux_pdu.add_name("PHY6222-EXT-2M").unwrap();
        let big_payload = [0xABu8; 180];
        aux_pdu.add_manufacturer_data(0xFFFF, &big_payload).unwrap();
        assert!(aux_pdu.adv_data_len() > 195);
        assert!(aux_pdu.as_bytes().len() <= MAX_EXT_PDU_LEN);

        let parsed_aux = parse_ext_adv(aux_pdu.as_bytes()).expect("valid AUX_ADV_IND");
        assert!(parsed_aux.tx_random);
        assert_eq!(parsed_aux.adv_addr, Some(mac));
        assert_eq!(parsed_aux.adi, Some(adi));
        assert_eq!(parsed_aux.tx_power, Some(-2));
        let mut ads = parsed_aux.ad_structures();
        let f = ads.next().unwrap();
        assert_eq!((f.ad_type, f.data), (0x01, &[0x06][..]));
        let n = ads.next().unwrap();
        assert_eq!((n.ad_type, n.data), (0x09, b"PHY6222-EXT-2M".as_slice()));
        let m = ads.next().unwrap();
        assert_eq!(m.ad_type, 0xFF);
        assert_eq!(&m.data[..2], &0xFFFFu16.to_le_bytes());
        assert_eq!(&m.data[2..], &big_payload[..]);
        assert!(ads.next().is_none());
    }

    #[test]
    fn parser_rejects_non_ext_and_truncated_pdus() {
        assert!(parse_ext_adv(&[]).is_none());
        assert!(parse_ext_adv(&[0x02, 0x06, 0, 0, 0, 0, 0, 0]).is_none()); // ADV_NONCONN_IND
        assert!(parse_ext_adv(&[0x07, 0x05, 0x04, 0x01]).is_none()); // declared len > slice
        assert!(parse_ext_adv(&[0x07, 0x02, 0x01, 0x01]).is_none()); // AdvA flag set but 0 addr bytes
    }
}
