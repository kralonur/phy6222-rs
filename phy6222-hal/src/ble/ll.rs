//! Pure-Rust Bluetooth Low Energy (BLE 4.2 / 5.x) Link Layer protocol core.
//!
//! Hardware-independent wire codecs, channel selection algorithms (CSA #1 and
//! CSA #2 verified against Bluetooth Core Spec Vol 6 Part C sample data), and
//! a peripheral connection state machine (SN/NESN acknowledgement, instant
//! updates, and LL control PDU handling).
//!
//! This module forms the protocol layer for building a pure-Rust BLE
//! peripheral Link Layer / `bt-hci` controller on top of [`super::BleRadio`].

use super::BlePhy;

/// Standard BLE advertising channel Access Address (`0x8E89BED6`).
pub const ADV_ACCESS_ADDRESS: u32 = 0x8E89_BED6;
/// Standard BLE advertising channel 24-bit CRC initialization (`0x555555`).
pub const ADV_CRC_INIT: u32 = 0x55_5555;
/// Number of BLE data channels (`0..=36`).
pub const NUM_DATA_CHANNELS: usize = 37;

/// Validates a 32-bit BLE Data Channel Access Address per Bluetooth Core Spec
/// Vol 6 Part B §2.1.2.
pub const fn is_valid_access_address(aa: u32) -> bool {
    // Must not equal the advertising access address or differ in only 1 bit.
    let diff = aa ^ ADV_ACCESS_ADDRESS;
    if diff == 0 || diff.count_ones() <= 1 {
        return false;
    }
    // Must not have all four octets equal.
    let b0 = aa as u8;
    let b1 = (aa >> 8) as u8;
    let b2 = (aa >> 16) as u8;
    let b3 = (aa >> 24) as u8;
    if b0 == b1 && b1 == b2 && b2 == b3 {
        return false;
    }
    // No more than 6 consecutive zeros or ones, and at least 2 transitions in the 6 MSBs.
    let mut run = 1u32;
    let mut transitions = 0u32;
    let mut msb_transitions = 0u32;
    let mut i = 1u32;
    while i < 32 {
        let cur = (aa >> i) & 1;
        let prev = (aa >> (i - 1)) & 1;
        if cur == prev {
            run += 1;
            if run > 6 {
                return false;
            }
        } else {
            run = 1;
            transitions += 1;
            if i >= 26 {
                msb_transitions += 1;
            }
        }
        i += 1;
    }
    transitions <= 24 && msb_transitions >= 2
}

/// Generates a Bluetooth-spec-compliant 32-bit Data Channel Access Address from
/// an arbitrary 32-bit entropy seed.
pub const fn generate_access_address(seed: u32) -> u32 {
    let mut x = seed ^ 0xA55A_5AA5;
    let mut attempts = 0u32;
    while attempts < 256 {
        // xorshift32 mixing
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x = x.wrapping_add(0x9E37_79B9);
        if is_valid_access_address(x) {
            return x;
        }
        attempts += 1;
    }
    0x5065_5DAB
}

/// Picks the preferred BLE PHY from a PHY bitmask (`0x01`=1M, `0x02`=2M, `0x04`=Coded),
/// preferring 2M > 1M > Coded S=2.
pub const fn choose_phy_from_mask(mask: u8) -> Option<BlePhy> {
    if (mask & 0x02) != 0 {
        Some(BlePhy::Le2M)
    } else if (mask & 0x01) != 0 {
        Some(BlePhy::Le1M)
    } else if (mask & 0x04) != 0 {
        Some(BlePhy::LeCodedS2)
    } else {
        None
    }
}

/// Link Layer codec or protocol error.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum LlError {
    /// PDU bytes are shorter than required or have a mismatched length field.
    MalformedPdu,
    /// PDU type does not match the expected packet type.
    UnexpectedPduType,
    /// Channel map has fewer than 2 used channels (forbidden by BLE Core Spec).
    InvalidChannelMap,
    /// Hop increment is outside the legal `5..=16` range.
    InvalidHopIncrement,
    /// Connection interval is outside the legal `6..=3200` (7.5 ms..4 s) range.
    InvalidInterval,
    /// Output buffer is too small to hold the encoded PDU.
    BufferTooSmall,
}

/// Maps a BLE data channel index (`0..=36`) to the PHY6222 RF frequency offset
/// (`2400 + rf_channel` MHz).
///
/// - Channels `0..=10` → `2404..=2424 MHz` (skips Adv Ch 37 at 2402 MHz)
/// - Channels `11..=36` → `2428..=2478 MHz` (skips Adv Ch 38 at 2426 MHz and Ch 39 at 2480 MHz)
pub const fn data_channel_rf_index(ble_ch: u8) -> u8 {
    if ble_ch <= 10 {
        4 + ble_ch * 2
    } else if ble_ch <= 36 {
        28 + (ble_ch - 11) * 2
    } else {
        2
    }
}

/// 37-bit BLE data channel map (`0..=36`) with precomputed remapping table.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ChannelMap {
    /// Raw 5-byte little-endian channel map (bits 37..39 masked to zero).
    raw: [u8; 5],
    /// Sorted list of used channel indices (`0..used_len`).
    used: [u8; NUM_DATA_CHANNELS],
    used_len: u8,
}

impl ChannelMap {
    /// Creates a validated channel map from its 5-byte BLE wire representation.
    /// Returns [`LlError::InvalidChannelMap`] if fewer than 2 channels are set.
    pub fn from_bytes(mut raw: [u8; 5]) -> Result<Self, LlError> {
        raw[4] &= 0x1F; // only bits 0..=36 are valid data channels
        let mut used = [0u8; NUM_DATA_CHANNELS];
        let mut used_len = 0u8;
        for ch in 0..NUM_DATA_CHANNELS {
            if (raw[ch / 8] & (1u8 << (ch % 8))) != 0 {
                used[usize::from(used_len)] = ch as u8;
                used_len += 1;
            }
        }
        if used_len < 2 {
            return Err(LlError::InvalidChannelMap);
        }
        Ok(Self { raw, used, used_len })
    }

    /// Creates a channel map with all 37 data channels enabled.
    pub fn all() -> Self {
        Self::from_bytes([0xFF, 0xFF, 0xFF, 0xFF, 0x1F]).expect("all 37 channels is valid")
    }

    /// Raw 5-byte little-endian channel map.
    pub const fn as_bytes(&self) -> [u8; 5] {
        self.raw
    }

    /// Number of used channels (`2..=37`).
    pub const fn used_count(&self) -> u8 {
        self.used_len
    }

    /// Returns `true` if data channel `ch` (`0..=36`) is marked used.
    pub const fn is_used(&self, ch: u8) -> bool {
        let idx = ch as usize;
        if idx >= NUM_DATA_CHANNELS {
            return false;
        }
        (self.raw[idx / 8] & (1u8 << (idx % 8))) != 0
    }

