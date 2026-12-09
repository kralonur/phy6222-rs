//! IEEE 802.15.4 radio (2.4 GHz O-QPSK, 250 kbit/s) on the BLE baseband.
//!
//! The radio receives continuously. Frames addressed to us (see
//! [`Radio::set_filter`]) are acknowledged from the baseband interrupt, within
//! the 864 us Imm-ACK window regardless of what the executor is doing, and
//! queued for [`Radio::receive`]. [`Radio::transmit`] does unslotted CSMA
//! backoff, receives the Imm-ACK by hardware turnaround, and after an ACK
//! with Frame Pending waits for the indirect frame (see there).
//!
//! The calibration and packet engine helpers live in the mask ROM.
//!
//! ```ignore
//! bind_interrupts!(struct Irqs { BB => radio::InterruptHandler; });
//!
//! let mut radio = Radio::new(p.RADIO, Irqs, radio::Config::default());
//! radio.set_filter(0x1234, None, &ext_addr);
//! let frame = radio.receive().await;
//! ```

use crate::interrupt::typelevel::Binding;
use crate::interrupt::{InterruptExt, Priority};
use crate::pac;
use crate::rom::*;
use crate::sys::{self, fine_delta, fine_time};
use crate::{Peri, peripherals};
use core::cell::UnsafeCell;
use core::future::poll_fn;
use core::marker::PhantomData;
use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::{
    AtomicBool, AtomicU8, AtomicU16, AtomicU32,
    Ordering::{Acquire, Relaxed, Release},
};
use core::task::Poll;
use embassy_sync::waitqueue::CriticalSectionWaker;

/// Highest TX power setting (about +10 dBm).
pub const TX_POWER_MAX: u8 = 0x3f;
const PKT_FMT_ZIGBEE: u8 = 0;
const LIRQ_MD: u32 = 0x0001;
const LIRQ_CERR: u32 = 0x0002;
const LIRQ_TD: u32 = 0x0100;
const LIRQ_COK: u32 = 0x0400;
const ZERO_SEED: [u8; 16] = [0; 16];

const IRQ: crate::interrupt::Interrupt = crate::interrupt::Interrupt::BB;

fn irq_disable() {
    IRQ.disable()
}

fn irq_enable() {
    unsafe { IRQ.enable() }
}

// ---- statistics ----

