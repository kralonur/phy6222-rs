//! Real-time BLE 1M Peripheral connection engine using PHY6222 hardware
//! `RTLP` (RX→TX loop) baseband mode.
//!
//! Drives a live BLE connection established by [`ll::ConnectInd`]:
//! - Schedules connection events using hardware anchor capture (`ll_hw_get_anchor`)
//!   and BLE sleep-clock-accuracy window widening.
//! - Uses hardware `RTLP_1ST` / `RTLP` / `RTLP_EMPT` mode for automatic 150 µs
//!   `T_IFS` turnaround and real-time SN/NESN/MD bit tracking.
//! - Automatically handles BLE Link Layer control procedures (`LL_VERSION_IND`,
//!   `LL_FEATURE_REQ`, `LL_PING_REQ`, `LL_LENGTH_REQ`, `LL_CHANNEL_MAP_IND`,
//!   `LL_CONNECTION_UPDATE_IND`, `LL_TERMINATE_IND`, `LL_UNKNOWN_RSP`).
//! - Delivers and queues ACL data channel fragments (`Llid::Start` /
//!   `Llid::ContinueOrEmpty`) with zero heap allocation.

use super::ccm::{Aes128Block, BleCcm, MIC_LEN};
use super::ll::{self, ConnectionState, DataHeader, LlControlPdu, Llid, VersionInfo};
use super::{Async, BLE_IRQ, BlePhy, BleRadio, LIRQ_COK, LIRQ_MD, LIRQ_RD, wait_bb_irq};
use crate::radio::{apply_channel_regs_for_phy, bbll_stop};
use crate::rom::*;
use crate::sys::{self, fine_delta, fine_time};
use core::ptr::write_volatile;
use embassy_hal_internal::drop::OnDrop;

const LL_HW_TFIFO: *mut u32 = 0x4003_1400 as *mut u32;
const LL_HW_TRLP: u8 = 0x20;
const LL_HW_TRLP_EMPT: u8 = 0x22;
const LL_HW_RTLP: u8 = 0x30;
const LL_HW_RTLP_1ST: u8 = 0x31;
const LL_HW_RTLP_EMPT: u8 = 0x32;
const LL_HW_IGN_ALL: u8 = 0x07;

const MAX_PKTS_PER_EVENT: u8 = 4;
const RX_BUF_WORDS: usize = 68;
const FINE_TIME_MASK: u32 = (1 << 22) - 1;
/// Conservative local clock accuracy (ppm) for internal 32 kHz RC oscillator.
const LOCAL_SCA_PPM: u32 = 500;
/// Lead time before the expected central TX anchor (µs) to turn on RX.
const RX_LEAD_US: u32 = 250;

/// Wire-encoded TX Data Channel PDU popped by host tests.
#[cfg(test)]
pub(crate) type TxWirePdu = (DataHeader, u8, [u8; MAX_WIRE_PAYLOAD], bool, Option<u8>);

/// Maximum BLE 4.2/5.0 data channel plaintext payload length in bytes.
pub const MAX_DATA_PAYLOAD: usize = 251;
/// Maximum over-the-air Data Channel PDU payload including 4-byte AES-CCM MIC.
const MAX_WIRE_PAYLOAD: usize = MAX_DATA_PAYLOAD + MIC_LEN;
/// Number of queued outgoing data PDUs held by [`PeripheralConn`].
pub const TX_QUEUE_DEPTH: usize = 4;
/// Maximum non-empty ACL data PDUs returned from a single connection event.
pub const MAX_RX_PER_EVENT: usize = 4;

/// Default Link Layer feature bitmask advertised in `LL_FEATURE_RSP`:
/// LE Encryption (bit 0) + Data Packet Length Extension (bit 5) + LE 2M PHY (bit 8)
/// + LE Coded PHY (bit 11) + Channel Selection Algorithm #2 (bit 14).
pub const DEFAULT_LL_FEATURES: u64 = (1 << 0) | (1 << 5) | (1 << 8) | (1 << 11) | (1 << 14);

/// Encryption-related Link Layer event reported to the host/caller from [`ConnEvent`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum EncEvent {
    /// Central initiated `LL_ENC_REQ`; host must supply LTK via [`PeripheralConn::supply_ltk`]
    /// or reject via [`PeripheralConn::reject_ltk`].
    LtkRequest {
        /// 64-bit random value from `LL_ENC_REQ` (LSB first).
        rand: [u8; 8],
        /// 16-bit Encrypted Diversifier from `LL_ENC_REQ`.
        ediv: u16,
    },
    /// Link encryption became active (`true`) or was paused/disabled (`false`).
    EncryptionChanged(bool),
    /// Link encryption key was refreshed cleanly after `LL_PAUSE_ENC_REQ`.
    KeyRefreshed,
    /// Link Layer encryption failed (e.g. MIC failure `0x3D`).
    Error(u8),
}

/// Connection engine error or disconnection reason.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ConnError {
    /// Invalid parameters in `CONNECT_IND`.
    InvalidParams(ll::LlError),
    /// Outgoing payload exceeds [`MAX_DATA_PAYLOAD`] (251 bytes).
    PayloadTooLong,
    /// Outgoing TX queue is full; try again after the next connection event.
    TxQueueFull,
    /// Connection was terminated cleanly (`LL_TERMINATE_IND`, with HCI reason).
    Terminated(u8),
    /// Peer stopped responding within the BLE supervision timeout (`0x08`) or
    /// failed to establish within 6 initial events (`0x3E`).
    SupervisionTimeout(u8),
    /// AES-CCM MIC check failed on an encrypted incoming PDU (`0x3D`).
    MicFailure,
}

/// A received BLE Data Channel ACL PDU fragment.
#[derive(Clone, Copy)]
pub struct RxDataPdu {
    /// `Llid::Start` (start of L2CAP PDU) or `Llid::ContinueOrEmpty` (continuation).
    pub llid: Llid,
    /// Valid byte count in `data`.
    pub len: u8,
    /// Payload bytes (`0..len`).
    pub data: [u8; MAX_DATA_PAYLOAD],
}

impl RxDataPdu {
    /// Returns the populated payload slice.
    pub fn payload(&self) -> &[u8] {
        &self.data[..usize::from(self.len)]
    }
}

impl core::fmt::Debug for RxDataPdu {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RxDataPdu")
            .field("llid", &self.llid)
            .field("len", &self.len)
            .finish()
    }
}

/// Summary of one completed BLE connection event.
#[derive(Clone, Copy, Debug)]
pub struct ConnEvent {
    /// BLE data channel (`0..=36`) used for this event.
    pub channel: u8,
    /// Connection event counter (`0, 1, 2, ...`).
    pub event_counter: u16,
    /// `true` if at least one packet from the central was received with valid CRC.
    pub synced: bool,
    /// Number of queued ACL (non-control) TX PDUs acknowledged by the peer.
    pub acked_acl_pkts: u8,
    /// Set if an `LL_PHY_UPDATE_IND` took effect on this connection event (`(tx_phy, rx_phy)`).
    pub phy_updated: Option<(BlePhy, BlePhy)>,
    /// Optional Link Layer encryption event triggered during this connection event.
    pub enc_event: Option<EncEvent>,
    /// Received non-empty ACL data PDUs (`0..rx_count`).
    rx_pdus: [Option<RxDataPdu>; MAX_RX_PER_EVENT],
    rx_count: usize,
}

impl ConnEvent {
    /// Iterates over non-empty ACL data PDUs received during this event.
    pub fn rx_acl(&self) -> impl Iterator<Item = &RxDataPdu> {
        self.rx_pdus[..self.rx_count].iter().flatten()
    }

    /// Number of ACL data PDUs received during this event.
    pub const fn rx_acl_count(&self) -> usize {
        self.rx_count
    }
}

#[derive(Clone, Copy)]
struct TxSlot {
    llid: Llid,
    is_acl: bool,
    is_local_terminate: bool,
    /// `true` if this PDU must be transmitted in plaintext (e.g. `LL_ENC_RSP`, `LL_START_ENC_REQ`).
    force_plain: bool,
    /// `true` once AES-CCM ciphertext + 4-byte MIC have been generated into `data[..len]`.
    encrypted: bool,
    len: u8,
    data: [u8; MAX_WIRE_PAYLOAD],
}

impl TxSlot {
    const fn empty() -> Self {
        Self {
            llid: Llid::ContinueOrEmpty,
            is_acl: false,
            is_local_terminate: false,
            force_plain: false,
            encrypted: false,
            len: 0,
            data: [0u8; MAX_WIRE_PAYLOAD],
        }
    }

    fn encrypt_in_place<A: Aes128Block>(&mut self, ccm: &mut BleCcm, aes: &mut A) {
        if self.force_plain || self.encrypted || self.len == 0 {
            return;
        }
        let pt_len = usize::from(self.len).min(MAX_DATA_PAYLOAD);
        let mut out = [0u8; MAX_WIRE_PAYLOAD];
        if let Ok(n) = ccm.encrypt_pdu(aes, self.llid as u8, &self.data[..pt_len], &mut out) {
            self.data[..n].copy_from_slice(&out[..n]);
            self.len = n as u8;
            self.encrypted = true;
        }
    }