    /// Returns the `index`-th used channel (`index < self.used_count()`).
    pub const fn remapped(&self, index: usize) -> u8 {
        self.used[index % (self.used_len as usize)]
    }
}

/// BLE Channel Selection Algorithm #1 (Core Spec Vol 6 Part B §4.5.8.2).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Csa1 {
    last_unmapped: u8,
    hop: u8,
}

impl Csa1 {
    /// Creates a CSA #1 state with `hop` (`5..=16`).
    pub fn new(hop: u8) -> Result<Self, LlError> {
        if !(5..=16).contains(&hop) {
            return Err(LlError::InvalidHopIncrement);
        }
        Ok(Self { last_unmapped: 0, hop })
    }

    /// Advances one connection event and returns the selected data channel (`0..=36`).
    pub fn next_channel(&mut self, map: &ChannelMap) -> u8 {
        let unmapped = (self.last_unmapped + self.hop) % (NUM_DATA_CHANNELS as u8);
        self.last_unmapped = unmapped;
        if map.is_used(unmapped) {
            unmapped
        } else {
            map.remapped(usize::from(unmapped))
        }
    }
}

/// BLE Channel Selection Algorithm #2 (Core Spec Vol 6 Part B §4.5.8.3).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Csa2 {
    channel_id: u16,
}

impl Csa2 {
    /// Creates a CSA #2 selector from the connection's 32-bit Access Address.
    pub const fn from_access_address(access_address: u32) -> Self {
        let channel_id = ((access_address >> 16) ^ (access_address & 0xFFFF)) as u16;
        Self { channel_id }
    }

    /// Returns the 16-bit `channelIdentifier`.
    pub const fn channel_id(&self) -> u16 {
        self.channel_id
    }

    /// Computes `prn_e(counter, channel_id)` per Core Spec Vol 6 Part B §4.5.8.3.2.
    pub const fn prn_e(&self, counter: u16) -> u16 {
        let mut p = counter ^ self.channel_id;
        p = mam(perm(p), self.channel_id);
        p = mam(perm(p), self.channel_id);
        p = mam(perm(p), self.channel_id);
        p ^ self.channel_id
    }

    /// Selects the data channel (`0..=36`) for connection event `counter`.
    pub const fn channel_for_event(&self, counter: u16, map: &ChannelMap) -> u8 {
        let prn = self.prn_e(counter);
        let unmapped = (prn % (NUM_DATA_CHANNELS as u16)) as u8;
        if map.is_used(unmapped) {
            unmapped
        } else {
            let remap_idx = (((map.used_count() as u32) * (prn as u32)) >> 16) as usize;
            map.remapped(remap_idx)
        }
    }
}

const fn perm(v: u16) -> u16 {
    let lo = (v as u8).reverse_bits() as u16;
    let hi = ((v >> 8) as u8).reverse_bits() as u16;
    lo | (hi << 8)
}

const fn mam(a: u16, b: u16) -> u16 {
    ((17u32 * (a as u32) + (b as u32)) & 0xFFFF) as u16
}

/// Active channel selection algorithm for a BLE connection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ChannelSelection {
    /// Channel Selection Algorithm #1.
    Csa1(Csa1),
    /// Channel Selection Algorithm #2.
    Csa2(Csa2),
}

/// Decoded BLE `SCAN_REQ` PDU (`0x03`, 12-byte payload).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ScanReq {
    /// Scanner device address (6 bytes, LSB first).
    pub scan_addr: [u8; 6],
    /// `true` if `scan_addr` is a random address (`TxAdd = 1`).
    pub scan_random: bool,
    /// Target advertiser address (6 bytes, LSB first).
    pub adv_addr: [u8; 6],
    /// `true` if `adv_addr` is a random address (`RxAdd = 1`).
    pub adv_random: bool,
}

impl ScanReq {
    /// Parses a raw BLE advertising PDU (`header[0..2] + payload`) as `SCAN_REQ`.
    pub fn parse(raw: &[u8]) -> Result<Self, LlError> {
        if raw.len() < 14 {
            return Err(LlError::MalformedPdu);
        }
        if raw[0] & 0x0F != 0x03 {
            return Err(LlError::UnexpectedPduType);
        }
        if raw[1] != 12 {
            return Err(LlError::MalformedPdu);
        }
        let mut scan_addr = [0u8; 6];
        let mut adv_addr = [0u8; 6];
        scan_addr.copy_from_slice(&raw[2..8]);
        adv_addr.copy_from_slice(&raw[8..14]);
        Ok(Self {
            scan_addr,
            scan_random: (raw[0] & (1 << 6)) != 0,
            adv_addr,
            adv_random: (raw[0] & (1 << 7)) != 0,
        })
    }

    /// Encodes this `SCAN_REQ` into a 14-byte wire PDU (without CRC).
    pub fn encode(&self) -> [u8; 14] {
        let mut out = [0u8; 14];
        out[0] = 0x03 | if self.scan_random { 1 << 6 } else { 0 } | if self.adv_random { 1 << 7 } else { 0 };
        out[1] = 12;
        out[2..8].copy_from_slice(&self.scan_addr);
        out[8..14].copy_from_slice(&self.adv_addr);
        out
    }
}

/// Decoded BLE `CONNECT_IND` PDU (`0x05`, 34-byte payload).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct ConnectInd {
    /// Initiator (central) address (LSB first).
    pub init_addr: [u8; 6],
    /// `true` if `init_addr` is random (`TxAdd = 1`).
    pub init_random: bool,
    /// Advertiser (peripheral) address (LSB first).
    pub adv_addr: [u8; 6],
    /// `true` if `adv_addr` is random (`RxAdd = 1`).
    pub adv_random: bool,
    /// `true` if the initiator supports CSA #2 (`ChSel = 1`, header0 bit 5).
    pub ch_sel_2: bool,
    /// 32-bit connection Access Address.
    pub access_address: u32,
    /// 24-bit CRC initialization value.
    pub crc_init: u32,
    /// Transmit window size in units of 1.25 ms (`1..=8`).
    pub win_size: u8,
    /// Transmit window offset in units of 1.25 ms.
    pub win_offset: u16,
    /// Connection interval in units of 1.25 ms (`6..=3200`).
    pub interval: u16,
    /// Peripheral latency (number of skipped connection events).
    pub latency: u16,
    /// Supervision timeout in units of 10 ms (`10..=3200`).
    pub timeout: u16,
    /// Data channel map.
    pub channel_map: ChannelMap,
    /// CSA #1 hop increment (`5..=16`).
    pub hop: u8,
    /// Central sleep clock accuracy index (`0..=7`).
    pub sca: u8,
}

