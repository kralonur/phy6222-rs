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

pub mod bond;
pub mod ccm;
pub mod conn;
pub mod ext_adv;
#[cfg(feature = "ble-hci")]
pub mod hci;
pub mod ll;

use crate::interrupt::typelevel::{Binding, Handler, Interrupt as TypeInterrupt};
use crate::interrupt::{InterruptExt, Priority};
use crate::radio::{TX_POWER_MAX, apply_channel_regs_for, bbll_stop};
use crate::rom::*;
use crate::sys::{self, fine_delta, fine_time};
use crate::{Peri, pac, peripherals};
use core::cell::Cell;
use core::future::poll_fn;
use core::marker::PhantomData;
use core::ptr::write_volatile;
use core::task::{Poll, Waker};
use critical_section::Mutex;
use embassy_hal_internal::drop::OnDrop;

const PKT_FMT_BLE1M: u8 = 1;
const PKT_FMT_BLE2M: u8 = 2;
const PKT_FMT_BLR500K: u8 = 3;
const PKT_FMT_BLR125K: u8 = 4;
const LL_HW_IGN_CRC: u8 = 0x02;

/// BLE 5.0 physical layer modulation / coding mode supported by the PHY6222 baseband.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BlePhy {
    /// BLE 1M uncoded PHY (`1 Mbps`, `PKT_FMT_BLE1M`).
    #[default]
    Le1M,
    /// BLE 2M high-throughput uncoded PHY (`2 Mbps`, `PKT_FMT_BLE2M`).
    Le2M,
    /// BLE Long Range Coded PHY S=2 (`500 kbps`, `PKT_FMT_BLR500K`).
    LeCodedS2,
    /// BLE Long Range Coded PHY S=8 (`125 kbps`, `PKT_FMT_BLR125K`).
    LeCodedS8,
}

impl BlePhy {
    /// PHY6222 ROM/baseband packet format ID (`g_rfPhyPktFmt` / `rf_phy_bb_cfg`).
    pub const fn pkt_fmt(self) -> u8 {
        match self {
            Self::Le1M => PKT_FMT_BLE1M,
            Self::Le2M => PKT_FMT_BLE2M,
            Self::LeCodedS2 => PKT_FMT_BLR500K,
            Self::LeCodedS8 => PKT_FMT_BLR125K,
        }
    }

    /// Standard BLE HCI PHY number (`1` = 1M, `2` = 2M, `3` = Coded).
    pub const fn hci_code(self) -> u8 {
        match self {
            Self::Le1M => 0x01,
            Self::Le2M => 0x02,
            Self::LeCodedS2 | Self::LeCodedS8 => 0x03,
        }
    }

    /// Standard BLE PHY preference bitmask (`0x01` = 1M, `0x02` = 2M, `0x04` = Coded).
    pub const fn bitmask(self) -> u8 {
        match self {
            Self::Le1M => 0x01,
            Self::Le2M => 0x02,
            Self::LeCodedS2 | Self::LeCodedS8 => 0x04,
        }
    }

    /// Selects the highest-throughput PHY from a BLE `LL_PHY_REQ` / `LL_PHY_UPDATE_IND`
    /// PHY bitmask (`0x01` = 1M, `0x02` = 2M, `0x04` = Coded). Returns `None` if no
    /// recognized PHY bit is set.
    pub const fn from_bitmask(mask: u8) -> Option<Self> {
        if (mask & 0x02) != 0 {
            Some(Self::Le2M)
        } else if (mask & 0x01) != 0 {
            Some(Self::Le1M)
        } else if (mask & 0x04) != 0 {
            Some(Self::LeCodedS2)
        } else {
            None
        }
    }

    /// Returns `true` for BLE 2M PHY (which uses the 2M two-point calibration registers).
    pub const fn is_2m(self) -> bool {
        matches!(self, Self::Le2M)
    }
}
pub(super) const LIRQ_MD: u32 = 0x0001;
pub(super) const LIRQ_RD: u32 = 0x0200;
pub(super) const LIRQ_COK: u32 = 0x0400;

pub(super) struct BleIrqState {
    status: Mutex<Cell<Option<u32>>>,
    waker: Mutex<Cell<Option<Waker>>>,
}

impl BleIrqState {
    const fn new() -> Self {
        Self {
            status: Mutex::new(Cell::new(None)),
            waker: Mutex::new(Cell::new(None)),
        }
    }

    pub(super) fn clear(&self) {
        let waker = critical_section::with(|cs| {
            self.status.borrow(cs).set(None);
            self.waker.borrow(cs).take()
        });
        drop(waker);
    }

    fn complete(&self, irq: u32) -> Option<Waker> {
        critical_section::with(|cs| {
            self.status.borrow(cs).set(Some(irq));
            self.waker.borrow(cs).take()
        })
    }
}

pub(super) static BLE_IRQ: BleIrqState = BleIrqState::new();

/// Baseband interrupt handler for async [`BleRadio`]; bind it with
/// [`crate::bind_interrupts!`] on `BB`.
pub struct InterruptHandler {
    _p: (),
}