    fn write_to_tfifo(&self) {
        let mut wire = [0u8; MAX_WIRE_PAYLOAD + 2];
        wire[0] = self.llid as u8;
        wire[1] = self.len;
        let n = usize::from(self.len);
        wire[2..2 + n].copy_from_slice(&self.data[..n]);
        unsafe { ll_hw_write_tfifo(wire.as_ptr(), (n + 2) as u16) };
    }
}

/// Bounded ring queue of outgoing Data Channel PDUs (control + ACL).
#[derive(Clone, Copy)]
struct TxQueue {
    slots: [TxSlot; TX_QUEUE_DEPTH],
    head: usize,
    len: usize,
}

impl TxQueue {
    const fn new() -> Self {
        Self {
            slots: [TxSlot::empty(); TX_QUEUE_DEPTH],
            head: 0,
            len: 0,
        }
    }

    const fn len(&self) -> usize {
        self.len
    }

    fn push(&mut self, slot: TxSlot) -> Result<(), ConnError> {
        if self.len >= TX_QUEUE_DEPTH {
            return Err(ConnError::TxQueueFull);
        }
        let idx = (self.head + self.len) % TX_QUEUE_DEPTH;
        self.slots[idx] = slot;
        self.len += 1;
        Ok(())
    }

    fn get(&self, offset: usize) -> Option<&TxSlot> {
        if offset >= self.len {
            return None;
        }
        Some(&self.slots[(self.head + offset) % TX_QUEUE_DEPTH])
    }

    fn get_mut(&mut self, offset: usize) -> Option<&mut TxSlot> {
        if offset >= self.len {
            return None;
        }
        let idx = (self.head + offset) % TX_QUEUE_DEPTH;
        Some(&mut self.slots[idx])
    }

    /// Pops `count` acknowledged packets, returning `(acked_acl_count, acked_local_terminate)`.
    fn pop_acked(&mut self, count: usize) -> (u8, bool) {
        let n = count.min(self.len);
        let mut acl = 0u8;
        let mut term = false;
        for _ in 0..n {
            let s = self.slots[self.head];
            if s.is_acl {
                acl = acl.saturating_add(1);
            }
            if s.is_local_terminate {
                term = true;
            }
            self.head = (self.head + 1) % TX_QUEUE_DEPTH;
            self.len -= 1;
        }
        (acl, term)
    }
}

/// Converts BLE `CONNECT_IND` Sleep Clock Accuracy index (`0..=7`) to worst-case ppm
/// per Bluetooth Core Spec Vol 6 Part B §4.2.2.
pub const fn central_sca_ppm(sca: u8) -> u32 {
    match sca & 0x07 {
        0 => 500,
        1 => 250,
        2 => 150,
        3 => 100,
        4 => 75,
        5 => 50,
        6 => 30,
        _ => 20,
    }
}

/// Computes BLE peripheral window widening in microseconds per Core Spec Vol 6 Part B §4.5.7.
pub const fn window_widening_us(elapsed_us: u32, combined_sca_ppm: u32) -> u32 {
    let widen = ((elapsed_us as u64) * (combined_sca_ppm as u64)).div_ceil(1_000_000) as u32;
    widen + 16
}