impl ConnectInd {
    /// Parses a raw BLE advertising PDU (`header[0..2] + 34-byte payload`) as `CONNECT_IND`.
    pub fn parse(raw: &[u8]) -> Result<Self, LlError> {
        if raw.len() < 36 {
            return Err(LlError::MalformedPdu);
        }
        if raw[0] & 0x0F != 0x05 {
            return Err(LlError::UnexpectedPduType);
        }
        if raw[1] != 34 {
            return Err(LlError::MalformedPdu);
        }
        let mut init_addr = [0u8; 6];
        let mut adv_addr = [0u8; 6];
        init_addr.copy_from_slice(&raw[2..8]);
        adv_addr.copy_from_slice(&raw[8..14]);

        let access_address = u32::from_le_bytes([raw[14], raw[15], raw[16], raw[17]]);
        let crc_init = u32::from_le_bytes([raw[18], raw[19], raw[20], 0]);
        let win_size = raw[21];
        let win_offset = u16::from_le_bytes([raw[22], raw[23]]);
        let interval = u16::from_le_bytes([raw[24], raw[25]]);
        let latency = u16::from_le_bytes([raw[26], raw[27]]);
        let timeout = u16::from_le_bytes([raw[28], raw[29]]);
        let channel_map = ChannelMap::from_bytes([raw[30], raw[31], raw[32], raw[33], raw[34]])?;
        let hop = raw[35] & 0x1F;
        let sca = raw[35] >> 5;

        if !(6..=3200).contains(&interval) {
            return Err(LlError::InvalidInterval);
        }
        if !(5..=16).contains(&hop) {
            return Err(LlError::InvalidHopIncrement);
        }

        Ok(Self {
            init_addr,
            init_random: (raw[0] & (1 << 6)) != 0,
            adv_addr,
            adv_random: (raw[0] & (1 << 7)) != 0,
            ch_sel_2: (raw[0] & (1 << 5)) != 0,
            access_address,
            crc_init,
            win_size,
            win_offset,
            interval,
            latency,
            timeout,
            channel_map,
            hop,
            sca,
        })
    }

    /// Encodes this `CONNECT_IND` into a 36-byte wire PDU (without CRC).
    pub fn encode(&self) -> [u8; 36] {
        let mut out = [0u8; 36];
        out[0] = 0x05
            | if self.ch_sel_2 { 1 << 5 } else { 0 }
            | if self.init_random { 1 << 6 } else { 0 }
            | if self.adv_random { 1 << 7 } else { 0 };
        out[1] = 34;
        out[2..8].copy_from_slice(&self.init_addr);
        out[8..14].copy_from_slice(&self.adv_addr);
        out[14..18].copy_from_slice(&self.access_address.to_le_bytes());
        let crc = self.crc_init.to_le_bytes();
        out[18..21].copy_from_slice(&crc[..3]);
        out[21] = self.win_size;
        out[22..24].copy_from_slice(&self.win_offset.to_le_bytes());
        out[24..26].copy_from_slice(&self.interval.to_le_bytes());
        out[26..28].copy_from_slice(&self.latency.to_le_bytes());
        out[28..30].copy_from_slice(&self.timeout.to_le_bytes());
        out[30..35].copy_from_slice(&self.channel_map.as_bytes());
        out[35] = (self.hop & 0x1F) | ((self.sca & 0x07) << 5);
        out
    }
}

/// BLE Data Channel Logical Link Identifier (`LLID`, 2 bits).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum Llid {
    /// Continuation fragment of an L2CAP message, or an Empty PDU (`0x01`).
    ContinueOrEmpty = 0x01,
    /// Start of an L2CAP message (`0x02`).
    Start = 0x02,
    /// Link Layer Control PDU (`0x03`).
    Control = 0x03,
}

impl Llid {
    /// Decodes a 2-bit LLID from data header byte 0.
    pub const fn from_bits(bits: u8) -> Option<Self> {
        match bits & 0x03 {
            0x01 => Some(Self::ContinueOrEmpty),
            0x02 => Some(Self::Start),
            0x03 => Some(Self::Control),
            _ => None,
        }
    }
}

/// 2-byte BLE Data Channel PDU header.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct DataHeader {
    /// Logical Link Identifier.
    pub llid: Llid,
    /// Next Expected Sequence Number.
    pub nesn: bool,
    /// Sequence Number.
    pub sn: bool,
    /// More Data flag.
    pub md: bool,
    /// Payload length in bytes (`0..=251`).
    pub len: u8,
}

impl DataHeader {
    /// Decodes a 2-byte data channel header.
    pub fn parse(bytes: [u8; 2]) -> Result<Self, LlError> {
        let llid = Llid::from_bits(bytes[0]).ok_or(LlError::MalformedPdu)?;
        Ok(Self {
            llid,
            nesn: (bytes[0] & (1 << 2)) != 0,
            sn: (bytes[0] & (1 << 3)) != 0,
            md: (bytes[0] & (1 << 4)) != 0,
            len: bytes[1],
        })
    }

    /// Encodes the 2-byte data channel header.
    pub const fn encode(self) -> [u8; 2] {
        let h0 = (self.llid as u8)
            | if self.nesn { 1 << 2 } else { 0 }
            | if self.sn { 1 << 3 } else { 0 }
            | if self.md { 1 << 4 } else { 0 };
        [h0, self.len]
    }
}

/// BLE Link Layer version parameters for `LL_VERSION_IND`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct VersionInfo {
    /// Link Layer version number (e.g. `0x08` = BLE 4.2, `0x09` = BLE 5.0).
    pub vers_nr: u8,
    /// Bluetooth SIG Company Identifier.
    pub comp_id: u16,
    /// Implementation subversion.
    pub sub_vers_nr: u16,
}

impl Default for VersionInfo {
    fn default() -> Self {
        Self {
            vers_nr: 0x09, // BLE 5.0
            comp_id: 0x0504,
            sub_vers_nr: 0x0001,
        }
    }
}