macro_rules! stats {
    ($($(#[$doc:meta])* $name:ident,)*) => {
        /// Radio counters since [`Radio::new`], from [`Radio::stats`].
        #[derive(Clone, Copy, Debug, Default)]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        #[non_exhaustive]
        pub struct Stats {
            $($(#[$doc])* pub $name: u32,)*
        }

        struct Counters {
            $($name: AtomicU32,)*
        }

        static STATS: Counters = Counters { $($name: AtomicU32::new(0),)* };

        impl Counters {
            fn snapshot(&self) -> Stats {
                Stats { $($name: self.$name.load(Relaxed),)* }
            }

            fn reset(&self) {
                $(self.$name.store(0, Relaxed);)*
                self.foff_min.store(u32::MAX, Relaxed);
            }
        }
    };
}

stats! {
    /// Frames received with a good CRC.
    rx_ok,
    /// Frames received with a bad CRC.
    rx_cerr,
    /// Good frames addressed to us (queued unless the queue was full).
    rx_for_us,
    /// Imm-ACKs sent.
    ack_tx,
    /// Frames transmitted (and acknowledged, if requested).
    tx_ok,
    /// Imm-ACKs received.
    tx_ack_ok,
    /// Imm-ACKs received with Frame Pending.
    tx_ack_fp,
    /// Transmissions that failed after all retries.
    tx_fail,
    /// Frames ACKed but dropped: receive queue full.
    rx_full,
    /// Frame Pending ACK, but no frame within 30 ms.
    fp_timeout,
    /// Same MAC sequence number twice in a row: our ACK was missed.
    rx_dup,
    /// Worst RX done -> Imm-ACK start, us.
    ack_us_max,
    /// Indirect frames that arrived after a Frame Pending ACK.
    fp_ok,
    /// Worst Frame Pending ACK -> indirect frame, us.
    fp_delay_max,
    /// CRC errors seen during Frame Pending waits that timed out.
    fp_to_cerr,
    /// Good frames not for us during Frame Pending waits that timed out.
    fp_to_other,
    /// Lowest RX frequency offset of frames for us (kHz + 512).
    foff_min,
    /// Highest RX frequency offset of frames for us (kHz + 512).
    foff_max,
    /// Worst TX done -> RX re-armed, us.
    rearm_us_max,
    /// Frames found by polling during Frame Pending waits (interrupt missed).
    poll_hits,
}

// thumbv6m has no atomic read-modify-write; IRQ/thread races only affect
// the statistics.
fn inc(a: &AtomicU32) {
    a.store(a.load(Relaxed).wrapping_add(1), Relaxed);
}

fn add(a: &AtomicU32, v: u32) {
    a.store(a.load(Relaxed).wrapping_add(v), Relaxed);
}

fn max(a: &AtomicU32, v: u32) {
    if v > a.load(Relaxed) {
        a.store(v, Relaxed);
    }
}

fn get(a: &AtomicU32) -> u32 {
    a.load(Relaxed)
}

// ---- state ----

/// 1 while continuous RX is armed: the BB interrupt owns the radio then.
static SRX_ON: AtomicBool = AtomicBool::new(false);
static RF_CHN: AtomicU8 = AtomicU8::new(25); // 2400 + rf_chn MHz
static RNG: AtomicU32 = AtomicU32::new(0x5A3C_9617);
static LAST_SEQ: AtomicU8 = AtomicU8::new(0xFF);

/// Our addresses, mirrored here so the interrupt never touches the caller's
/// state.
static F_PAN: AtomicU16 = AtomicU16::new(0);
/// Short address, or 0xFFFF for none (broadcast is always accepted).
static F_SHORT: AtomicU16 = AtomicU16::new(0xFFFF);
static F_EXT: [AtomicU8; 8] = [const { AtomicU8::new(0) }; 8];

fn set_filter(pan: u16, short: Option<u16>, ext: &[u8; 8]) {
    F_PAN.store(pan, Relaxed);
    F_SHORT.store(short.unwrap_or(0xFFFF), Relaxed);
    for (f, &b) in F_EXT.iter().zip(ext) {
        f.store(b, Relaxed);
    }
}

/// Data frame addressed to our PAN and short/extended address (or
/// broadcast). Rejects frames with header IEs or a suppressed sequence.
fn for_us(f: &[u8]) -> bool {
    if f.len() < 5 {
        return false;
    }
    let fcf = u16::from_le_bytes([f[0], f[1]]);
    let (frame_type, version, dst_mode) = (fcf & 7, (fcf >> 12) & 3, (fcf >> 10) & 3);
    if frame_type != 1 || (version >= 2 && fcf & 0x0100 != 0) || fcf & 0x0200 != 0 {
        return false;
    }
    let dst_pan = u16::from_le_bytes([f[3], f[4]]);
    if dst_pan != F_PAN.load(Relaxed) && dst_pan != 0xFFFF {
        return false;
    }
    match dst_mode {
        2 => f.get(5..7).is_some_and(|a| {
            let a = u16::from_le_bytes([a[0], a[1]]);
            a == 0xFFFF || a == F_SHORT.load(Relaxed)
        }),
        // on air least significant byte first
        3 => f
            .get(5..13)
            .is_some_and(|a| a.iter().rev().zip(&F_EXT).all(|(&x, y)| x == y.load(Relaxed))),
        _ => false,
    }
}

// ---- RX queue: IRQ producer, single consumer ----

const FIFO_DEPTH: u8 = 8;

/// A received frame.
#[derive(Clone, Copy)]
pub struct Frame {
    len: u8,
    rssi: i8,
    buf: [u8; 127],
}

impl Frame {
    /// The MAC frame without the FCS.
    pub fn mpdu(&self) -> &[u8] {
        &self.buf[..usize::from(self.len)]
    }

    /// Signal strength, dBm.
    pub fn rssi(&self) -> i8 {
        self.rssi
    }
}

struct Fifo(UnsafeCell<[Frame; FIFO_DEPTH as usize]>);
// SAFETY: slot `head` is written only by the producer before publishing
// `head`; slot `tail` is read only by the consumer before releasing it.
unsafe impl Sync for Fifo {}
static FIFO: Fifo = Fifo(UnsafeCell::new(
    [Frame {
        len: 0,
        rssi: 0,
        buf: [0; 127],
    }; FIFO_DEPTH as usize],
));
static HEAD: AtomicU8 = AtomicU8::new(0);
static TAIL: AtomicU8 = AtomicU8::new(0);
static RX_WAKER: CriticalSectionWaker = CriticalSectionWaker::new();

fn push_rx(mpdu: &[u8], rssi: i8) {
    let head = HEAD.load(Relaxed);
    let next = (head + 1) % FIFO_DEPTH;
    if next == TAIL.load(Acquire) {
        inc(&STATS.rx_full);
        return;
    }
    let f = unsafe { &mut (*FIFO.0.get())[usize::from(head)] };
    f.len = mpdu.len() as u8;
    f.rssi = rssi;
    f.buf[..mpdu.len()].copy_from_slice(mpdu);
    HEAD.store(next, Release);
    RX_WAKER.wake();
}

fn try_receive() -> Option<Frame> {
    let tail = TAIL.load(Relaxed);
    if tail == HEAD.load(Acquire) {
        return None;
    }
    let f = unsafe { (*FIFO.0.get())[usize::from(tail)] };
    // Do not let the ISR reuse the slot until the complete frame has been copied.
    TAIL.store((tail + 1) % FIFO_DEPTH, Release);
    Some(f)
}

async fn receive() -> Frame {
    poll_fn(|cx| {
        RX_WAKER.register(cx.waker());
        match try_receive() {
            Some(f) => Poll::Ready(f),
            None => Poll::Pending,
        }
    })
    .await
}

// ---- radio control ----

fn prng_next() -> u32 {
    // Mix hardware fine time into xorshift32.
    let mut x = RNG.load(Relaxed) ^ fine_time();
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    let x = if x != 0 { x } else { 0xA5A5_5A5A };
    RNG.store(x, Relaxed);
    x
}

fn stir(v: u32) {
    RNG.store(RNG.load(Relaxed) ^ v, Relaxed);
}

fn random(buf: &mut [u8]) {
    for b in buf {
        *b = (prng_next() >> 16) as u8;
    }
}

fn ch154_to_rfchn(ch: u8) -> u8 {
    (ch.clamp(11, 26) - 11) * 5 + 5
}

pub(crate) fn bbll_stop() {
    pac::PCR.sw_reset2().modify(|w| w.set_bbll(false));
    pac::BB.tx_ctrl().write_value(0x140);
    pac::BB.pll_ctrl().write_value(0x0e);
    pac::BB.pll_ctrl().write_value(0);
    pac::PCR.sw_reset2().modify(|w| w.set_bbll(true));
}

fn apply_channel_regs() {
    apply_channel_regs_for(RF_CHN.load(Relaxed));
}

pub(crate) fn apply_channel_regs_for(chn: u8) {
    apply_channel_regs_for_phy(chn, false);
}

pub(crate) fn apply_channel_regs_for_phy(chn: u8, is_2m: bool) {
    if chn & 0x0F == 0 {
        // 16 MHz harmonic: plain channel, spur notch on
        pac::BB.rf_chn().write(|w| w.set_chn(chn));
        pac::BB.spur_ctrl().modify(|w| w.set_notch(3));
    } else {
        pac::BB.spur_ctrl().modify(|w| w.set_notch(0));
        let foff = unsafe { read_volatile(&raw const g_rfPhyFreqOffSet) };
        let (chn, f) = if foff >= 0 {
            (chn, foff as u8)
        } else {
            (chn - 1, (255 + i16::from(foff)) as u8)
        };
        pac::BB.rf_chn().write(|w| {
            w.set_chn(chn);
            w.set_foff(0, f);
            w.set_foff(1, f);
        });
    }
    let idx = u32::from(chn).clamp(2, 80);
    let (tp0_2m, tp1_2m) = unsafe {
        (
            read_volatile(&raw const g_rfPhyTpCal0_2Mbps),
            read_volatile(&raw const g_rfPhyTpCal1_2Mbps),
        )
    };
    let (tp0, tp1) = if is_2m && tp0_2m != 0 {
        (i32::from(tp0_2m), i32::from(tp1_2m))
    } else {
        unsafe {
            (
                i32::from(read_volatile(&raw const g_rfPhyTpCal0)),
                i32::from(read_volatile(&raw const g_rfPhyTpCal1)),
            )
        }
    };
    // RF_PHY_TPCAL_CALC, in C int arithmetic
    let n = ((idx - 2) >> 1) as i32;
    let tp = if tp0 > tp1 {
        ((tp0 << 5) - (tp0 - tp1) * n + 16) >> 5
    } else {
        tp0
    };
    pac::BB.tpcal().modify(|w| w.set_cal(tp as u8));
}

fn configure_zb_base() {
    unsafe {
        write_volatile(&raw mut g_rfPhyPktFmt, PKT_FMT_ZIGBEE);
        rf_phy_ini();
        rf_phy_set_txPower(read_volatile(&raw const g_rfPhyTxPower));
        ll_hw_set_timing(PKT_FMT_ZIGBEE);
    }
    apply_channel_regs();
    pac::BB.tx_ctrl().write_value(0x140); // TP modulation + PA ramp
    pac::BB.pkt_len().write_value(130); // max 802.15.4 PHR + margin
    unsafe {
        ll_hw_set_tfifo_space(0x200); // 512 words TX, 512 words RX
        ll_hw_set_irq(0); // polled mode
    }
}

fn arm_srx() {
    unsafe {
        ll_hw_rst_rfifo();
        pac::LL.rx_timeout_1st().write_value(30_000); // 30 ms RX window
        pac::LL.rx_timeout().write_value(30_000);
        ll_hw_set_srx();
        ll_hw_clr_irq();
        SRX_ON.store(true, Relaxed);
        ll_hw_set_irq(LIRQ_MD);
        ll_hw_trigger();
    }
}

fn send_imm_ack(seq: u8) {
    // PHR = 3-byte MPDU + 2-byte FCS; FCF: Imm-ACK, no Frame Pending
    let mut ack = [5u8, 0x02, 0x00, seq, 0, 0];
    unsafe {
        zigbee_crc16_gen(ack.as_ptr().add(1), 3, ZERO_SEED.as_ptr(), ack.as_mut_ptr().add(4));
        ll_hw_set_irq(0); // busy-waited below; arm_srx re-enables
        ll_hw_rst_tfifo();
        pac::LL.rd_cnt_last().write_value(0);
        pac::BB.tx_ctrl().write_value(0x140);
        ll_hw_write_tfifo(ack.as_ptr(), 6);
        ll_hw_set_stx();
        ll_hw_clr_irq();
        ll_hw_trigger();
        let t0 = fine_time();
        while ll_hw_get_irq_status() & LIRQ_MD == 0 {
            if fine_delta(fine_time(), t0) > 1500 {
                break;
            }
        }
        ll_hw_clr_irq();
    }
    inc(&STATS.ack_tx);
}

/// One finished RX window: ACK + queue a frame for us, then re-arm. Runs in
/// the BB interrupt so the Imm-ACK never waits for the main loop.
fn rx_service() {
    let irq = unsafe { ll_hw_get_irq_status() };
    if irq & LIRQ_MD == 0 {
        return;
    }
    if irq & LIRQ_COK == 0 {
        if irq & LIRQ_CERR != 0 {
            inc(&STATS.rx_cerr);
        }
        unsafe { ll_hw_clr_irq() };
        arm_srx();
        return;
    }
    let t_md = fine_time();
    let mut raw = [0u8; 136];
    let (mut len, mut f0, mut f1) = (0u16, 0u32, 0u32);
    let (mut rssi_u, mut foff, mut cs) = (0u8, 0u16, 0u8);
    unsafe {
        rf_phy_get_pktFoot(&mut rssi_u, &mut foff, &mut cs);
        stir((u32::from(rssi_u) << 8) ^ u32::from(foff) ^ fine_time());
        ll_hw_read_rfifo_zb(raw.as_mut_ptr(), &mut len, &mut f0, &mut f1);
        ll_hw_clr_irq();
    }
    inc(&STATS.rx_ok);

    // raw[0] = PHR (includes 2-byte FCS); raw[1..=phr] = PSDU
    let phr = raw[0];
    if len >= 6 && (5..=127).contains(&phr) && u16::from(phr) < len {
        let mpdu = &raw[1..usize::from(phr) - 1];
        if mpdu[0] & 0x07 != 2 && for_us(mpdu) {
            if mpdu[2] == LAST_SEQ.load(Relaxed) {
                inc(&STATS.rx_dup); // sender retried: our last ACK was missed
            }
            LAST_SEQ.store(mpdu[2], Relaxed);
            // Imm-ACK before queueing if ACK_REQ is set
            if mpdu[0] & 0x20 != 0 {
                max(&STATS.ack_us_max, fine_delta(fine_time(), t_md));
                send_imm_ack(mpdu[2]);
            }
            let foff = u32::from(foff);
            if foff < get(&STATS.foff_min) {
                STATS.foff_min.store(foff, Relaxed);
            }
            max(&STATS.foff_max, foff);
            inc(&STATS.rx_for_us);
            push_rx(mpdu, -(i32::from(rssi_u)) as i8);
        }
    }
    arm_srx();
}

/// Baseband interrupt handler; bind it with [`crate::bind_interrupts!`].
pub struct InterruptHandler {
    _private: (),
}

impl crate::interrupt::typelevel::Handler<crate::interrupt::typelevel::BB> for InterruptHandler {
    unsafe fn on_interrupt() {
        if !SRX_ON.load(Relaxed) {
            unsafe { ll_hw_set_irq(0) }; // TX owns the radio and polls it
            return;
        }
        rx_service();
    }
}

fn bb_irq_off() {
    irq_disable();
    SRX_ON.store(false, Relaxed);
    unsafe { ll_hw_set_irq(0) };
    IRQ.unpend();
}

fn bb_irq_on() {
    IRQ.unpend();
    irq_enable();
}

fn init(config: Config) {
    irq_disable();
    STATS.reset();
    HEAD.store(0, Relaxed);
    TAIL.store(0, Relaxed);

    set_phy_defaults();
    unsafe { write_volatile(&raw mut g_rfPhyTxPower, config.tx_power.min(TX_POWER_MAX)) };

    // Factory RF calibration: use the XTAL trim if programmed.
    sys::xtal16m_cap(sys::factory_xtal_cap().unwrap_or(0x09));
    sys::xtal16m_current(0x03);

    let chn = ch154_to_rfchn(config.channel);
    RF_CHN.store(chn, Relaxed);

    bbll_stop();
    unsafe {
        rf_phy_ana_cfg();
        rf_tpCal_cfg_avg(chn, 4);
        rf_rxDcoc_cfg(chn, 1, &raw mut g_rfPhyRxDcIQ);
    }
    configure_zb_base();
    IRQ.set_priority(Priority::P0); // the Imm-ACK is due within 864 us
    arm_srx();
    bb_irq_on();

    stir(unsafe { read_volatile(&raw const g_rfPhyRxDcIQ) } ^ fine_time());
}

/// Max TX power, 802.15.4 packet format, no frequency offset.
pub(crate) fn set_phy_defaults() {
    unsafe {
        write_volatile(&raw mut g_rfPhyTxPower, TX_POWER_MAX);
        write_volatile(&raw mut g_rfPhyPktFmt, PKT_FMT_ZIGBEE);
        write_volatile(&raw mut g_rfPhyFreqOffSet, 0);
    }
}

fn poll() {
    irq_disable();
    if SRX_ON.load(Relaxed) {
        rx_service();
    }
    irq_enable();
}

fn tx(mpdu: &[u8], ack_req: bool) -> i32 {
    let len = mpdu.len();

    // Drain any completed RX frame, then take the radio from the interrupt.
    irq_disable();
    if SRX_ON.load(Relaxed) {
        rx_service();
    }
    bb_irq_off();

    // PHR + MPDU + IEEE 802.15.4 CRC-16
    let mut pkt = [0u8; 132];
    pkt[0] = (len + 2) as u8;
    pkt[1..=len].copy_from_slice(mpdu);
    unsafe {
        zigbee_crc16_gen(
            pkt.as_ptr().add(1),
            len as i32,
            ZERO_SEED.as_ptr(),
            pkt.as_mut_ptr().add(1 + len),
        )
    };

    // Stop any active SRX window cleanly before TX.
    bbll_stop();
    configure_zb_base();

    let mut result = -1;
    for attempt in 0..if ack_req { 4 } else { 1 } {
        // Unslotted CSMA backoff jitter
        if attempt > 0 {
            sys::delay_us((prng_next() & 7) * 320 + 320);
        } else {
            let b = (prng_next() & 3) * 320;
            if b != 0 {
                sys::delay_us(b);
            }
        }

        unsafe {
            ll_hw_rst_tfifo();
            ll_hw_rst_rfifo();
            pac::LL.rd_cnt_last().write_value(0);
            pac::BB.tx_ctrl().write_value(0x140);
            ll_hw_write_tfifo(pkt.as_ptr(), (len + 3) as u16);
            if ack_req {
                pac::LL.rx_timeout_1st().write_value(3000); // 3 ms ACK receive window
                pac::LL.rx_timeout().write_value(3000);
                ll_hw_set_trx();
            } else {
                ll_hw_set_stx();
            }
            ll_hw_clr_irq();
            ll_hw_trigger();
        }

        let t0 = fine_time();
        let mut irq = 0;
        while fine_delta(fine_time(), t0) < 12_000 {
            irq = unsafe { ll_hw_get_irq_status() };
            if irq & LIRQ_MD != 0 {
                break;
            }
        }

        if !ack_req {
            unsafe { ll_hw_clr_irq() };
            if irq & (LIRQ_MD | LIRQ_TD) != 0 {
                inc(&STATS.tx_ok);
                result = 0;
                break;
            }
            bbll_stop();
            configure_zb_base();
            continue;
        }

        // Expect LIRQ_COK with a 5-byte Imm-ACK carrying our seq.
        if irq & LIRQ_MD != 0 && irq & LIRQ_COK != 0 {
            let mut rx = [0u8; 136];
            let (mut rlen, mut f0, mut f1) = (0u16, 0u32, 0u32);
            unsafe {
                ll_hw_read_rfifo_zb(rx.as_mut_ptr(), &mut rlen, &mut f0, &mut f1);
                ll_hw_clr_irq();
            }
            if rlen >= 6 && rx[0] == 5 && rx[1] & 0x07 == 2 && rx[3] == mpdu[2] {
                let fp = rx[1] & 0x10 != 0;
                inc(&STATS.tx_ok);
                inc(&STATS.tx_ack_ok);
                if fp {
                    inc(&STATS.tx_ack_fp);
                }
                result = i32::from(fp);
                break;
            }
            // A non-ACK frame while waiting for the ACK: retry.
        } else {
            unsafe { ll_hw_clr_irq() };
            if irq & LIRQ_MD == 0 {
                bbll_stop();
                configure_zb_base();
            }
        }
    }

    if result < 0 {
        inc(&STATS.tx_fail);
    }

    // Back to continuous SRX from a clean radio state: after TRX the link
    // layer may still be mid-sequence, so reset it like every other path.
    let t_rearm = fine_time();
    bbll_stop();
    configure_zb_base();
    arm_srx();
    bb_irq_on();
    max(&STATS.rearm_us_max, fine_delta(fine_time(), t_rearm));

    // Frame Pending: the indirect frame follows; an RCP border router needs a
    // host round trip first (often > 6 ms). Wait here so its Imm-ACK goes out
    // from the interrupt within the 864 us ACK window.
    if ack_req && result == 1 {
        let before = get(&STATS.rx_for_us);
        let (cerr0, ok0) = (get(&STATS.rx_cerr), get(&STATS.rx_ok));
        let t0 = fine_time();
        loop {
            let us = fine_delta(fine_time(), t0);
            if get(&STATS.rx_for_us) != before {
                inc(&STATS.fp_ok);
                max(&STATS.fp_delay_max, us);
                break;
            }
            // Backup for a lost BB interrupt: service the radio directly.
            irq_disable();
            if SRX_ON.load(Relaxed) && unsafe { ll_hw_get_irq_status() } & LIRQ_MD != 0 {
                inc(&STATS.poll_hits);
                rx_service();
            }
            irq_enable();
            if us >= 30_000 {
                inc(&STATS.fp_timeout);
                add(&STATS.fp_to_cerr, get(&STATS.rx_cerr).wrapping_sub(cerr0));
                add(&STATS.fp_to_other, get(&STATS.rx_ok).wrapping_sub(ok0));
                // Nothing came: like OpenThread's data poll timeout, report
                // "no data" so the next poll is not a fast one. Some parents
                // set Frame Pending on every ACK; otherwise we would poll
                // back-to-back forever. A late frame is still ACKed and
                // queued by the interrupt.
                result = 0;
                break;
            }
        }
    }
    result
}

/// Radio configuration.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Config {
    /// IEEE 802.15.4 channel, 11..=26 (clamped).
    pub channel: u8,
    /// TX power setting, 0..=[`TX_POWER_MAX`].
    pub tx_power: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            channel: 11,
            tx_power: TX_POWER_MAX,
        }
    }
}

/// Acknowledgement of a transmitted frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Ack {
    /// No ACK was requested.
    None,
    /// ACK received.
    Received,
    /// ACK received with Frame Pending, and the indirect frame followed.
    FramePending,
}

