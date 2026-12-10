//! Pure-Rust Bluetooth HCI Dual-Role (Peripheral & Central) Controller and
//! [`bt_hci::transport::Transport`].
//!
//! Bridges [`BleRadio`] + [`PeripheralConn`] / [`CentralConn`] to
//! standard `bt-hci` hosts such as Embassy's `trouble-host`:
//!
//! ```ignore
//! use bt_hci::controller::ExternalController;
//! use phy6222_hal::ble::hci::PhyHciState;
//!
//! static HCI_STATE: PhyHciState = PhyHciState::new();
//! let (transport, mut runner) = HCI_STATE.split([0x11, 0x22, 0x33, 0x44, 0x55, 0xC6]);
//! // Spawn `runner.run_with_aes(&mut ble_radio, Some(&mut aes))` on an Embassy task,
//! // then wrap `transport`:
//! let controller: ExternalController<_, 4> = ExternalController::new(transport);
//! ```
//!
//! Enabled via `--features ble-hci`.

use super::ccm::{Aes128Block, reverse_16};
use super::conn::{
    CentralConn, ConnError, DEFAULT_LL_FEATURES, EncEvent, MAX_DATA_PAYLOAD, PeripheralConn, RxDataPdu, TX_QUEUE_DEPTH,
};
use super::ll::{ChannelMap, ConnectInd, Llid, VersionInfo, generate_access_address};
use super::{AdvChannel, AdvEvent, AdvPdu, Async, BlePhy, BleRadio, MAX_ADV_DATA_LEN, PduType, RxPacket};
use bt_hci::transport::{PacketKind, PacketToController, PacketToHost, Transport};
use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::Poll;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_time::{Duration, Timer};
use embedded_io::{ErrorType, Read, ReadExactError, Write};

/// Maximum HCI packet body bytes (ACL header 4 B + max LE data 251 B = 255 B, rounded to 260 B).
pub const MAX_HCI_FRAME: usize = 260;
/// Single active peripheral connection handle exposed over HCI.
pub const PERIPHERAL_CONN_HANDLE: u16 = 0x0001;

const CHANNEL_DEPTH: usize = 6;

// Standard HCI Opcodes (OGF << 10 | OCF)
const OP_DISCONNECT: u16 = 0x0406;
const OP_SET_EVENT_MASK: u16 = 0x0C01;
const OP_RESET: u16 = 0x0C03;
const OP_SET_C2H_FLOW_CTRL: u16 = 0x0C31;
const OP_HOST_BUFFER_SIZE: u16 = 0x0C33;
const OP_HOST_NUM_COMPLETED_PACKETS: u16 = 0x0C35;
const OP_SET_EVENT_MASK_PAGE2: u16 = 0x0C63;
const OP_READ_LOCAL_VERSION: u16 = 0x1001;
const OP_READ_LOCAL_COMMANDS: u16 = 0x1002;
const OP_READ_LOCAL_FEATURES: u16 = 0x1003;
const OP_READ_BUFFER_SIZE: u16 = 0x1005;
const OP_READ_BD_ADDR: u16 = 0x1009;
const OP_READ_RSSI: u16 = 0x1405;
const OP_LE_SET_EVENT_MASK: u16 = 0x2001;
const OP_LE_READ_BUFFER_SIZE: u16 = 0x2002;
const OP_LE_READ_LOCAL_FEATURES: u16 = 0x2003;
const OP_LE_SET_RANDOM_ADDR: u16 = 0x2005;
const OP_LE_SET_ADV_PARAMS: u16 = 0x2006;
const OP_LE_READ_ADV_TX_POWER: u16 = 0x2007;
const OP_LE_SET_ADV_DATA: u16 = 0x2008;
const OP_LE_SET_SCAN_RSP_DATA: u16 = 0x2009;
const OP_LE_SET_ADV_ENABLE: u16 = 0x200A;
const OP_LE_SET_SCAN_PARAMS: u16 = 0x200B;
const OP_LE_SET_SCAN_ENABLE: u16 = 0x200C;
const OP_LE_CREATE_CONN: u16 = 0x200D;
const OP_LE_CREATE_CONN_CANCEL: u16 = 0x200E;
const OP_LE_READ_ACCEPT_LIST_SIZE: u16 = 0x200F;
const OP_LE_CLEAR_ACCEPT_LIST: u16 = 0x2010;
const OP_LE_ADD_ACCEPT_LIST: u16 = 0x2011;
const OP_LE_CONN_UPDATE: u16 = 0x2013;
const OP_LE_ENCRYPT: u16 = 0x2017;
const OP_LE_RAND: u16 = 0x2018;
const OP_LE_ENABLE_ENCRYPTION: u16 = 0x2019;
const OP_LE_LTK_REQ_REPLY: u16 = 0x201A;
const OP_LE_LTK_REQ_NEG_REPLY: u16 = 0x201B;
const OP_LE_READ_SUPPORTED_STATES: u16 = 0x201C;
const OP_LE_SET_DATA_LENGTH: u16 = 0x2022;
const OP_LE_READ_DEFAULT_DATA_LEN: u16 = 0x2023;
const OP_LE_WRITE_DEFAULT_DATA_LEN: u16 = 0x2024;
const OP_LE_ADD_RESOLVING_LIST: u16 = 0x2027;
const OP_LE_REMOVE_RESOLVING_LIST: u16 = 0x2028;
const OP_LE_CLEAR_RESOLVING_LIST: u16 = 0x2029;
const OP_LE_READ_RESOLVING_LIST_SIZE: u16 = 0x202A;
const OP_LE_SET_ADDR_RES_ENABLE: u16 = 0x202D;
const OP_LE_SET_RPA_TIMEOUT: u16 = 0x202E;
const OP_LE_READ_MAX_DATA_LEN: u16 = 0x202F;
const OP_LE_READ_PHY: u16 = 0x2030;
const OP_LE_SET_DEFAULT_PHY: u16 = 0x2031;
const OP_LE_SET_PHY: u16 = 0x2032;
const OP_LE_SET_PRIVACY_MODE: u16 = 0x204E;

// Standard HCI Event Codes
const EVT_DISCONNECTION_COMPLETE: u8 = 0x05;
const EVT_ENCRYPTION_CHANGE: u8 = 0x08;
const EVT_COMMAND_COMPLETE: u8 = 0x0E;
const EVT_COMMAND_STATUS: u8 = 0x0F;
const EVT_NUM_COMPLETED_PACKETS: u8 = 0x13;
const EVT_ENCRYPTION_KEY_REFRESH_COMPLETE: u8 = 0x30;
const EVT_LE_META: u8 = 0x3E;
const LE_SUBEVT_CONN_COMPLETE: u8 = 0x01;
const LE_SUBEVT_ADV_REPORT: u8 = 0x02;
const LE_SUBEVT_LTK_REQUEST: u8 = 0x05;
const LE_SUBEVT_PHY_UPDATE_COMPLETE: u8 = 0x0C;

// HCI Error / Status Codes
const STATUS_SUCCESS: u8 = 0x00;
const STATUS_UNKNOWN_CMD: u8 = 0x01;
const STATUS_UNKNOWN_CONN_ID: u8 = 0x02;
const STATUS_INVALID_PARAMS: u8 = 0x12;

/// Error returned by [`PhyHciTransport`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum HciError {
    /// Outgoing or incoming HCI packet exceeded [`MAX_HCI_FRAME`] or the caller's buffer.
    BufferTooSmall,
    /// Malformed or unsupported HCI packet bytes.
    InvalidPacket,
    /// Underlying `embedded-io` read/write error.
    Io(embedded_io::ErrorKind),
}

impl core::fmt::Display for HciError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl core::error::Error for HciError {}

impl embedded_io::Error for HciError {
    fn kind(&self) -> embedded_io::ErrorKind {
        match *self {
            Self::BufferTooSmall => embedded_io::ErrorKind::OutOfMemory,
            Self::InvalidPacket => embedded_io::ErrorKind::InvalidData,
            Self::Io(k) => k,
        }
    }
}

impl<E: embedded_io::Error> From<bt_hci::ReadHciError<E>> for HciError {
    fn from(err: bt_hci::ReadHciError<E>) -> Self {
        match err {
            bt_hci::ReadHciError::BufferTooSmall => Self::BufferTooSmall,
            bt_hci::ReadHciError::InvalidValue => Self::InvalidPacket,
            bt_hci::ReadHciError::Read(ReadExactError::UnexpectedEof) => Self::InvalidPacket,
            bt_hci::ReadHciError::Read(ReadExactError::Other(e)) => Self::Io(e.kind()),
        }
    }
}

impl From<bt_hci::FromHciBytesError> for HciError {
    fn from(err: bt_hci::FromHciBytesError) -> Self {
        match err {
            bt_hci::FromHciBytesError::InvalidSize => Self::BufferTooSmall,
            bt_hci::FromHciBytesError::InvalidValue => Self::InvalidPacket,
        }
    }
}

/// A single raw HCI packet frame without the 1-byte H4 packet indicator.
#[derive(Clone, Copy)]
pub struct HciFrame {
    /// HCI packet type (`Cmd`, `AclData`, `Event`).
    pub kind: PacketKind,
    /// Valid byte count in `data`.
    pub len: u16,
    /// Raw HCI packet bytes (`0..len`).
    pub data: [u8; MAX_HCI_FRAME],
}

impl core::fmt::Debug for HciFrame {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("HciFrame")
            .field("kind", &self.kind)
            .field("len", &self.len)
            .finish()
    }
}

impl HciFrame {
    const fn empty(kind: PacketKind) -> Self {
        Self {
            kind,
            len: 0,
            data: [0u8; MAX_HCI_FRAME],
        }
    }

    /// Returns the populated packet payload bytes.
    pub fn as_bytes(&self) -> &[u8] {
        &self.data[..usize::from(self.len)]
    }

    fn event(code: u8, params: &[u8]) -> Self {
        let mut f = Self::empty(PacketKind::Event);
        let n = params.len().min(MAX_HCI_FRAME - 2);
        f.data[0] = code;
        f.data[1] = n as u8;
        f.data[2..2 + n].copy_from_slice(&params[..n]);
        f.len = (2 + n) as u16;
        f
    }

    fn cmd_complete(opcode: u16, status: u8, ret: &[u8]) -> Self {
        let mut params = [0u8; 72];
        params[0] = 1; // Num_HCI_Command_Packets
        params[1..3].copy_from_slice(&opcode.to_le_bytes());
        params[3] = status;
        let n = ret.len().min(params.len() - 4);
        params[4..4 + n].copy_from_slice(&ret[..n]);
        Self::event(EVT_COMMAND_COMPLETE, &params[..4 + n])
    }

    fn cmd_status(opcode: u16, status: u8) -> Self {
        let mut params = [0u8; 4];
        params[0] = status;
        params[1] = 1; // Num_HCI_Command_Packets
        params[2..4].copy_from_slice(&opcode.to_le_bytes());
        Self::event(EVT_COMMAND_STATUS, &params)
    }

    /// Builds an HCI `LE Connection Complete` meta event (`0x3E`, subevent `0x01`)
    /// for a Peripheral role connection (`role = 0x01`).
    pub fn le_connection_complete(handle: u16, ind: &ConnectInd) -> Self {
        let mut p = [0u8; 19];
        p[0] = LE_SUBEVT_CONN_COMPLETE;
        p[1] = STATUS_SUCCESS;
        p[2..4].copy_from_slice(&handle.to_le_bytes());
        p[4] = 0x01; // Role = Peripheral
        p[5] = u8::from(ind.init_random);
        p[6..12].copy_from_slice(&ind.init_addr);
        p[12..14].copy_from_slice(&ind.interval.to_le_bytes());
        p[14..16].copy_from_slice(&ind.latency.to_le_bytes());
        p[16..18].copy_from_slice(&ind.timeout.to_le_bytes());
        p[18] = ind.sca & 0x07;
        Self::event(EVT_LE_META, &p)
    }

    /// Builds an HCI `LE Connection Complete` meta event (`0x3E`, subevent `0x01`)
    /// for a Central role connection (`role = 0x00`).
    pub fn le_connection_complete_central(handle: u16, ind: &ConnectInd) -> Self {
        let mut p = [0u8; 19];
        p[0] = LE_SUBEVT_CONN_COMPLETE;
        p[1] = STATUS_SUCCESS;
        p[2..4].copy_from_slice(&handle.to_le_bytes());
        p[4] = 0x00; // Role = Central
        p[5] = u8::from(ind.adv_random);
        p[6..12].copy_from_slice(&ind.adv_addr);
        p[12..14].copy_from_slice(&ind.interval.to_le_bytes());
        p[14..16].copy_from_slice(&ind.latency.to_le_bytes());
        p[16..18].copy_from_slice(&ind.timeout.to_le_bytes());
        p[18] = ind.sca & 0x07;
        Self::event(EVT_LE_META, &p)
    }

    /// Builds an HCI `LE Connection Complete` error event (e.g. `0x02` when
    /// `LE_Create_Connection_Cancel` aborts an in-progress initiation).
    pub fn le_connection_complete_error(status: u8) -> Self {
        let mut p = [0u8; 19];
        p[0] = LE_SUBEVT_CONN_COMPLETE;
        p[1] = status;
        Self::event(EVT_LE_META, &p)
    }

    /// Builds an HCI `Disconnection Complete` event (`0x05`).
    pub fn disconnection_complete(handle: u16, reason: u8) -> Self {
        let mut p = [0u8; 4];
        p[0] = STATUS_SUCCESS;
        p[1..3].copy_from_slice(&handle.to_le_bytes());
        p[3] = reason;
        Self::event(EVT_DISCONNECTION_COMPLETE, &p)
    }

    /// Builds an HCI `Number Of Completed Packets` event (`0x13`).
    pub fn num_completed_packets(handle: u16, completed: u16) -> Self {
        let mut p = [0u8; 5];
        p[0] = 1;
        p[1..3].copy_from_slice(&handle.to_le_bytes());
        p[3..5].copy_from_slice(&completed.to_le_bytes());
        Self::event(EVT_NUM_COMPLETED_PACKETS, &p)
    }