/// Decoded BLE Link Layer Control PDU (`LLID == 0x03`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum LlControlPdu {
    /// `LL_CONNECTION_UPDATE_IND` (`0x00`).
    ConnectionUpdateInd {
        /// New transmit window size (1.25 ms units).
        win_size: u8,
        /// New transmit window offset (1.25 ms units).
        win_offset: u16,
        /// New connection interval (1.25 ms units).
        interval: u16,
        /// New peripheral latency.
        latency: u16,
        /// New supervision timeout (10 ms units).
        timeout: u16,
        /// Connection event counter instant at which parameters take effect.
        instant: u16,
    },
    /// `LL_CHANNEL_MAP_IND` (`0x01`).
    ChannelMapInd {
        /// New 37-bit data channel map.
        channel_map: ChannelMap,
        /// Connection event counter instant at which the map takes effect.
        instant: u16,
    },
    /// `LL_TERMINATE_IND` (`0x02`).
    TerminateInd {
        /// HCI disconnect reason code (e.g. `0x13` = Remote User Terminated).
        error_code: u8,
    },
    /// `LL_ENC_REQ` (`0x03`).
    EncReq {
        /// 64-bit random number from central (LSB first).
        rand: [u8; 8],
        /// 16-bit Encrypted Diversifier (LSB first).
        ediv: u16,
        /// Central session key diversifier `SKDm` (8 bytes, LSB first).
        skd_m: [u8; 8],
        /// Central initialization vector `IVm` (4 bytes, LSB first).
        iv_m: [u8; 4],
    },
    /// `LL_ENC_RSP` (`0x04`).
    EncRsp {
        /// Peripheral session key diversifier `SKDs` (8 bytes, LSB first).
        skd_s: [u8; 8],
        /// Peripheral initialization vector `IVs` (4 bytes, LSB first).
        iv_s: [u8; 4],
    },
    /// `LL_START_ENC_REQ` (`0x05`).
    StartEncReq,
    /// `LL_START_ENC_RSP` (`0x06`).
    StartEncRsp,
    /// `LL_UNKNOWN_RSP` (`0x07`).
    UnknownRsp {
        /// Unrecognized opcode echoed back to the peer.
        unknown_type: u8,
    },
    /// `LL_FEATURE_REQ` (`0x08`).
    FeatureReq(u64),
    /// `LL_FEATURE_RSP` (`0x09`).
    FeatureRsp(u64),
    /// `LL_PAUSE_ENC_REQ` (`0x0A`).
    PauseEncReq,
    /// `LL_PAUSE_ENC_RSP` (`0x0B`).
    PauseEncRsp,
    /// `LL_VERSION_IND` (`0x0C`).
    VersionInd(VersionInfo),
    /// `LL_REJECT_IND` (`0x0D`).
    RejectInd {
        /// HCI error code.
        error_code: u8,
    },
    /// `LL_PING_REQ` (`0x12`).
    PingReq,
    /// `LL_PING_RSP` (`0x13`).
    PingRsp,
    /// `LL_LENGTH_REQ` (`0x14`).
    LengthReq {
        /// Max RX octets (`27..=251`).
        max_rx_octets: u16,
        /// Max RX time in µs.
        max_rx_time: u16,
        /// Max TX octets (`27..=251`).
        max_tx_octets: u16,
        /// Max TX time in µs.
        max_tx_time: u16,
    },
    /// `LL_LENGTH_RSP` (`0x15`).
    LengthRsp {
        /// Max RX octets (`27..=251`).
        max_rx_octets: u16,
        /// Max RX time in µs.
        max_rx_time: u16,
        /// Max TX octets (`27..=251`).
        max_tx_octets: u16,
        /// Max TX time in µs.
        max_tx_time: u16,
    },
    /// `LL_PHY_REQ` (`0x16`).
    PhyReq {
        /// Sender's preferred TX PHYs bitmask (`0x01`=1M, `0x02`=2M, `0x04`=Coded).
        tx_phys: u8,
        /// Sender's preferred RX PHYs bitmask.
        rx_phys: u8,
    },
    /// `LL_PHY_RSP` (`0x17`).
    PhyRsp {
        /// Responder's preferred TX PHYs bitmask.
        tx_phys: u8,
        /// Responder's preferred RX PHYs bitmask.
        rx_phys: u8,
    },
    /// `LL_PHY_UPDATE_IND` (`0x18`).
    PhyUpdateInd {
        /// Central-to-peripheral PHY bitmask (`0` = no change).
        m_to_s_phy: u8,
        /// Peripheral-to-central PHY bitmask (`0` = no change).
        s_to_m_phy: u8,
        /// Connection event counter instant at which the PHY change takes effect.
        instant: u16,
    },
    /// Any other LL Control opcode.
    Unknown(u8),
}