/// Computes the initial RX window opening delay and window duration (µs) after
/// `CONNECT_IND` per Core Spec Vol 6 Part B §4.5.3.
pub const fn first_window_timing(win_offset: u16, win_size: u8, interval: u16) -> (u32, u32) {
    let offset_us = 1_250u32 + (win_offset as u32) * 1_250;
    let interval_us = (interval as u32) * 1_250;
    let max_win = if interval_us > 1_250 {
        let m = interval_us - 1_250;
        if m < 10_000 { m } else { 10_000 }
    } else {
        1_250
    };
    let raw_win = (win_size as u32).saturating_mul(1_250).saturating_add(500);
    let win_us = if raw_win < 1_250 {
        1_250
    } else if raw_win > max_win {
        max_win
    } else {
        raw_win
    };
    (offset_us, win_us)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EncPhase {
    Plain,
    WaitLtk {
        skd_m: [u8; 8],
        iv_m: [u8; 4],
        skd_s: [u8; 8],
        iv_s: [u8; 4],
    },
    WaitStartEncRsp,
    Encrypted,
    PausedWaitEncReq,
}

/// Real-time BLE 1M/2M/Coded Peripheral connection runner with optional AES-CCM encryption.
pub struct PeripheralConn {
    state: ConnectionState,
    local_version: VersionInfo,
    local_features: u64,
    combined_sca_ppm: u32,
    win_offset: u16,
    win_size: u8,
    ll_mode: u8,
    sn_nesn: u8,
    last_anchor_us: u32,
    next_due_us: u32,
    established: bool,
    missed_events: u16,
    unheard_us: u32,
    tx_in_flight: u8,
    local_terminate_reason: Option<u8>,
    tx_queue: TxQueue,
    enc_phase: EncPhase,
    ccm: Option<BleCcm>,
    enc_rx_active: bool,
    enc_tx_active: bool,
    was_encrypted: bool,
    enc_prng: u64,
}

impl PeripheralConn {
    /// Creates a new peripheral connection from a received [`ll::ConnectInd`]
    /// and the `fine_time()` timestamp (`rx_time_us`) captured when `CONNECT_IND`
    /// finished arriving.
    pub fn new(ind: &ll::ConnectInd, rx_time_us: u32) -> Result<Self, ConnError> {
        let state = ConnectionState::from_connect_ind(ind, true).map_err(ConnError::InvalidParams)?;
        let (first_offset_us, _) = first_window_timing(ind.win_offset, ind.win_size, ind.interval);
        let next_due_us = rx_time_us.wrapping_add(first_offset_us.saturating_sub(RX_LEAD_US)) & FINE_TIME_MASK;
        let enc_prng = u64::from(ind.access_address)
            ^ (u64::from(ind.crc_init) << 32)
            ^ u64::from(rx_time_us)
            ^ 0x9E37_79B9_7F4A_7C15;
        Ok(Self {
            state,
            local_version: VersionInfo::default(),
            local_features: DEFAULT_LL_FEATURES,
            combined_sca_ppm: central_sca_ppm(ind.sca) + LOCAL_SCA_PPM,
            win_offset: ind.win_offset,
            win_size: ind.win_size,
            ll_mode: LL_HW_RTLP_1ST,
            sn_nesn: 0,
            last_anchor_us: rx_time_us & FINE_TIME_MASK,
            next_due_us,
            established: false,
            missed_events: 0,
            unheard_us: 0,
            tx_in_flight: 0,
            local_terminate_reason: None,
            tx_queue: TxQueue::new(),
            enc_phase: EncPhase::Plain,
            ccm: None,
            enc_rx_active: false,
            enc_tx_active: false,
            was_encrypted: false,
            enc_prng,
        })
    }

    /// Returns a reference to the underlying Link Layer [`ConnectionState`].
    pub const fn state(&self) -> &ConnectionState {
        &self.state
    }

    /// Returns `(tx_phy, rx_phy)` currently active on this connection.
    pub const fn active_phy(&self) -> (BlePhy, BlePhy) {
        (self.state.tx_phy, self.state.rx_phy)
    }

    /// Returns `true` once Link Layer AES-CCM encryption is active.
    pub const fn is_encrypted(&self) -> bool {
        matches!(self.enc_phase, EncPhase::Encrypted)
    }

    /// Sets the `LL_VERSION_IND` identity advertised to the peer.
    pub fn set_local_version(&mut self, version: VersionInfo) {
        self.local_version = version;
    }

    /// Sets the 64-bit LE feature mask advertised in `LL_FEATURE_RSP`.
    pub fn set_local_features(&mut self, features: u64) {
        self.local_features = features;
    }

    /// Sets preferred TX/RX PHYs (`0x01`=1M, `0x02`=2M, `0x04`=Coded) and
    /// enqueues an `LL_PHY_REQ` to negotiate a PHY update with the central.
    pub fn request_phy(&mut self, tx_phys: u8, rx_phys: u8) -> Result<(), ConnError> {
        let tx = if tx_phys == 0 { 0x07 } else { tx_phys & 0x07 };
        let rx = if rx_phys == 0 { 0x07 } else { rx_phys & 0x07 };
        self.state.preferred_tx_phys = tx;
        self.state.preferred_rx_phys = rx;
        self.queue_control(
            &LlControlPdu::PhyReq {
                tx_phys: tx,
                rx_phys: rx,
            },
            false,
            false,
        )
    }

    /// Supplies the 16-byte Long Term Key (HCI LSB-first order) in response to
    /// [`EncEvent::LtkRequest`]. Derives the AES-CCM session key, enables RX
    /// decryption, and enqueues plaintext `LL_START_ENC_REQ`.
    pub fn supply_ltk<A: Aes128Block>(&mut self, aes: &mut A, ltk_le: &[u8; 16]) -> Result<(), ConnError> {
        let EncPhase::WaitLtk {
            skd_m,
            iv_m,
            skd_s,
            iv_s,
        } = self.enc_phase
        else {
            return Ok(());
        };
        self.ccm = Some(BleCcm::new(aes, ltk_le, &skd_m, &skd_s, &iv_m, &iv_s, true));
        self.enc_rx_active = true;
        self.enc_tx_active = false;
        self.enc_phase = EncPhase::WaitStartEncRsp;
        // Core Spec Vol 6 Part B §5.1.3.1: LL_START_ENC_REQ is sent UNENCRYPTED!
        self.queue_control(&LlControlPdu::StartEncReq, false, true)
    }

    /// Rejects a pending [`EncEvent::LtkRequest`] (no matching LTK available),
    /// enqueuing `LL_REJECT_IND` with HCI error `0x06` (PIN or Key Missing).
    pub fn reject_ltk(&mut self) -> Result<(), ConnError> {
        if matches!(self.enc_phase, EncPhase::WaitLtk { .. }) {
            self.enc_phase = EncPhase::Plain;
            self.ccm = None;
            self.enc_rx_active = false;
            self.enc_tx_active = false;
            self.queue_control(&LlControlPdu::RejectInd { error_code: 0x06 }, false, true)?;
        }
        Ok(())
    }

    /// Mixes extra hardware entropy (e.g. from [`crate::rng::Rng`]) into the
    /// Link Layer `SKDs`/`IVs` generator.
    pub fn stir_entropy(&mut self, entropy: u64) {
        self.enc_prng ^= entropy;
    }

    fn next_rand_u64(&mut self) -> u64 {
        let mut x = self.enc_prng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.enc_prng = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Returns the number of free slots in the outgoing TX queue.
    pub const fn tx_free_slots(&self) -> usize {
        TX_QUEUE_DEPTH - self.tx_queue.len()
    }

    /// Enqueues an ACL Data Channel PDU fragment (`Llid::Start` or
    /// `Llid::ContinueOrEmpty`) for transmission on the next connection event.
    pub fn queue_acl(&mut self, llid: Llid, payload: &[u8]) -> Result<(), ConnError> {
        if payload.len() > MAX_DATA_PAYLOAD {
            return Err(ConnError::PayloadTooLong);
        }
        let mut slot = TxSlot::empty();
        slot.llid = llid;
        slot.is_acl = true;
        slot.len = payload.len() as u8;
        slot.data[..payload.len()].copy_from_slice(payload);
        self.tx_queue.push(slot)
    }

    /// Enqueues an `LL_TERMINATE_IND` control PDU with the given HCI reason
    /// (e.g. `0x13` = Remote User Terminated Connection).
    pub fn terminate(&mut self, reason: u8) -> Result<(), ConnError> {
        self.local_terminate_reason = Some(reason);
        self.queue_control(&LlControlPdu::TerminateInd { error_code: reason }, true, false)
    }

    fn queue_control(
        &mut self,
        pdu: &LlControlPdu,
        is_local_terminate: bool,
        force_plain: bool,
    ) -> Result<(), ConnError> {
        let mut slot = TxSlot::empty();
        slot.llid = Llid::Control;
        slot.is_acl = false;
        slot.is_local_terminate = is_local_terminate;
        slot.force_plain = force_plain;
        let len = pdu.encode(&mut slot.data).map_err(ConnError::InvalidParams)?;
        slot.len = len as u8;
        self.tx_queue.push(slot)
    }

    /// Processes one received Data Channel PDU (handling decryption when active
    /// and Link Layer control procedures including encryption and PHY updates).
    fn process_rx_pdu<A: Aes128Block>(
        &mut self,
        hdr: DataHeader,
        raw_payload: &[u8],
        aes: Option<&mut A>,
    ) -> Result<(Option<RxDataPdu>, Option<EncEvent>), ConnError> {
        let mut plain_buf = [0u8; MAX_DATA_PAYLOAD];
        let payload = if self.enc_rx_active && !raw_payload.is_empty() {
            let (Some(ccm), Some(aes)) = (self.ccm.as_mut(), aes) else {
                return Err(ConnError::MicFailure);
            };
            let n = ccm
                .decrypt_pdu(aes, hdr.encode()[0], raw_payload, &mut plain_buf)
                .map_err(|_| ConnError::MicFailure)?;
            &plain_buf[..n]
        } else {
            let n = raw_payload.len().min(MAX_DATA_PAYLOAD);
            plain_buf[..n].copy_from_slice(&raw_payload[..n]);
            &plain_buf[..n]
        };

        match hdr.llid {
            Llid::Control => {
                let Ok(ctrl) = LlControlPdu::parse(payload) else {
                    return Ok((None, None));
                };
                match ctrl {
                    LlControlPdu::EncReq {
                        rand,
                        ediv,
                        skd_m,
                        iv_m,
                    } => {
                        let skd_s = self.next_rand_u64().to_le_bytes();
                        let iv_s = (self.next_rand_u64() as u32).to_le_bytes();
                        self.enc_phase = EncPhase::WaitLtk {
                            skd_m,
                            iv_m,
                            skd_s,
                            iv_s,
                        };
                        let _ = self.queue_control(&LlControlPdu::EncRsp { skd_s, iv_s }, false, true);
                        Ok((None, Some(EncEvent::LtkRequest { rand, ediv })))
                    }
                    LlControlPdu::StartEncRsp => {
                        if matches!(self.enc_phase, EncPhase::WaitStartEncRsp) {
                            self.enc_tx_active = true;
                            self.enc_phase = EncPhase::Encrypted;
                            let _ = self.queue_control(&LlControlPdu::StartEncRsp, false, false);
                            let ev = if self.was_encrypted {
                                EncEvent::KeyRefreshed
                            } else {
                                self.was_encrypted = true;
                                EncEvent::EncryptionChanged(true)
                            };
                            Ok((None, Some(ev)))
                        } else {
                            Ok((None, None))
                        }
                    }
                    LlControlPdu::PauseEncReq => {
                        if matches!(self.enc_phase, EncPhase::Encrypted) {
                            // Reply with encrypted LL_PAUSE_ENC_RSP, then pause encryption.
                            let _ = self.queue_control(&LlControlPdu::PauseEncRsp, false, false);
                            self.enc_phase = EncPhase::PausedWaitEncReq;
                            self.enc_rx_active = false;
                            // Wait for next event to flush encrypted PauseEncRsp before disabling TX enc.
                        }
                        Ok((None, None))
                    }
                    LlControlPdu::PauseEncRsp => {
                        if matches!(self.enc_phase, EncPhase::PausedWaitEncReq) {
                            self.enc_tx_active = false;
                            self.ccm = None;
                        }
                        Ok((None, None))
                    }
                    other => {
                        if let Some(rsp) =
                            self.state
                                .handle_control_pdu(&other, self.local_version, self.local_features)
                        {
                            let _ = self.queue_control(&rsp, false, false);
                        }
                        Ok((None, None))
                    }
                }
            }
            Llid::Start | Llid::ContinueOrEmpty => {
                if payload.is_empty() {
                    return Ok((None, None));
                }
                let mut data = [0u8; MAX_DATA_PAYLOAD];
                data[..payload.len()].copy_from_slice(payload);
                Ok((
                    Some(RxDataPdu {
                        llid: hdr.llid,
                        len: payload.len() as u8,
                        data,
                    }),
                    None,
                ))
            }
        }
    }

    /// Waits for the next scheduled connection event anchor, runs a hardware
    /// `RTLP` RX/TX exchange on the selected BLE data channel, updates anchor
    /// timing and LL control state, and returns any received ACL fragments.
    ///
    /// For encrypted connections, use [`Self::run_event_with_aes`] and pass the
    /// hardware [`crate::aes::Aes`] engine.
    pub async fn run_event(&mut self, radio: &mut BleRadio<'_, Async>) -> Result<ConnEvent, ConnError> {
        self.run_event_with_aes::<fn(&[u8; 16], &[u8; 16]) -> [u8; 16]>(radio, None)
            .await
    }

    /// Runs one BLE connection event with optional hardware AES-128 support for
    /// transparent Link Layer AES-CCM encryption/decryption.
    pub async fn run_event_with_aes<A: Aes128Block>(
        &mut self,
        radio: &mut BleRadio<'_, Async>,
        mut aes: Option<&mut A>,
    ) -> Result<ConnEvent, ConnError> {
        if let Some(reason) = self.state.terminated_reason {
            return Err(ConnError::Terminated(reason));
        }

        let event_counter = self.state.event_counter;
        let (ble_ch, rf_ch) = self.state.step_event();
        let phy_updated = self.state.phy_updated_this_event;
        let active_phy = self.state.rx_phy;
        let interval_us = u32::from(self.state.interval) * 1_250;
        let supervision_us = u32::from(self.state.timeout) * 10_000;

        // Wait until the scheduled RX anchor window opens.
        wait_until_fine_time(self.next_due_us).await;

        let rx_win_1st = if !self.established {
            let (_, first_win) = first_window_timing(self.win_offset, self.win_size, self.state.interval);
            first_win
        } else {
            let elapsed = (u32::from(self.missed_events) + 1).saturating_mul(interval_us);
            let widen = window_widening_us(elapsed, self.combined_sca_ppm);
            (500 + 2 * widen).clamp(500, (interval_us / 2).max(500))
        };
        let loop_timeout_us = interval_us.saturating_sub(2_500).clamp(1_000, 30_000);

        bbll_stop();
        radio.configure_ble_base(active_phy);
        BLE_IRQ.clear();

        let _cleanup = OnDrop::new(|| {
            bbll_stop();
            unsafe {
                ll_hw_set_irq(0);
                ll_hw_clr_irq();
            }
            BLE_IRQ.clear();
        });

        // Encrypt any newly queued TX slots once (retransmissions reuse ciphertext+MIC).
        if self.enc_tx_active
            && let (Some(ccm), Some(aes_ref)) = (self.ccm.as_mut(), aes.as_deref_mut())
        {
            for idx in 0..self.tx_queue.len() {
                if let Some(slot) = self.tx_queue.get_mut(idx) {
                    slot.encrypt_in_place(ccm, aes_ref);
                }
            }
        }

        let (tx_num, rd_cnt_ini) = unsafe {
            set_crc_seed(self.state.crc_init);
            set_access_address(self.state.access_address);
            apply_channel_regs_for_phy(rf_ch, active_phy.is_2m());
            set_whiten_seed(u32::from(ble_ch));
            set_max_length(0xFF);
            ll_hw_rst_rfifo();
            ll_hw_rst_tfifo();
            ll_hw_ign_rfifo(LL_HW_IGN_ALL);

            let mut count = 0u8;
            let mut start_idx = 0usize;
            if self.ll_mode == LL_HW_RTLP_EMPT {
                write_volatile(LL_HW_TFIFO, 0x0000_0001);
                count += 1;
            } else if self.ll_mode == LL_HW_RTLP
                && self.tx_in_flight > 0
                && let Some(slot) = self.tx_queue.get(0)
            {
                slot.write_to_tfifo();
                count += 1;
                start_idx = 1;
            }
            let rd_cnt = if self.ll_mode == LL_HW_RTLP_1ST {
                0
            } else {
                u32::from(ll_hw_get_tfifo_wrptr())
            };

            while count < MAX_PKTS_PER_EVENT {
                let Some(slot) = self.tx_queue.get(start_idx) else {
                    break;
                };
                slot.write_to_tfifo();
                count += 1;
                start_idx += 1;
            }
            (count, rd_cnt)
        };

        let trig_us = fine_time();
        unsafe {
            ll_hw_set_rx_timeout_1st(rx_win_1st);
            ll_hw_set_rx_timeout(88);
            ll_hw_set_loop_timeout(loop_timeout_us);
            ll_hw_set_loop_nack_num(4);
            if self.ll_mode == LL_HW_RTLP_1ST {
                ll_hw_set_rtlp_1st(self.sn_nesn, tx_num, MAX_PKTS_PER_EVENT, 1);
            } else {
                ll_hw_set_rtlp(self.sn_nesn, tx_num, MAX_PKTS_PER_EVENT, 1, rd_cnt_ini);
            }
            ll_hw_clr_irq();
            ll_hw_set_irq(LIRQ_MD);
            ll_hw_trigger();
        }

        let irq = wait_bb_irq().await;
        core::mem::forget(_cleanup);

        let mut tx_ack = 0u8;
        let mut rx_rec = 0u8;
        let mut new_sn_nesn = self.sn_nesn;
        let next_mode = unsafe { ll_hw_update(self.ll_mode, &mut tx_ack, &mut rx_rec, &mut new_sn_nesn) };
        self.ll_mode = next_mode;
        self.sn_nesn = new_sn_nesn;

        let (acked_acl_pkts, acked_local_term) = self.tx_queue.pop_acked(usize::from(tx_ack));
        self.tx_in_flight = self.tx_queue.len().min(usize::from(MAX_PKTS_PER_EVENT)) as u8;

        let synced = (irq & (LIRQ_RD | LIRQ_COK)) != 0;
        if synced {
            let hclk_mhz = (sys::hclk_hz() / 1_000_000).max(1);
            let anchor_off_us = unsafe { ll_hw_get_anchor() } / hclk_mhz;
            self.last_anchor_us = trig_us.wrapping_add(anchor_off_us) & FINE_TIME_MASK;
            self.established = true;
            self.missed_events = 0;
            self.unheard_us = 0;
        } else {
            self.missed_events = self.missed_events.saturating_add(1);
            self.unheard_us = self.unheard_us.saturating_add(interval_us);
            self.last_anchor_us = self.last_anchor_us.wrapping_add(interval_us) & FINE_TIME_MASK;
        }

        // Schedule next connection event anchor (subtracting widening + RX lead).
        let next_interval_us = u32::from(self.state.interval) * 1_250;
        let next_elapsed = (u32::from(self.missed_events) + 1).saturating_mul(next_interval_us);
        let next_lead = RX_LEAD_US + window_widening_us(next_elapsed, self.combined_sca_ppm);
        self.next_due_us = self
            .last_anchor_us
            .wrapping_add(next_interval_us.saturating_sub(next_lead))
            & FINE_TIME_MASK;

        let mut rx_pdus: [Option<RxDataPdu>; MAX_RX_PER_EVENT] = [None; MAX_RX_PER_EVENT];
        let mut rx_count = 0usize;
        let mut enc_event = None;
        let to_read = usize::from(rx_rec).min(MAX_RX_PER_EVENT * 2);
        for _ in 0..to_read {
            let Some((hdr, len, buf)) = read_data_rfifo_pkt() else {
                break;
            };
            let (acl, ev) = self.process_rx_pdu(hdr, &buf[..usize::from(len)], aes.as_deref_mut())?;
            if ev.is_some() {
                enc_event = ev;
            }
            if let Some(pdu) = acl
                && rx_count < MAX_RX_PER_EVENT
            {
                rx_pdus[rx_count] = Some(pdu);
                rx_count += 1;
            }
        }

        if let Some(reason) = self.state.terminated_reason {
            return Err(ConnError::Terminated(reason));
        }
        if acked_local_term {
            return Err(ConnError::Terminated(self.local_terminate_reason.unwrap_or(0x16)));
        }
        if !self.established && self.missed_events >= 6 {
            return Err(ConnError::SupervisionTimeout(0x3E));
        }
        if self.established && self.unheard_us >= supervision_us {
            return Err(ConnError::SupervisionTimeout(0x08));
        }

        Ok(ConnEvent {
            channel: ble_ch,
            event_counter,
            synced,
            acked_acl_pkts,
            phy_updated,
            enc_event,
            rx_pdus,
            rx_count,
        })
    }

    #[cfg(test)]
    pub(crate) fn take_next_tx_wire<A: Aes128Block>(&mut self, aes: Option<&mut A>) -> Option<TxWirePdu> {
        if self.tx_queue.len() == 0 {
            return None;
        }
        if self.enc_tx_active
            && let (Some(ccm), Some(aes_ref)) = (self.ccm.as_mut(), aes)
            && let Some(slot) = self.tx_queue.get_mut(0)
        {
            slot.encrypt_in_place(ccm, aes_ref);
        }
        let slot = *self.tx_queue.get(0)?;
        let (acked_acl, acked_term) = self.tx_queue.pop_acked(1);
        let hdr = DataHeader {
            llid: slot.llid,
            nesn: self.state.nesn,
            sn: self.state.sn,
            md: self.tx_queue.len() > 0,
            len: slot.len,
        };
        let term = if acked_term {
            Some(self.local_terminate_reason.unwrap_or(0x16))
        } else {
            None
        };
        Some((hdr, slot.len, slot.data, acked_acl > 0, term))
    }

    #[cfg(test)]
    pub(crate) fn deliver_rx_wire<A: Aes128Block>(
        &mut self,
        hdr: DataHeader,
        raw_payload: &[u8],
        aes: Option<&mut A>,
    ) -> Result<(Option<RxDataPdu>, Option<EncEvent>), ConnError> {
        let out = self.process_rx_pdu(hdr, raw_payload, aes)?;
        if let Some(reason) = self.state.terminated_reason {
            return Err(ConnError::Terminated(reason));
        }
        Ok(out)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CentralEncPhase {
    Plain,
    WaitPauseEncRsp {
        ltk_le: [u8; 16],
        rand: [u8; 8],
        ediv: u16,
    },
    WaitEncRsp {
        ltk_le: [u8; 16],
        skd_m: [u8; 8],
        iv_m: [u8; 4],
    },
    WaitStartEncReq,
    WaitStartEncRsp,
    Encrypted,
}

/// Real-time BLE 1M/2M/Coded Central (Master) connection runner using PHY6222
/// hardware `TRLP` (TX→RX loop) baseband mode, with AES-CCM encryption and PHY
/// update initiation.
pub struct CentralConn {
    state: ConnectionState,
    local_version: VersionInfo,
    local_features: u64,
    ll_mode: u8,
    sn_nesn: u8,
    last_anchor_us: u32,
    next_due_us: u32,
    established: bool,
    missed_events: u16,
    unheard_us: u32,
    tx_in_flight: u8,
    local_terminate_reason: Option<u8>,
    tx_queue: TxQueue,
    enc_phase: CentralEncPhase,
    ccm: Option<BleCcm>,
    enc_rx_active: bool,
    enc_tx_active: bool,
    was_encrypted: bool,
    enc_prng: u64,
}

impl CentralConn {
    /// Creates a new central connection from the transmitted [`ll::ConnectInd`]
    /// and the `fine_time()` timestamp (`tx_done_us`) captured when `CONNECT_IND`
    /// finished transmitting.
    pub fn new(ind: &ll::ConnectInd, tx_done_us: u32) -> Result<Self, ConnError> {
        let state = ConnectionState::from_connect_ind(ind, true).map_err(ConnError::InvalidParams)?;
        let first_offset_us = 1_250u32 + u32::from(ind.win_offset) * 1_250;
        let next_due_us = tx_done_us.wrapping_add(first_offset_us) & FINE_TIME_MASK;
        let enc_prng = u64::from(ind.access_address)
            ^ (u64::from(ind.crc_init) << 32)
            ^ u64::from(tx_done_us)
            ^ 0xD1B5_4A32_D192_ED03;
        Ok(Self {
            state,
            local_version: VersionInfo::default(),
            local_features: DEFAULT_LL_FEATURES,
            ll_mode: LL_HW_TRLP,
            sn_nesn: 0,
            last_anchor_us: next_due_us,
            next_due_us,
            established: false,
            missed_events: 0,
            unheard_us: 0,
            tx_in_flight: 0,
            local_terminate_reason: None,
            tx_queue: TxQueue::new(),
            enc_phase: CentralEncPhase::Plain,
            ccm: None,
            enc_rx_active: false,
            enc_tx_active: false,
            was_encrypted: false,
            enc_prng,
        })
    }

    /// Returns a reference to the underlying Link Layer [`ConnectionState`].
    pub const fn state(&self) -> &ConnectionState {
        &self.state
    }

    /// Returns `(tx_phy, rx_phy)` currently active on this connection.
    pub const fn active_phy(&self) -> (BlePhy, BlePhy) {
        (self.state.tx_phy, self.state.rx_phy)
    }

    /// Returns `true` once Link Layer AES-CCM encryption is active.
    pub const fn is_encrypted(&self) -> bool {
        matches!(self.enc_phase, CentralEncPhase::Encrypted)
    }

    /// Sets the `LL_VERSION_IND` identity advertised to the peripheral.
    pub fn set_local_version(&mut self, version: VersionInfo) {
        self.local_version = version;
    }

    /// Sets the 64-bit LE feature mask advertised in `LL_FEATURE_REQ`/`RSP`.
    pub fn set_local_features(&mut self, features: u64) {
        self.local_features = features;
    }

    /// Mixes extra hardware entropy into the `SKDm`/`IVm` generator.
    pub fn stir_entropy(&mut self, entropy: u64) {
        self.enc_prng ^= entropy;
    }

    fn next_rand_u64(&mut self) -> u64 {
        let mut x = self.enc_prng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.enc_prng = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Returns the number of free slots in the outgoing TX queue.
    pub const fn tx_free_slots(&self) -> usize {
        TX_QUEUE_DEPTH - self.tx_queue.len()
    }

    /// Enqueues an ACL Data Channel PDU fragment (`Llid::Start` or
    /// `Llid::ContinueOrEmpty`) for transmission on the next connection event.
    pub fn queue_acl(&mut self, llid: Llid, payload: &[u8]) -> Result<(), ConnError> {
        if payload.len() > MAX_DATA_PAYLOAD {
            return Err(ConnError::PayloadTooLong);
        }
        let mut slot = TxSlot::empty();
        slot.llid = llid;
        slot.is_acl = true;
        slot.len = payload.len() as u8;
        slot.data[..payload.len()].copy_from_slice(payload);
        self.tx_queue.push(slot)
    }

    /// Enqueues an `LL_TERMINATE_IND` control PDU with the given HCI reason.
    pub fn terminate(&mut self, reason: u8) -> Result<(), ConnError> {
        self.local_terminate_reason = Some(reason);
        self.queue_control(&LlControlPdu::TerminateInd { error_code: reason }, true, false)
    }

    /// Initiates a BLE 5.0 PHY update by sending `LL_PHY_REQ` to the peripheral.
    pub fn request_phy(&mut self, tx_phys: u8, rx_phys: u8) -> Result<(), ConnError> {
        let tx = if tx_phys == 0 { 0x07 } else { tx_phys & 0x07 };
        let rx = if rx_phys == 0 { 0x07 } else { rx_phys & 0x07 };
        self.state.preferred_tx_phys = tx;
        self.state.preferred_rx_phys = rx;
        self.queue_control(
            &LlControlPdu::PhyReq {
                tx_phys: tx,
                rx_phys: rx,
            },
            false,
            false,
        )
    }

    /// Initiates Link Layer AES-CCM encryption (or key refresh if already
    /// encrypted) using the given 16-byte Long Term Key (HCI LSB-first order),
    /// 8-byte `rand`, and 16-bit `ediv`.
    pub fn start_encryption(&mut self, ltk_le: &[u8; 16], rand: [u8; 8], ediv: u16) -> Result<(), ConnError> {
        if matches!(self.enc_phase, CentralEncPhase::Encrypted) {
            self.enc_phase = CentralEncPhase::WaitPauseEncRsp {
                ltk_le: *ltk_le,
                rand,
                ediv,
            };
            self.queue_control(&LlControlPdu::PauseEncReq, false, false)
        } else {
            self.send_enc_req(*ltk_le, rand, ediv)
        }
    }

    fn send_enc_req(&mut self, ltk_le: [u8; 16], rand: [u8; 8], ediv: u16) -> Result<(), ConnError> {
        let skd_m = self.next_rand_u64().to_le_bytes();
        let iv_m = (self.next_rand_u64() as u32).to_le_bytes();
        self.enc_phase = CentralEncPhase::WaitEncRsp { ltk_le, skd_m, iv_m };
        self.queue_control(
            &LlControlPdu::EncReq {
                rand,
                ediv,
                skd_m,
                iv_m,
            },
            false,
            true,
        )
    }

    fn queue_control(
        &mut self,
        pdu: &LlControlPdu,
        is_local_terminate: bool,
        force_plain: bool,
    ) -> Result<(), ConnError> {
        let mut slot = TxSlot::empty();
        slot.llid = Llid::Control;
        slot.is_acl = false;
        slot.is_local_terminate = is_local_terminate;
        slot.force_plain = force_plain;
        let len = pdu.encode(&mut slot.data).map_err(ConnError::InvalidParams)?;
        slot.len = len as u8;
        self.tx_queue.push(slot)
    }

    /// Processes one received Data Channel PDU from the peripheral.
    fn process_rx_pdu<A: Aes128Block>(
        &mut self,
        hdr: DataHeader,
        raw_payload: &[u8],
        mut aes: Option<&mut A>,
    ) -> Result<(Option<RxDataPdu>, Option<EncEvent>), ConnError> {
        let mut plain_buf = [0u8; MAX_DATA_PAYLOAD];
        let payload = if self.enc_rx_active && !raw_payload.is_empty() {
            let (Some(ccm), Some(aes_ref)) = (self.ccm.as_mut(), aes.as_deref_mut()) else {
                return Err(ConnError::MicFailure);
            };
            let n = ccm
                .decrypt_pdu(aes_ref, hdr.encode()[0], raw_payload, &mut plain_buf)
                .map_err(|_| ConnError::MicFailure)?;
            &plain_buf[..n]
        } else {
            let n = raw_payload.len().min(MAX_DATA_PAYLOAD);
            plain_buf[..n].copy_from_slice(&raw_payload[..n]);
            &plain_buf[..n]
        };

        match hdr.llid {
            Llid::Control => {
                let Ok(ctrl) = LlControlPdu::parse(payload) else {
                    return Ok((None, None));
                };
                match ctrl {
                    LlControlPdu::EncRsp { skd_s, iv_s } => {
                        if let CentralEncPhase::WaitEncRsp { ltk_le, skd_m, iv_m } = self.enc_phase {
                            if let Some(aes) = aes {
                                self.ccm = Some(BleCcm::new(aes, &ltk_le, &skd_m, &skd_s, &iv_m, &iv_s, false));
                                // Core Spec Vol 6 Part B §5.1.3.1: peripheral sends LL_START_ENC_REQ
                                // UNENCRYPTED, so keep enc_rx_active = false until it arrives.
                                self.enc_phase = CentralEncPhase::WaitStartEncReq;
                            } else {
                                self.enc_phase = CentralEncPhase::Plain;
                                return Ok((None, Some(EncEvent::Error(0x1A))));
                            }
                        }
                        Ok((None, None))
                    }
                    LlControlPdu::StartEncReq => {
                        if matches!(self.enc_phase, CentralEncPhase::WaitStartEncReq) {
                            self.enc_tx_active = true;
                            self.enc_rx_active = true;
                            self.enc_phase = CentralEncPhase::WaitStartEncRsp;
                            // Central sends LL_START_ENC_RSP ENCRYPTED.
                            let _ = self.queue_control(&LlControlPdu::StartEncRsp, false, false);
                        }
                        Ok((None, None))
                    }
                    LlControlPdu::StartEncRsp => {
                        if matches!(self.enc_phase, CentralEncPhase::WaitStartEncRsp) {
                            self.enc_phase = CentralEncPhase::Encrypted;
                            let ev = if self.was_encrypted {
                                EncEvent::KeyRefreshed
                            } else {
                                self.was_encrypted = true;
                                EncEvent::EncryptionChanged(true)
                            };
                            Ok((None, Some(ev)))
                        } else {
                            Ok((None, None))
                        }
                    }
                    LlControlPdu::PauseEncRsp => {
                        if let CentralEncPhase::WaitPauseEncRsp { ltk_le, rand, ediv } = self.enc_phase {
                            self.enc_rx_active = false;
                            self.enc_tx_active = false;
                            self.ccm = None;
                            // Core Spec Vol 6 Part B §5.1.3.2: central replies with plaintext LL_PAUSE_ENC_RSP,
                            // then immediately starts encryption again with LL_ENC_REQ.
                            let _ = self.queue_control(&LlControlPdu::PauseEncRsp, false, true);
                            let _ = self.send_enc_req(ltk_le, rand, ediv);
                        }
                        Ok((None, None))
                    }
                    LlControlPdu::RejectInd { error_code } => {
                        if !matches!(self.enc_phase, CentralEncPhase::Plain | CentralEncPhase::Encrypted) {
                            self.enc_phase = CentralEncPhase::Plain;
                            self.enc_rx_active = false;
                            self.enc_tx_active = false;
                            self.ccm = None;
                            return Ok((None, Some(EncEvent::Error(error_code))));
                        }
                        Ok((None, None))
                    }
                    LlControlPdu::PhyReq { tx_phys, rx_phys } => {
                        // Peripheral requested a PHY change: central chooses PHYs and issues LL_PHY_UPDATE_IND.
                        self.issue_phy_update(rx_phys, tx_phys);
                        Ok((None, None))
                    }
                    LlControlPdu::PhyRsp { tx_phys, rx_phys } => {
                        // Peripheral replied to our LL_PHY_REQ: central issues LL_PHY_UPDATE_IND.
                        self.issue_phy_update(rx_phys, tx_phys);
                        Ok((None, None))
                    }
                    other => {
                        if let Some(rsp) =
                            self.state
                                .handle_control_pdu(&other, self.local_version, self.local_features)
                        {
                            let _ = self.queue_control(&rsp, false, false);
                        }
                        Ok((None, None))
                    }
                }
            }
            Llid::Start | Llid::ContinueOrEmpty => {
                if payload.is_empty() {
                    return Ok((None, None));
                }
                let mut data = [0u8; MAX_DATA_PAYLOAD];
                data[..payload.len()].copy_from_slice(payload);
                Ok((
                    Some(RxDataPdu {
                        llid: hdr.llid,
                        len: payload.len() as u8,
                        data,
                    }),
                    None,
                ))
            }
        }
    }

    fn issue_phy_update(&mut self, peer_rx_phys: u8, peer_tx_phys: u8) {
        let m_to_s_mask = self.state.preferred_tx_phys & peer_rx_phys;
        let s_to_m_mask = self.state.preferred_rx_phys & peer_tx_phys;
        let new_tx = ll::choose_phy_from_mask(m_to_s_mask).unwrap_or(self.state.tx_phy);
        let new_rx = ll::choose_phy_from_mask(s_to_m_mask).unwrap_or(self.state.rx_phy);
        let m_to_s_phy = if new_tx == self.state.tx_phy {
            0
        } else {
            new_tx.bitmask()
        };
        let s_to_m_phy = if new_rx == self.state.rx_phy {
            0
        } else {
            new_rx.bitmask()
        };
        let instant = self.state.event_counter.wrapping_add(6);
        if m_to_s_phy != 0 || s_to_m_phy != 0 {
            self.state.schedule_phy_update(new_tx, new_rx, instant);
        }
        let _ = self.queue_control(
            &LlControlPdu::PhyUpdateInd {
                m_to_s_phy,
                s_to_m_phy,
                instant,
            },
            false,
            false,
        );
    }

    /// Runs one Central connection event using PHY6222 hardware `TRLP` mode
    /// (without encryption). For AES-CCM encryption, use [`Self::run_event_with_aes`].
    pub async fn run_event(&mut self, radio: &mut BleRadio<'_, Async>) -> Result<ConnEvent, ConnError> {
        self.run_event_with_aes::<fn(&[u8; 16], &[u8; 16]) -> [u8; 16]>(radio, None)
            .await
    }

    /// Runs one Central connection event using PHY6222 hardware `TRLP` mode
    /// with optional AES-128 block cipher support for Link Layer AES-CCM encryption.
    pub async fn run_event_with_aes<A: Aes128Block>(
        &mut self,
        radio: &mut BleRadio<'_, Async>,
        mut aes: Option<&mut A>,
    ) -> Result<ConnEvent, ConnError> {
        let interval_us = u32::from(self.state.interval) * 1_250;
        let supervision_us = u32::from(self.state.timeout) * 10_000;
        let event_counter = self.state.event_counter;
        let (ble_ch, rf_ch) = self.state.step_event();
        let phy_updated = self.state.phy_updated_this_event;
        let active_phy = self.state.tx_phy;

        let loop_timeout_us = interval_us.saturating_sub(1_200).clamp(1_500, 12_000);

        wait_until_fine_time(self.next_due_us).await;

        bbll_stop();
        radio.set_phy(active_phy);
        BLE_IRQ.clear();

        let _cleanup = OnDrop::new(|| {
            bbll_stop();
            unsafe {
                ll_hw_set_irq(0);
                ll_hw_clr_irq();
            }
            BLE_IRQ.clear();
        });

        if self.enc_tx_active
            && let (Some(ccm), Some(aes_ref)) = (self.ccm.as_mut(), aes.as_deref_mut())
        {
            for idx in 0..self.tx_queue.len() {
                if let Some(slot) = self.tx_queue.get_mut(idx) {
                    slot.encrypt_in_place(ccm, aes_ref);
                }
            }
        }

        let tx_num = unsafe {
            set_crc_seed(self.state.crc_init);
            set_access_address(self.state.access_address);
            apply_channel_regs_for_phy(rf_ch, active_phy.is_2m());
            set_whiten_seed(u32::from(ble_ch));
            set_max_length(0xFF);
            ll_hw_rst_rfifo();
            ll_hw_rst_tfifo();
            ll_hw_ign_rfifo(LL_HW_IGN_ALL);

            let mut count = 0u8;
            if self.ll_mode == LL_HW_TRLP_EMPT || self.tx_queue.len() == 0 {
                write_volatile(LL_HW_TFIFO, 0x0000_0001);
                count += 1;
            }
            let mut idx = 0usize;
            while count < MAX_PKTS_PER_EVENT {
                let Some(slot) = self.tx_queue.get(idx) else {
                    break;
                };
                slot.write_to_tfifo();
                count += 1;
                idx += 1;
            }
            count
        };

        let anchor_us = fine_time() & FINE_TIME_MASK;
        unsafe {
            ll_hw_set_rx_timeout_1st(450);
            ll_hw_set_rx_timeout(450);
            ll_hw_set_loop_timeout(loop_timeout_us);
            ll_hw_set_loop_nack_num(4);
            ll_hw_set_trlp(self.sn_nesn, tx_num, MAX_PKTS_PER_EVENT, 1);
            ll_hw_clr_irq();
            ll_hw_set_irq(LIRQ_MD);
            ll_hw_trigger();
        }

        let irq = wait_bb_irq().await;
        core::mem::forget(_cleanup);

        let mut tx_ack = 0u8;
        let mut rx_rec = 0u8;
        let mut new_sn_nesn = self.sn_nesn;
        let next_mode = unsafe { ll_hw_update(self.ll_mode, &mut tx_ack, &mut rx_rec, &mut new_sn_nesn) };
        self.ll_mode = next_mode;
        self.sn_nesn = new_sn_nesn;

        let (acked_acl_pkts, acked_local_term) = self.tx_queue.pop_acked(usize::from(tx_ack));
        self.tx_in_flight = self.tx_queue.len().min(usize::from(MAX_PKTS_PER_EVENT)) as u8;

        let synced = (irq & (LIRQ_RD | LIRQ_COK)) != 0;
        self.last_anchor_us = anchor_us;
        if synced {
            self.established = true;
            self.missed_events = 0;
            self.unheard_us = 0;
        } else {
            self.missed_events = self.missed_events.saturating_add(1);
            self.unheard_us = self.unheard_us.saturating_add(interval_us);
        }

        let next_interval_us = u32::from(self.state.interval) * 1_250;
        self.next_due_us = self.last_anchor_us.wrapping_add(next_interval_us) & FINE_TIME_MASK;

        let mut rx_pdus: [Option<RxDataPdu>; MAX_RX_PER_EVENT] = [None; MAX_RX_PER_EVENT];
        let mut rx_count = 0usize;
        let mut enc_event = None;
        let to_read = usize::from(rx_rec).min(MAX_RX_PER_EVENT * 2);
        for _ in 0..to_read {
            let Some((hdr, len, buf)) = read_data_rfifo_pkt() else {
                break;
            };
            let (acl, ev) = self.process_rx_pdu(hdr, &buf[..usize::from(len)], aes.as_deref_mut())?;
            if ev.is_some() {
                enc_event = ev;
            }
            if let Some(pdu) = acl
                && rx_count < MAX_RX_PER_EVENT
            {
                rx_pdus[rx_count] = Some(pdu);
                rx_count += 1;
            }
        }

        if let Some(reason) = self.state.terminated_reason {
            return Err(ConnError::Terminated(reason));
        }
        if acked_local_term {
            return Err(ConnError::Terminated(self.local_terminate_reason.unwrap_or(0x16)));
        }
        if !self.established && self.missed_events >= 6 {
            return Err(ConnError::SupervisionTimeout(0x3E));
        }
        if self.established && self.unheard_us >= supervision_us {
            return Err(ConnError::SupervisionTimeout(0x08));
        }

        Ok(ConnEvent {
            channel: ble_ch,
            event_counter,
            synced,
            acked_acl_pkts,
            phy_updated,
            enc_event,
            rx_pdus,
            rx_count,
        })
    }

    #[cfg(test)]
    pub(crate) fn take_next_tx_wire<A: Aes128Block>(&mut self, aes: Option<&mut A>) -> Option<TxWirePdu> {
        if self.tx_queue.len() == 0 {
            return None;
        }
        if self.enc_tx_active
            && let (Some(ccm), Some(aes_ref)) = (self.ccm.as_mut(), aes)
            && let Some(slot) = self.tx_queue.get_mut(0)
        {
            slot.encrypt_in_place(ccm, aes_ref);
        }
        let slot = *self.tx_queue.get(0)?;
        let (acked_acl, acked_term) = self.tx_queue.pop_acked(1);
        let hdr = DataHeader {
            llid: slot.llid,
            nesn: self.state.nesn,
            sn: self.state.sn,
            md: self.tx_queue.len() > 0,
            len: slot.len,
        };
        let term = if acked_term {
            Some(self.local_terminate_reason.unwrap_or(0x16))
        } else {
            None
        };
        Some((hdr, slot.len, slot.data, acked_acl > 0, term))
    }

    #[cfg(test)]
    pub(crate) fn deliver_rx_wire<A: Aes128Block>(
        &mut self,
        hdr: DataHeader,
        raw_payload: &[u8],
        aes: Option<&mut A>,
    ) -> Result<(Option<RxDataPdu>, Option<EncEvent>), ConnError> {
        let out = self.process_rx_pdu(hdr, raw_payload, aes)?;
        if let Some(reason) = self.state.terminated_reason {
            return Err(ConnError::Terminated(reason));
        }
        Ok(out)
    }
}

fn read_data_rfifo_pkt() -> Option<(DataHeader, u8, [u8; MAX_WIRE_PAYLOAD])> {
    let mut aligned = [0u32; RX_BUF_WORDS];
    let mut pkt_len = 0u16;
    let (mut f0, mut f1) = (0u32, 0u32);
    let words = unsafe { ll_hw_read_rfifo(aligned.as_mut_ptr().cast::<u8>(), &mut pkt_len, &mut f0, &mut f1) };
    if words == 0 || pkt_len < 2 {
        return None;
    }
    let bytes = unsafe { core::slice::from_raw_parts(aligned.as_ptr().cast::<u8>(), RX_BUF_WORDS * 4) };
    let hdr = DataHeader::parse([bytes[0], bytes[1]]).ok()?;
    let payload_len = usize::from(hdr.len)
        .min(usize::from(pkt_len).saturating_sub(2))
        .min(MAX_WIRE_PAYLOAD);
    let mut out = [0u8; MAX_WIRE_PAYLOAD];
    out[..payload_len].copy_from_slice(&bytes[2..2 + payload_len]);
    Some((hdr, payload_len as u8, out))
}

/// Sleeps cooperatively (when `time-driver` is enabled and >1.5 ms remains)
/// then aligns precisely to `target_us` on the 22-bit `fine_time()` clock.
async fn wait_until_fine_time(target_us: u32) {
    let now = fine_time();
    let rem = fine_delta(target_us, now);
    // If `target_us` is already in the past (wrapped past half-period), return immediately.
    if rem == 0 || rem > (1 << 21) {
        return;
    }
    #[cfg(feature = "time-driver")]
    if rem > 1_500 {
        embassy_time::Timer::after(embassy_time::Duration::from_micros(u64::from(rem - 1_000))).await;
    }
    loop {
        let cur = fine_time();
        let left = fine_delta(target_us, cur);
        if left == 0 || left > (1 << 21) {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sca_ppm_and_window_widening_follow_ble_spec() {
        assert_eq!(central_sca_ppm(0), 500);
        assert_eq!(central_sca_ppm(7), 20);
        // 100 ms interval with 500 + 500 = 1000 ppm -> 100 µs + 16 µs = 116 µs
        assert_eq!(window_widening_us(100_000, 1_000), 116);
    }

    #[test]
    fn first_window_timing_clamps_to_ble_spec_limits() {
        // win_offset=0, win_size=2 (2.5ms), interval=24 (30ms)
        let (off, win) = first_window_timing(0, 2, 24);
        assert_eq!(off, 1_250);
        assert_eq!(win, 3_000);

        // win_size larger than 10 ms caps at 10 ms
        let (off2, win2) = first_window_timing(4, 12, 80);
        assert_eq!(off2, 1_250 + 4 * 1_250);
        assert_eq!(win2, 10_000);
    }

    #[test]
    fn tx_queue_tracks_acl_and_local_terminate_acks() {
        let mut q = TxQueue::new();
        let mut s1 = TxSlot::empty();
        s1.llid = Llid::Start;
        s1.is_acl = true;
        s1.len = 3;
        q.push(s1).unwrap();

        let mut s2 = TxSlot::empty();
        s2.llid = Llid::Control;
        s2.is_acl = false;
        s2.is_local_terminate = true;
        s2.len = 2;
        q.push(s2).unwrap();

        assert_eq!(q.len(), 2);
        assert_eq!(q.pop_acked(1), (1, false));
        assert_eq!(q.len(), 1);
        assert_eq!(q.pop_acked(1), (0, true));
        assert_eq!(q.len(), 0);
    }

    #[test]
    fn peripheral_conn_queues_acl_and_rejects_oversize() {
        let ind = ll::ConnectInd {
            init_addr: [1; 6],
            init_random: false,
            adv_addr: [2; 6],
            adv_random: true,
            ch_sel_2: true,
            access_address: 0x5065_5DAB,
            crc_init: 0x12_3456,
            win_size: 2,
            win_offset: 2,
            interval: 24,
            latency: 0,
            timeout: 100,
            channel_map: ll::ChannelMap::all(),
            hop: 7,
            sca: 0,
        };
        let mut conn = PeripheralConn::new(&ind, 1_000).unwrap();
        assert_eq!(conn.tx_free_slots(), TX_QUEUE_DEPTH);
        assert_eq!(conn.queue_acl(Llid::Start, &[0u8; 252]), Err(ConnError::PayloadTooLong));
        for _ in 0..TX_QUEUE_DEPTH {
            conn.queue_acl(Llid::Start, &[1, 2, 3, 4]).unwrap();
        }
        assert_eq!(conn.queue_acl(Llid::Start, &[5]), Err(ConnError::TxQueueFull));
    }

    #[test]
    fn peripheral_conn_completes_aes_ccm_handshake_and_encrypted_acl_roundtrip() {
        let ind = ll::ConnectInd {
            init_addr: [1; 6],
            init_random: false,
            adv_addr: [2; 6],
            adv_random: true,
            ch_sel_2: true,
            access_address: 0x5065_5DAB,
            crc_init: 0x12_3456,
            win_size: 2,
            win_offset: 2,
            interval: 24,
            latency: 0,
            timeout: 100,
            channel_map: ll::ChannelMap::all(),
            hop: 7,
            sca: 0,
        };
        let mut conn = PeripheralConn::new(&ind, 1_000).unwrap();
        let mut aes = super::super::ccm::test_aes::encrypt_block;
        let ltk_le = [
            0x10, 0x21, 0x32, 0x43, 0x54, 0x65, 0x76, 0x87, 0x98, 0xA9, 0xBA, 0xCB, 0xDC, 0xED, 0xFE, 0x0F,
        ];
        let skd_m = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
        let iv_m = [0xAA, 0xBB, 0xCC, 0xDD];

        // 1. Central sends plaintext LL_ENC_REQ.
        let mut enc_req = [0u8; 23];
        let n = LlControlPdu::EncReq {
            rand: [1, 2, 3, 4, 5, 6, 7, 8],
            ediv: 0x1234,
            skd_m,
            iv_m,
        }
        .encode(&mut enc_req)
        .unwrap();
        let hdr_ctrl = DataHeader {
            llid: Llid::Control,
            nesn: false,
            sn: false,
            md: false,
            len: n as u8,
        };
        let (acl, ev) = conn.process_rx_pdu(hdr_ctrl, &enc_req[..n], Some(&mut aes)).unwrap();
        assert!(acl.is_none());
        assert_eq!(
            ev,
            Some(EncEvent::LtkRequest {
                rand: [1, 2, 3, 4, 5, 6, 7, 8],
                ediv: 0x1234,
            })
        );

        // Peripheral queued plaintext LL_ENC_RSP(SKDs, IVs).
        let rsp_slot = *conn.tx_queue.get(0).unwrap();
        assert!(rsp_slot.force_plain);
        let LlControlPdu::EncRsp { skd_s, iv_s } =
            LlControlPdu::parse(&rsp_slot.data[..usize::from(rsp_slot.len)]).unwrap()
        else {
            panic!("expected LL_ENC_RSP");
        };
        conn.tx_queue.pop_acked(1);

        // 2. Host supplies LTK -> Peripheral queues plaintext LL_START_ENC_REQ.
        conn.supply_ltk(&mut aes, &ltk_le).unwrap();
        let start_req = *conn.tx_queue.get(0).unwrap();
        assert!(start_req.force_plain);
        assert_eq!(
            LlControlPdu::parse(&start_req.data[..usize::from(start_req.len)]).unwrap(),
            LlControlPdu::StartEncReq
        );
        conn.tx_queue.pop_acked(1);

        // 3. Central derives matching BleCcm and sends encrypted LL_START_ENC_RSP.
        let mut central_ccm = BleCcm::new(&mut aes, &ltk_le, &skd_m, &skd_s, &iv_m, &iv_s, false);
        let mut ct = [0u8; 64];
        let cn = central_ccm
            .encrypt_pdu(&mut aes, Llid::Control as u8, &[0x06], &mut ct)
            .unwrap();
        let (_, ev2) = conn
            .process_rx_pdu(
                DataHeader {
                    llid: Llid::Control,
                    nesn: false,
                    sn: false,
                    md: false,
                    len: cn as u8,
                },
                &ct[..cn],
                Some(&mut aes),
            )
            .unwrap();
        assert_eq!(ev2, Some(EncEvent::EncryptionChanged(true)));
        assert!(conn.is_encrypted());

        // Peripheral's LL_START_ENC_RSP gets encrypted in place once and central decrypts it!
        {
            let ccm = conn.ccm.as_mut().unwrap();
            let slot = conn.tx_queue.get_mut(0).unwrap();
            slot.encrypt_in_place(ccm, &mut aes);
            // Calling encrypt_in_place again (retransmission) is a no-op!
            let ct_before = slot.data[..usize::from(slot.len)].to_vec();
            slot.encrypt_in_place(ccm, &mut aes);
            assert_eq!(&slot.data[..usize::from(slot.len)], ct_before.as_slice());

            let mut pt = [0u8; 64];
            let pn = central_ccm
                .decrypt_pdu(&mut aes, slot.llid as u8, &slot.data[..usize::from(slot.len)], &mut pt)
                .unwrap();
            assert_eq!(LlControlPdu::parse(&pt[..pn]).unwrap(), LlControlPdu::StartEncRsp);
        }
        conn.tx_queue.pop_acked(1);

        // 4. Encrypted ACL data roundtrip Central -> Peripheral.
        let msg = b"\x04\x00\x04\x00\x02\x17\x00";
        let cn2 = central_ccm
            .encrypt_pdu(&mut aes, Llid::Start as u8, msg, &mut ct)
            .unwrap();
        let (acl_rx, _) = conn
            .process_rx_pdu(
                DataHeader {
                    llid: Llid::Start,
                    nesn: true,
                    sn: true,
                    md: false,
                    len: cn2 as u8,
                },
                &ct[..cn2],
                Some(&mut aes),
            )
            .unwrap();
        assert_eq!(acl_rx.unwrap().payload(), msg);

        // 5. Tampered ciphertext triggers ConnError::MicFailure.
        ct[0] ^= 0xFF;
        assert_eq!(
            conn.process_rx_pdu(
                DataHeader {
                    llid: Llid::Start,
                    nesn: false,
                    sn: false,
                    md: false,
                    len: cn2 as u8,
                },
                &ct[..cn2],
                Some(&mut aes),
            )
            .unwrap_err(),
            ConnError::MicFailure
        );
    }

    #[test]
    fn phy_update_instant_switches_connection_to_2m_phy() {
        let ind = ll::ConnectInd {
            init_addr: [1; 6],
            init_random: false,
            adv_addr: [2; 6],
            adv_random: true,
            ch_sel_2: true,
            access_address: 0x5065_5DAB,
            crc_init: 0x12_3456,
            win_size: 2,
            win_offset: 2,
            interval: 24,
            latency: 0,
            timeout: 100,
            channel_map: ll::ChannelMap::all(),
            hop: 7,
            sca: 0,
        };
        let mut conn = PeripheralConn::new(&ind, 1_000).unwrap();
        assert_eq!(conn.active_phy(), (BlePhy::Le1M, BlePhy::Le1M));

        let mut buf = [0u8; 16];
        let n = LlControlPdu::PhyReq {
            tx_phys: 0x02,
            rx_phys: 0x02,
        }
        .encode(&mut buf)
        .unwrap();
        let hdr = DataHeader {
            llid: Llid::Control,
            nesn: false,
            sn: false,
            md: false,
            len: n as u8,
        };
        conn.process_rx_pdu::<fn(&[u8; 16], &[u8; 16]) -> [u8; 16]>(hdr, &buf[..n], None)
            .unwrap();
        let rsp = *conn.tx_queue.get(0).unwrap();
        assert_eq!(
            LlControlPdu::parse(&rsp.data[..usize::from(rsp.len)]).unwrap(),
            LlControlPdu::PhyRsp {
                tx_phys: 0x07,
                rx_phys: 0x07,
            }
        );

        let n2 = LlControlPdu::PhyUpdateInd {
            m_to_s_phy: 0x02,
            s_to_m_phy: 0x02,
            instant: 2,
        }
        .encode(&mut buf)
        .unwrap();
        conn.process_rx_pdu::<fn(&[u8; 16], &[u8; 16]) -> [u8; 16]>(hdr, &buf[..n2], None)
            .unwrap();

        conn.state.step_event(); // event 0
        assert_eq!(conn.active_phy(), (BlePhy::Le1M, BlePhy::Le1M));
        conn.state.step_event(); // event 1
        assert_eq!(conn.active_phy(), (BlePhy::Le1M, BlePhy::Le1M));
        conn.state.step_event(); // event 2 == instant!
        assert_eq!(conn.active_phy(), (BlePhy::Le2M, BlePhy::Le2M));
        assert_eq!(conn.state.phy_updated_this_event, Some((BlePhy::Le2M, BlePhy::Le2M)));
    }

    #[test]
    fn central_and_peripheral_complete_encryption_key_refresh_acl_and_phy_update() {
        let ind = ll::ConnectInd {
            init_addr: [0x11; 6],
            init_random: true,
            adv_addr: [0x22; 6],
            adv_random: true,
            ch_sel_2: true,
            access_address: ll::generate_access_address(0xCAFE_BABE),
            crc_init: 0x55_AA33,
            win_size: 2,
            win_offset: 2,
            interval: 24,
            latency: 0,
            timeout: 100,
            channel_map: ll::ChannelMap::all(),
            hop: 7,
            sca: 0,
        };
        let mut central = CentralConn::new(&ind, 500).unwrap();
        let mut periph = PeripheralConn::new(&ind, 500).unwrap();
        let mut aes: fn(&[u8; 16], &[u8; 16]) -> [u8; 16] = super::super::ccm::test_aes::encrypt_block;
        let ltk1 = [0x42; 16];
        let ltk2 = [0x84; 16];

        let pump = |c: &mut CentralConn,
                    p: &mut PeripheralConn,
                    aes: &mut fn(&[u8; 16], &[u8; 16]) -> [u8; 16],
                    active_ltk: &[u8; 16]|
         -> (Option<EncEvent>, Option<EncEvent>, Option<RxDataPdu>, Option<RxDataPdu>) {
            let (mut c_ev, mut p_ev, mut c_rx, mut p_rx) = (None, None, None, None);
            for _ in 0..16 {
                let mut moved = false;
                if let Some((hdr, len, data, _, _)) = c.take_next_tx_wire(Some(aes)) {
                    moved = true;
                    let (acl, ev) = p.deliver_rx_wire(hdr, &data[..usize::from(len)], Some(aes)).unwrap();
                    if acl.is_some() {
                        p_rx = acl;
                    }
                    if let Some(e) = ev {
                        if matches!(e, EncEvent::LtkRequest { .. }) {
                            p.supply_ltk(aes, active_ltk).unwrap();
                        } else {
                            p_ev = Some(e);
                        }
                    }
                }
                if let Some((hdr, len, data, _, _)) = p.take_next_tx_wire(Some(aes)) {
                    moved = true;
                    let (acl, ev) = c.deliver_rx_wire(hdr, &data[..usize::from(len)], Some(aes)).unwrap();
                    if acl.is_some() {
                        c_rx = acl;
                    }
                    if ev.is_some() {
                        c_ev = ev;
                    }
                }
                if !moved {
                    break;
                }
            }
            (c_ev, p_ev, c_rx, p_rx)
        };

        // 1. Initial encryption start (Central -> Peripheral)
        central.start_encryption(&ltk1, [0; 8], 0).unwrap();
        let (c_ev, p_ev, _, _) = pump(&mut central, &mut periph, &mut aes, &ltk1);
        assert_eq!(c_ev, Some(EncEvent::EncryptionChanged(true)));
        assert_eq!(p_ev, Some(EncEvent::EncryptionChanged(true)));
        assert!(central.is_encrypted());
        assert!(periph.is_encrypted());

        // 2. Bidirectional encrypted ACL data
        central.queue_acl(Llid::Start, b"hello-periph").unwrap();
        periph.queue_acl(Llid::Start, b"hello-central").unwrap();
        let (_, _, c_rx, p_rx) = pump(&mut central, &mut periph, &mut aes, &ltk1);
        assert_eq!(p_rx.unwrap().payload(), b"hello-periph");
        assert_eq!(c_rx.unwrap().payload(), b"hello-central");

        // 3. Key refresh (LL_PAUSE_ENC_REQ -> LL_PAUSE_ENC_RSP -> LL_ENC_REQ -> encrypted again)
        central.start_encryption(&ltk2, [1; 8], 0x1234).unwrap();
        let (c_ev, p_ev, _, _) = pump(&mut central, &mut periph, &mut aes, &ltk2);
        assert_eq!(c_ev, Some(EncEvent::KeyRefreshed));
        assert_eq!(p_ev, Some(EncEvent::KeyRefreshed));

        // 4. Central-initiated PHY update to 2M over encrypted link!
        central.request_phy(0x02, 0x02).unwrap();
        let _ = pump(&mut central, &mut periph, &mut aes, &ltk2);
        for _ in 0..7 {
            central.state.step_event();
            periph.state.step_event();
        }
        assert_eq!(central.active_phy(), (BlePhy::Le2M, BlePhy::Le2M));
        assert_eq!(periph.active_phy(), (BlePhy::Le2M, BlePhy::Le2M));
    }
}
