//! Raw BLE 1M PHY advertising transmitter and passive scanner.
//!
//! Takes exclusive ownership of the [`RADIO`](crate::peripherals::RADIO)
//! peripheral (compile-time mutually exclusive with the IEEE 802.15.4
//! [`radio::Radio`](crate::radio::Radio) driver).
//!
//! Uses the PHY6222 baseband in `PKT_FMT_BLE1M` mode with hardware whitening,
//! standard BLE advertising access address (`0x8E89BED6`), and hardware 24-bit
//! BLE CRC. Suitable for beacons (BTHome, iBeacon, Eddystone, custom
//! manufacturer data) and passive advertising scanning without the vendor BLE
//! host library.
//!
//! ```ignore
//! let mut ble = ble::BleRadio::new(p.RADIO, ble::Config::default());
//! let mut pdu = ble::AdvPdu::new_nonconn([0x11, 0x22, 0x33, 0x44, 0x55, 0xC6], true);
//! pdu.add_flags(0x06).unwrap();
//! pdu.add_name("PHY6222").unwrap();
//! ble.advertise_all(&pdu).unwrap();
//! ```

use crate::interrupt::InterruptExt;
use crate::radio::{TX_POWER_MAX, apply_channel_regs_for, bbll_stop};
use crate::rom::*;
use crate::sys::{self, fine_delta, fine_time};
use crate::{Peri, pac, peripherals};
use core::marker::PhantomData;
use core::ptr::write_volatile;

const PKT_FMT_BLE1M: u8 = 1;
const LL_HW_IGN_CRC: u8 = 0x02;
const LIRQ_MD: u32 = 0x0001;
const LIRQ_COK: u32 = 0x0400;

/// Legacy BLE 4.x advertising data capacity (bytes, excluding the 6-byte address).
pub const MAX_ADV_DATA_LEN: usize = 31;
/// Maximum legacy BLE advertising PDU wire length (`2` header + `6` addr + `31` AD data).
pub const MAX_ADV_PDU_LEN: usize = 2 + 6 + MAX_ADV_DATA_LEN;
/// Maximum raw BLE RX buffer size (4-byte aligned for `ll_hw_read_rfifo`).
const RX_BUF_WORDS: usize = 68;

/// Primary BLE advertising channel.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum AdvChannel {
    /// Channel 37 (`2402 MHz`, RF channel index `2`).
    Ch37,
    /// Channel 38 (`2426 MHz`, RF channel index `26`).
    Ch38,
    /// Channel 39 (`2480 MHz`, RF channel index `80`).
    Ch39,
}

impl AdvChannel {
    /// All three primary BLE advertising channels in standard order.
    pub const ALL: [Self; 3] = [Self::Ch37, Self::Ch38, Self::Ch39];

    /// BLE logical channel index (`37`, `38`, or `39`) used for whitening.
    pub const fn ble_index(self) -> u8 {
        match self {
            Self::Ch37 => 37,
            Self::Ch38 => 38,
            Self::Ch39 => 39,
        }
    }

    /// PHY6222 RF frequency offset (`2400 + rf_channel` MHz).
    pub const fn rf_channel(self) -> u8 {
        match self {
            Self::Ch37 => 2,
            Self::Ch38 => 26,
            Self::Ch39 => 80,
        }
    }
}

/// BLE advertising PDU type (low 4 bits of the PDU header).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(u8)]
pub enum PduType {
    /// Connectable undirected advertising (`0x00`).
    AdvInd = 0x00,
    /// Non-connectable undirected advertising (`0x02`).
    AdvNonconnInd = 0x02,
    /// Scan request (`0x03`).
    ScanReq = 0x03,
    /// Scan response (`0x04`).
    ScanRsp = 0x04,
    /// Scannable undirected advertising (`0x06`).
    AdvScanInd = 0x06,
    /// Any other 4-bit PDU type.
    Other(u8),
}