impl Handler<crate::interrupt::typelevel::BB> for InterruptHandler {
    unsafe fn on_interrupt() {
        let irq = unsafe { ll_hw_get_irq_status() };
        unsafe {
            ll_hw_set_irq(0);
            ll_hw_clr_irq();
        }
        if let Some(waker) = BLE_IRQ.complete(irq) {
            waker.wake();
        }
    }
}

/// Blocking mode marker for [`BleRadio`].
pub struct Blocking;
/// Async (interrupt-driven) mode marker for [`BleRadio`].
pub struct Async;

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
    /// Connectable directed advertising (`0x01`).
    AdvDirectInd = 0x01,
    /// Non-connectable undirected advertising (`0x02`).
    AdvNonconnInd = 0x02,
    /// Scan request (`0x03`).
    ScanReq = 0x03,
    /// Scan response (`0x04`).
    ScanRsp = 0x04,
    /// Connection indication (`0x05`).
    ConnectInd = 0x05,
    /// Scannable undirected advertising (`0x06`).
    AdvScanInd = 0x06,
    /// BLE 5.x Extended Advertising (`0x07`: `ADV_EXT_IND`, `AUX_ADV_IND`, `AUX_SCAN_RSP`, `AUX_CHAIN_IND`).
    AdvExtInd = 0x07,
    /// Any other 4-bit PDU type.
    Other(u8),
}

impl PduType {
    /// Decodes the 4-bit PDU type from header byte 0.
    pub const fn from_header(hdr0: u8) -> Self {
        match hdr0 & 0x0f {
            0x00 => Self::AdvInd,
            0x01 => Self::AdvDirectInd,
            0x02 => Self::AdvNonconnInd,
            0x03 => Self::ScanReq,
            0x04 => Self::ScanRsp,
            0x05 => Self::ConnectInd,
            0x06 => Self::AdvScanInd,
            0x07 => Self::AdvExtInd,
            other => Self::Other(other),
        }
    }

    /// Encodes the 4-bit PDU type.
    pub const fn raw(self) -> u8 {
        match self {
            Self::AdvInd => 0x00,
            Self::AdvDirectInd => 0x01,
            Self::AdvNonconnInd => 0x02,
            Self::ScanReq => 0x03,
            Self::ScanRsp => 0x04,
            Self::ConnectInd => 0x05,
            Self::AdvScanInd => 0x06,
            Self::AdvExtInd => 0x07,
            Self::Other(v) => v & 0x0f,
        }
    }
}

/// Peer response received immediately after a scannable or connectable
/// advertisement (within the 150 µs BLE `T_IFS` window).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum AdvEvent {
    /// No peer request arrived addressed to our advertiser address.
    None,
    /// A scanner sent `SCAN_REQ` addressed to us (and `scan_rsp` was sent if supplied).
    ScanReq {
        /// Decoded `SCAN_REQ` payload.
        req: ll::ScanReq,
        /// Received signal strength in dBm.
        rssi_dbm: i16,
    },
    /// A central sent `CONNECT_IND` addressed to us.
    ConnectInd {
        /// Decoded `CONNECT_IND` connection parameters.
        ind: ll::ConnectInd,
        /// Received signal strength in dBm.
        rssi_dbm: i16,
        /// `sys::fine_time()` timestamp captured when `CONNECT_IND` arrived.
        rx_time_us: u32,
    },
}

/// BLE advertising builder or radio error.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Error {
    /// Advertising data would exceed [`MAX_ADV_DATA_LEN`] (31 bytes).
    PayloadTooLong,
    /// Baseband did not report transmit completion within the safety timeout.
    TxTimeout,
    /// Invalid extended advertising channel, primary PHY or secondary PDU/ADI.
    InvalidExtendedAdvertising,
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

    /// Creates an empty `ADV_IND` (connectable & scannable undirected) PDU.
    pub fn new_connectable(addr: [u8; 6], random_addr: bool) -> Self {
        Self::new(PduType::AdvInd, addr, random_addr)
    }

    /// Creates an empty `ADV_SCAN_IND` (scannable undirected) PDU.
    pub fn new_scannable(addr: [u8; 6], random_addr: bool) -> Self {
        Self::new(PduType::AdvScanInd, addr, random_addr)
    }

    /// Creates an empty `SCAN_RSP` PDU.
    pub fn new_scan_rsp(addr: [u8; 6], random_addr: bool) -> Self {
        Self::new(PduType::ScanRsp, addr, random_addr)
    }

    /// Sets or clears the `ChSel` bit (header0 bit 5) advertising Channel
    /// Selection Algorithm #2 support on connectable advertisements.
    pub fn set_ch_sel_2(&mut self, enable: bool) -> &mut Self {
        if enable {
            self.buf[0] |= 1 << 5;
        } else {
            self.buf[0] &= !(1 << 5);
        }
        self
    }

    /// Replaces the raw AD payload bytes directly (used by HCI `LE Set Advertising Data`).
    pub fn set_raw_ad(&mut self, data: &[u8]) -> Result<&mut Self, Error> {
        if data.len() > MAX_ADV_DATA_LEN {
            return Err(Error::PayloadTooLong);
        }
        self.buf[8..8 + data.len()].copy_from_slice(data);
        self.ad_len = data.len();
        self.buf[1] = (6 + self.ad_len) as u8;
        Ok(self)
    }

    /// Returns the 6-byte advertiser address stored in this PDU (LSB first).
    pub fn addr(&self) -> [u8; 6] {
        let mut a = [0u8; 6];
        a.copy_from_slice(&self.buf[2..8]);
        a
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

/// A parsed BLE Advertising Data (AD) structure (`[len, ad_type, data...]`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct AdStructure<'a> {
    /// 8-bit AD Type (e.g. `0x01` Flags, `0x09` Complete Local Name, `0x16`
    /// 16-bit Service Data, `0xFF` Manufacturer Specific Data).
    pub ad_type: u8,
    /// Value bytes following the AD Type byte.
    pub data: &'a [u8],
}