impl LlControlPdu {
    /// Parses the payload bytes of an LL Control PDU (`opcode` + control data).
    pub fn parse(payload: &[u8]) -> Result<Self, LlError> {
        let &op = payload.first().ok_or(LlError::MalformedPdu)?;
        let d = &payload[1..];
        match op {
            0x00 => {
                if d.len() != 11 {
                    return Err(LlError::MalformedPdu);
                }
                let interval = u16::from_le_bytes([d[3], d[4]]);
                if !(6..=3200).contains(&interval) {
                    return Err(LlError::InvalidInterval);
                }
                Ok(Self::ConnectionUpdateInd {
                    win_size: d[0],
                    win_offset: u16::from_le_bytes([d[1], d[2]]),
                    interval,
                    latency: u16::from_le_bytes([d[5], d[6]]),
                    timeout: u16::from_le_bytes([d[7], d[8]]),
                    instant: u16::from_le_bytes([d[9], d[10]]),
                })
            }
            0x01 => {
                if d.len() != 7 {
                    return Err(LlError::MalformedPdu);
                }
                let channel_map = ChannelMap::from_bytes([d[0], d[1], d[2], d[3], d[4]])?;
                Ok(Self::ChannelMapInd {
                    channel_map,
                    instant: u16::from_le_bytes([d[5], d[6]]),
                })
            }
            0x02 => {
                if d.len() != 1 {
                    return Err(LlError::MalformedPdu);
                }
                Ok(Self::TerminateInd { error_code: d[0] })
            }
            0x03 => {
                if d.len() != 22 {
                    return Err(LlError::MalformedPdu);
                }
                let mut rand = [0u8; 8];
                let mut skd_m = [0u8; 8];
                let mut iv_m = [0u8; 4];
                rand.copy_from_slice(&d[0..8]);
                let ediv = u16::from_le_bytes([d[8], d[9]]);
                skd_m.copy_from_slice(&d[10..18]);
                iv_m.copy_from_slice(&d[18..22]);
                Ok(Self::EncReq {
                    rand,
                    ediv,
                    skd_m,
                    iv_m,
                })
            }
            0x04 => {
                if d.len() != 12 {
                    return Err(LlError::MalformedPdu);
                }
                let mut skd_s = [0u8; 8];
                let mut iv_s = [0u8; 4];
                skd_s.copy_from_slice(&d[0..8]);
                iv_s.copy_from_slice(&d[8..12]);
                Ok(Self::EncRsp { skd_s, iv_s })
            }
            0x05 => {
                if !d.is_empty() {
                    return Err(LlError::MalformedPdu);
                }
                Ok(Self::StartEncReq)
            }
            0x06 => {
                if !d.is_empty() {
                    return Err(LlError::MalformedPdu);
                }
                Ok(Self::StartEncRsp)
            }
            0x07 => {
                if d.len() != 1 {
                    return Err(LlError::MalformedPdu);
                }
                Ok(Self::UnknownRsp { unknown_type: d[0] })
            }
            0x08 | 0x09 => {
                if d.len() != 8 {
                    return Err(LlError::MalformedPdu);
                }
                let mut f = [0u8; 8];
                f.copy_from_slice(d);
                let features = u64::from_le_bytes(f);
                Ok(if op == 0x08 {
                    Self::FeatureReq(features)
                } else {
                    Self::FeatureRsp(features)
                })
            }
            0x0A => {
                if !d.is_empty() {
                    return Err(LlError::MalformedPdu);
                }
                Ok(Self::PauseEncReq)
            }
            0x0B => {
                if !d.is_empty() {
                    return Err(LlError::MalformedPdu);
                }
                Ok(Self::PauseEncRsp)
            }
            0x0C => {
                if d.len() != 5 {
                    return Err(LlError::MalformedPdu);
                }
                Ok(Self::VersionInd(VersionInfo {
                    vers_nr: d[0],
                    comp_id: u16::from_le_bytes([d[1], d[2]]),
                    sub_vers_nr: u16::from_le_bytes([d[3], d[4]]),
                }))
            }
            0x0D => {
                if d.len() != 1 {
                    return Err(LlError::MalformedPdu);
                }
                Ok(Self::RejectInd { error_code: d[0] })
            }
            0x12 => {
                if !d.is_empty() {
                    return Err(LlError::MalformedPdu);
                }
                Ok(Self::PingReq)
            }
            0x13 => {
                if !d.is_empty() {
                    return Err(LlError::MalformedPdu);
                }
                Ok(Self::PingRsp)
            }
            0x14 | 0x15 => {
                if d.len() != 8 {
                    return Err(LlError::MalformedPdu);
                }
                let max_rx_octets = u16::from_le_bytes([d[0], d[1]]);
                let max_rx_time = u16::from_le_bytes([d[2], d[3]]);
                let max_tx_octets = u16::from_le_bytes([d[4], d[5]]);
                let max_tx_time = u16::from_le_bytes([d[6], d[7]]);
                Ok(if op == 0x14 {
                    Self::LengthReq {
                        max_rx_octets,
                        max_rx_time,
                        max_tx_octets,
                        max_tx_time,
                    }
                } else {
                    Self::LengthRsp {
                        max_rx_octets,
                        max_rx_time,
                        max_tx_octets,
                        max_tx_time,
                    }
                })
            }
            0x16 | 0x17 => {
                if d.len() != 2 {
                    return Err(LlError::MalformedPdu);
                }
                Ok(if op == 0x16 {
                    Self::PhyReq {
                        tx_phys: d[0],
                        rx_phys: d[1],
                    }
                } else {
                    Self::PhyRsp {
                        tx_phys: d[0],
                        rx_phys: d[1],
                    }
                })
            }
            0x18 => {
                if d.len() != 4 {
                    return Err(LlError::MalformedPdu);
                }
                Ok(Self::PhyUpdateInd {
                    m_to_s_phy: d[0],
                    s_to_m_phy: d[1],
                    instant: u16::from_le_bytes([d[2], d[3]]),
                })
            }
            other => Ok(Self::Unknown(other)),
        }
    }

    /// Encodes the LL Control PDU payload into `out` and returns the encoded length.
    pub fn encode(&self, out: &mut [u8]) -> Result<usize, LlError> {
        let need = match self {
            Self::ConnectionUpdateInd { .. } => 12,
            Self::ChannelMapInd { .. } => 8,
            Self::TerminateInd { .. } | Self::UnknownRsp { .. } | Self::RejectInd { .. } => 2,
            Self::EncReq { .. } => 23,
            Self::EncRsp { .. } => 13,
            Self::StartEncReq | Self::StartEncRsp | Self::PauseEncReq | Self::PauseEncRsp => 1,
            Self::FeatureReq(_) | Self::FeatureRsp(_) => 9,
            Self::VersionInd(_) => 6,
            Self::PingReq | Self::PingRsp => 1,
            Self::LengthReq { .. } | Self::LengthRsp { .. } => 9,
            Self::PhyReq { .. } | Self::PhyRsp { .. } => 3,
            Self::PhyUpdateInd { .. } => 5,
            Self::Unknown(_) => 1,
        };
        if out.len() < need {
            return Err(LlError::BufferTooSmall);
        }
        match *self {
            Self::ConnectionUpdateInd {
                win_size,
                win_offset,
                interval,
                latency,
                timeout,
                instant,
            } => {
                out[0] = 0x00;
                out[1] = win_size;
                out[2..4].copy_from_slice(&win_offset.to_le_bytes());
                out[4..6].copy_from_slice(&interval.to_le_bytes());
                out[6..8].copy_from_slice(&latency.to_le_bytes());
                out[8..10].copy_from_slice(&timeout.to_le_bytes());
                out[10..12].copy_from_slice(&instant.to_le_bytes());
            }
            Self::ChannelMapInd { channel_map, instant } => {
                out[0] = 0x01;
                out[1..6].copy_from_slice(&channel_map.as_bytes());
                out[6..8].copy_from_slice(&instant.to_le_bytes());
            }
            Self::TerminateInd { error_code } => {
                out[0] = 0x02;
                out[1] = error_code;
            }
            Self::EncReq {
                rand,
                ediv,
                skd_m,
                iv_m,
            } => {
                out[0] = 0x03;
                out[1..9].copy_from_slice(&rand);
                out[9..11].copy_from_slice(&ediv.to_le_bytes());
                out[11..19].copy_from_slice(&skd_m);
                out[19..23].copy_from_slice(&iv_m);
            }
            Self::EncRsp { skd_s, iv_s } => {
                out[0] = 0x04;
                out[1..9].copy_from_slice(&skd_s);
                out[9..13].copy_from_slice(&iv_s);
            }
            Self::StartEncReq => out[0] = 0x05,
            Self::StartEncRsp => out[0] = 0x06,
            Self::UnknownRsp { unknown_type } => {
                out[0] = 0x07;
                out[1] = unknown_type;
            }
            Self::FeatureReq(f) => {
                out[0] = 0x08;
                out[1..9].copy_from_slice(&f.to_le_bytes());
            }
            Self::FeatureRsp(f) => {
                out[0] = 0x09;
                out[1..9].copy_from_slice(&f.to_le_bytes());
            }
            Self::PauseEncReq => out[0] = 0x0A,
            Self::PauseEncRsp => out[0] = 0x0B,
            Self::VersionInd(v) => {
                out[0] = 0x0C;
                out[1] = v.vers_nr;
                out[2..4].copy_from_slice(&v.comp_id.to_le_bytes());
                out[4..6].copy_from_slice(&v.sub_vers_nr.to_le_bytes());
            }
            Self::RejectInd { error_code } => {
                out[0] = 0x0D;
                out[1] = error_code;
            }
            Self::PingReq => out[0] = 0x12,
            Self::PingRsp => out[0] = 0x13,
            Self::LengthReq {
                max_rx_octets,
                max_rx_time,
                max_tx_octets,
                max_tx_time,
            } => {
                out[0] = 0x14;
                out[1..3].copy_from_slice(&max_rx_octets.to_le_bytes());
                out[3..5].copy_from_slice(&max_rx_time.to_le_bytes());
                out[5..7].copy_from_slice(&max_tx_octets.to_le_bytes());
                out[7..9].copy_from_slice(&max_tx_time.to_le_bytes());
            }
            Self::LengthRsp {
                max_rx_octets,
                max_rx_time,
                max_tx_octets,
                max_tx_time,
            } => {
                out[0] = 0x15;
                out[1..3].copy_from_slice(&max_rx_octets.to_le_bytes());
                out[3..5].copy_from_slice(&max_rx_time.to_le_bytes());
                out[5..7].copy_from_slice(&max_tx_octets.to_le_bytes());
                out[7..9].copy_from_slice(&max_tx_time.to_le_bytes());
            }
            Self::PhyReq { tx_phys, rx_phys } => {
                out[0] = 0x16;
                out[1] = tx_phys;
                out[2] = rx_phys;
            }
            Self::PhyRsp { tx_phys, rx_phys } => {
                out[0] = 0x17;
                out[1] = tx_phys;
                out[2] = rx_phys;
            }
            Self::PhyUpdateInd {
                m_to_s_phy,
                s_to_m_phy,
                instant,
            } => {
                out[0] = 0x18;
                out[1] = m_to_s_phy;
                out[2] = s_to_m_phy;
                out[3..5].copy_from_slice(&instant.to_le_bytes());
            }
            Self::Unknown(op) => out[0] = op,
        }
        Ok(need)
    }
}