impl PduType {
    /// Decodes the 4-bit PDU type from header byte 0.
    pub const fn from_header(hdr0: u8) -> Self {
        match hdr0 & 0x0f {
            0x00 => Self::AdvInd,
            0x02 => Self::AdvNonconnInd,
            0x03 => Self::ScanReq,
            0x04 => Self::ScanRsp,
            0x06 => Self::AdvScanInd,
            other => Self::Other(other),
        }
    }

    /// Encodes the 4-bit PDU type.
    pub const fn raw(self) -> u8 {
        match self {
            Self::AdvInd => 0x00,
            Self::AdvNonconnInd => 0x02,
            Self::ScanReq => 0x03,
            Self::ScanRsp => 0x04,
            Self::AdvScanInd => 0x06,
            Self::Other(v) => v & 0x0f,
        }
    }
}

/// BLE advertising builder or radio error.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Error {
    /// Advertising data would exceed [`MAX_ADV_DATA_LEN`] (31 bytes).
    PayloadTooLong,
    /// Baseband did not report transmit completion within the safety timeout.
    TxTimeout,
}

/// Legacy BLE 1M advertising PDU builder (`header + AdvA + AD structures`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct AdvPdu {
    buf: [u8; MAX_ADV_PDU_LEN],
    ad_len: usize,
}

impl AdvPdu {
    /// Creates an empty `ADV_NONCONN_IND` PDU with the 6-byte advertiser
    /// address `addr` (LSB first, as transmitted on air). Set `random_addr` to
    /// `true` for a static random address (sets `TxAdd = 1`).
    pub fn new_nonconn(addr: [u8; 6], random_addr: bool) -> Self {
        Self::new(PduType::AdvNonconnInd, addr, random_addr)
    }

    /// Creates an empty advertising PDU of any [`PduType`].
    pub fn new(pdu_type: PduType, addr: [u8; 6], random_addr: bool) -> Self {
        let mut buf = [0u8; MAX_ADV_PDU_LEN];
        buf[0] = pdu_type.raw() | if random_addr { 1 << 6 } else { 0 };
        buf[1] = 6;
        buf[2..8].copy_from_slice(&addr);
        Self { buf, ad_len: 0 }
    }

    /// Appends a raw BLE AD structure (`[len = 1 + data.len(), ad_type, data...]`).
    pub fn add_ad(&mut self, ad_type: u8, data: &[u8]) -> Result<&mut Self, Error> {
        let needed = 2 + data.len();
        if self.ad_len + needed > MAX_ADV_DATA_LEN {
            return Err(Error::PayloadTooLong);
        }
        let off = 8 + self.ad_len;
        self.buf[off] = (1 + data.len()) as u8;
        self.buf[off + 1] = ad_type;
        self.buf[off + 2..off + needed].copy_from_slice(data);
        self.ad_len += needed;
        self.buf[1] = (6 + self.ad_len) as u8;
        Ok(self)
    }

    /// Appends a BLE Flags AD structure (`0x01`, e.g. `0x06` for LE General Discoverable).
    pub fn add_flags(&mut self, flags: u8) -> Result<&mut Self, Error> {
        self.add_ad(0x01, &[flags])
    }

    /// Appends a Complete Local Name AD structure (`0x09`).
    pub fn add_name(&mut self, name: &str) -> Result<&mut Self, Error> {
        self.add_ad(0x09, name.as_bytes())
    }

    /// Appends a 16-bit Service Data AD structure (`0x16`, e.g. BTHome v2 `0xFCD2`).
    pub fn add_service_data_16(&mut self, uuid16: u16, data: &[u8]) -> Result<&mut Self, Error> {
        let needed = 4 + data.len();
        if self.ad_len + needed > MAX_ADV_DATA_LEN {
            return Err(Error::PayloadTooLong);
        }
        let off = 8 + self.ad_len;
        self.buf[off] = (3 + data.len()) as u8;
        self.buf[off + 1] = 0x16;
        self.buf[off + 2..off + 4].copy_from_slice(&uuid16.to_le_bytes());
        self.buf[off + 4..off + needed].copy_from_slice(data);
        self.ad_len += needed;
        self.buf[1] = (6 + self.ad_len) as u8;
        Ok(self)
    }