/// Transmit error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum TxError {
    /// The MPDU is not 3..=125 bytes.
    InvalidLength,
    /// No (matching) ACK after all retries, or the transmission timed out.
    NoAck,
}

/// IEEE 802.15.4 radio driver.
pub struct Radio<'d> {
    _p: PhantomData<&'d mut ()>,
}

impl<'d> Radio<'d> {
    /// Calibrates the radio for the configured channel and starts continuous
    /// receive. Also resets the statistics and the receive queue.
    pub fn new(
        _radio: Peri<'d, peripherals::RADIO>,
        _irq: impl Binding<crate::interrupt::typelevel::BB, InterruptHandler> + 'd,
        config: Config,
    ) -> Self {
        init(config);
        Self { _p: PhantomData }
    }

    /// Sets the addresses frames are acknowledged and queued for: our PAN,
    /// short address and extended address (most significant byte first).
    /// Broadcast frames to our PAN are always queued.
    pub fn set_filter(&mut self, pan: u16, short: Option<u16>, ext: &[u8; 8]) {
        // The ISR must see either the entire old address or the entire new one.
        critical_section::with(|_| set_filter(pan, short, ext))
    }

    /// Transmits an MPDU (without the FCS, which is appended). Blocks for the
    /// transmission, up to 3 retries if `ack_request`, and, after an ACK with
    /// Frame Pending, up to 30 ms for the indirect frame so its Imm-ACK goes
    /// out on time. If that frame does not come, the result is
    /// [`Ack::Received`], so a parent that always sets Frame Pending does not
    /// cause back-to-back polls.
    pub fn transmit(&mut self, mpdu: &[u8], ack_request: bool) -> Result<Ack, TxError> {
        if !(3..=125).contains(&mpdu.len()) {
            return Err(TxError::InvalidLength);
        }
        match tx(mpdu, ack_request) {
            0 if !ack_request => Ok(Ack::None),
            0 => Ok(Ack::Received),
            1 => Ok(Ack::FramePending),
            _ => Err(TxError::NoAck),
        }
    }