    /// Builds an HCI `Encryption Change` event (`0x08`).
    pub fn encryption_change(handle: u16, status: u8, enabled: bool) -> Self {
        let mut p = [0u8; 4];
        p[0] = status;
        p[1..3].copy_from_slice(&handle.to_le_bytes());
        p[3] = u8::from(enabled);
        Self::event(EVT_ENCRYPTION_CHANGE, &p)
    }

    /// Builds an HCI `Encryption Key Refresh Complete` event (`0x30`).
    pub fn encryption_key_refresh_complete(handle: u16, status: u8) -> Self {
        let mut p = [0u8; 3];
        p[0] = status;
        p[1..3].copy_from_slice(&handle.to_le_bytes());
        Self::event(EVT_ENCRYPTION_KEY_REFRESH_COMPLETE, &p)
    }

    /// Builds an HCI `LE Long Term Key Request` meta event (`0x3E`, subevent `0x05`).
    pub fn le_ltk_request(handle: u16, rand: [u8; 8], ediv: u16) -> Self {
        let mut p = [0u8; 13];
        p[0] = LE_SUBEVT_LTK_REQUEST;
        p[1..3].copy_from_slice(&handle.to_le_bytes());
        p[3..11].copy_from_slice(&rand);
        p[11..13].copy_from_slice(&ediv.to_le_bytes());
        Self::event(EVT_LE_META, &p)
    }

    /// Builds an HCI `LE PHY Update Complete` meta event (`0x3E`, subevent `0x0C`).
    pub fn le_phy_update_complete(handle: u16, status: u8, tx_phy: BlePhy, rx_phy: BlePhy) -> Self {
        let mut p = [0u8; 6];
        p[0] = LE_SUBEVT_PHY_UPDATE_COMPLETE;
        p[1] = status;
        p[2..4].copy_from_slice(&handle.to_le_bytes());
        p[4] = tx_phy.hci_code();
        p[5] = rx_phy.hci_code();
        Self::event(EVT_LE_META, &p)
    }

    /// Builds an HCI `LE Advertising Report` event (`0x3E`, subevent `0x02`) from a scanned packet.
    pub fn le_advertising_report(pkt: &RxPacket) -> Option<Self> {
        let addr = pkt.addr()?;
        let adv = pkt.adv_data();
        if adv.len() > MAX_ADV_DATA_LEN {
            return None;
        }
        let evt_type = match pkt.pdu_type() {
            PduType::AdvInd => 0x00,
            PduType::AdvDirectInd => 0x01,
            PduType::AdvScanInd => 0x02,
            PduType::AdvNonconnInd => 0x03,
            PduType::ScanRsp => 0x04,
            _ => return None,
        };
        let mut p = [0u8; 12 + MAX_ADV_DATA_LEN + 1];
        p[0] = LE_SUBEVT_ADV_REPORT;
        p[1] = 1; // Num_Reports
        p[2] = evt_type;
        p[3] = u8::from(pkt.tx_random());
        p[4..10].copy_from_slice(&addr);
        p[10] = adv.len() as u8;
        p[11..11 + adv.len()].copy_from_slice(adv);
        p[11 + adv.len()] = pkt.rssi_dbm.clamp(-127, 20) as i8 as u8;
        Some(Self::event(EVT_LE_META, &p[..12 + adv.len()]))
    }

    /// Builds an inbound HCI `AclData` packet from a received BLE Data Channel PDU.
    pub fn acl_from_rx(handle: u16, pdu: &RxDataPdu) -> Self {
        let mut f = Self::empty(PacketKind::AclData);
        let pb_flag: u16 = match pdu.llid {
            Llid::Start => 0x02,           // First automatically flushable packet
            Llid::ContinueOrEmpty => 0x01, // Continuing fragment
            Llid::Control => 0x02,
        };
        let hf = (handle & 0x0FFF) | (pb_flag << 12);
        let n = usize::from(pdu.len).min(MAX_HCI_FRAME - 4);
        f.data[0..2].copy_from_slice(&hf.to_le_bytes());
        f.data[2..4].copy_from_slice(&(n as u16).to_le_bytes());
        f.data[4..4 + n].copy_from_slice(&pdu.data[..n]);
        f.len = (4 + n) as u16;
        f
    }
}

/// Parameters parsed from an HCI `LE_Create_Connection` (`0x200D`) command.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CreateConnParams {
    /// `true` to match any peer in the accept list rather than `peer_addr`.
    pub use_accept_list: bool,
    /// `true` if `peer_addr` is a random address.
    pub peer_random: bool,
    /// Target peer Bluetooth Device Address (LSB first).
    pub peer_addr: [u8; 6],
    /// `true` if the initiator uses its random address (`Own_Address_Type & 1 == 1`).
    pub own_random: bool,
    /// Selected connection interval in 1.25 ms units (`6..=3200`).
    pub interval: u16,
    /// Peripheral latency (skipped events).
    pub latency: u16,
    /// Supervision timeout in 10 ms units (`10..=3200`).
    pub timeout: u16,
}

/// Side effect requested by [`HciCore::handle_command`] for the radio runner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HciAction {
    /// No radio-side action needed beyond sending the reply event.
    None,
    /// Terminate the active connection with this HCI disconnect reason.
    Disconnect(u8),
    /// Drop any active connection and reset radio state (`HCI_Reset`).
    Reset,
    /// Request a BLE 5.0 PHY update (`LL_PHY_REQ`) on the active connection.
    SetPhy {
        /// Preferred TX PHYs bitmask (`0x01`=1M, `0x02`=2M, `0x04`=Coded).
        tx_phys: u8,
        /// Preferred RX PHYs bitmask.
        rx_phys: u8,
    },
    /// Start initiating a Central connection to a connectable advertiser.
    CreateConn(CreateConnParams),
    /// Cancel an active Central connection initiation.
    CancelCreateConn,
    /// Start or refresh Link Layer AES-CCM encryption as Central (`LE_Enable_Encryption`).
    EnableEncryption {
        /// 64-bit random number (zeros for LESC).
        rand: [u8; 8],
        /// 16-bit encrypted diversifier (0 for LESC).
        ediv: u16,
        /// 16-byte Long Term Key (HCI LSB-first order).
        ltk: [u8; 16],
    },
    /// Host supplied an LTK in response to `LE_Long_Term_Key_Request` (LSB first).
    LtkReply([u8; 16]),
    /// Host rejected `LE_Long_Term_Key_Request` (no matching LTK).
    LtkNegReply,
}

/// Pure-Rust BLE Peripheral HCI command processor and state container.
pub struct HciCore {
    /// Public Bluetooth Device Address (LSB first).
    pub bd_addr: [u8; 6],
    /// Random static/private address set by `LE Set Random Address`.
    pub random_addr: [u8; 6],
    /// Whether advertising uses `random_addr` (`Own_Address_Type == 1`).
    pub own_addr_random: bool,
    /// Configured advertising PDU type.
    pub adv_type: PduType,
    /// Configured advertising interval in microseconds.
    pub adv_interval_us: u32,
    /// Advertising channel map bitmap (bit 0 = Ch37, bit 1 = Ch38, bit 2 = Ch39).
    pub adv_channel_map: u8,
    /// `true` while advertising is enabled.
    pub adv_enabled: bool,
    /// Raw advertising data bytes (`0..adv_data_len`).
    pub adv_data: [u8; MAX_ADV_DATA_LEN],
    /// Populated length of `adv_data`.
    pub adv_data_len: usize,
    /// Raw scan response data bytes (`0..scan_rsp_len`).
    pub scan_rsp_data: [u8; MAX_ADV_DATA_LEN],
    /// Populated length of `scan_rsp_data`.
    pub scan_rsp_len: usize,
    /// `true` while passive scanning is enabled.
    pub scan_enabled: bool,
    /// Active Central connection initiation request, if initiating.
    pub initiating: Option<CreateConnParams>,
    /// Active connection handle, if connected (Peripheral or Central).
    pub conn_handle: Option<u16>,
    /// Active connection `(tx_phy, rx_phy)` reported by `LE_Read_PHY`.
    pub active_phy: (BlePhy, BlePhy),
    /// Last measured RSSI (dBm) for the active connection (`Read_RSSI`).
    pub last_rssi_dbm: i8,
    /// Local version metadata reported in `ReadLocalVersionInformation`.
    pub version: VersionInfo,
    prng_state: u64,
}