/// Iterator over BLE Advertising Data structures in an [`RxPacket`].
#[derive(Clone, Copy, Debug)]
pub struct AdIter<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for AdIter<'a> {
    type Item = AdStructure<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let &len_byte = self.rest.first()?;
        let len = usize::from(len_byte);
        if len == 0 || 1 + len > self.rest.len() {
            self.rest = &[];
            return None;
        }
        let ad_type = self.rest[1];
        let data = &self.rest[2..1 + len];
        self.rest = &self.rest[1 + len..];
        Some(AdStructure { ad_type, data })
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

impl core::fmt::Debug for RxPacket {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RxPacket")
            .field("pdu_type", &self.pdu_type())
            .field("tx_random", &self.tx_random())
            .field("addr", &self.addr())
            .field("len", &self.len)
            .field("rssi_dbm", &self.rssi_dbm)
            .field("freq_offset", &self.freq_offset)
            .finish()
    }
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

    /// Iterates over well-formed AD structures in [`Self::adv_data`].
    pub fn ad_structures(&self) -> AdIter<'_> {
        AdIter { rest: self.adv_data() }
    }

    /// Returns the advertiser's UTF-8 local name, preferring Complete Local
    /// Name (`0x09`) over Shortened Local Name (`0x08`).
    pub fn local_name(&self) -> Option<&str> {
        let mut shortened = None;
        for ad in self.ad_structures() {
            if ad.ad_type == 0x09 {
                if let Ok(name) = core::str::from_utf8(ad.data) {
                    return Some(name);
                }
            } else if ad.ad_type == 0x08 && shortened.is_none() {
                shortened = core::str::from_utf8(ad.data).ok();
            }
        }
        shortened
    }

    /// Returns the payload bytes of the first 16-bit Service Data AD structure
    /// (`0x16`) matching `uuid16` (excluding the 2-byte UUID prefix).
    pub fn service_data_16(&self, uuid16: u16) -> Option<&[u8]> {
        let target = uuid16.to_le_bytes();
        self.ad_structures()
            .find(|ad| ad.ad_type == 0x16 && ad.data.len() >= 2 && ad.data[..2] == target)
            .map(|ad| &ad.data[2..])
    }

    /// Returns the payload bytes of the first Manufacturer Specific Data AD
    /// structure (`0xFF`) matching `company_id` (excluding the 2-byte ID prefix).
    pub fn manufacturer_data(&self, company_id: u16) -> Option<&[u8]> {
        let target = company_id.to_le_bytes();
        self.ad_structures()
            .find(|ad| ad.ad_type == 0xFF && ad.data.len() >= 2 && ad.data[..2] == target)
            .map(|ad| &ad.data[2..])
    }

    /// Parses this packet as a BLE 5.x Extended Advertising PDU (`ADV_EXT_IND`
    /// or `AUX_ADV_IND`) if its PDU type is [`PduType::AdvExtInd`].
    pub fn parse_ext_adv(&self) -> Option<ext_adv::ParsedExtAdv<'_>> {
        ext_adv::parse_ext_adv(self.raw())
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

/// BLE 1M/2M/Coded PHY advertising transmitter, passive scanner, and connection radio.
pub struct BleRadio<'d, M = Blocking> {
    _p: PhantomData<&'d mut ()>,
    _mode: PhantomData<M>,
    tx_power: u8,
    phy: BlePhy,
}

impl<'d> BleRadio<'d, Blocking> {
    /// Calibrates the 2.4 GHz radio and configures the baseband for BLE 1M PHY
    /// in blocking (polled) mode.
    pub fn new(radio: Peri<'d, peripherals::RADIO>, config: Config) -> Self {
        Self::init_inner(radio, config)
    }
}