    /// Next queued frame, if any.
    pub fn try_receive(&mut self) -> Option<Frame> {
        try_receive()
    }

    /// Waits for the next frame addressed to us.
    pub async fn receive(&mut self) -> Frame {
        receive().await
    }

    /// Services the radio directly, as a backup for a lost interrupt.
    /// Normally a no-op.
    pub fn poll(&mut self) {
        poll()
    }

    /// Fills `buf` from a PRNG seeded with radio noise and timing. Fine for
    /// backoff and nonces' uniqueness, not for keys.
    pub fn random(&mut self, buf: &mut [u8]) {
        random(buf)
    }

    /// Counters since [`Radio::new`].
    pub fn stats(&self) -> Stats {
        STATS.snapshot()
    }
}

impl Drop for Radio<'_> {
    fn drop(&mut self) {
        bb_irq_off();
        bbll_stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receive_filter_checks_pan_and_both_address_forms() {
        set_filter(0x1234, Some(0x5678), &[1, 2, 3, 4, 5, 6, 7, 8]);
        let short = [1, 8, 0, 0x34, 0x12, 0x78, 0x56];
        assert!(for_us(&short));
        assert!(!for_us(&short[..6]));
        assert!(!for_us(&[1, 8, 0, 0x34, 0x12, 0, 0]));
        assert!(!for_us(&[1, 8, 0, 1, 2, 0x78, 0x56]));
        assert!(for_us(&[1, 8, 0, 0xff, 0xff, 0xff, 0xff]));
        assert!(for_us(&[1, 12, 0, 0x34, 0x12, 8, 7, 6, 5, 4, 3, 2, 1]));
    }
}