impl HciCore {
    /// Creates a new HCI peripheral controller core with public address `bd_addr`.
    pub fn new(bd_addr: [u8; 6]) -> Self {
        let seed = u64::from_le_bytes([
            bd_addr[0], bd_addr[1], bd_addr[2], bd_addr[3], bd_addr[4], bd_addr[5], 0xA5, 0x5A,
        ]);
        Self {
            bd_addr,
            random_addr: bd_addr,
            own_addr_random: false,
            adv_type: PduType::AdvInd,
            adv_interval_us: 100_000,
            adv_channel_map: 0x07,
            adv_enabled: false,
            adv_data: [0u8; MAX_ADV_DATA_LEN],
            adv_data_len: 0,
            scan_rsp_data: [0u8; MAX_ADV_DATA_LEN],
            scan_rsp_len: 0,
            scan_enabled: false,
            initiating: None,
            conn_handle: None,
            active_phy: (BlePhy::Le1M, BlePhy::Le1M),
            last_rssi_dbm: -60,
            version: VersionInfo::default(),
            prng_state: seed ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    /// Builds the current advertising [`AdvPdu`] and optional `SCAN_RSP` PDU.
    pub fn build_adv_pdus(&self) -> (AdvPdu, Option<AdvPdu>) {
        let addr = if self.own_addr_random {
            self.random_addr
        } else {
            self.bd_addr
        };
        let mut adv = AdvPdu::new(self.adv_type, addr, self.own_addr_random);
        if matches!(self.adv_type, PduType::AdvInd | PduType::AdvDirectInd) {
            adv.set_ch_sel_2(true);
        }
        let _ = adv.set_raw_ad(&self.adv_data[..self.adv_data_len]);

        let scan_rsp = if matches!(self.adv_type, PduType::AdvInd | PduType::AdvScanInd) {
            let mut rsp = AdvPdu::new_scan_rsp(addr, self.own_addr_random);
            let _ = rsp.set_raw_ad(&self.scan_rsp_data[..self.scan_rsp_len]);
            Some(rsp)
        } else {
            None
        };
        (adv, scan_rsp)
    }

    /// Builds a spec-compliant [`ConnectInd`] PDU from [`CreateConnParams`] and
    /// an entropy seed.
    pub fn build_connect_ind(&self, params: &CreateConnParams, seed: u32) -> ConnectInd {
        let init_addr = if params.own_random {
            self.random_addr
        } else {
            self.bd_addr
        };
        let aa = generate_access_address(
            seed ^ u32::from_le_bytes([init_addr[0], init_addr[1], init_addr[2], init_addr[3]]),
        );
        let crc_init = ((seed.wrapping_mul(0x9E37_79B9) ^ 0x55_AA33) & 0x00FF_FFFF).max(1);
        let hop = 5 + ((seed as u8) % 12);
        ConnectInd {
            init_addr,
            init_random: params.own_random,
            adv_addr: params.peer_addr,
            adv_random: params.peer_random,
            ch_sel_2: true,
            access_address: aa,
            crc_init,
            win_size: 2,
            win_offset: 2,
            interval: params.interval.clamp(6, 3200),
            latency: params.latency,
            timeout: params.timeout.clamp(10, 3200),
            channel_map: ChannelMap::all(),
            hop,
            sca: 0, // 500 ppm (conservative RC32k)
        }
    }

    /// Processes a raw HCI Command frame (`opcode_lo, opcode_hi, plen, params...`)
    /// and returns `(reply_event, action)`.
    pub fn handle_command(&mut self, raw: &[u8], rand_u64: impl FnOnce() -> u64) -> (HciFrame, HciAction) {
        self.handle_command_with_aes::<fn(&[u8; 16], &[u8; 16]) -> [u8; 16]>(raw, rand_u64, None)
    }

    /// Processes a raw HCI Command frame with optional AES-128 block cipher
    /// support (enabling `LE_Encrypt`).
    pub fn handle_command_with_aes<A: Aes128Block>(
        &mut self,
        raw: &[u8],
        rand_u64: impl FnOnce() -> u64,
        aes: Option<&mut A>,
    ) -> (HciFrame, HciAction) {
        if raw.len() < 3 {
            return (HciFrame::cmd_complete(0, STATUS_INVALID_PARAMS, &[]), HciAction::None);
        }
        let opcode = u16::from_le_bytes([raw[0], raw[1]]);
        let plen = usize::from(raw[2]);
        if raw.len() < 3 + plen {
            return (
                HciFrame::cmd_complete(opcode, STATUS_INVALID_PARAMS, &[]),
                HciAction::None,
            );
        }
        let p = &raw[3..3 + plen];

        match opcode {
            OP_RESET => {
                self.adv_enabled = false;
                self.scan_enabled = false;
                self.initiating = None;
                self.conn_handle = None;
                self.active_phy = (BlePhy::Le1M, BlePhy::Le1M);
                self.adv_data_len = 0;
                self.scan_rsp_len = 0;
                self.own_addr_random = false;
                self.adv_type = PduType::AdvInd;
                self.adv_interval_us = 100_000;
                self.adv_channel_map = 0x07;
                (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &[]), HciAction::Reset)
            }
            OP_SET_EVENT_MASK
            | OP_SET_C2H_FLOW_CTRL
            | OP_HOST_BUFFER_SIZE
            | OP_HOST_NUM_COMPLETED_PACKETS
            | OP_SET_EVENT_MASK_PAGE2
            | OP_LE_SET_EVENT_MASK
            | OP_LE_CLEAR_ACCEPT_LIST
            | OP_LE_ADD_ACCEPT_LIST
            | OP_LE_WRITE_DEFAULT_DATA_LEN
            | OP_LE_ADD_RESOLVING_LIST
            | OP_LE_REMOVE_RESOLVING_LIST
            | OP_LE_CLEAR_RESOLVING_LIST
            | OP_LE_SET_ADDR_RES_ENABLE
            | OP_LE_SET_RPA_TIMEOUT
            | OP_LE_SET_PRIVACY_MODE
            | OP_LE_SET_DEFAULT_PHY => (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &[]), HciAction::None),
            OP_LE_READ_RESOLVING_LIST_SIZE => (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &[4]), HciAction::None),
            OP_LE_CONN_UPDATE => (HciFrame::cmd_status(opcode, STATUS_SUCCESS), HciAction::None),

            OP_READ_LOCAL_VERSION => {
                let v = self.version;
                let mut ret = [0u8; 8];
                ret[0] = v.vers_nr; // HCI Version
                ret[1..3].copy_from_slice(&v.sub_vers_nr.to_le_bytes());
                ret[3] = v.vers_nr; // LMP/LL Version
                ret[4..6].copy_from_slice(&v.comp_id.to_le_bytes());
                ret[6..8].copy_from_slice(&v.sub_vers_nr.to_le_bytes());
                (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &ret), HciAction::None)
            }
            OP_READ_LOCAL_COMMANDS => {
                let mut cmds = [0u8; 64];
                // Octet 0 bit 5 = Disconnect; Octet 5 bit 6/7 = SetEventMask/Reset
                cmds[0] = 1 << 5;
                cmds[5] = (1 << 6) | (1 << 7);
                // Octet 14: ReadLocalVersion/Commands/Features/BufferSize; Octet 15 bit 1 = ReadBdAddr
                cmds[14] = (1 << 3) | (1 << 4) | (1 << 5) | (1 << 7);
                cmds[15] = 1 << 1;
                // Octet 22 bit 2 = SetEventMaskPage2
                cmds[22] = 1 << 2;
                // Octets 25..28 = LE SetEventMask, ReadBufSize, ReadLocalFeat, SetRandAddr,
                // SetAdvParams, ReadAdvTxPwr, SetAdvData, SetScanRsp, SetAdvEnable,
                // SetScanParams, SetScanEnable, ReadAcceptListSize, ClearAcceptList, Rand, SupportedStates
                cmds[25] = 0xF7;
                cmds[26] = 0xFF;
                cmds[27] = 0x3C;
                cmds[28] = 0x0C;
                // Octet 33/34/35 = Data Length + Default PHY
                cmds[33] = 0xC0;
                cmds[34] = 0x01;
                cmds[35] = 0x18;
                (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &cmds), HciAction::None)
            }
            OP_READ_LOCAL_FEATURES => {
                // Bit 37 = BR/EDR Not Supported, Bit 38 = LE Supported (Controller)
                let feat: u64 = (1u64 << 37) | (1u64 << 38);
                (
                    HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &feat.to_le_bytes()),
                    HciAction::None,
                )
            }
            OP_READ_BUFFER_SIZE => {
                let mut ret = [0u8; 7];
                ret[0..2].copy_from_slice(&(MAX_DATA_PAYLOAD as u16).to_le_bytes());
                ret[2] = 0; // SCO packet length
                ret[3..5].copy_from_slice(&(TX_QUEUE_DEPTH as u16).to_le_bytes());
                ret[5..7].copy_from_slice(&0u16.to_le_bytes());
                (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &ret), HciAction::None)
            }
            OP_READ_BD_ADDR => (
                HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &self.bd_addr),
                HciAction::None,
            ),
            OP_READ_RSSI => {
                if p.len() != 2 {
                    return (
                        HciFrame::cmd_complete(opcode, STATUS_INVALID_PARAMS, &[]),
                        HciAction::None,
                    );
                }
                let handle = u16::from_le_bytes([p[0], p[1]]) & 0x0FFF;
                if self.conn_handle == Some(handle) {
                    let mut ret = [0u8; 3];
                    ret[0..2].copy_from_slice(&handle.to_le_bytes());
                    ret[2] = self.last_rssi_dbm as u8;
                    (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &ret), HciAction::None)
                } else {
                    let mut ret = [0u8; 3];
                    ret[0..2].copy_from_slice(&handle.to_le_bytes());
                    (
                        HciFrame::cmd_complete(opcode, STATUS_UNKNOWN_CONN_ID, &ret),
                        HciAction::None,
                    )
                }
            }
            OP_LE_READ_BUFFER_SIZE => {
                let mut ret = [0u8; 3];
                ret[0..2].copy_from_slice(&(MAX_DATA_PAYLOAD as u16).to_le_bytes());
                ret[2] = TX_QUEUE_DEPTH as u8;
                (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &ret), HciAction::None)
            }
            OP_LE_READ_LOCAL_FEATURES => (
                HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &DEFAULT_LL_FEATURES.to_le_bytes()),
                HciAction::None,
            ),
            OP_LE_SET_RANDOM_ADDR => {
                if p.len() != 6 {
                    return (
                        HciFrame::cmd_complete(opcode, STATUS_INVALID_PARAMS, &[]),
                        HciAction::None,
                    );
                }
                self.random_addr.copy_from_slice(p);
                (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &[]), HciAction::None)
            }
            OP_LE_SET_ADV_PARAMS => {
                if p.len() != 15 {
                    return (
                        HciFrame::cmd_complete(opcode, STATUS_INVALID_PARAMS, &[]),
                        HciAction::None,
                    );
                }
                let min_int = u16::from_le_bytes([p[0], p[1]]).max(0x0020);
                self.adv_interval_us = u32::from(min_int) * 625;
                self.adv_type = match p[4] {
                    0x00 => PduType::AdvInd,
                    0x01 | 0x04 => PduType::AdvDirectInd,
                    0x02 => PduType::AdvScanInd,
                    _ => PduType::AdvNonconnInd,
                };
                self.own_addr_random = (p[5] & 0x01) != 0;
                self.adv_channel_map = p[13] & 0x07;
                if self.adv_channel_map == 0 {
                    self.adv_channel_map = 0x07;
                }
                (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &[]), HciAction::None)
            }
            OP_LE_READ_ADV_TX_POWER => (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &[0]), HciAction::None),
            OP_LE_SET_ADV_DATA => {
                if p.is_empty() || usize::from(p[0]) > MAX_ADV_DATA_LEN || p.len() < 1 + usize::from(p[0]) {
                    return (
                        HciFrame::cmd_complete(opcode, STATUS_INVALID_PARAMS, &[]),
                        HciAction::None,
                    );
                }
                let n = usize::from(p[0]);
                self.adv_data[..n].copy_from_slice(&p[1..1 + n]);
                self.adv_data_len = n;
                (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &[]), HciAction::None)
            }
            OP_LE_SET_SCAN_RSP_DATA => {
                if p.is_empty() || usize::from(p[0]) > MAX_ADV_DATA_LEN || p.len() < 1 + usize::from(p[0]) {
                    return (
                        HciFrame::cmd_complete(opcode, STATUS_INVALID_PARAMS, &[]),
                        HciAction::None,
                    );
                }
                let n = usize::from(p[0]);
                self.scan_rsp_data[..n].copy_from_slice(&p[1..1 + n]);
                self.scan_rsp_len = n;
                (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &[]), HciAction::None)
            }
            OP_LE_SET_ADV_ENABLE => {
                if p.len() != 1 {
                    return (
                        HciFrame::cmd_complete(opcode, STATUS_INVALID_PARAMS, &[]),
                        HciAction::None,
                    );
                }
                self.adv_enabled = p[0] != 0;
                (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &[]), HciAction::None)
            }
            OP_LE_SET_SCAN_PARAMS => (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &[]), HciAction::None),
            OP_LE_SET_SCAN_ENABLE => {
                if p.len() != 2 {
                    return (
                        HciFrame::cmd_complete(opcode, STATUS_INVALID_PARAMS, &[]),
                        HciAction::None,
                    );
                }
                self.scan_enabled = p[0] != 0;
                (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &[]), HciAction::None)
            }
            OP_LE_CREATE_CONN => {
                if p.len() != 25 {
                    return (HciFrame::cmd_status(opcode, STATUS_INVALID_PARAMS), HciAction::None);
                }
                let use_accept_list = p[4] != 0;
                let peer_random = (p[5] & 1) != 0;
                let mut peer_addr = [0u8; 6];
                peer_addr.copy_from_slice(&p[6..12]);
                let own_random = (p[12] & 1) != 0;
                let min_interval = u16::from_le_bytes([p[13], p[14]]).clamp(6, 3200);
                let max_interval = u16::from_le_bytes([p[15], p[16]]).clamp(min_interval, 3200);
                let latency = u16::from_le_bytes([p[17], p[18]]);
                let timeout = u16::from_le_bytes([p[19], p[20]]).clamp(10, 3200);
                let params = CreateConnParams {
                    use_accept_list,
                    peer_random,
                    peer_addr,
                    own_random,
                    interval: max_interval,
                    latency,
                    timeout,
                };
                self.initiating = Some(params);
                (
                    HciFrame::cmd_status(opcode, STATUS_SUCCESS),
                    HciAction::CreateConn(params),
                )
            }
            OP_LE_CREATE_CONN_CANCEL => {
                let was_init = self.initiating.take().is_some();
                let act = if was_init {
                    HciAction::CancelCreateConn
                } else {
                    HciAction::None
                };
                (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &[]), act)
            }
            OP_LE_ENABLE_ENCRYPTION => {
                if p.len() != 28 {
                    return (HciFrame::cmd_status(opcode, STATUS_INVALID_PARAMS), HciAction::None);
                }
                let handle = u16::from_le_bytes([p[0], p[1]]) & 0x0FFF;
                if self.conn_handle == Some(handle) {
                    let mut rand = [0u8; 8];
                    rand.copy_from_slice(&p[2..10]);
                    let ediv = u16::from_le_bytes([p[10], p[11]]);
                    let mut ltk = [0u8; 16];
                    ltk.copy_from_slice(&p[12..28]);
                    (
                        HciFrame::cmd_status(opcode, STATUS_SUCCESS),
                        HciAction::EnableEncryption { rand, ediv, ltk },
                    )
                } else {
                    (HciFrame::cmd_status(opcode, STATUS_UNKNOWN_CONN_ID), HciAction::None)
                }
            }
            OP_LE_READ_ACCEPT_LIST_SIZE => (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &[1]), HciAction::None),
            OP_LE_ENCRYPT => {
                if p.len() != 32 {
                    return (
                        HciFrame::cmd_complete(opcode, STATUS_INVALID_PARAMS, &[]),
                        HciAction::None,
                    );
                }
                if let Some(aes) = aes {
                    let mut key_le = [0u8; 16];
                    let mut pt_le = [0u8; 16];
                    key_le.copy_from_slice(&p[0..16]);
                    pt_le.copy_from_slice(&p[16..32]);
                    let ct_be = aes.encrypt_block(&reverse_16(&key_le), &reverse_16(&pt_le));
                    let ct_le = reverse_16(&ct_be);
                    (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &ct_le), HciAction::None)
                } else {
                    (HciFrame::cmd_complete(opcode, STATUS_UNKNOWN_CMD, &[]), HciAction::None)
                }
            }
            OP_LE_RAND => {
                self.prng_state ^= rand_u64();
                // xorshift64* mixing
                let mut x = self.prng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
                x ^= x >> 12;
                x ^= x << 25;
                x ^= x >> 27;
                self.prng_state = x;
                let out = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
                (
                    HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &out.to_le_bytes()),
                    HciAction::None,
                )
            }
            OP_LE_LTK_REQ_REPLY => {
                if p.len() != 18 {
                    return (
                        HciFrame::cmd_complete(opcode, STATUS_INVALID_PARAMS, &[]),
                        HciAction::None,
                    );
                }
                let handle = u16::from_le_bytes([p[0], p[1]]) & 0x0FFF;
                if self.conn_handle == Some(handle) {
                    let mut ltk = [0u8; 16];
                    ltk.copy_from_slice(&p[2..18]);
                    (
                        HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &handle.to_le_bytes()),
                        HciAction::LtkReply(ltk),
                    )
                } else {
                    (
                        HciFrame::cmd_complete(opcode, STATUS_UNKNOWN_CONN_ID, &handle.to_le_bytes()),
                        HciAction::None,
                    )
                }
            }
            OP_LE_LTK_REQ_NEG_REPLY => {
                if p.len() != 2 {
                    return (
                        HciFrame::cmd_complete(opcode, STATUS_INVALID_PARAMS, &[]),
                        HciAction::None,
                    );
                }
                let handle = u16::from_le_bytes([p[0], p[1]]) & 0x0FFF;
                if self.conn_handle == Some(handle) {
                    (
                        HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &handle.to_le_bytes()),
                        HciAction::LtkNegReply,
                    )
                } else {
                    (
                        HciFrame::cmd_complete(opcode, STATUS_UNKNOWN_CONN_ID, &handle.to_le_bytes()),
                        HciAction::None,
                    )
                }
            }
            OP_LE_SET_DATA_LENGTH => {
                if p.len() != 6 {
                    return (
                        HciFrame::cmd_complete(opcode, STATUS_INVALID_PARAMS, &[]),
                        HciAction::None,
                    );
                }
                let handle = u16::from_le_bytes([p[0], p[1]]) & 0x0FFF;
                let status = if self.conn_handle == Some(handle) {
                    STATUS_SUCCESS
                } else {
                    STATUS_UNKNOWN_CONN_ID
                };
                (
                    HciFrame::cmd_complete(opcode, status, &handle.to_le_bytes()),
                    HciAction::None,
                )
            }
            OP_LE_READ_PHY => {
                if p.len() != 2 {
                    return (
                        HciFrame::cmd_complete(opcode, STATUS_INVALID_PARAMS, &[]),
                        HciAction::None,
                    );
                }
                let handle = u16::from_le_bytes([p[0], p[1]]) & 0x0FFF;
                let mut ret = [0u8; 4];
                ret[0..2].copy_from_slice(&handle.to_le_bytes());
                ret[2] = self.active_phy.0.hci_code();
                ret[3] = self.active_phy.1.hci_code();
                let status = if self.conn_handle == Some(handle) {
                    STATUS_SUCCESS
                } else {
                    STATUS_UNKNOWN_CONN_ID
                };
                (HciFrame::cmd_complete(opcode, status, &ret), HciAction::None)
            }
            OP_LE_SET_PHY => {
                if p.len() != 7 {
                    return (HciFrame::cmd_status(opcode, STATUS_INVALID_PARAMS), HciAction::None);
                }
                let handle = u16::from_le_bytes([p[0], p[1]]) & 0x0FFF;
                let all_phys = p[2];
                let tx_phys = if (all_phys & 0x01) != 0 { 0x07 } else { p[3] & 0x07 };
                let rx_phys = if (all_phys & 0x02) != 0 { 0x07 } else { p[4] & 0x07 };
                if self.conn_handle == Some(handle) {
                    (
                        HciFrame::cmd_status(opcode, STATUS_SUCCESS),
                        HciAction::SetPhy { tx_phys, rx_phys },
                    )
                } else {
                    (HciFrame::cmd_status(opcode, STATUS_UNKNOWN_CONN_ID), HciAction::None)
                }
            }
            OP_LE_READ_SUPPORTED_STATES => {
                // Non-conn/scannable/connectable adv, passive scan, initiating, central & peripheral connections
                let states: u64 =
                    (1 << 0) | (1 << 1) | (1 << 2) | (1 << 4) | (1 << 8) | (1 << 9) | (1 << 10) | (1 << 11);
                (
                    HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &states.to_le_bytes()),
                    HciAction::None,
                )
            }
            OP_LE_READ_DEFAULT_DATA_LEN => {
                let mut ret = [0u8; 4];
                ret[0..2].copy_from_slice(&(MAX_DATA_PAYLOAD as u16).to_le_bytes());
                ret[2..4].copy_from_slice(&2120u16.to_le_bytes());
                (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &ret), HciAction::None)
            }
            OP_LE_READ_MAX_DATA_LEN => {
                let mut ret = [0u8; 8];
                ret[0..2].copy_from_slice(&(MAX_DATA_PAYLOAD as u16).to_le_bytes());
                ret[2..4].copy_from_slice(&2120u16.to_le_bytes());
                ret[4..6].copy_from_slice(&(MAX_DATA_PAYLOAD as u16).to_le_bytes());
                ret[6..8].copy_from_slice(&2120u16.to_le_bytes());
                (HciFrame::cmd_complete(opcode, STATUS_SUCCESS, &ret), HciAction::None)
            }
            OP_DISCONNECT => {
                if p.len() != 3 {
                    return (HciFrame::cmd_status(opcode, STATUS_INVALID_PARAMS), HciAction::None);
                }
                let handle = u16::from_le_bytes([p[0], p[1]]) & 0x0FFF;
                let reason = p[2];
                if self.conn_handle == Some(handle) {
                    (
                        HciFrame::cmd_status(opcode, STATUS_SUCCESS),
                        HciAction::Disconnect(reason),
                    )
                } else {
                    (HciFrame::cmd_status(opcode, STATUS_UNKNOWN_CONN_ID), HciAction::None)
                }
            }
            _ => (HciFrame::cmd_complete(opcode, STATUS_UNKNOWN_CMD, &[]), HciAction::None),
        }
    }

    /// Parses an outbound HCI `AclData` frame into `(handle, llid, payload)`.
    pub fn parse_acl(raw: &[u8]) -> Option<(u16, Llid, &[u8])> {
        if raw.len() < 4 {
            return None;
        }
        let hf = u16::from_le_bytes([raw[0], raw[1]]);
        let handle = hf & 0x0FFF;
        let pb_flag = (hf >> 12) & 0x03;
        let len = usize::from(u16::from_le_bytes([raw[2], raw[3]]));
        if raw.len() < 4 + len || len > MAX_DATA_PAYLOAD {
            return None;
        }
        let llid = match pb_flag {
            0x01 => Llid::ContinueOrEmpty,
            _ => Llid::Start,
        };
        Some((handle, llid, &raw[4..4 + len]))
    }
}