impl<'d> BleRadio<'d, Async> {
    /// Calibrates the 2.4 GHz radio and configures the baseband for BLE 1M PHY
    /// with interrupt-driven async TX/RX via `BB` IRQ.
    pub fn new_async(
        radio: Peri<'d, peripherals::RADIO>,
        _irq: impl Binding<crate::interrupt::typelevel::BB, InterruptHandler> + 'd,
        config: Config,
    ) -> Self {
        let this = Self::init_inner(radio, config);
        BLE_IRQ.clear();
        crate::interrupt::typelevel::BB::set_priority(Priority::P1);
        crate::interrupt::typelevel::BB::unpend();
        unsafe { crate::interrupt::typelevel::BB::enable() };
        this
    }

    /// Transmits a BLE advertising PDU on one channel, sleeping until the
    /// baseband `BB` interrupt signals completion. Cancelling stops the radio.
    pub async fn advertise_async(&mut self, channel: AdvChannel, pdu: &AdvPdu) -> Result<(), Error> {
        let wire = pdu.as_bytes();
        bbll_stop();
        self.configure_ble1m_base();
        self.tune(channel);
        BLE_IRQ.clear();

        let _cleanup = OnDrop::new(|| {
            bbll_stop();
            unsafe {
                ll_hw_set_irq(0);
                ll_hw_clr_irq();
            }
            BLE_IRQ.clear();
        });

        unsafe {
            ll_hw_rst_tfifo();
            ll_hw_write_tfifo(wire.as_ptr(), wire.len() as u16);
            ll_hw_set_stx();
            ll_hw_clr_irq();
            ll_hw_set_irq(LIRQ_MD);
            ll_hw_trigger();
        }

        let _irq = wait_bb_irq().await;
        core::mem::forget(_cleanup);
        Ok(())
    }

    /// Transmits `pdu` asynchronously across all three primary advertising
    /// channels (37, 38, 39) with a short inter-channel gap (~300 µs).
    pub async fn advertise_all_async(&mut self, pdu: &AdvPdu) -> Result<(), Error> {
        for (idx, ch) in AdvChannel::ALL.iter().enumerate() {
            if idx > 0 {
                sys::delay_us(300);
            }
            self.advertise_async(*ch, pdu).await?;
        }
        Ok(())
    }

    /// Transmits `adv` on `channel` using hardware TX→RX turnaround (`T_IFS` =
    /// 150 µs) and listens asynchronously for a peer `SCAN_REQ` or `CONNECT_IND`.
    ///
    /// If a matching `SCAN_REQ` arrives and `scan_rsp` is provided, immediately
    /// transmits `scan_rsp` before returning [`AdvEvent::ScanReq`].
    pub async fn advertise_scannable_async(
        &mut self,
        channel: AdvChannel,
        adv: &AdvPdu,
        scan_rsp: Option<&AdvPdu>,
    ) -> Result<AdvEvent, Error> {
        let wire = adv.as_bytes();
        bbll_stop();
        self.configure_ble1m_base();
        self.tune(channel);
        BLE_IRQ.clear();

        let _cleanup = OnDrop::new(|| {
            bbll_stop();
            unsafe {
                ll_hw_set_irq(0);
                ll_hw_clr_irq();
            }
            BLE_IRQ.clear();
        });

        unsafe {
            ll_hw_rst_tfifo();
            ll_hw_rst_rfifo();
            ll_hw_write_tfifo(wire.as_ptr(), wire.len() as u16);
            pac::LL.rx_timeout_1st().write_value(450);
            pac::LL.rx_timeout().write_value(450);
            ll_hw_set_trx();
            ll_hw_clr_irq();
            ll_hw_set_irq(LIRQ_MD);
            ll_hw_trigger();
        }

        let irq = wait_bb_irq().await;
        let rx_time_us = fine_time();
        core::mem::forget(_cleanup);
        if irq & LIRQ_COK == 0 {
            return Ok(AdvEvent::None);
        }
        let Some(pkt) = read_rx_packet() else {
            return Ok(AdvEvent::None);
        };
        let ev = decode_adv_event(&pkt, adv.addr(), rx_time_us);
        if matches!(ev, AdvEvent::ScanReq { .. })
            && let Some(rsp) = scan_rsp
        {
            self.advertise_async(channel, rsp).await?;
        }
        Ok(ev)
    }

    /// Listens on one advertising channel for up to `timeout_us` microseconds
    /// (clamped to `100..=65_000`), sleeping until either a packet arrives or
    /// the baseband hardware RX timeout expires. Cancelling stops the radio.
    pub async fn scan_once_async(&mut self, channel: AdvChannel, timeout_us: u32) -> Option<RxPacket> {
        let win = timeout_us.clamp(100, 65_000);
        bbll_stop();
        self.configure_ble1m_base();
        self.tune(channel);
        BLE_IRQ.clear();

        let _cleanup = OnDrop::new(|| {
            bbll_stop();
            unsafe {
                ll_hw_set_irq(0);
                ll_hw_clr_irq();
            }
            BLE_IRQ.clear();
        });

        unsafe {
            ll_hw_rst_rfifo();
            pac::LL.rx_timeout_1st().write_value(win);
            pac::LL.rx_timeout().write_value(win);
            ll_hw_set_srx();
            ll_hw_clr_irq();
            ll_hw_set_irq(LIRQ_MD);
            ll_hw_trigger();
        }

        let irq = wait_bb_irq().await;
        core::mem::forget(_cleanup);
        if irq & LIRQ_COK == 0 {
            return None;
        }
        read_rx_packet()
    }