    /// Appends a Manufacturer Specific Data AD structure (`0xFF`).
    pub fn add_manufacturer_data(&mut self, company_id: u16, data: &[u8]) -> Result<&mut Self, Error> {
        let needed = 4 + data.len();
        if self.ad_len + needed > MAX_ADV_DATA_LEN {
            return Err(Error::PayloadTooLong);
        }
        let off = 8 + self.ad_len;
        self.buf[off] = (3 + data.len()) as u8;
        self.buf[off + 1] = 0xFF;
        self.buf[off + 2..off + 4].copy_from_slice(&company_id.to_le_bytes());
        self.buf[off + 4..off + needed].copy_from_slice(data);
        self.ad_len += needed;
        self.buf[1] = (6 + self.ad_len) as u8;
        Ok(self)
    }

    /// Returns the wire bytes (`2`-byte header + `6`-byte address + AD data),
    /// excluding the 24-bit BLE CRC appended by hardware.
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..8 + self.ad_len]
    }

    /// Returns the number of AD payload bytes currently populated (`0..=31`).
    pub const fn ad_len(&self) -> usize {
        self.ad_len
    }
}

/// A received BLE 1M advertising packet.
#[derive(Clone, Copy)]
pub struct RxPacket {
    data: [u8; 257],
    len: usize,
    /// Received signal strength in dBm (e.g. `-65`).
    pub rssi_dbm: i16,
    /// Raw frequency offset metric reported by `rf_phy_get_pktFoot`.
    pub freq_offset: u16,
}

impl RxPacket {
    /// Raw PDU bytes (`header[0..2]` + `payload[2..len]`, without CRC).
    pub fn raw(&self) -> &[u8] {
        &self.data[..self.len]
    }

    /// Decoded 4-bit BLE PDU type.
    pub fn pdu_type(&self) -> PduType {
        PduType::from_header(self.data[0])
    }

    /// `true` if `TxAdd` (random advertiser address) is set in header byte 0.
    pub const fn tx_random(&self) -> bool {
        (self.data[0] & (1 << 6)) != 0
    }

    /// 6-byte advertiser address (LSB first), if the payload is at least 6 bytes.
    pub fn addr(&self) -> Option<[u8; 6]> {
        if self.len < 8 {
            return None;
        }
        let mut a = [0u8; 6];
        a.copy_from_slice(&self.data[2..8]);
        Some(a)
    }

    /// Advertising data bytes following the 6-byte address.
    pub fn adv_data(&self) -> &[u8] {
        if self.len > 8 { &self.data[8..self.len] } else { &[] }
    }
}

/// BLE 1M radio configuration.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Config {
    /// TX power setting, `0..=`[`TX_POWER_MAX`].
    pub tx_power: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self { tx_power: TX_POWER_MAX }
    }
}

/// BLE 1M PHY advertising transmitter and passive scanner.
pub struct BleRadio<'d> {
    _p: PhantomData<&'d mut ()>,
    tx_power: u8,
}

impl<'d> BleRadio<'d> {
    /// Calibrates the 2.4 GHz radio and configures the baseband for BLE 1M PHY.
    pub fn new(_radio: Peri<'d, peripherals::RADIO>, config: Config) -> Self {
        let tx_power = config.tx_power.min(TX_POWER_MAX);
        crate::interrupt::Interrupt::BB.disable();

        // Factory crystal trim if programmed.
        sys::xtal16m_cap(sys::factory_xtal_cap().unwrap_or(0x09));
        sys::xtal16m_current(0x03);

        bbll_stop();
        unsafe {
            write_volatile(&raw mut g_rfPhyTxPower, tx_power);
            write_volatile(&raw mut g_rfPhyPktFmt, PKT_FMT_BLE1M);
            write_volatile(&raw mut g_rfPhyFreqOffSet, 0);
            calculate_whiten_seed();
            rf_phy_ana_cfg();
            rf_tpCal_cfg_avg(AdvChannel::Ch38.rf_channel(), 4);
            rf_rxDcoc_cfg(AdvChannel::Ch38.rf_channel(), 1, &raw mut g_rfPhyRxDcIQ);
        }

        let mut this = Self {
            _p: PhantomData,
            tx_power,
        };
        this.configure_ble1m_base();
        this
    }