/// Shared static channel storage backing [`PhyHciTransport`] and [`PhyHciRunner`].
pub struct PhyHciState {
    h2c: Channel<CriticalSectionRawMutex, HciFrame, CHANNEL_DEPTH>,
    c2h: Channel<CriticalSectionRawMutex, HciFrame, CHANNEL_DEPTH>,
}

impl PhyHciState {
    /// Creates a new static HCI channel pair.
    pub const fn new() -> Self {
        Self {
            h2c: Channel::new(),
            c2h: Channel::new(),
        }
    }

    /// Splits this state into the host-facing [`PhyHciTransport`] (pass to
    /// `bt_hci::controller::ExternalController::new`) and the radio-facing
    /// [`PhyHciRunner`] (run in an Embassy task with [`BleRadio`]).
    pub fn split(&self, bd_addr: [u8; 6]) -> (PhyHciTransport<'_>, PhyHciRunner<'_>) {
        (
            PhyHciTransport { state: self },
            PhyHciRunner {
                state: self,
                core: HciCore::new(bd_addr),
                conn: None,
            },
        )
    }
}

impl Default for PhyHciState {
    fn default() -> Self {
        Self::new()
    }
}

/// Host-facing [`bt_hci::transport::Transport`] implementation for PHY6222.
pub struct PhyHciTransport<'a> {
    state: &'a PhyHciState,
}

impl ErrorType for PhyHciTransport<'_> {
    type Error = HciError;
}

impl Transport for PhyHciTransport<'_> {
    async fn read<'a, P: PacketToHost<'a>>(&self, rx: &'a mut [u8]) -> Result<P, Self::Error> {
        let frame = self.state.c2h.receive().await;
        let mut reader = SliceReader {
            buf: frame.as_bytes(),
            pos: 0,
        };
        P::read_hci(frame.kind, &mut reader, rx).map_err(Into::into)
    }

    async fn write<P: PacketToController>(&self, tx: &P) -> Result<(), Self::Error> {
        if tx.size() > MAX_HCI_FRAME {
            return Err(HciError::BufferTooSmall);
        }
        let mut frame = HciFrame::empty(P::KIND);
        let mut writer = SliceWriter {
            buf: &mut frame.data,
            pos: 0,
        };
        tx.write_hci(&mut writer)?;
        frame.len = writer.pos as u16;
        self.state.h2c.send(frame).await;
        Ok(())
    }
}

enum ActiveConn {
    Peripheral(PeripheralConn),
    Central(CentralConn),
}

impl ActiveConn {
    async fn run_event_with_aes<A: Aes128Block>(
        &mut self,
        radio: &mut BleRadio<'_, Async>,
        aes: Option<&mut A>,
    ) -> Result<super::conn::ConnEvent, ConnError> {
        match self {
            Self::Peripheral(c) => c.run_event_with_aes(radio, aes).await,
            Self::Central(c) => c.run_event_with_aes(radio, aes).await,
        }
    }

    fn queue_acl(&mut self, llid: Llid, payload: &[u8]) -> Result<(), ConnError> {
        match self {
            Self::Peripheral(c) => c.queue_acl(llid, payload),
            Self::Central(c) => c.queue_acl(llid, payload),
        }
    }

    fn terminate(&mut self, reason: u8) -> Result<(), ConnError> {
        match self {
            Self::Peripheral(c) => c.terminate(reason),
            Self::Central(c) => c.terminate(reason),
        }
    }

    fn request_phy(&mut self, tx_phys: u8, rx_phys: u8) -> Result<(), ConnError> {
        match self {
            Self::Peripheral(c) => c.request_phy(tx_phys, rx_phys),
            Self::Central(c) => c.request_phy(tx_phys, rx_phys),
        }
    }
}

/// Radio-side async HCI controller task driving [`BleRadio`] and
/// [`PeripheralConn`] / [`CentralConn`].
pub struct PhyHciRunner<'a> {
    state: &'a PhyHciState,
    core: HciCore,
    conn: Option<ActiveConn>,
}

impl PhyHciRunner<'_> {
    /// Drives the PHY6222 BLE radio indefinitely, serving HCI commands,
    /// advertising, passive scanning, and active peripheral connections.
    ///
    /// To enable Link Layer AES-CCM encryption and `LE_Encrypt`, use
    /// [`Self::run_with_aes`] and pass `&mut Aes::new(p.AES)`.
    pub async fn run(&mut self, radio: &mut BleRadio<'_, Async>) -> ! {
        self.run_with_aes::<fn(&[u8; 16], &[u8; 16]) -> [u8; 16]>(radio, None)
            .await
    }

    /// Drives the PHY6222 BLE radio indefinitely with optional hardware AES-128
    /// support for Link Layer AES-CCM encryption and `LE_Encrypt`.
    pub async fn run_with_aes<A: Aes128Block>(
        &mut self,
        radio: &mut BleRadio<'_, Async>,
        mut aes: Option<&mut A>,
    ) -> ! {
        loop {
            // Drain any pending host commands / ACL frames first.
            while let Ok(frame) = self.state.h2c.try_receive() {
                self.process_h2c(frame, aes.as_deref_mut()).await;
            }

            if let Some(conn) = self.conn.as_mut() {
                match conn.run_event_with_aes(radio, aes.as_deref_mut()).await {
                    Ok(ev) => {
                        if let Some((tx_phy, rx_phy)) = ev.phy_updated {
                            self.core.active_phy = (tx_phy, rx_phy);
                            let _ = self.state.c2h.try_send(HciFrame::le_phy_update_complete(
                                PERIPHERAL_CONN_HANDLE,
                                STATUS_SUCCESS,
                                tx_phy,
                                rx_phy,
                            ));
                        }
                        if let Some(enc_ev) = ev.enc_event {
                            match enc_ev {
                                EncEvent::LtkRequest { rand, ediv } => {
                                    let _ = self.state.c2h.try_send(HciFrame::le_ltk_request(
                                        PERIPHERAL_CONN_HANDLE,
                                        rand,
                                        ediv,
                                    ));
                                }
                                EncEvent::EncryptionChanged(enabled) => {
                                    let _ = self.state.c2h.try_send(HciFrame::encryption_change(
                                        PERIPHERAL_CONN_HANDLE,
                                        STATUS_SUCCESS,
                                        enabled,
                                    ));
                                }
                                EncEvent::KeyRefreshed => {
                                    let _ = self.state.c2h.try_send(HciFrame::encryption_key_refresh_complete(
                                        PERIPHERAL_CONN_HANDLE,
                                        STATUS_SUCCESS,
                                    ));
                                }
                                EncEvent::Error(code) => {
                                    let _ = self.state.c2h.try_send(HciFrame::encryption_change(
                                        PERIPHERAL_CONN_HANDLE,
                                        code,
                                        false,
                                    ));
                                }
                            }
                        }
                        if ev.acked_acl_pkts > 0 {
                            let _ = self.state.c2h.try_send(HciFrame::num_completed_packets(
                                PERIPHERAL_CONN_HANDLE,
                                u16::from(ev.acked_acl_pkts),
                            ));
                        }
                        for pdu in ev.rx_acl() {
                            self.state
                                .c2h
                                .send(HciFrame::acl_from_rx(PERIPHERAL_CONN_HANDLE, pdu))
                                .await;
                        }
                    }
                    Err(ConnError::Terminated(reason)) | Err(ConnError::SupervisionTimeout(reason)) => {
                        self.conn = None;
                        self.core.conn_handle = None;
                        self.core.active_phy = (BlePhy::Le1M, BlePhy::Le1M);
                        self.state
                            .c2h
                            .send(HciFrame::disconnection_complete(PERIPHERAL_CONN_HANDLE, reason))
                            .await;
                    }
                    Err(ConnError::MicFailure) => {
                        self.conn = None;
                        self.core.conn_handle = None;
                        self.core.active_phy = (BlePhy::Le1M, BlePhy::Le1M);
                        self.state
                            .c2h
                            .send(HciFrame::disconnection_complete(PERIPHERAL_CONN_HANDLE, 0x3D))
                            .await;
                    }
                    Err(_) => {
                        self.conn = None;
                        self.core.conn_handle = None;
                        self.core.active_phy = (BlePhy::Le1M, BlePhy::Le1M);
                        self.state
                            .c2h
                            .send(HciFrame::disconnection_complete(PERIPHERAL_CONN_HANDLE, 0x1F))
                            .await;
                    }
                }
                continue;
            }

            if self.core.adv_enabled {
                let (adv, scan_rsp) = self.core.build_adv_pdus();
                let mut connected = false;
                for (bit, ch) in AdvChannel::ALL.iter().enumerate() {
                    if self.core.adv_channel_map & (1 << bit) == 0 {
                        continue;
                    }
                    let res = match self.core.adv_type {
                        PduType::AdvNonconnInd => radio.advertise_async(*ch, &adv).await.map(|()| AdvEvent::None),
                        _ => radio.advertise_scannable_async(*ch, &adv, scan_rsp.as_ref()).await,
                    };
                    if let Ok(AdvEvent::ConnectInd {
                        ind,
                        rssi_dbm,
                        rx_time_us,
                    }) = res
                        && let Ok(conn) = PeripheralConn::new(&ind, rx_time_us)
                    {
                        self.core.adv_enabled = false;
                        self.core.conn_handle = Some(PERIPHERAL_CONN_HANDLE);
                        self.core.active_phy = (BlePhy::Le1M, BlePhy::Le1M);
                        self.core.last_rssi_dbm = rssi_dbm.clamp(-127, 20) as i8;
                        self.conn = Some(ActiveConn::Peripheral(conn));
                        self.state
                            .c2h
                            .send(HciFrame::le_connection_complete(PERIPHERAL_CONN_HANDLE, &ind))
                            .await;
                        connected = true;
                        break;
                    }
                }
                if !connected {
                    let wait = Duration::from_micros(u64::from(self.core.adv_interval_us));
                    if let Some(frame) = wait_or_h2c(self.state, wait).await {
                        self.process_h2c(frame, aes.as_deref_mut()).await;
                    }
                }
                continue;
            }

            if let Some(params) = self.core.initiating {
                let target = if params.use_accept_list {
                    None
                } else {
                    Some((params.peer_addr, params.peer_random))
                };
                let seed = crate::sys::fine_time() ^ crate::rtc::count();
                let mut ind = self.core.build_connect_ind(&params, seed);
                for ch in AdvChannel::ALL {
                    if let Ok(Some((tx_done_us, rssi_dbm))) = radio.initiate_async(ch, target, &mut ind, 20_000).await
                        && let Ok(conn) = CentralConn::new(&ind, tx_done_us)
                    {
                        self.core.initiating = None;
                        self.core.conn_handle = Some(PERIPHERAL_CONN_HANDLE);
                        self.core.active_phy = (BlePhy::Le1M, BlePhy::Le1M);
                        self.core.last_rssi_dbm = rssi_dbm.clamp(-127, 20) as i8;
                        self.conn = Some(ActiveConn::Central(conn));
                        self.state
                            .c2h
                            .send(HciFrame::le_connection_complete_central(PERIPHERAL_CONN_HANDLE, &ind))
                            .await;
                        break;
                    }
                    if let Ok(frame) = self.state.h2c.try_receive() {
                        self.process_h2c(frame, aes.as_deref_mut()).await;
                        if self.core.initiating.is_none() {
                            break;
                        }
                    }
                }
                continue;
            }

            if self.core.scan_enabled {
                for ch in AdvChannel::ALL {
                    if let Some(pkt) = radio.scan_once_async(ch, 20_000).await
                        && let Some(report) = HciFrame::le_advertising_report(&pkt)
                    {
                        let _ = self.state.c2h.try_send(report);
                    }
                    if let Ok(frame) = self.state.h2c.try_receive() {
                        self.process_h2c(frame, aes.as_deref_mut()).await;
                        if !self.core.scan_enabled {
                            break;
                        }
                    }
                }
                continue;
            }

            // Idle: sleep until the host sends an HCI command.
            let frame = self.state.h2c.receive().await;
            self.process_h2c(frame, aes.as_deref_mut()).await;
        }
    }

    async fn process_h2c<A: Aes128Block>(&mut self, frame: HciFrame, mut aes: Option<&mut A>) {
        match frame.kind {
            PacketKind::Cmd => {
                let (reply, action) = self.core.handle_command_with_aes(
                    frame.as_bytes(),
                    || (u64::from(crate::sys::fine_time()) << 32) | u64::from(crate::rtc::count()),
                    aes.as_deref_mut(),
                );
                match action {
                    HciAction::Reset => {
                        self.conn = None;
                    }
                    HciAction::Disconnect(reason) => {
                        if let Some(conn) = self.conn.as_mut() {
                            let _ = conn.terminate(reason);
                        }
                    }
                    HciAction::SetPhy { tx_phys, rx_phys } => {
                        if let Some(conn) = self.conn.as_mut() {
                            let _ = conn.request_phy(tx_phys, rx_phys);
                        }
                    }
                    HciAction::CreateConn(_) => {}
                    HciAction::CancelCreateConn => {
                        self.state.c2h.send(reply).await;
                        self.state
                            .c2h
                            .send(HciFrame::le_connection_complete_error(STATUS_UNKNOWN_CONN_ID))
                            .await;
                        return;
                    }
                    HciAction::EnableEncryption { rand, ediv, ltk } => {
                        if let Some(ActiveConn::Central(conn)) = self.conn.as_mut() {
                            let _ = conn.start_encryption(&ltk, rand, ediv);
                        }
                    }
                    HciAction::LtkReply(ltk) => {
                        if let (Some(ActiveConn::Peripheral(conn)), Some(aes_ref)) = (self.conn.as_mut(), aes) {
                            let _ = conn.supply_ltk(aes_ref, &ltk);
                        }
                    }
                    HciAction::LtkNegReply => {
                        if let Some(ActiveConn::Peripheral(conn)) = self.conn.as_mut() {
                            let _ = conn.reject_ltk();
                        }
                    }
                    HciAction::None => {}
                }
                self.state.c2h.send(reply).await;
            }
            PacketKind::AclData => {
                if let Some((handle, llid, payload)) = HciCore::parse_acl(frame.as_bytes())
                    && self.core.conn_handle == Some(handle)
                    && let Some(conn) = self.conn.as_mut()
                {
                    let _ = conn.queue_acl(llid, payload);
                }
            }
            _ => {}
        }
    }
}