    /// Listens on `channel` for up to `timeout_us` µs for a connectable
    /// advertising PDU (`ADV_IND` or `ADV_DIRECT_IND`) matching `target` (or any
    /// connectable advertiser when `target` is `None`), and immediately replies
    /// with `connect_ind` on the already-tuned channel.
    ///
    /// Returns `Ok(Some((tx_done_us, rssi_dbm, adv_addr, adv_random)))` when
    /// `CONNECT_IND` was transmitted, or `Ok(None)` if no matching advertiser
    /// was heard within `timeout_us`.
    pub async fn initiate_async(
        &mut self,
        channel: AdvChannel,
        target: Option<([u8; 6], bool)>,
        connect_ind: &mut ll::ConnectInd,
        timeout_us: u32,
    ) -> Result<Option<(u32, i16)>, Error> {
        let Some(pkt) = self.scan_once_async(channel, timeout_us).await else {
            return Ok(None);
        };
        if !matches!(pkt.pdu_type(), PduType::AdvInd | PduType::AdvDirectInd) {
            return Ok(None);
        }
        let Some(adv_addr) = pkt.addr() else {
            return Ok(None);
        };
        let adv_random = pkt.tx_random();
        if let Some((want_addr, want_random)) = target
            && (adv_addr != want_addr || adv_random != want_random)
        {
            return Ok(None);
        }

        connect_ind.adv_addr = adv_addr;
        connect_ind.adv_random = adv_random;
        let wire = connect_ind.encode();

        BLE_IRQ.clear();
        let _cleanup = OnDrop::new(|| {
            bbll_stop();
            unsafe {
                ll_hw_set_irq(0);
                ll_hw_clr_irq();
            }
            BLE_IRQ.clear();
        });

        // Radio is already configured in BLE 1M and tuned to `channel`; send immediately
        // to stay inside the 150 µs BLE T_IFS turnaround window.
        unsafe {
            ll_hw_rst_tfifo();
            ll_hw_write_tfifo(wire.as_ptr(), wire.len() as u16);
            ll_hw_set_stx();
            ll_hw_clr_irq();
            ll_hw_set_irq(LIRQ_MD);
            ll_hw_trigger();
        }
        let _irq = wait_bb_irq().await;
        let tx_done_us = fine_time();
        core::mem::forget(_cleanup);
        Ok(Some((tx_done_us, pkt.rssi_dbm)))
    }

    // Prepare the radio and FIFO before the scheduled trigger so PHY setup
    // doesn't move the secondary packet outside its advertised AuxPtr slot.
    async fn tx_raw_async(
        &mut self,
        phy: BlePhy,
        rf_ch: u8,
        whiten_ch: u8,
        wire: &[u8],
        schedule: (u32, u32),
    ) -> Result<(), Error> {
        bbll_stop();
        self.configure_ble_base(phy);
        apply_channel_regs_for(rf_ch);
        unsafe { set_whiten_seed(u32::from(whiten_ch)) };
        BLE_IRQ.clear();

        let _cleanup = OnDrop::new(|| {
            bbll_stop();
            unsafe {
                ll_hw_set_irq(0);
                ll_hw_clr_irq();
            }
            BLE_IRQ.clear();
            if self.phy != BlePhy::Le1M {
                self.configure_ble1m_base();
            }
        });

        unsafe {
            ll_hw_rst_tfifo();
            ll_hw_write_tfifo(wire.as_ptr(), wire.len() as u16);
            ll_hw_set_stx();
            ll_hw_clr_irq();
            ll_hw_set_irq(LIRQ_MD);
        }
        let (base, target) = schedule;
        let remaining = target
            .checked_sub(fine_delta(fine_time(), base))
            .ok_or(Error::TxTimeout)?;
        sys::delay_us(remaining);
        if fine_delta(fine_time(), base) >= target + 30 {
            return Err(Error::TxTimeout);
        }
        unsafe { ll_hw_trigger() };
        let _irq = wait_bb_irq().await;
        core::mem::forget(_cleanup);
        Ok(())
    }