    fn configure_ble1m_base(&mut self) {
        unsafe {
            write_volatile(&raw mut g_rfPhyPktFmt, PKT_FMT_BLE1M);
            rf_phy_ini();
            rf_phy_set_txPower(self.tx_power);
            ll_hw_set_timing(PKT_FMT_BLE1M);
            ll_hw_set_tfifo_space(0x200);
            ll_hw_ign_rfifo(LL_HW_IGN_CRC);
            ll_hw_set_irq(0);
        }
    }

    fn tune(&self, ch: AdvChannel) {
        apply_channel_regs_for(ch.rf_channel());
        unsafe { set_whiten_seed(u32::from(ch.ble_index())) };
    }

    /// Updates TX power (`0..=`[`TX_POWER_MAX`]).
    pub fn set_tx_power(&mut self, tx_power: u8) {
        self.tx_power = tx_power.min(TX_POWER_MAX);
        unsafe {
            write_volatile(&raw mut g_rfPhyTxPower, self.tx_power);
            rf_phy_set_txPower(self.tx_power);
        }
    }

    /// Transmits a BLE advertising PDU on one advertising channel (`37`, `38`, or `39`).
    pub fn advertise(&mut self, channel: AdvChannel, pdu: &AdvPdu) -> Result<(), Error> {
        let wire = pdu.as_bytes();
        bbll_stop();
        self.configure_ble1m_base();
        self.tune(channel);

        unsafe {
            ll_hw_rst_tfifo();
            ll_hw_write_tfifo(wire.as_ptr(), wire.len() as u16);
            ll_hw_set_stx();
            ll_hw_clr_irq();
            ll_hw_trigger();
        }

        let t0 = fine_time();
        while unsafe { ll_hw_get_irq_status() } & LIRQ_MD == 0 {
            if fine_delta(fine_time(), t0) > 5_000 {
                bbll_stop();
                return Err(Error::TxTimeout);
            }
        }
        unsafe { ll_hw_clr_irq() };
        Ok(())
    }

    /// Transmits `pdu` across all three primary advertising channels (37, 38, 39)
    /// with a short inter-channel gap (~300 µs).
    pub fn advertise_all(&mut self, pdu: &AdvPdu) -> Result<(), Error> {
        for (idx, ch) in AdvChannel::ALL.iter().enumerate() {
            if idx > 0 {
                sys::delay_us(300);
            }
            self.advertise(*ch, pdu)?;
        }
        Ok(())
    }

    /// Listens on one advertising channel for up to `timeout_us` microseconds
    /// (clamped to `100..=65_000`) and returns the first valid-CRC packet received.
    pub fn scan_once(&mut self, channel: AdvChannel, timeout_us: u32) -> Option<RxPacket> {
        let win = timeout_us.clamp(100, 65_000);
        bbll_stop();
        self.configure_ble1m_base();
        self.tune(channel);

        unsafe {
            ll_hw_rst_rfifo();
            pac::LL.rx_timeout_1st().write_value(win);
            pac::LL.rx_timeout().write_value(win);
            ll_hw_set_srx();
            ll_hw_clr_irq();
            ll_hw_trigger();
        }

        let t0 = fine_time();
        let irq = loop {
            let st = unsafe { ll_hw_get_irq_status() };
            if st & LIRQ_MD != 0 {
                break st;
            }
            if fine_delta(fine_time(), t0) > win + 5_000 {
                bbll_stop();
                return None;
            }
        };
        unsafe { ll_hw_clr_irq() };

        if irq & LIRQ_COK == 0 {
            return None;
        }

        let mut aligned = [0u32; RX_BUF_WORDS];
        let mut pkt_len = 0u16;
        let (mut f0, mut f1) = (0u32, 0u32);
        let words = unsafe { ll_hw_read_rfifo(aligned.as_mut_ptr().cast::<u8>(), &mut pkt_len, &mut f0, &mut f1) };
        if words == 0 || pkt_len < 2 {
            return None;
        }

        let (mut rssi, mut foff, mut cs) = (0u8, 0u16, 0u8);
        unsafe { rf_phy_get_pktFoot(&mut rssi, &mut foff, &mut cs) };

        let bytes = unsafe { core::slice::from_raw_parts(aligned.as_ptr().cast::<u8>(), RX_BUF_WORDS * 4) };
        let len = usize::from(pkt_len).min(257);
        let mut data = [0u8; 257];
        data[..len].copy_from_slice(&bytes[..len]);

        Some(RxPacket {
            data,
            len,
            rssi_dbm: -i16::from(rssi),
            freq_offset: foff,
        })
    }
}