/// Outcome of processing a received Data Channel PDU header's SN/NESN bits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct RxAction {
    /// `true` if the peer acknowledged our last transmitted PDU (advance TX queue).
    pub tx_acked: bool,
    /// `true` if the received PDU carries new data (`rx.sn == local.nesn`),
    /// `false` if it is a retransmission of an already-received PDU.
    pub rx_is_new: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct PendingConnUpdate {
    interval: u16,
    latency: u16,
    timeout: u16,
    instant: u16,
}

/// Pure-Rust BLE Peripheral Link Layer connection state machine.
#[derive(Clone, Copy, Debug)]
pub struct ConnectionState {
    /// 32-bit connection Access Address.
    pub access_address: u32,
    /// 24-bit CRC initialization value.
    pub crc_init: u32,
    /// Current connection interval in 1.25 ms units.
    pub interval: u16,
    /// Current peripheral latency.
    pub latency: u16,
    /// Current supervision timeout in 10 ms units.
    pub timeout: u16,
    /// Current data channel map.
    pub channel_map: ChannelMap,
    /// Active channel selection algorithm (CSA #1 or CSA #2).
    pub csa: ChannelSelection,
    /// Next connection event counter (starts at 0 for the first event).
    pub event_counter: u16,
    /// Local Sequence Number for outgoing data PDUs.
    pub sn: bool,
    /// Local Next Expected Sequence Number for incoming data PDUs.
    pub nesn: bool,
    /// Set if the peer sent `LL_TERMINATE_IND`.
    pub terminated_reason: Option<u8>,
    /// Active TX PHY (peripheral → central).
    pub tx_phy: BlePhy,
    /// Active RX PHY (central → peripheral).
    pub rx_phy: BlePhy,
    /// Preferred TX PHYs advertised in `LL_PHY_RSP` (`0x01`=1M, `0x02`=2M, `0x04`=Coded).
    pub preferred_tx_phys: u8,
    /// Preferred RX PHYs advertised in `LL_PHY_RSP`.
    pub preferred_rx_phys: u8,
    /// Set to `Some((tx_phy, rx_phy))` during `step_event()` when a scheduled
    /// `LL_PHY_UPDATE_IND` takes effect at its instant.
    pub phy_updated_this_event: Option<(BlePhy, BlePhy)>,
    /// Peer LE features learned from `LL_FEATURE_REQ` / `LL_FEATURE_RSP`.
    pub peer_features: Option<u64>,
    pending_channel_map: Option<(ChannelMap, u16)>,
    pending_conn_update: Option<PendingConnUpdate>,
    pending_phy_update: Option<(BlePhy, BlePhy, u16)>,
    sent_version_ind: bool,
}

impl ConnectionState {
    /// Creates a peripheral connection state from a received [`ConnectInd`].
    ///
    /// Uses CSA #2 when both `local_supports_csa2` and `ind.ch_sel_2` are `true`,
    /// otherwise uses CSA #1.
    pub fn from_connect_ind(ind: &ConnectInd, local_supports_csa2: bool) -> Result<Self, LlError> {
        let csa = if local_supports_csa2 && ind.ch_sel_2 {
            ChannelSelection::Csa2(Csa2::from_access_address(ind.access_address))
        } else {
            ChannelSelection::Csa1(Csa1::new(ind.hop)?)
        };
        Ok(Self {
            access_address: ind.access_address,
            crc_init: ind.crc_init,
            interval: ind.interval,
            latency: ind.latency,
            timeout: ind.timeout,
            channel_map: ind.channel_map,
            csa,
            event_counter: 0,
            sn: false,
            nesn: false,
            terminated_reason: None,
            tx_phy: BlePhy::Le1M,
            rx_phy: BlePhy::Le1M,
            preferred_tx_phys: 0x07, // 1M | 2M | Coded
            preferred_rx_phys: 0x07,
            phy_updated_this_event: None,
            peer_features: None,
            pending_channel_map: None,
            pending_conn_update: None,
            pending_phy_update: None,
            sent_version_ind: false,
        })
    }

    /// Schedules a local PHY change to take effect when `event_counter == instant`.
    pub fn schedule_phy_update(&mut self, tx_phy: BlePhy, rx_phy: BlePhy, instant: u16) {
        self.pending_phy_update = Some((tx_phy, rx_phy, instant));
    }