    /// Transmits a complete BLE 5.x Extended Advertising event asynchronously:
    /// sends `ADV_EXT_IND` on primary channels 37, 38, and 39 at `primary_phy`
    /// (`Le1M` or `LeCodedS8`) pointing via `AuxPtr` to `aux_pdu` transmitted on
    /// secondary channel `aux_channel` (`0..=36`) at `secondary_phy` (`Le1M`,
    /// `Le2M`, `LeCodedS2`, or `LeCodedS8`).
    pub async fn advertise_ext_async(
        &mut self,
        primary_phy: BlePhy,
        secondary_phy: BlePhy,
        aux_channel: u8,
        aux_pdu: &ext_adv::ExtAdvPdu,
        adi: ext_adv::AdvDataInfo,
        tx_power: Option<i8>,
    ) -> Result<(), Error> {
        let aux = ext_adv::parse_ext_adv(aux_pdu.as_bytes())
            .filter(|p| p.adv_addr.is_some() && p.adi == Some(adi))
            .ok_or(Error::InvalidExtendedAdvertising)?;
        if aux_channel > 36 || !matches!(primary_phy, BlePhy::Le1M | BlePhy::LeCodedS8) {
            return Err(Error::InvalidExtendedAdvertising);
        }
        let sec_ch = aux_channel;
        let sample_ext = ext_adv::ExtAdvPdu::new_adv_ext_ind(
            aux.mode,
            adi,
            ext_adv::AuxPtr {
                channel: sec_ch,
                ca_50ppm: true,
                offset_us: 3_000,
                phy: secondary_phy,
            },
            tx_power,
        );
        // Align all primary-to-secondary deltas to whole 30 µs slots.
        let airtime = ext_adv::primary_airtime_us(primary_phy, sample_ext.as_bytes().len());
        let step_us = (airtime + 500).next_multiple_of(30);
        let t_start = fine_time();
        let aux_delay_us = 500 + step_us * 3;

        for (idx, ch) in AdvChannel::ALL.iter().enumerate() {
            let target = 500 + idx as u32 * step_us;
            let offset_us = aux_delay_us - target;
            let ext_pdu = ext_adv::ExtAdvPdu::new_adv_ext_ind(
                aux.mode,
                adi,
                ext_adv::AuxPtr {
                    channel: sec_ch,
                    ca_50ppm: true,
                    offset_us,
                    phy: secondary_phy,
                },
                tx_power,
            );
            self.tx_raw_async(
                primary_phy,
                ch.rf_channel(),
                ch.ble_index(),
                ext_pdu.as_bytes(),
                (t_start, target),
            )
            .await?;
        }

        let res = self
            .tx_raw_async(
                secondary_phy,
                ll::data_channel_rf_index(sec_ch),
                sec_ch,
                aux_pdu.as_bytes(),
                (t_start, aux_delay_us),
            )
            .await;
        if self.phy != BlePhy::Le1M {
            self.configure_ble1m_base();
        }
        res
    }

    /// Passively scans `primary_channel` at `primary_phy` (`Le1M` or `LeCodedS8`)
    /// for up to `timeout_us` µs and, when an `ADV_EXT_IND` with an `AuxPtr` is
    /// received, automatically tunes to the secondary channel & PHY to receive
    /// the full up-to-255-byte `AUX_ADV_IND` packet.
    pub async fn scan_ext_once_async(
        &mut self,
        primary_channel: AdvChannel,
        primary_phy: BlePhy,
        timeout_us: u32,
    ) -> Option<RxPacket> {
        if !matches!(primary_phy, BlePhy::Le1M | BlePhy::LeCodedS8) {
            return None;
        }
        let win = timeout_us.clamp(100, 65_000);
        bbll_stop();
        self.configure_ble_base(primary_phy);
        self.tune(primary_channel);
        BLE_IRQ.clear();

        let _cleanup = OnDrop::new(|| {
            bbll_stop();
            unsafe {
                ll_hw_set_irq(0);
                ll_hw_clr_irq();
            }
            BLE_IRQ.clear();
            if self.phy != BlePhy::Le1M {
                self.configure_ble1m_base();
            }
        });

        unsafe {
            ll_hw_rst_rfifo();
            pac::LL.rx_timeout_1st().write_value(win);
            pac::LL.rx_timeout().write_value(win);
            ll_hw_set_srx();
            ll_hw_clr_irq();
            ll_hw_set_irq(LIRQ_MD);
            ll_hw_trigger();
        }
        let irq = wait_bb_irq().await;
        let rx_done_us = fine_time();
        core::mem::forget(_cleanup);
        if irq & LIRQ_COK == 0 {
            if self.phy != BlePhy::Le1M {
                self.configure_ble1m_base();
            }
            return None;
        }
        let pkt = read_rx_packet();
        if self.phy != BlePhy::Le1M {
            self.configure_ble1m_base();
        }
        let pkt = pkt?;
        let ext = pkt.parse_ext_adv()?;
        let adi = ext.adi?;
        let aux = ext.aux_ptr?;
        let primary_air = ext_adv::primary_airtime_us(primary_phy, pkt.len);
        let delay = aux.offset_us.checked_sub(primary_air)?;
        // Sleep cooperatively even for the largest 300 us-unit AuxPtr.
        // Allow for both clocks drifting during the gap and radio setup.
        let margin = 300 + delay / 1000;
        let wait_us = delay.saturating_sub(margin);
        let remaining = wait_us.saturating_sub(fine_delta(fine_time(), rx_done_us));
        if remaining > 0 {
            embassy_time::Timer::after_micros(u64::from(remaining)).await;
        }

        let sec_win = 2 * margin
            + match aux.phy {
                BlePhy::LeCodedS2 | BlePhy::LeCodedS8 => 18_000,
                BlePhy::Le1M | BlePhy::Le2M => 2_500,
            };
        bbll_stop();
        self.configure_ble_base(aux.phy);
        apply_channel_regs_for(ll::data_channel_rf_index(aux.channel));
        unsafe { set_whiten_seed(u32::from(aux.channel)) };
        BLE_IRQ.clear();

        let _sec_cleanup = OnDrop::new(|| {
            bbll_stop();
            unsafe {
                ll_hw_set_irq(0);
                ll_hw_clr_irq();
            }
            BLE_IRQ.clear();
            if self.phy != BlePhy::Le1M {
                self.configure_ble1m_base();
            }
        });

        unsafe {
            ll_hw_rst_rfifo();
            pac::LL.rx_timeout_1st().write_value(sec_win);
            pac::LL.rx_timeout().write_value(sec_win);
            ll_hw_set_srx();
            ll_hw_clr_irq();
            ll_hw_set_irq(LIRQ_MD);
            ll_hw_trigger();
        }
        let sec_irq = wait_bb_irq().await;
        core::mem::forget(_sec_cleanup);
        let out = if sec_irq & LIRQ_COK != 0 {
            read_rx_packet()
        } else {
            None
        };
        if self.phy != BlePhy::Le1M {
            self.configure_ble1m_base();
        }
        out.filter(|p| ext_adv::matches_aux(p.raw(), ext.mode, adi))
    }
}