impl Drop for BleRadio<'_> {
    fn drop(&mut self) {
        bbll_stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advertising_channel_mapping_matches_ble_spec() {
        assert_eq!(AdvChannel::Ch37.ble_index(), 37);
        assert_eq!(AdvChannel::Ch37.rf_channel(), 2); // 2402 MHz
        assert_eq!(AdvChannel::Ch38.ble_index(), 38);
        assert_eq!(AdvChannel::Ch38.rf_channel(), 26); // 2426 MHz
        assert_eq!(AdvChannel::Ch39.ble_index(), 39);
        assert_eq!(AdvChannel::Ch39.rf_channel(), 80); // 2480 MHz
    }

    #[test]
    fn builds_nonconn_pdu_with_bthome_and_name() {
        let addr = [0x11, 0x22, 0x33, 0x44, 0x55, 0xC6];
        let mut pdu = AdvPdu::new_nonconn(addr, true);
        pdu.add_flags(0x06).unwrap();
        pdu.add_name("PHY").unwrap();
        pdu.add_service_data_16(0xFCD2, &[0x40, 0x01, 0x64]).unwrap();

        let wire = pdu.as_bytes();
        assert_eq!(wire[0], 0x42); // ADV_NONCONN_IND (0x02) | TxAdd (0x40)
        assert_eq!(wire[1] as usize, wire.len() - 2);
        assert_eq!(&wire[2..8], &addr);
        // Flags: [2, 0x01, 0x06]
        assert_eq!(&wire[8..11], &[2, 0x01, 0x06]);
        // Complete Local Name: [4, 0x09, 'P', 'H', 'Y']
        assert_eq!(&wire[11..16], &[4, 0x09, b'P', b'H', b'Y']);
        // Service Data 16-bit (0xFCD2 little-endian): [6, 0x16, 0xD2, 0xFC, 0x40, 0x01, 0x64]
        assert_eq!(&wire[16..23], &[6, 0x16, 0xD2, 0xFC, 0x40, 0x01, 0x64]);
    }

    #[test]
    fn rejects_payloads_over_31_bytes() {
        let mut pdu = AdvPdu::new_nonconn([0; 6], false);
        assert_eq!(
            pdu.add_manufacturer_data(0xFFFF, &[0u8; 28]),
            Err(Error::PayloadTooLong)
        );
        assert!(pdu.add_manufacturer_data(0xFFFF, &[0u8; 27]).is_ok());
        assert_eq!(pdu.ad_len(), MAX_ADV_DATA_LEN);
        assert_eq!(pdu.add_flags(0x06), Err(Error::PayloadTooLong));
    }

    #[test]
    fn decodes_rx_packet_fields() {
        let mut p = RxPacket {
            data: [0u8; 257],
            len: 11,
            rssi_dbm: -62,
            freq_offset: 0,
        };
        p.data[..11].copy_from_slice(&[0x42, 9, 1, 2, 3, 4, 5, 6, 2, 0x01, 0x06]);
        assert_eq!(p.pdu_type(), PduType::AdvNonconnInd);
        assert!(p.tx_random());
        assert_eq!(p.addr(), Some([1, 2, 3, 4, 5, 6]));
        assert_eq!(p.adv_data(), &[2, 0x01, 0x06]);
    }
}