    /// Computes `(ble_data_channel, rf_channel_offset)` for the current
    /// `event_counter`, applying any pending channel-map, connection-parameter,
    /// or PHY update scheduled for this instant, then advances `event_counter`.
    pub fn step_event(&mut self) -> (u8, u8) {
        let counter = self.event_counter;
        self.phy_updated_this_event = None;
        if let Some((new_map, instant)) = self.pending_channel_map
            && instant == counter
        {
            self.channel_map = new_map;
            self.pending_channel_map = None;
        }
        if let Some(upd) = self.pending_conn_update
            && upd.instant == counter
        {
            self.interval = upd.interval;
            self.latency = upd.latency;
            self.timeout = upd.timeout;
            self.pending_conn_update = None;
        }
        if let Some((new_tx, new_rx, instant)) = self.pending_phy_update
            && instant == counter
        {
            self.tx_phy = new_tx;
            self.rx_phy = new_rx;
            self.phy_updated_this_event = Some((new_tx, new_rx));
            self.pending_phy_update = None;
        }

        let ch = match &mut self.csa {
            ChannelSelection::Csa1(csa1) => csa1.next_channel(&self.channel_map),
            ChannelSelection::Csa2(csa2) => csa2.channel_for_event(counter, &self.channel_map),
        };
        self.event_counter = counter.wrapping_add(1);
        (ch, data_channel_rf_index(ch))
    }

    /// Updates local SN and NESN from a CRC-valid received Data Channel header
    /// per BLE Core Spec Vol 6 Part B §4.5.9.
    pub fn process_rx_header(&mut self, hdr: DataHeader) -> RxAction {
        let tx_acked = hdr.nesn != self.sn;
        if tx_acked {
            self.sn = !self.sn;
        }
        let rx_is_new = hdr.sn == self.nesn;
        if rx_is_new {
            self.nesn = !self.nesn;
        }
        RxAction { tx_acked, rx_is_new }
    }

    /// Builds a Data Channel header carrying the current `sn` and `nesn`.
    pub const fn tx_header(&self, llid: Llid, len: u8, md: bool) -> DataHeader {
        DataHeader {
            llid,
            nesn: self.nesn,
            sn: self.sn,
            md,
            len,
        }
    }