pub(super) async fn wait_bb_irq() -> u32 {
    poll_fn(|cx| {
        critical_section::with(|cs| {
            if let Some(irq) = BLE_IRQ.status.borrow(cs).take() {
                Poll::Ready(irq)
            } else {
                let slot = BLE_IRQ.waker.borrow(cs);
                slot.set(Some(match slot.take() {
                    Some(old) if old.will_wake(cx.waker()) => old,
                    _ => cx.waker().clone(),
                }));
                Poll::Pending
            }
        })
    })
    .await
}

fn read_rx_packet() -> Option<RxPacket> {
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

impl<'d, M> BleRadio<'d, M> {
    fn init_inner(_radio: Peri<'d, peripherals::RADIO>, config: Config) -> Self {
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
            _mode: PhantomData,
            tx_power,
            phy: BlePhy::Le1M,
        };
        this.configure_ble1m_base();
        this
    }

    /// Returns the currently configured BLE PHY.
    pub const fn phy(&self) -> BlePhy {
        self.phy
    }

    /// Switches the baseband PHY (`1M`, `2M`, `Coded S=2`, or `Coded S=8`).
    ///
    /// Note that legacy primary advertising (`advertise*`, `scan_once*`) always
    /// uses `BlePhy::Le1M` as required by the Bluetooth specification.
    pub fn set_phy(&mut self, phy: BlePhy) {
        self.configure_ble_base(phy);
    }

    pub(super) fn configure_ble1m_base(&mut self) {
        self.configure_ble_base(BlePhy::Le1M);
    }

    pub(super) fn configure_ble_base(&mut self, phy: BlePhy) {
        let fmt = phy.pkt_fmt();
        self.phy = phy;
        unsafe {
            write_volatile(&raw mut g_rfPhyPktFmt, fmt);
            rf_phy_ini();
            if phy != BlePhy::Le1M {
                rf_phy_bb_cfg(fmt);
            }
            rf_phy_set_txPower(self.tx_power);
            ll_hw_set_timing(fmt);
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

    /// Transmits `adv` on `channel` using hardware TX→RX turnaround (`T_IFS` =
    /// 150 µs) and listens for a peer `SCAN_REQ` or `CONNECT_IND`.
    ///
    /// If a matching `SCAN_REQ` arrives and `scan_rsp` is provided, transmits
    /// `scan_rsp` before returning [`AdvEvent::ScanReq`].
    pub fn advertise_scannable(
        &mut self,
        channel: AdvChannel,
        adv: &AdvPdu,
        scan_rsp: Option<&AdvPdu>,
    ) -> Result<AdvEvent, Error> {
        let wire = adv.as_bytes();
        bbll_stop();
        self.configure_ble1m_base();
        self.tune(channel);

        unsafe {
            ll_hw_rst_tfifo();
            ll_hw_rst_rfifo();
            ll_hw_write_tfifo(wire.as_ptr(), wire.len() as u16);
            pac::LL.rx_timeout_1st().write_value(450);
            pac::LL.rx_timeout().write_value(450);
            ll_hw_set_trx();
            ll_hw_clr_irq();
            ll_hw_trigger();
        }

        let t0 = fine_time();
        let irq = loop {
            let st = unsafe { ll_hw_get_irq_status() };
            if st & LIRQ_MD != 0 {
                break st;
            }
            if fine_delta(fine_time(), t0) > 6_000 {
                bbll_stop();
                return Err(Error::TxTimeout);
            }
        };
        let rx_time_us = fine_time();
        unsafe { ll_hw_clr_irq() };

        if irq & LIRQ_COK == 0 {
            return Ok(AdvEvent::None);
        }
        let Some(pkt) = read_rx_packet() else {
            return Ok(AdvEvent::None);
        };
        let ev = decode_adv_event(&pkt, adv.addr(), rx_time_us);
        if matches!(ev, AdvEvent::ScanReq { .. })
            && let Some(rsp) = scan_rsp
        {
            self.advertise(channel, rsp)?;
        }
        Ok(ev)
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
        read_rx_packet()
    }
}

fn decode_adv_event(pkt: &RxPacket, our_addr: [u8; 6], rx_time_us: u32) -> AdvEvent {
    if let Ok(req) = ll::ScanReq::parse(pkt.raw())
        && req.adv_addr == our_addr
    {
        return AdvEvent::ScanReq {
            req,
            rssi_dbm: pkt.rssi_dbm,
        };
    }
    if let Ok(ind) = ll::ConnectInd::parse(pkt.raw())
        && ind.adv_addr == our_addr
    {
        return AdvEvent::ConnectInd {
            ind,
            rssi_dbm: pkt.rssi_dbm,
            rx_time_us,
        };
    }
    AdvEvent::None
}

impl<M> Drop for BleRadio<'_, M> {
    fn drop(&mut self) {
        crate::interrupt::Interrupt::BB.disable();
        bbll_stop();
        unsafe {
            ll_hw_set_irq(0);
            ll_hw_clr_irq();
        }
        BLE_IRQ.clear();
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

    #[test]
    fn parses_ad_structures_and_helpers_from_adv_pdu() {
        let addr = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xC1];
        let mut pdu = AdvPdu::new_nonconn(addr, true);
        pdu.add_flags(0x06).unwrap();
        pdu.add_ad(0x08, b"PH").unwrap();
        pdu.add_name("PHY6222").unwrap();
        pdu.add_service_data_16(0xFCD2, &[0x40, 0x01, 0x55]).unwrap();
        pdu.add_manufacturer_data(0x004C, &[0x02, 0x15]).unwrap();

        let wire = pdu.as_bytes();
        let mut rx = RxPacket {
            data: [0u8; 257],
            len: wire.len(),
            rssi_dbm: -58,
            freq_offset: 4,
        };
        rx.data[..wire.len()].copy_from_slice(wire);

        assert_eq!(rx.ad_structures().count(), 5);
        assert_eq!(rx.local_name(), Some("PHY6222"));
        assert_eq!(rx.service_data_16(0xFCD2), Some(&[0x40, 0x01, 0x55][..]));
        assert_eq!(rx.service_data_16(0x180F), None);
        assert_eq!(rx.manufacturer_data(0x004C), Some(&[0x02, 0x15][..]));
        assert_eq!(rx.manufacturer_data(0xFFFF), None);
    }

    #[test]
    fn ad_iter_stops_cleanly_on_zero_padding_or_truncation() {
        // Valid Flags, then zero padding, then trailing junk
        let mut p = RxPacket {
            data: [0u8; 257],
            len: 15,
            rssi_dbm: -70,
            freq_offset: 0,
        };
        p.data[..15].copy_from_slice(&[0x02, 13, 0, 0, 0, 0, 0, 0, 2, 0x01, 0x06, 0, 2, 0x09, b'X']);
        let ads: [Option<AdStructure<'_>>; 2] = {
            let mut it = p.ad_structures();
            [it.next(), it.next()]
        };
        assert_eq!(
            ads[0],
            Some(AdStructure {
                ad_type: 0x01,
                data: &[0x06]
            })
        );
        assert_eq!(ads[1], None);

        // Truncated AD record (claims len=5 with only 2 bytes left)
        p.len = 11;
        p.data[8..11].copy_from_slice(&[5, 0x09, b'A']);
        assert_eq!(p.ad_structures().next(), None);
        assert_eq!(p.local_name(), None);
    }

    #[test]
    fn ble_irq_state_tracks_completion() {
        let state = BleIrqState::new();
        assert!(state.complete(LIRQ_MD | LIRQ_COK).is_none());
        assert_eq!(
            critical_section::with(|cs| state.status.borrow(cs).take()),
            Some(LIRQ_MD | LIRQ_COK)
        );
        state.clear();
        assert_eq!(critical_section::with(|cs| state.status.borrow(cs).get()), None);
    }

    #[test]
    fn decodes_matching_scan_req_and_ignores_other_advertisers() {
        let our_addr = [0x11, 0x22, 0x33, 0x44, 0x55, 0xC6];
        let req = ll::ScanReq {
            scan_addr: [9, 8, 7, 6, 5, 4],
            scan_random: true,
            adv_addr: our_addr,
            adv_random: true,
        };
        let wire = req.encode();
        let mut pkt = RxPacket {
            data: [0u8; 257],
            len: wire.len(),
            rssi_dbm: -55,
            freq_offset: 0,
        };
        pkt.data[..wire.len()].copy_from_slice(&wire);

        assert_eq!(
            decode_adv_event(&pkt, our_addr, 1234),
            AdvEvent::ScanReq { req, rssi_dbm: -55 }
        );
        assert_eq!(decode_adv_event(&pkt, [0; 6], 1234), AdvEvent::None);
    }
}