async fn wait_or_h2c(state: &PhyHciState, dur: Duration) -> Option<HciFrame> {
    let mut timer = pin!(Timer::after(dur));
    let mut recv = pin!(state.h2c.receive());
    poll_fn(|cx| {
        if let Poll::Ready(frame) = recv.as_mut().poll(cx) {
            return Poll::Ready(Some(frame));
        }
        if let Poll::Ready(()) = timer.as_mut().poll(cx) {
            return Poll::Ready(None);
        }
        Poll::Pending
    })
    .await
}

struct SliceReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl ErrorType for SliceReader<'_> {
    type Error = HciError;
}

impl Read for SliceReader<'_> {
    fn read(&mut self, dst: &mut [u8]) -> Result<usize, Self::Error> {
        let rem = &self.buf[self.pos..];
        let n = rem.len().min(dst.len());
        dst[..n].copy_from_slice(&rem[..n]);
        self.pos += n;
        Ok(n)
    }
}

struct SliceWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl ErrorType for SliceWriter<'_> {
    type Error = HciError;
}

impl Write for SliceWriter<'_> {
    fn write(&mut self, src: &[u8]) -> Result<usize, Self::Error> {
        let rem = self.buf.len().saturating_sub(self.pos);
        if src.len() > rem {
            return Err(HciError::BufferTooSmall);
        }
        self.buf[self.pos..self.pos + src.len()].copy_from_slice(src);
        self.pos += src.len();
        Ok(src.len())
    }

    fn flush(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bt_hci::ControllerToHostPacket;

    #[test]
    fn hci_core_handles_init_and_advertising_sequence_compatible_with_bt_hci() {
        let mac = [0x11, 0x22, 0x33, 0x44, 0x55, 0xC6];
        let mut core = HciCore::new(mac);

        // 1. Reset
        let (rep, act) = core.handle_command(&[0x03, 0x0C, 0x00], || 0);
        assert_eq!(act, HciAction::Reset);
        let (pkt, rest) = ControllerToHostPacket::from_hci_bytes_with_kind(rep.kind, rep.as_bytes()).unwrap();
        assert!(rest.is_empty());
        assert!(matches!(pkt, ControllerToHostPacket::Event(_)));

        // 2. Read BD_ADDR
        let (rep, _) = core.handle_command(&[0x09, 0x10, 0x00], || 0);
        assert_eq!(&rep.as_bytes()[6..12], &mac);
        ControllerToHostPacket::from_hci_bytes_with_kind(rep.kind, rep.as_bytes()).unwrap();

        // 3. LE Read Buffer Size
        let (rep, _) = core.handle_command(&[0x02, 0x20, 0x00], || 0);
        assert_eq!(u16::from_le_bytes([rep.as_bytes()[6], rep.as_bytes()[7]]), 251);
        assert_eq!(rep.as_bytes()[8], TX_QUEUE_DEPTH as u8);

        // 4. LE Set Advertising Parameters (ADV_IND, random addr, 100 ms)
        let mut params = [0u8; 18];
        params[0..2].copy_from_slice(&OP_LE_SET_ADV_PARAMS.to_le_bytes());
        params[2] = 15;
        params[3..5].copy_from_slice(&160u16.to_le_bytes());
        params[5..7].copy_from_slice(&160u16.to_le_bytes());
        params[7] = 0x00; // ADV_IND
        params[8] = 0x01; // Random address
        params[16] = 0x07; // All 3 channels
        let (rep, _) = core.handle_command(&params, || 0);
        assert_eq!(rep.as_bytes()[5], STATUS_SUCCESS);
        assert_eq!(core.adv_interval_us, 100_000);
        assert!(core.own_addr_random);

        // 5. LE Set Advertising Data + Enable
        let mut adv_cmd = [0u8; 3 + 1 + 31];
        adv_cmd[0..2].copy_from_slice(&OP_LE_SET_ADV_DATA.to_le_bytes());
        adv_cmd[2] = 32;
        adv_cmd[3] = 3;
        adv_cmd[4..7].copy_from_slice(&[2, 0x01, 0x06]);
        let (rep, _) = core.handle_command(&adv_cmd, || 0);
        assert_eq!(rep.as_bytes()[5], STATUS_SUCCESS);

        let (rep, _) = core.handle_command(&[0x0A, 0x20, 0x01, 0x01], || 0);
        assert_eq!(rep.as_bytes()[5], STATUS_SUCCESS);
        assert!(core.adv_enabled);

        let (adv, scan_rsp) = core.build_adv_pdus();
        assert_eq!(adv.as_bytes()[0], 0x60); // ADV_IND | ChSel2 | TxAdd
        assert_eq!(&adv.as_bytes()[8..11], &[2, 0x01, 0x06]);
        assert!(scan_rsp.is_some());
    }

    #[test]
    fn hci_events_and_acl_frames_deserialize_via_bt_hci() {
        let ind = ConnectInd {
            init_addr: [1, 2, 3, 4, 5, 6],
            init_random: true,
            adv_addr: [0xAA; 6],
            adv_random: true,
            ch_sel_2: true,
            access_address: 0x5065_5DAB,
            crc_init: 0x12_3456,
            win_size: 2,
            win_offset: 1,
            interval: 24,
            latency: 0,
            timeout: 200,
            channel_map: super::super::ll::ChannelMap::all(),
            hop: 7,
            sca: 2,
        };

        for frame in [
            HciFrame::le_connection_complete(PERIPHERAL_CONN_HANDLE, &ind),
            HciFrame::disconnection_complete(PERIPHERAL_CONN_HANDLE, 0x13),
            HciFrame::num_completed_packets(PERIPHERAL_CONN_HANDLE, 2),
        ] {
            let (pkt, rest) = ControllerToHostPacket::from_hci_bytes_with_kind(frame.kind, frame.as_bytes()).unwrap();
            assert!(rest.is_empty());
            assert!(matches!(pkt, ControllerToHostPacket::Event(_)));
        }

        // ACL roundtrip: RxDataPdu -> HciFrame -> bt_hci::ControllerToHostPacket::Acl -> HciCore::parse_acl
        let mut data = [0u8; MAX_DATA_PAYLOAD];
        data[..5].copy_from_slice(&[0x01, 0x00, 0x04, 0x00, 0x02]);
        let rx = RxDataPdu {
            llid: Llid::Start,
            len: 5,
            data,
        };
        let acl = HciFrame::acl_from_rx(PERIPHERAL_CONN_HANDLE, &rx);
        let (pkt, rest) = ControllerToHostPacket::from_hci_bytes_with_kind(acl.kind, acl.as_bytes()).unwrap();
        assert!(rest.is_empty());
        assert!(matches!(pkt, ControllerToHostPacket::Acl(_)));

        let (handle, llid, payload) = HciCore::parse_acl(acl.as_bytes()).unwrap();
        assert_eq!(handle, PERIPHERAL_CONN_HANDLE);
        assert_eq!(llid, Llid::Start);
        assert_eq!(payload, &[0x01, 0x00, 0x04, 0x00, 0x02]);
    }

    #[test]
    fn disconnect_command_validates_connection_handle() {
        let mut core = HciCore::new([0; 6]);
        let cmd = [0x06, 0x04, 0x03, 0x01, 0x00, 0x13];
        let (rep, act) = core.handle_command(&cmd, || 0);
        assert_eq!(act, HciAction::None);
        assert_eq!(rep.as_bytes()[2], STATUS_UNKNOWN_CONN_ID);

        core.conn_handle = Some(PERIPHERAL_CONN_HANDLE);
        let (rep, act) = core.handle_command(&cmd, || 0);
        assert_eq!(act, HciAction::Disconnect(0x13));
        assert_eq!(rep.as_bytes()[2], STATUS_SUCCESS);
    }

    #[test]
    fn external_controller_roundtrips_commands_through_phy_hci_transport() {
        use bt_hci::cmd::controller_baseband::Reset;
        use bt_hci::cmd::info::ReadBdAddr;
        use bt_hci::cmd::le::LeReadBufferSize;
        use bt_hci::controller::{Controller, ControllerCmdSync, ExternalController};
        use core::task::{Context, RawWaker, RawWakerVTable, Waker};

        fn noop_waker() -> Waker {
            const VTABLE: RawWakerVTable = RawWakerVTable::new(|p| RawWaker::new(p, &VTABLE), |_| {}, |_| {}, |_| {});
            unsafe { Waker::from_raw(RawWaker::new(core::ptr::null(), &VTABLE)) }
        }

        let mac = [0x11, 0x22, 0x33, 0x44, 0x55, 0xC6];
        let state = PhyHciState::new();
        let (transport, mut runner) = state.split(mac);
        let ctrl: ExternalController<_, 4> = ExternalController::new(transport);
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);

        // Drive a command future concurrently with HciCore + ctrl.read()
        let mut run_sync = |cmd_fut: &mut core::pin::Pin<&mut dyn Future<Output = ()>>| {
            let mut rx_buf = ctrl.alloc_buf().unwrap();
            for _ in 0..8 {
                if cmd_fut.as_mut().poll(&mut cx).is_ready() {
                    return true;
                }
                while let Ok(frame) = runner.state.h2c.try_receive() {
                    let (rep, _) = runner.core.handle_command(frame.as_bytes(), || 0x1234_5678);
                    runner.state.c2h.try_send(rep).unwrap();
                }
                let mut rfut = pin!(ctrl.read(&mut rx_buf));
                let _ = rfut.as_mut().poll(&mut cx);
            }
            false
        };

        let mut got_bd = None;
        let mut got_buf = None;
        {
            let f = pin!(async {
                ctrl.exec(&Reset::new()).await.unwrap();
                got_bd = Some(ctrl.exec(&ReadBdAddr::new()).await.unwrap());
                got_buf = Some(ctrl.exec(&LeReadBufferSize::new()).await.unwrap());
            });
            let mut dyn_f: core::pin::Pin<&mut dyn Future<Output = ()>> = f;
            assert!(run_sync(&mut dyn_f));
        }

        assert_eq!(got_bd.unwrap().raw(), &mac);
        let buf_info = got_buf.unwrap();
        let pkt_len = buf_info.le_acl_data_packet_length;
        assert_eq!(pkt_len, MAX_DATA_PAYLOAD as u16);
        assert_eq!(buf_info.total_num_le_acl_data_packets, TX_QUEUE_DEPTH as u8);
    }

    #[test]
    fn hci_phy_and_encryption_commands_and_events_deserialize_via_bt_hci() {
        let mut core = HciCore::new([0x11, 0x22, 0x33, 0x44, 0x55, 0xC6]);
        core.conn_handle = Some(PERIPHERAL_CONN_HANDLE);
        core.active_phy = (BlePhy::Le2M, BlePhy::Le2M);
        core.last_rssi_dbm = -54;

        // LE_Read_PHY
        let (rep, act) = core.handle_command(&[0x30, 0x20, 0x02, 0x01, 0x00], || 0);
        assert_eq!(act, HciAction::None);
        assert_eq!(rep.as_bytes()[5], STATUS_SUCCESS);
        assert_eq!(rep.as_bytes()[8], 0x02); // TX = 2M
        assert_eq!(rep.as_bytes()[9], 0x02); // RX = 2M
        ControllerToHostPacket::from_hci_bytes_with_kind(rep.kind, rep.as_bytes()).unwrap();

        // LE_Set_PHY (request 2M)
        let (rep, act) = core.handle_command(&[0x32, 0x20, 0x07, 0x01, 0x00, 0x00, 0x02, 0x02, 0x00, 0x00], || 0);
        assert_eq!(
            act,
            HciAction::SetPhy {
                tx_phys: 0x02,
                rx_phys: 0x02
            }
        );
        assert_eq!(rep.as_bytes()[2], STATUS_SUCCESS);
        ControllerToHostPacket::from_hci_bytes_with_kind(rep.kind, rep.as_bytes()).unwrap();

        // Read_RSSI
        let (rep, _) = core.handle_command(&[0x05, 0x14, 0x02, 0x01, 0x00], || 0);
        assert_eq!(rep.as_bytes()[5], STATUS_SUCCESS);
        assert_eq!(rep.as_bytes()[8] as i8, -54);
        ControllerToHostPacket::from_hci_bytes_with_kind(rep.kind, rep.as_bytes()).unwrap();

        // LE_Encrypt (FIPS-197 vector in HCI LSB-first byte order)
        let key_be = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        let pt_be = [
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
        ];
        let expected_be = [
            0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4, 0xc5, 0x5a,
        ];
        let mut enc_cmd = [0u8; 3 + 32];
        enc_cmd[0..2].copy_from_slice(&OP_LE_ENCRYPT.to_le_bytes());
        enc_cmd[2] = 32;
        enc_cmd[3..19].copy_from_slice(&reverse_16(&key_be));
        enc_cmd[19..35].copy_from_slice(&reverse_16(&pt_be));
        let mut aes = super::super::ccm::test_aes::encrypt_block;
        let (rep, _) = core.handle_command_with_aes(&enc_cmd, || 0, Some(&mut aes));
        assert_eq!(rep.as_bytes()[5], STATUS_SUCCESS);
        assert_eq!(&rep.as_bytes()[6..22], &reverse_16(&expected_be));
        ControllerToHostPacket::from_hci_bytes_with_kind(rep.kind, rep.as_bytes()).unwrap();

        // LE_Long_Term_Key_Request_Reply + Negative_Reply
        let mut ltk_cmd = [0u8; 3 + 18];
        ltk_cmd[0..2].copy_from_slice(&OP_LE_LTK_REQ_REPLY.to_le_bytes());
        ltk_cmd[2] = 18;
        ltk_cmd[3..5].copy_from_slice(&PERIPHERAL_CONN_HANDLE.to_le_bytes());
        ltk_cmd[5..21].copy_from_slice(&[0x5A; 16]);
        let (rep, act) = core.handle_command(&ltk_cmd, || 0);
        assert_eq!(act, HciAction::LtkReply([0x5A; 16]));
        assert_eq!(rep.as_bytes()[5], STATUS_SUCCESS);

        let (rep, act) = core.handle_command(&[0x1B, 0x20, 0x02, 0x01, 0x00], || 0);
        assert_eq!(act, HciAction::LtkNegReply);
        assert_eq!(rep.as_bytes()[5], STATUS_SUCCESS);

        // Verify all new HCI events parse cleanly through bt-hci.
        for frame in [
            HciFrame::le_phy_update_complete(PERIPHERAL_CONN_HANDLE, STATUS_SUCCESS, BlePhy::Le2M, BlePhy::Le2M),
            HciFrame::le_ltk_request(PERIPHERAL_CONN_HANDLE, [1, 2, 3, 4, 5, 6, 7, 8], 0x1234),
            HciFrame::encryption_change(PERIPHERAL_CONN_HANDLE, STATUS_SUCCESS, true),
            HciFrame::encryption_key_refresh_complete(PERIPHERAL_CONN_HANDLE, STATUS_SUCCESS),
        ] {
            let (pkt, rest) = ControllerToHostPacket::from_hci_bytes_with_kind(frame.kind, frame.as_bytes()).unwrap();
            assert!(rest.is_empty());
            assert!(matches!(pkt, ControllerToHostPacket::Event(_)));
        }
    }

    #[test]
    fn trouble_host_gatt_server_roundtrips_mtu_read_write_over_phy_hci_transport() {
        extern crate alloc;
        use alloc::vec::Vec;
        use core::task::{Context, RawWaker, RawWakerVTable, Waker};
        use trouble_host::prelude::*;

        #[gatt_server]
        struct TestServer {
            battery: BatteryService,
        }

        #[gatt_service(uuid = service::BATTERY)]
        struct BatteryService {
            #[characteristic(uuid = characteristic::BATTERY_LEVEL, read, write, notify)]
            level: u8,
        }

        fn noop_waker() -> Waker {
            const VTABLE: RawWakerVTable = RawWakerVTable::new(|p| RawWaker::new(p, &VTABLE), |_| {}, |_| {}, |_| {});
            unsafe { Waker::from_raw(RawWaker::new(core::ptr::null(), &VTABLE)) }
        }

        let mac = [0x11, 0x22, 0x33, 0x44, 0x55, 0xC6];
        let state = PhyHciState::new();
        let (transport, mut phy_runner) = state.split(mac);
        let controller: ExternalController<_, 4> = ExternalController::new(transport);

        let mut resources: HostResources<DefaultPacketPool, 1, 2> = HostResources::new();
        let stack = trouble_host::new(controller, &mut resources)
            .set_random_address(Address::random(mac))
            .build();
        let mut runner = stack.runner();
        let mut peripheral = stack.peripheral();

        let server = TestServer::new_with_config(GapConfig::Peripheral(PeripheralConfig {
            name: "PHY6222",
            appearance: &appearance::power_device::GENERIC_POWER_DEVICE,
        }))
        .unwrap();
        server.set(&server.battery.level, &87u8).unwrap();
        let level_handle = server.battery.level.handle;

        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);

        let mut run_fut = pin!(runner.run());
        let mut adv_data = [0u8; 31];
        let adv_len = AdStructure::encode_slice(
            &[
                AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED),
                AdStructure::CompleteLocalName(b"PHY6222"),
            ],
            &mut adv_data,
        )
        .unwrap();

        let gatt_write_seen = core::cell::Cell::new(None::<u8>);
        let disconnected_ok = core::cell::Cell::new(false);

        let mut app_fut = pin!(async {
            let advertiser = peripheral
                .advertise(
                    &Default::default(),
                    Advertisement::ConnectableScannableUndirected {
                        adv_data: &adv_data[..adv_len],
                        scan_data: &[],
                    },
                )
                .await
                .unwrap();
            let conn = advertiser
                .accept()
                .await
                .unwrap()
                .with_attribute_server(&server)
                .unwrap();
            loop {
                match conn.next().await {
                    GattConnectionEvent::Disconnected { .. } => {
                        disconnected_ok.set(true);
                        break;
                    }
                    GattConnectionEvent::Gatt { event } => {
                        if let GattEvent::Write(ref w) = event
                            && w.handle() == level_handle
                            && let Some(v) = w.with_data(|_, bytes| bytes.first().copied())
                        {
                            gatt_write_seen.set(Some(v));
                        }
                        event.accept().unwrap().send().await;
                    }
                    _ => {}
                }
            }
        });

        fn pump<F1: Future, F2: Future>(
            run_fut: &mut core::pin::Pin<&mut F1>,
            app_fut: &mut core::pin::Pin<&mut F2>,
            app_done: &mut bool,
            phy_runner: &mut PhyHciRunner<'_>,
            outbound_acl: &mut Vec<Vec<u8>>,
            cx: &mut Context<'_>,
            steps: usize,
        ) {
            for _ in 0..steps {
                let _ = run_fut.as_mut().poll(cx);
                if !*app_done && app_fut.as_mut().poll(cx).is_ready() {
                    *app_done = true;
                }
                while let Ok(frame) = phy_runner.state.h2c.try_receive() {
                    match frame.kind {
                        PacketKind::Cmd => {
                            let (rep, _) = phy_runner.core.handle_command(frame.as_bytes(), || 0xDEAD_BEEF);
                            phy_runner.state.c2h.try_send(rep).unwrap();
                        }
                        PacketKind::AclData => {
                            if let Some((h, _, payload)) = HciCore::parse_acl(frame.as_bytes()) {
                                outbound_acl.push(payload.to_vec());
                                let _ = phy_runner.state.c2h.try_send(HciFrame::num_completed_packets(h, 1));
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        let mut outbound_acl: Vec<Vec<u8>> = Vec::new();
        let mut app_done = false;

        // 1. Boot trouble-host and let it enable advertising.
        pump(
            &mut run_fut,
            &mut app_fut,
            &mut app_done,
            &mut phy_runner,
            &mut outbound_acl,
            &mut cx,
            64,
        );
        assert!(phy_runner.core.adv_enabled, "trouble-host should enable advertising");

        // 2. Simulate central CONNECT_IND -> inject LE Connection Complete.
        let ind = ConnectInd {
            init_addr: [0xA1, 0xB2, 0xC3, 0xD4, 0xE5, 0xF6],
            init_random: true,
            adv_addr: mac,
            adv_random: true,
            ch_sel_2: true,
            access_address: 0x5065_5DAB,
            crc_init: 0x12_3456,
            win_size: 2,
            win_offset: 1,
            interval: 24,
            latency: 0,
            timeout: 200,
            channel_map: super::super::ll::ChannelMap::all(),
            hop: 7,
            sca: 2,
        };
        phy_runner.core.adv_enabled = false;
        phy_runner.core.conn_handle = Some(PERIPHERAL_CONN_HANDLE);
        phy_runner
            .state
            .c2h
            .try_send(HciFrame::le_connection_complete(PERIPHERAL_CONN_HANDLE, &ind))
            .unwrap();
        pump(
            &mut run_fut,
            &mut app_fut,
            &mut app_done,
            &mut phy_runner,
            &mut outbound_acl,
            &mut cx,
            32,
        );

        let send_att = |phy_runner: &mut PhyHciRunner<'_>, att_pdu: &[u8]| {
            let mut l2cap = [0u8; MAX_DATA_PAYLOAD];
            let len = att_pdu.len() as u16;
            l2cap[0..2].copy_from_slice(&len.to_le_bytes());
            l2cap[2..4].copy_from_slice(&0x0004u16.to_le_bytes()); // ATT CID
            l2cap[4..4 + att_pdu.len()].copy_from_slice(att_pdu);
            let rx = RxDataPdu {
                llid: Llid::Start,
                len: (4 + att_pdu.len()) as u8,
                data: l2cap,
            };
            phy_runner
                .state
                .c2h
                .try_send(HciFrame::acl_from_rx(PERIPHERAL_CONN_HANDLE, &rx))
                .unwrap();
        };

        // 3. ATT Exchange MTU Request (0x02, client_mtu=128) -> expect Exchange MTU Response (0x03).
        outbound_acl.clear();
        send_att(&mut phy_runner, &[0x02, 128, 0]);
        pump(
            &mut run_fut,
            &mut app_fut,
            &mut app_done,
            &mut phy_runner,
            &mut outbound_acl,
            &mut cx,
            32,
        );
        let mtu_rsp = outbound_acl
            .iter()
            .find(|p| p.len() >= 7 && p[4] == 0x03)
            .expect("ATT Exchange MTU Rsp");
        let server_mtu = u16::from_le_bytes([mtu_rsp[5], mtu_rsp[6]]);
        assert!(server_mtu >= 23);

        // 4. ATT Read Request (0x0A, level_handle) -> expect Read Response (0x0B, 87).
        outbound_acl.clear();
        let h_le = level_handle.to_le_bytes();
        send_att(&mut phy_runner, &[0x0A, h_le[0], h_le[1]]);
        pump(
            &mut run_fut,
            &mut app_fut,
            &mut app_done,
            &mut phy_runner,
            &mut outbound_acl,
            &mut cx,
            32,
        );
        let read_rsp = outbound_acl
            .iter()
            .find(|p| p.len() >= 6 && p[4] == 0x0B)
            .expect("ATT Read Rsp");
        assert_eq!(read_rsp[5], 87);

        // 5. ATT Write Request (0x12, level_handle, 42) -> expect Write Response (0x13) and value=42.
        outbound_acl.clear();
        send_att(&mut phy_runner, &[0x12, h_le[0], h_le[1], 42]);
        pump(
            &mut run_fut,
            &mut app_fut,
            &mut app_done,
            &mut phy_runner,
            &mut outbound_acl,
            &mut cx,
            32,
        );
        assert!(
            outbound_acl.iter().any(|p| p.len() >= 5 && p[4] == 0x13),
            "ATT Write Rsp"
        );
        assert_eq!(gatt_write_seen.get(), Some(42));
        assert_eq!(server.get(&server.battery.level).unwrap(), 42);

        // 6. Simulate disconnect -> app task exits cleanly.
        phy_runner.core.conn_handle = None;
        phy_runner
            .state
            .c2h
            .try_send(HciFrame::disconnection_complete(PERIPHERAL_CONN_HANDLE, 0x13))
            .unwrap();
        pump(
            &mut run_fut,
            &mut app_fut,
            &mut app_done,
            &mut phy_runner,
            &mut outbound_acl,
            &mut cx,
            32,
        );
        assert!(app_done);
        assert!(disconnected_ok.get());
    }

    #[test]
    fn hci_central_and_security_commands_deserialize_via_bt_hci() {
        let mut core = HciCore::new([0x21, 0x22, 0x23, 0x24, 0x25, 0xD6]);

        // LE_Create_Connection (25 param bytes)
        let mut cc = [0u8; 3 + 25];
        cc[0..2].copy_from_slice(&OP_LE_CREATE_CONN.to_le_bytes());
        cc[2] = 25;
        cc[3..5].copy_from_slice(&0x0060u16.to_le_bytes()); // scan_interval
        cc[5..7].copy_from_slice(&0x0030u16.to_le_bytes()); // scan_window
        cc[7] = 0; // direct peer
        cc[8] = 1; // random peer
        cc[9..15].copy_from_slice(&[0x11, 0x22, 0x33, 0x44, 0x55, 0xC6]);
        cc[15] = 1; // own random
        cc[16..18].copy_from_slice(&24u16.to_le_bytes()); // min_interval
        cc[18..20].copy_from_slice(&40u16.to_le_bytes()); // max_interval
        cc[20..22].copy_from_slice(&0u16.to_le_bytes()); // latency
        cc[22..24].copy_from_slice(&200u16.to_le_bytes()); // timeout
        let (rep, act) = core.handle_command(&cc, || 0);
        assert_eq!(rep.as_bytes()[2], STATUS_SUCCESS);
        let HciAction::CreateConn(params) = act else {
            panic!("expected HciAction::CreateConn");
        };
        assert_eq!(params.peer_addr, [0x11, 0x22, 0x33, 0x44, 0x55, 0xC6]);
        assert!(params.peer_random);
        assert!(params.own_random);
        assert_eq!(params.interval, 40);
        ControllerToHostPacket::from_hci_bytes_with_kind(rep.kind, rep.as_bytes()).unwrap();

        // LE_Create_Connection_Cancel
        let (rep, act) = core.handle_command(&[0x0E, 0x20, 0x00], || 0);
        assert_eq!(act, HciAction::CancelCreateConn);
        assert_eq!(rep.as_bytes()[5], STATUS_SUCCESS);
        ControllerToHostPacket::from_hci_bytes_with_kind(rep.kind, rep.as_bytes()).unwrap();

        // LE_Enable_Encryption (28 param bytes)
        core.conn_handle = Some(PERIPHERAL_CONN_HANDLE);
        let mut ee = [0u8; 3 + 28];
        ee[0..2].copy_from_slice(&OP_LE_ENABLE_ENCRYPTION.to_le_bytes());
        ee[2] = 28;
        ee[3..5].copy_from_slice(&PERIPHERAL_CONN_HANDLE.to_le_bytes());
        ee[5..13].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        ee[13..15].copy_from_slice(&0x5678u16.to_le_bytes());
        ee[15..31].copy_from_slice(&[0xA5; 16]);
        let (rep, act) = core.handle_command(&ee, || 0);
        assert_eq!(rep.as_bytes()[2], STATUS_SUCCESS);
        assert_eq!(
            act,
            HciAction::EnableEncryption {
                rand: [1, 2, 3, 4, 5, 6, 7, 8],
                ediv: 0x5678,
                ltk: [0xA5; 16],
            }
        );
        ControllerToHostPacket::from_hci_bytes_with_kind(rep.kind, rep.as_bytes()).unwrap();

        // Resolving list size + privacy mode + Central connection complete events
        let (rep, _) = core.handle_command(&[0x2A, 0x20, 0x00], || 0);
        assert_eq!(rep.as_bytes()[5], STATUS_SUCCESS);
        assert_eq!(rep.as_bytes()[6], 4);
        ControllerToHostPacket::from_hci_bytes_with_kind(rep.kind, rep.as_bytes()).unwrap();

        let ind = core.build_connect_ind(&params, 0x1234_5678);
        for frame in [
            HciFrame::le_connection_complete_central(PERIPHERAL_CONN_HANDLE, &ind),
            HciFrame::le_connection_complete_error(STATUS_UNKNOWN_CONN_ID),
        ] {
            let (pkt, rest) = ControllerToHostPacket::from_hci_bytes_with_kind(frame.kind, frame.as_bytes()).unwrap();
            assert!(rest.is_empty());
            assert!(matches!(pkt, ControllerToHostPacket::Event(_)));
        }
    }

    #[test]
    fn trouble_host_central_and_peripheral_pair_bond_encrypt_gatt_and_reconnect() {
        use super::super::bond::{BondRecord, BondStore};
        use crate::flash::SECTOR;
        use core::cell::Cell;
        use core::task::{Context, RawWaker, RawWakerVTable, Waker};
        use embedded_storage::nor_flash::{ErrorType, NorFlash, NorFlashError, NorFlashErrorKind, ReadNorFlash};
        use trouble_host::prelude::*;

        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        struct MockFlashErr;
        impl NorFlashError for MockFlashErr {
            fn kind(&self) -> NorFlashErrorKind {
                NorFlashErrorKind::Other
            }
        }
        struct MockFlash([u8; (SECTOR as usize) * 2]);
        impl MockFlash {
            fn new() -> Self {
                Self([0xFF; (SECTOR as usize) * 2])
            }
        }
        impl ErrorType for MockFlash {
            type Error = MockFlashErr;
        }
        impl ReadNorFlash for MockFlash {
            const READ_SIZE: usize = 1;
            fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), Self::Error> {
                bytes.copy_from_slice(&self.0[offset as usize..offset as usize + bytes.len()]);
                Ok(())
            }
            fn capacity(&self) -> usize {
                self.0.len()
            }
        }
        impl NorFlash for MockFlash {
            const WRITE_SIZE: usize = 4;
            const ERASE_SIZE: usize = SECTOR as usize;
            fn erase(&mut self, from: u32, to: u32) -> Result<(), Self::Error> {
                self.0[from as usize..to as usize].fill(0xFF);
                Ok(())
            }
            fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), Self::Error> {
                for (d, &s) in self.0[offset as usize..offset as usize + bytes.len()]
                    .iter_mut()
                    .zip(bytes)
                {
                    *d &= s;
                }
                Ok(())
            }
        }

        fn bond_from_record(rec: &BondRecord) -> BondInformation {
            let kind = if rec.addr_kind & 1 != 0 {
                AddrKind::RANDOM
            } else {
                AddrKind::PUBLIC
            };
            let identity = Identity {
                addr: Address::new(kind, BdAddr::new(rec.addr)),
                irk: rec.irk.and_then(IdentityResolvingKey::from_le_bytes),
            };
            let sec = match rec.security_level {
                2 => SecurityLevel::EncryptedAuthenticated,
                1 => SecurityLevel::Encrypted,
                _ => SecurityLevel::NoEncryption,
            };
            BondInformation::new(identity, LongTermKey::from_le_bytes(rec.ltk), sec, rec.is_bonded)
        }

        fn record_from_bond(bond: &BondInformation) -> BondRecord {
            let sec = match bond.security_level {
                SecurityLevel::EncryptedAuthenticated => 2,
                SecurityLevel::Encrypted => 1,
                SecurityLevel::NoEncryption => 0,
            };
            let mut rec = BondRecord::new_lesc(
                bond.identity.addr.kind.into_inner(),
                bond.identity.addr.addr.into_inner(),
                bond.ltk.to_le_bytes(),
                bond.identity.irk.map(|k| k.0.get().to_le_bytes()),
                sec,
            );
            rec.is_bonded = bond.is_bonded;
            rec
        }

        #[gatt_server]
        struct PairedServer {
            battery: BatteryService,
        }

        #[gatt_service(uuid = service::BATTERY)]
        struct BatteryService {
            #[characteristic(uuid = characteristic::BATTERY_LEVEL, read, write)]
            level: u8,
        }

        fn noop_waker() -> Waker {
            const VTABLE: RawWakerVTable = RawWakerVTable::new(|p| RawWaker::new(p, &VTABLE), |_| {}, |_| {}, |_| {});
            unsafe { Waker::from_raw(RawWaker::new(core::ptr::null(), &VTABLE)) }
        }

        /// Runs one full Central ↔ Peripheral session over two real `PhyHciState`s
        /// linked by a `CentralConn` ↔ `PeripheralConn` AES-CCM virtual air bridge.
        fn run_session(
            periph_flash: MockFlash,
            central_flash: MockFlash,
            initial_battery: u8,
            write_battery: u8,
        ) -> (MockFlash, MockFlash, (bool, bool), (bool, bool), usize) {
            let periph_mac = [0x11, 0x22, 0x33, 0x44, 0x55, 0xC6];
            let central_mac = [0xA1, 0xB2, 0xC3, 0xD4, 0xE5, 0xD6];

            let periph_state = PhyHciState::new();
            let central_state = PhyHciState::new();
            let (p_transport, mut p_phy) = periph_state.split(periph_mac);
            let (c_transport, mut c_phy) = central_state.split(central_mac);

            let p_ctrl: ExternalController<_, 4> = ExternalController::new(p_transport);
            let c_ctrl: ExternalController<_, 4> = ExternalController::new(c_transport);

            let mut p_res: HostResources<DefaultPacketPool, 1, 2, 1, 8> = HostResources::new();
            let mut c_res: HostResources<DefaultPacketPool, 1, 2, 1, 8> = HostResources::new();

            let p_stack = trouble_host::new(p_ctrl, &mut p_res)
                .set_random_address(Address::random(periph_mac))
                .set_io_capabilities(IoCapabilities::NoInputNoOutput)
                .build();
            let c_stack = trouble_host::new(c_ctrl, &mut c_res)
                .set_random_address(Address::random(central_mac))
                .set_io_capabilities(IoCapabilities::NoInputNoOutput)
                .build();

            let mut p_bonds = BondStore::open(periph_flash, 0, SECTOR).unwrap();
            let mut c_bonds = BondStore::open(central_flash, 0, SECTOR).unwrap();
            for rec in p_bonds.iter() {
                p_stack.add_bond_information(bond_from_record(rec)).unwrap();
            }
            for rec in c_bonds.iter() {
                c_stack.add_bond_information(bond_from_record(rec)).unwrap();
            }

            let mut p_runner = p_stack.runner();
            let mut c_runner = c_stack.runner();
            let mut peripheral = p_stack.peripheral();
            let mut central = c_stack.central();

            let server = PairedServer::new_with_config(GapConfig::Peripheral(PeripheralConfig {
                name: "PHY-SEC",
                appearance: &appearance::power_device::GENERIC_POWER_DEVICE,
            }))
            .unwrap();
            server.set(&server.battery.level, &initial_battery).unwrap();

            let p_paired = Cell::new(false);
            let p_encrypted = Cell::new(false);
            let p_saved_bond: Cell<Option<BondRecord>> = Cell::new(None);
            let c_paired = Cell::new(false);
            let c_encrypted = Cell::new(false);
            let c_saved_bond: Cell<Option<BondRecord>> = Cell::new(None);
            let c_read_val = Cell::new(None::<u8>);

            let mut adv_data = [0u8; 31];
            let adv_len = AdStructure::encode_slice(
                &[
                    AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED),
                    AdStructure::CompleteLocalName(b"PHY-SEC"),
                ],
                &mut adv_data,
            )
            .unwrap();

            let mut p_run_fut = pin!(p_runner.run());
            let mut c_run_fut = pin!(c_runner.run());

            let mut p_app_fut = pin!(async {
                let advertiser = peripheral
                    .advertise(
                        &Default::default(),
                        Advertisement::ConnectableScannableUndirected {
                            adv_data: &adv_data[..adv_len],
                            scan_data: &[],
                        },
                    )
                    .await
                    .unwrap();
                let conn = advertiser.accept().await.unwrap();
                conn.set_bondable(true).unwrap();
                let gatt = conn.with_attribute_server(&server).unwrap();
                loop {
                    match gatt.next().await {
                        GattConnectionEvent::PairingComplete { security_level, bond } => {
                            assert_eq!(security_level, SecurityLevel::Encrypted);
                            p_paired.set(true);
                            if let Some(b) = bond {
                                p_saved_bond.set(Some(record_from_bond(&b)));
                            }
                        }
                        GattConnectionEvent::Encrypted { security_level, .. } => {
                            assert_eq!(security_level, SecurityLevel::Encrypted);
                            p_encrypted.set(true);
                        }
                        GattConnectionEvent::Gatt { event } => {
                            event.accept().unwrap().send().await;
                        }
                        GattConnectionEvent::Disconnected { .. } => break,
                        _ => {}
                    }
                }
            });

            let target = [Address::random(periph_mac)];
            let mut c_app_fut = pin!(async {
                let cfg = ConnectConfig {
                    connect_params: Default::default(),
                    scan_config: ScanConfig {
                        filter_accept_list: &target,
                        ..Default::default()
                    },
                };
                let conn = central.connect(&cfg).await.unwrap();
                conn.set_bondable(true).unwrap();
                conn.request_security().unwrap();
                loop {
                    match conn.next().await {
                        ConnectionEvent::PairingComplete { security_level, bond } => {
                            assert_eq!(security_level, SecurityLevel::Encrypted);
                            c_paired.set(true);
                            if let Some(b) = bond {
                                c_saved_bond.set(Some(record_from_bond(&b)));
                            }
                        }
                        ConnectionEvent::Encrypted { security_level, .. } => {
                            assert_eq!(security_level, SecurityLevel::Encrypted);
                            c_encrypted.set(true);
                            break;
                        }
                        ConnectionEvent::PairingFailed(e) => panic!("pairing failed: {e:?}"),
                        ConnectionEvent::Disconnected { reason } => panic!("unexpected disconnect: {reason:?}"),
                        _ => {}
                    }
                }

                // Now perform GATT discovery, read, and write over the AES-CCM encrypted link!
                let client = GattClient::<_, _, 4>::new(&c_stack, &conn).await.unwrap();
                let gatt_ops = async {
                    let svcs = client.services_by_uuid(&Uuid::new_short(0x180F)).await.unwrap();
                    let svc = svcs.first().expect("battery service");
                    let chr = client
                        .characteristic_by_uuid::<u8>(svc, &Uuid::new_short(0x2A19))
                        .await
                        .unwrap();
                    let mut buf = [0u8; 4];
                    let n = client.read_characteristic(&chr, &mut buf).await.unwrap();
                    assert_eq!(n, 1);
                    c_read_val.set(Some(buf[0]));
                    client.write_characteristic(&chr, &[write_battery]).await.unwrap();
                };
                let _ = embassy_futures::select::select(client.task(), gatt_ops).await;
                conn.disconnect();
            });

            let waker = noop_waker();
            let mut cx = Context::from_waker(&waker);
            let mut aes: fn(&[u8; 16], &[u8; 16]) -> [u8; 16] = super::super::ccm::test_aes::encrypt_block;
            let mut rand_counter = 0x1357_9BDF_2468_ACE0u64;
            let mut next_rand = || {
                rand_counter = rand_counter.wrapping_add(0x9E37_79B9_7F4A_7C15);
                rand_counter
            };

            let mut p_done = false;
            let mut c_done = false;
            let mut link_ever_encrypted = false;
            let mut smp_pdu_count = 0usize;

            for _ in 0..800 {
                let _ = p_run_fut.as_mut().poll(&mut cx);
                let _ = c_run_fut.as_mut().poll(&mut cx);
                if !p_done && p_app_fut.as_mut().poll(&mut cx).is_ready() {
                    p_done = true;
                }
                if !c_done && c_app_fut.as_mut().poll(&mut cx).is_ready() {
                    c_done = true;
                }

                // Process host->controller HCI frames on both controllers.
                for phy in [&mut p_phy, &mut c_phy] {
                    while let Ok(frame) = phy.state.h2c.try_receive() {
                        match frame.kind {
                            PacketKind::Cmd => {
                                let (rep, act) =
                                    phy.core
                                        .handle_command_with_aes(frame.as_bytes(), &mut next_rand, Some(&mut aes));
                                match act {
                                    HciAction::Reset => phy.conn = None,
                                    HciAction::Disconnect(r) => {
                                        if let Some(conn) = phy.conn.as_mut() {
                                            let _ = conn.terminate(r);
                                        }
                                    }
                                    HciAction::EnableEncryption { rand, ediv, ltk } => {
                                        if let Some(ActiveConn::Central(c)) = phy.conn.as_mut() {
                                            c.start_encryption(&ltk, rand, ediv).unwrap();
                                        }
                                    }
                                    HciAction::LtkReply(ltk) => {
                                        if let Some(ActiveConn::Peripheral(p)) = phy.conn.as_mut() {
                                            p.supply_ltk(&mut aes, &ltk).unwrap();
                                        }
                                    }
                                    HciAction::LtkNegReply => {
                                        if let Some(ActiveConn::Peripheral(p)) = phy.conn.as_mut() {
                                            p.reject_ltk().unwrap();
                                        }
                                    }
                                    _ => {}
                                }
                                let _ = phy.state.c2h.try_send(rep);
                            }
                            PacketKind::AclData => {
                                if let Some((h, llid, payload)) = HciCore::parse_acl(frame.as_bytes())
                                    && phy.core.conn_handle == Some(h)
                                    && let Some(conn) = phy.conn.as_mut()
                                {
                                    conn.queue_acl(llid, payload).unwrap();
                                }
                            }
                            _ => {}
                        }
                    }
                }

                // Air bridge: connect Central initiating to Peripheral advertising!
                if p_phy.conn.is_none()
                    && c_phy.conn.is_none()
                    && p_phy.core.adv_enabled
                    && let Some(params) = c_phy.core.initiating
                {
                    let (adv, _) = p_phy.core.build_adv_pdus();
                    if params.use_accept_list || adv.addr() == params.peer_addr {
                        let mut ind = c_phy.core.build_connect_ind(&params, 0xCAFE_BABE);
                        ind.adv_addr = adv.addr();
                        ind.adv_random = p_phy.core.own_addr_random;
                        p_phy.core.adv_enabled = false;
                        c_phy.core.initiating = None;
                        p_phy.core.conn_handle = Some(PERIPHERAL_CONN_HANDLE);
                        c_phy.core.conn_handle = Some(PERIPHERAL_CONN_HANDLE);
                        p_phy.conn = Some(ActiveConn::Peripheral(PeripheralConn::new(&ind, 0).unwrap()));
                        c_phy.conn = Some(ActiveConn::Central(CentralConn::new(&ind, 0).unwrap()));
                        p_phy
                            .state
                            .c2h
                            .try_send(HciFrame::le_connection_complete(PERIPHERAL_CONN_HANDLE, &ind))
                            .unwrap();
                        c_phy
                            .state
                            .c2h
                            .try_send(HciFrame::le_connection_complete_central(PERIPHERAL_CONN_HANDLE, &ind))
                            .unwrap();
                    }
                }

                // Air bridge: pump encrypted/plaintext LL PDUs between CentralConn and PeripheralConn!
                if let (Some(ActiveConn::Central(c_conn)), Some(ActiveConn::Peripheral(p_conn))) =
                    (c_phy.conn.as_mut(), p_phy.conn.as_mut())
                {
                    if c_conn.is_encrypted() && p_conn.is_encrypted() {
                        link_ever_encrypted = true;
                    }
                    let mut disconnect_reason: Option<u8> = None;

                    if let Some((hdr, len, data, acked_acl, local_term)) = c_conn.take_next_tx_wire(Some(&mut aes)) {
                        if acked_acl {
                            let _ = c_phy
                                .state
                                .c2h
                                .try_send(HciFrame::num_completed_packets(PERIPHERAL_CONN_HANDLE, 1));
                        }
                        match p_conn.deliver_rx_wire(hdr, &data[..usize::from(len)], Some(&mut aes)) {
                            Ok((acl, enc_ev)) => {
                                if let Some(ev) = enc_ev {
                                    match ev {
                                        EncEvent::LtkRequest { rand, ediv } => {
                                            let _ = p_phy.state.c2h.try_send(HciFrame::le_ltk_request(
                                                PERIPHERAL_CONN_HANDLE,
                                                rand,
                                                ediv,
                                            ));
                                        }
                                        EncEvent::EncryptionChanged(en) => {
                                            let _ = p_phy.state.c2h.try_send(HciFrame::encryption_change(
                                                PERIPHERAL_CONN_HANDLE,
                                                STATUS_SUCCESS,
                                                en,
                                            ));
                                        }
                                        EncEvent::KeyRefreshed => {
                                            let _ =
                                                p_phy.state.c2h.try_send(HciFrame::encryption_key_refresh_complete(
                                                    PERIPHERAL_CONN_HANDLE,
                                                    STATUS_SUCCESS,
                                                ));
                                        }
                                        EncEvent::Error(e) => {
                                            let _ = p_phy.state.c2h.try_send(HciFrame::encryption_change(
                                                PERIPHERAL_CONN_HANDLE,
                                                e,
                                                false,
                                            ));
                                        }
                                    }
                                }
                                if let Some(pdu) = acl {
                                    let pl = pdu.payload();
                                    if pl.len() >= 4 && u16::from_le_bytes([pl[2], pl[3]]) == 0x0006 {
                                        smp_pdu_count += 1;
                                    }
                                    let _ = p_phy
                                        .state
                                        .c2h
                                        .try_send(HciFrame::acl_from_rx(PERIPHERAL_CONN_HANDLE, &pdu));
                                }
                            }
                            Err(ConnError::Terminated(r)) => disconnect_reason = Some(r),
                            Err(e) => panic!("peripheral rx error: {e:?}"),
                        }
                        if let Some(r) = local_term {
                            disconnect_reason = Some(r);
                        }
                    }

                    if disconnect_reason.is_none()
                        && let Some((hdr, len, data, acked_acl, local_term)) = p_conn.take_next_tx_wire(Some(&mut aes))
                    {
                        if acked_acl {
                            let _ = p_phy
                                .state
                                .c2h
                                .try_send(HciFrame::num_completed_packets(PERIPHERAL_CONN_HANDLE, 1));
                        }
                        match c_conn.deliver_rx_wire(hdr, &data[..usize::from(len)], Some(&mut aes)) {
                            Ok((acl, enc_ev)) => {
                                if let Some(ev) = enc_ev {
                                    match ev {
                                        EncEvent::EncryptionChanged(en) => {
                                            let _ = c_phy.state.c2h.try_send(HciFrame::encryption_change(
                                                PERIPHERAL_CONN_HANDLE,
                                                STATUS_SUCCESS,
                                                en,
                                            ));
                                        }
                                        EncEvent::KeyRefreshed => {
                                            let _ =
                                                c_phy.state.c2h.try_send(HciFrame::encryption_key_refresh_complete(
                                                    PERIPHERAL_CONN_HANDLE,
                                                    STATUS_SUCCESS,
                                                ));
                                        }
                                        EncEvent::Error(e) => {
                                            let _ = c_phy.state.c2h.try_send(HciFrame::encryption_change(
                                                PERIPHERAL_CONN_HANDLE,
                                                e,
                                                false,
                                            ));
                                        }
                                        EncEvent::LtkRequest { .. } => {}
                                    }
                                }
                                if let Some(pdu) = acl {
                                    let _ = c_phy
                                        .state
                                        .c2h
                                        .try_send(HciFrame::acl_from_rx(PERIPHERAL_CONN_HANDLE, &pdu));
                                }
                            }
                            Err(ConnError::Terminated(r)) => disconnect_reason = Some(r),
                            Err(e) => panic!("central rx error: {e:?}"),
                        }
                        if let Some(r) = local_term {
                            disconnect_reason = Some(r);
                        }
                    }

                    if let Some(r) = disconnect_reason {
                        p_phy.conn = None;
                        c_phy.conn = None;
                        p_phy.core.conn_handle = None;
                        c_phy.core.conn_handle = None;
                        let _ = p_phy
                            .state
                            .c2h
                            .try_send(HciFrame::disconnection_complete(PERIPHERAL_CONN_HANDLE, r));
                        let _ = c_phy
                            .state
                            .c2h
                            .try_send(HciFrame::disconnection_complete(PERIPHERAL_CONN_HANDLE, r));
                    }
                }

                if p_done && c_done {
                    break;
                }
            }

            assert!(p_done, "peripheral task should finish cleanly");
            assert!(c_done, "central task should finish cleanly");
            assert!(link_ever_encrypted, "Link Layer AES-CCM encryption must be active");
            assert_eq!(c_read_val.get(), Some(initial_battery));
            assert_eq!(server.get(&server.battery.level).unwrap(), write_battery);

            if let Some(rec) = p_saved_bond.get() {
                p_bonds.upsert(rec).unwrap();
            }
            if let Some(rec) = c_saved_bond.get() {
                c_bonds.upsert(rec).unwrap();
            }

            (
                p_bonds.into_inner(),
                c_bonds.into_inner(),
                (p_paired.get(), c_paired.get()),
                (p_encrypted.get(), c_encrypted.get()),
                smp_pdu_count,
            )
        }

        // Session 1: fresh flash -> full LESC P-256 ECDH pairing + bonding + encrypted GATT Read/Write.
        let (p_flash, c_flash, paired1, encrypted1, smp1) = run_session(MockFlash::new(), MockFlash::new(), 88, 42);
        assert_eq!(paired1, (true, true), "first session must complete LESC pairing");
        assert_eq!(encrypted1, (true, true), "first session must encrypt both peers");
        assert!(smp1 >= 4, "first session must exchange LESC SMP PDUs (saw {smp1})");

        // Verify both flash BondStores durably contain the exact same LTK!
        let p_store = BondStore::open(p_flash, 0, SECTOR).unwrap();
        let c_store = BondStore::open(c_flash, 0, SECTOR).unwrap();
        assert_eq!(p_store.len(), 1);
        assert_eq!(c_store.len(), 1);
        assert_eq!(
            p_store.iter().next().unwrap().ltk,
            c_store.iter().next().unwrap().ltk,
            "Central and Peripheral must persist identical LESC LTK in flash"
        );
        let p_flash = p_store.into_inner();
        let c_flash = c_store.into_inner();

        // Session 2: cold reboot -> reload bonds from flash -> reconnect encrypted WITHOUT re-pairing!
        let (_, _, paired2, encrypted2, smp2) = run_session(p_flash, c_flash, 73, 19);
        assert_eq!(smp2, 0, "reconnecting bonded peers must send ZERO SMP pairing PDUs");
        assert!(!paired2.0, "peripheral must not run pairing on bonded reconnect");
        assert_eq!(encrypted2, (true, true), "both peers must re-encrypt from flash LTK");
    }
}