    /// Processes an incoming [`LlControlPdu`] and returns an optional response
    /// control PDU to enqueue for the peer.
    pub fn handle_control_pdu(
        &mut self,
        pdu: &LlControlPdu,
        local_version: VersionInfo,
        local_features: u64,
    ) -> Option<LlControlPdu> {
        match *pdu {
            LlControlPdu::ChannelMapInd { channel_map, instant } => {
                self.pending_channel_map = Some((channel_map, instant));
                None
            }
            LlControlPdu::ConnectionUpdateInd {
                interval,
                latency,
                timeout,
                instant,
                ..
            } => {
                self.pending_conn_update = Some(PendingConnUpdate {
                    interval,
                    latency,
                    timeout,
                    instant,
                });
                None
            }
            LlControlPdu::TerminateInd { error_code } => {
                self.terminated_reason = Some(error_code);
                None
            }
            LlControlPdu::FeatureReq(peer_features) => {
                self.peer_features = Some(peer_features);
                Some(LlControlPdu::FeatureRsp(peer_features & local_features))
            }
            LlControlPdu::FeatureRsp(peer_features) => {
                self.peer_features = Some(peer_features);
                None
            }
            LlControlPdu::VersionInd(_) => {
                if !self.sent_version_ind {
                    self.sent_version_ind = true;
                    Some(LlControlPdu::VersionInd(local_version))
                } else {
                    None
                }
            }
            LlControlPdu::PingReq => Some(LlControlPdu::PingRsp),
            LlControlPdu::LengthReq {
                max_rx_octets,
                max_rx_time,
                max_tx_octets,
                max_tx_time,
            } => Some(LlControlPdu::LengthRsp {
                max_rx_octets: max_rx_octets.clamp(27, 251),
                max_rx_time: max_rx_time.clamp(328, 2120),
                max_tx_octets: max_tx_octets.clamp(27, 251),
                max_tx_time: max_tx_time.clamp(328, 2120),
            }),
            LlControlPdu::PhyReq { .. } => Some(LlControlPdu::PhyRsp {
                tx_phys: self.preferred_tx_phys,
                rx_phys: self.preferred_rx_phys,
            }),
            LlControlPdu::PhyUpdateInd {
                m_to_s_phy,
                s_to_m_phy,
                instant,
            } => {
                let new_rx = if m_to_s_phy == 0 {
                    self.rx_phy
                } else {
                    BlePhy::from_bitmask(m_to_s_phy).unwrap_or(self.rx_phy)
                };
                let new_tx = if s_to_m_phy == 0 {
                    self.tx_phy
                } else {
                    BlePhy::from_bitmask(s_to_m_phy).unwrap_or(self.tx_phy)
                };
                if m_to_s_phy != 0 || s_to_m_phy != 0 {
                    self.pending_phy_update = Some((new_tx, new_rx, instant));
                }
                None
            }
            LlControlPdu::Unknown(op) => Some(LlControlPdu::UnknownRsp { unknown_type: op }),
            LlControlPdu::EncReq { .. }
            | LlControlPdu::EncRsp { .. }
            | LlControlPdu::StartEncReq
            | LlControlPdu::StartEncRsp
            | LlControlPdu::PauseEncReq
            | LlControlPdu::PauseEncRsp
            | LlControlPdu::PhyRsp { .. }
            | LlControlPdu::LengthRsp { .. }
            | LlControlPdu::PingRsp
            | LlControlPdu::RejectInd { .. }
            | LlControlPdu::UnknownRsp { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csa2_matches_bluetooth_core_spec_vol6_part_c_section_3() {
        // Core Spec Vol 6 Part C §3.1: AA = 0x8E89BED6, all 37 channels used.
        let csa2 = Csa2::from_access_address(ADV_ACCESS_ADDRESS);
        assert_eq!(csa2.channel_id(), 0x305F);
        assert_eq!(csa2.prn_e(0), 0xDE19);
        assert_eq!(csa2.prn_e(1), 0x0695);
        assert_eq!(csa2.prn_e(2), 0x959D);
        assert_eq!(csa2.prn_e(3), 0x6B53);

        let all = ChannelMap::all();
        assert_eq!(csa2.channel_for_event(0, &all), 25);
        assert_eq!(csa2.channel_for_event(1, &all), 20);
        assert_eq!(csa2.channel_for_event(2, &all), 6);
        assert_eq!(csa2.channel_for_event(3, &all), 21);

        // Core Spec Vol 6 Part C §3.2: 9 used channels {9,10,21,22,23,33,34,35,36}.
        let map9 = ChannelMap::from_bytes([0x00, 0x06, 0xE0, 0x00, 0x1E]).unwrap();
        assert_eq!(map9.used_count(), 9);
        assert_eq!(csa2.channel_for_event(0, &map9), 35);
        assert_eq!(csa2.channel_for_event(1, &map9), 9);
        assert_eq!(csa2.channel_for_event(2, &map9), 33);
        assert_eq!(csa2.channel_for_event(3, &map9), 21);
    }

    #[test]
    fn csa1_hops_and_remaps_unused_channels() {
        let mut csa1 = Csa1::new(7).unwrap();
        let all = ChannelMap::all();
        assert_eq!(csa1.next_channel(&all), 7);
        assert_eq!(csa1.next_channel(&all), 14);
        assert_eq!(csa1.next_channel(&all), 21);

        // Only channels 0, 1, 2 used -> unmapped 28 % 3 = 1 -> ch 1.
        let small = ChannelMap::from_bytes([0x07, 0, 0, 0, 0]).unwrap();
        assert_eq!(csa1.next_channel(&small), 1);

        assert_eq!(Csa1::new(4), Err(LlError::InvalidHopIncrement));
        assert_eq!(Csa1::new(17), Err(LlError::InvalidHopIncrement));
    }

    #[test]
    fn access_address_generator_satisfies_ble_spec_rules() {
        assert!(!is_valid_access_address(ADV_ACCESS_ADDRESS));
        assert!(!is_valid_access_address(ADV_ACCESS_ADDRESS ^ 1));
        assert!(!is_valid_access_address(0x0000_0000));
        assert!(!is_valid_access_address(0xAAAA_AAAA));
        assert!(!is_valid_access_address(0x5555_5555));
        assert!(!is_valid_access_address(0x00FF_1234)); // >6 consecutive zeros/ones
        assert!(is_valid_access_address(0x5065_5DAB));

        for seed in [0u32, 1, 42, 0x1234_5678, ADV_ACCESS_ADDRESS, u32::MAX] {
            let aa = generate_access_address(seed);
            assert!(is_valid_access_address(aa), "seed {seed:#x} -> invalid AA {aa:#x}");
        }
    }

    #[test]
    fn data_channel_rf_mapping_avoids_advertising_channels() {
        assert_eq!(data_channel_rf_index(0), 4); // 2404 MHz
        assert_eq!(data_channel_rf_index(10), 24); // 2424 MHz
        assert_eq!(data_channel_rf_index(11), 28); // 2428 MHz (skips ch 38 at 2426 MHz)
        assert_eq!(data_channel_rf_index(36), 78); // 2478 MHz (skips ch 39 at 2480 MHz)
    }

    #[test]
    fn scan_req_and_connect_ind_roundtrip() {
        let req = ScanReq {
            scan_addr: [1, 2, 3, 4, 5, 6],
            scan_random: true,
            adv_addr: [0xA1, 0xB2, 0xC3, 0xD4, 0xE5, 0xF6],
            adv_random: false,
        };
        assert_eq!(ScanReq::parse(&req.encode()), Ok(req));

        let ind = ConnectInd {
            init_addr: [0x10, 0x20, 0x30, 0x40, 0x50, 0x60],
            init_random: true,
            adv_addr: [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF],
            adv_random: true,
            ch_sel_2: true,
            access_address: 0x5065_5DAB,
            crc_init: 0x12_3456,
            win_size: 2,
            win_offset: 10,
            interval: 24, // 30 ms
            latency: 0,
            timeout: 200, // 2 s
            channel_map: ChannelMap::all(),
            hop: 9,
            sca: 3,
        };
        assert_eq!(ConnectInd::parse(&ind.encode()), Ok(ind));
    }

    #[test]
    fn control_pdu_codec_and_connection_state_machine() {
        let ind = ConnectInd {
            init_addr: [1; 6],
            init_random: false,
            adv_addr: [2; 6],
            adv_random: true,
            ch_sel_2: true,
            access_address: ADV_ACCESS_ADDRESS,
            crc_init: 0x11_2233,
            win_size: 1,
            win_offset: 0,
            interval: 24,
            latency: 0,
            timeout: 100,
            channel_map: ChannelMap::all(),
            hop: 7,
            sca: 0,
        };
        let mut conn = ConnectionState::from_connect_ind(&ind, true).unwrap();

        // Event 0 -> CSA#2 ch 25 (2456 MHz -> RF offset 56)
        assert_eq!(conn.step_event(), (25, 56));

        // Schedule channel map update at instant = 2
        let map9 = ChannelMap::from_bytes([0x00, 0x06, 0xE0, 0x00, 0x1E]).unwrap();
        let mut buf = [0u8; 16];
        let n = LlControlPdu::ChannelMapInd {
            channel_map: map9,
            instant: 2,
        }
        .encode(&mut buf)
        .unwrap();
        let parsed = LlControlPdu::parse(&buf[..n]).unwrap();
        assert_eq!(conn.handle_control_pdu(&parsed, VersionInfo::default(), 0x01), None);

        // Event 1 still uses old all-37 map -> ch 20
        assert_eq!(conn.step_event().0, 20);
        // Event 2 switches to map9 at instant == 2 -> ch 33
        assert_eq!(conn.step_event().0, 33);

        // SN/NESN handshake: peer sends SN=0, NESN=0 (new RX, our TX not yet acked)
        let h0 = DataHeader::parse(
            DataHeader {
                llid: Llid::Start,
                nesn: false,
                sn: false,
                md: false,
                len: 4,
            }
            .encode(),
        )
        .unwrap();
        assert_eq!(
            conn.process_rx_header(h0),
            RxAction {
                tx_acked: false,
                rx_is_new: true
            }
        );
        assert!(conn.nesn);
        assert!(!conn.sn);

        // Retransmitted SN=0 with NESN=1 (acks our TX, duplicate RX ignored)
        let h1 = DataHeader {
            llid: Llid::Start,
            nesn: true,
            sn: false,
            md: false,
            len: 4,
        };
        assert_eq!(
            conn.process_rx_header(h1),
            RxAction {
                tx_acked: true,
                rx_is_new: false
            }
        );
        assert!(conn.sn);
        assert!(conn.nesn);

        // LL control responses
        let ver = VersionInfo::default();
        assert_eq!(
            conn.handle_control_pdu(&LlControlPdu::VersionInd(ver), ver, 0xFF),
            Some(LlControlPdu::VersionInd(ver))
        );
        // Second VersionInd does not re-send
        assert_eq!(conn.handle_control_pdu(&LlControlPdu::VersionInd(ver), ver, 0xFF), None);
        assert_eq!(
            conn.handle_control_pdu(&LlControlPdu::PingReq, ver, 0xFF),
            Some(LlControlPdu::PingRsp)
        );
        assert_eq!(
            conn.handle_control_pdu(&LlControlPdu::Unknown(0x7F), ver, 0xFF),
            Some(LlControlPdu::UnknownRsp { unknown_type: 0x7F })
        );
        conn.handle_control_pdu(&LlControlPdu::TerminateInd { error_code: 0x13 }, ver, 0xFF);
        assert_eq!(conn.terminated_reason, Some(0x13));
    }
}
