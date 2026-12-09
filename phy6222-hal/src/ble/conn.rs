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

use super::ll::{self, ConnectionState, DataHeader, LlControlPdu, Llid, VersionInfo};
use super::{Async, BLE_IRQ, BleRadio, LIRQ_COK, LIRQ_MD, LIRQ_RD, wait_bb_irq};
use crate::radio::{apply_channel_regs_for, bbll_stop};
use crate::rom::*;
use crate::sys::{self, fine_delta, fine_time};
use core::ptr::write_volatile;
use embassy_hal_internal::drop::OnDrop;

const LL_HW_TFIFO: *mut u32 = 0x4003_1400 as *mut u32;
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

/// Maximum BLE 4.2/5.0 data channel payload length in bytes.
pub const MAX_DATA_PAYLOAD: usize = 251;
/// Number of queued outgoing data PDUs held by [`PeripheralConn`].
pub const TX_QUEUE_DEPTH: usize = 4;
/// Maximum non-empty ACL data PDUs returned from a single connection event.
pub const MAX_RX_PER_EVENT: usize = 4;

/// Default Link Layer feature bitmask advertised in `LL_FEATURE_RSP`:
/// LE Data Packet Length Extension (bit 5) + Channel Selection Algorithm #2 (bit 14).
pub const DEFAULT_LL_FEATURES: u64 = (1 << 5) | (1 << 14);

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
    len: u8,
    data: [u8; MAX_DATA_PAYLOAD],
}

impl TxSlot {
    const fn empty() -> Self {
        Self {
            llid: Llid::ContinueOrEmpty,
            is_acl: false,
            is_local_terminate: false,
            len: 0,
            data: [0u8; MAX_DATA_PAYLOAD],
        }
    }

    fn write_to_tfifo(&self) {
        let mut wire = [0u8; MAX_DATA_PAYLOAD + 2];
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

/// Real-time BLE 1M Peripheral connection runner.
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
}

impl PeripheralConn {
    /// Creates a new peripheral connection from a received [`ll::ConnectInd`]
    /// and the `fine_time()` timestamp (`rx_time_us`) captured when `CONNECT_IND`
    /// finished arriving.
    pub fn new(ind: &ll::ConnectInd, rx_time_us: u32) -> Result<Self, ConnError> {
        let state = ConnectionState::from_connect_ind(ind, true).map_err(ConnError::InvalidParams)?;
        let (first_offset_us, _) = first_window_timing(ind.win_offset, ind.win_size, ind.interval);
        let next_due_us = rx_time_us.wrapping_add(first_offset_us.saturating_sub(RX_LEAD_US)) & FINE_TIME_MASK;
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
        })
    }

    /// Returns a reference to the underlying Link Layer [`ConnectionState`].
    pub const fn state(&self) -> &ConnectionState {
        &self.state
    }

    /// Sets the `LL_VERSION_IND` identity advertised to the peer.
    pub fn set_local_version(&mut self, version: VersionInfo) {
        self.local_version = version;
    }

    /// Sets the 64-bit LE feature mask advertised in `LL_FEATURE_RSP`.
    pub fn set_local_features(&mut self, features: u64) {
        self.local_features = features;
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
        self.queue_control(&LlControlPdu::TerminateInd { error_code: reason }, true)
    }

    fn queue_control(&mut self, pdu: &LlControlPdu, is_local_terminate: bool) -> Result<(), ConnError> {
        let mut slot = TxSlot::empty();
        slot.llid = Llid::Control;
        slot.is_acl = false;
        slot.is_local_terminate = is_local_terminate;
        let len = pdu.encode(&mut slot.data).map_err(ConnError::InvalidParams)?;
        slot.len = len as u8;
        self.tx_queue.push(slot)
    }

    /// Waits for the next scheduled connection event anchor, runs a hardware
    /// `RTLP` RX/TX exchange on the selected BLE data channel, updates anchor
    /// timing and LL control state, and returns any received ACL fragments.
    pub async fn run_event(&mut self, radio: &mut BleRadio<'_, Async>) -> Result<ConnEvent, ConnError> {
        if let Some(reason) = self.state.terminated_reason {
            return Err(ConnError::Terminated(reason));
        }

        let event_counter = self.state.event_counter;
        let (ble_ch, rf_ch) = self.state.step_event();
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
        radio.configure_ble1m_base();
        BLE_IRQ.clear();

        let _cleanup = OnDrop::new(|| {
            bbll_stop();
            unsafe {
                ll_hw_set_irq(0);
                ll_hw_clr_irq();
            }
            BLE_IRQ.clear();
        });

        let (tx_num, rd_cnt_ini) = unsafe {
            set_crc_seed(self.state.crc_init);
            set_access_address(self.state.access_address);
            apply_channel_regs_for(rf_ch);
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
        let to_read = usize::from(rx_rec).min(MAX_RX_PER_EVENT * 2);
        for _ in 0..to_read {
            let Some((hdr, len, buf)) = read_data_rfifo_pkt() else {
                break;
            };
            let payload = &buf[..usize::from(len)];
            match hdr.llid {
                Llid::Control => {
                    if let Ok(ctrl) = LlControlPdu::parse(payload)
                        && let Some(rsp) = self
                            .state
                            .handle_control_pdu(&ctrl, self.local_version, self.local_features)
                    {
                        let _ = self.queue_control(&rsp, false);
                    }
                }
                Llid::Start | Llid::ContinueOrEmpty => {
                    if len > 0 && rx_count < MAX_RX_PER_EVENT {
                        rx_pdus[rx_count] = Some(RxDataPdu {
                            llid: hdr.llid,
                            len,
                            data: buf,
                        });
                        rx_count += 1;
                    }
                }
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
            rx_pdus,
            rx_count,
        })
    }
}

fn read_data_rfifo_pkt() -> Option<(DataHeader, u8, [u8; MAX_DATA_PAYLOAD])> {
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
        .min(MAX_DATA_PAYLOAD);
    let mut out = [0u8; MAX_DATA_PAYLOAD];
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
}
