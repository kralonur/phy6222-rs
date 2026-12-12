//! Voice / Audio capture (DMIC digital microphone & AMIC analog PGA microphone).
//!
//! Shares the `ADCC` peripheral block (`0x4005_0000`) and interrupt with
//! [`crate::adc::Adc`]; taking [`peripherals::ADCC`] guarantees compile-time
//! mutual exclusion. Samples arrive in a 512-sample (256-word) hardware
//! ping-pong buffer at `0x4005_0800..0x4005_0C00`, raising half-full (bit 8)
//! and full (bit 9) interrupts every [`HALF_WORDS`] 32-bit words (256 16-bit
//! samples in bypass mode).

use crate::gpio::{AnyPin, Pin, Pull, SealedPin};
use crate::interrupt::Priority;
use crate::interrupt::typelevel::{ADCC, Binding, Handler, Interrupt};
use crate::pac;
use crate::pac::iomux::vals::Fmux;
use crate::{Peri, peripherals, sys};
use core::cell::Cell;
use core::future::poll_fn;
use core::ptr::read_volatile;
use core::task::{Poll, Waker};
use critical_section::Mutex;

/// Hardware ping-pong voice SRAM base (`0x4005_0800`, first half: 128 words).
const VOICE_HALF0_BASE: usize = 0x4005_0800;
/// Second half of the ping-pong voice SRAM (`0x4005_0A00`, 128 words).
const VOICE_HALF1_BASE: usize = 0x4005_0A00;

/// Number of 32-bit words delivered per half-buffer interrupt (128 words = 512 bytes).
pub const HALF_WORDS: usize = 128;

const VOICE_HALF_BIT: u32 = 1 << 8;
const VOICE_FULL_BIT: u32 = 1 << 9;
const VOICE_IRQ_MASK: u32 = VOICE_HALF_BIT | VOICE_FULL_BIT;

/// Output encoding format for captured voice frames.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Encode {
    /// G.711 A-law.
    PcmA = 0,
    /// G.711 µ-law.
    PcmU = 1,
    /// Continuously Variable Slope Delta modulation.
    Cvsd = 2,
    /// Raw unencoded 16-bit PCM (bypass).
    #[default]
    Bypass = 3,
}

/// Output sample rate.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum SampleRate {
    /// 64 kHz.
    Rate64k = 0,
    /// 32 kHz.
    Rate32k = 1,
    /// 16 kHz.
    #[default]
    Rate16k = 2,
    /// 8 kHz.
    Rate8k = 3,
}

/// Hardware DC-blocking notch filter selection.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum NotchFilter {
    /// Bypassed.
    Bypass = 0,
    /// Filter 1 (SDK default).
    #[default]
    Notch1 = 1,
    /// Filter 2.
    Notch2 = 2,
    /// Filter 3.
    Notch3 = 3,
}

/// Digital microphone clock sampling edge / data polarity.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Polarity {
    /// Positive edge / non-inverted (SDK default).
    #[default]
    Positive = 0,
    /// Negative edge / inverted.
    Negative = 1,
}

/// Voice capture configuration.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Config {
    /// Output encoding format (default: [`Encode::Bypass`] 16-bit PCM).
    pub encode: Encode,
    /// Output sample rate (default: [`SampleRate::Rate16k`]).
    pub sample_rate: SampleRate,
    /// Notch filter setting (default: [`NotchFilter::Notch1`]).
    pub notch: NotchFilter,
    /// Data polarity (default: [`Polarity::Positive`]).
    pub polarity: Polarity,
    /// Digital voice processing gain (`0..=127`; SDK typical default: `40`).
    pub voice_gain: u8,
    /// AMIC programmable-gain amplifier setting (`0..=15`, bit 3 = 1st stage 5×/15×,
    /// bits 2..0 = 2nd stage gain). Ignored in DMIC mode.
    pub amic_gain: u8,
    /// Enable hardware auto-mute (default: `false`).
    pub auto_mute: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            encode: Encode::Bypass,
            sample_rate: SampleRate::Rate16k,
            notch: NotchFilter::Notch1,
            polarity: Polarity::Positive,
            voice_gain: 40,
            amic_gain: 0,
            auto_mute: false,
        }
    }
}

/// Which half of the hardware ping-pong voice SRAM holds the next ready frame.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ReadyHalf {
    /// First half (`0x4005_0800`, 128 words).
    First,
    /// Second half (`0x4005_0A00`, 128 words).
    Second,
}

/// Capture advanced past a frame before it could be safely consumed.
/// Discard the destination contents and retry for the next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Overrun;

struct VoiceIrqState {
    pending: Mutex<Cell<u8>>,
    waker: Mutex<Cell<Option<Waker>>>,
}

impl VoiceIrqState {
    const fn new() -> Self {
        Self {
            pending: Mutex::new(Cell::new(0)),
            waker: Mutex::new(Cell::new(None)),
        }
    }

    fn reset(&self) {
        let w = critical_section::with(|cs| {
            self.pending.borrow(cs).set(0);
            self.waker.borrow(cs).take()
        });
        drop(w);
    }

    fn notify(&self, bits: u8) {
        let w = critical_section::with(|cs| {
            let p = self.pending.borrow(cs);
            // Only the most recently completed half is stable. If another
            // event is pending, the producer has started overwriting it.
            p.set(if p.get() == 0 { bits } else { 3 });
            self.waker.borrow(cs).take()
        });
        if let Some(w) = w {
            w.wake();
        }
    }

    fn take_half(&self) -> Option<Result<ReadyHalf, Overrun>> {
        critical_section::with(|cs| Self::consume(self.pending.borrow(cs)))
    }

    fn consume(pending: &Cell<u8>) -> Option<Result<ReadyHalf, Overrun>> {
        match pending.replace(0) {
            0 => None,
            1 => Some(Ok(ReadyHalf::First)),
            2 => Some(Ok(ReadyHalf::Second)),
            _ => Some(Err(Overrun)),
        }
    }

    fn poll_half(&self, cx: &core::task::Context<'_>) -> Poll<Result<ReadyHalf, Overrun>> {
        critical_section::with(|cs| {
            if let Some(frame) = Self::consume(self.pending.borrow(cs)) {
                return Poll::Ready(frame);
            }
            let slot = self.waker.borrow(cs);
            slot.set(Some(match slot.take() {
                Some(old) if old.will_wake(cx.waker()) => old,
                _ => cx.waker().clone(),
            }));
            Poll::Pending
        })
    }
}

static IRQ_STATE: VoiceIrqState = VoiceIrqState::new();

/// Interrupt handler for `ADCC` when used in [`Voice`] mode. Bind with
/// [`crate::bind_interrupts!`].
pub struct InterruptHandler;

impl Handler<ADCC> for InterruptHandler {
    unsafe fn on_interrupt() {
        let st = pac::ADCC.intr_status().read();
        let mut bits = 0u8;
        if st & VOICE_HALF_BIT != 0 {
            pac::ADCC.intr_clear().write_value(VOICE_HALF_BIT);
            bits |= 1;
        }
        if st & VOICE_FULL_BIT != 0 {
            pac::ADCC.intr_clear().write_value(VOICE_FULL_BIT);
            bits |= 2;
        }
        if bits != 0 {
            IRQ_STATE.notify(bits);
        }
    }
}

/// Encodes `ADCC.control[0]` from mode and [`Config`], matching SDK `voice.c`.
pub(crate) const fn encode_control0(is_dmic: bool, cfg: Config) -> u32 {
    let mode = if is_dmic { 1u32 } else { 0u32 };
    let pol = (cfg.polarity as u32 & 1) << 1;
    let notch = (cfg.notch as u32 & 3) << 2;
    let rate = (cfg.sample_rate as u32 & 3) << 8;
    let enc = (cfg.encode as u32 & 3) << 12;
    let gain = ((cfg.voice_gain & 0x7F) as u32) << 16;
    mode | pol | notch | rate | enc | gain
}

/// Encodes the SDK default auto-mute registers (`control[1]`, `control[2]`,
/// `control[3]`).
pub(crate) const fn encode_amute_regs(auto_mute: bool) -> (u32, u32, u32) {
    // SDK defaults: gainMax=64, gainBwMax=6, gdut=9, gst2=0, gst1=1,
    // lvl2=55, lvl1=10, alvl=48, beta=3, winl=10.
    let ctl1 = (64u32 << 20) | (6u32 << 16) | (9u32 << 8) | 1u32;
    let off_bit = if auto_mute { 0u32 } else { 1u32 };
    let ctl2 = (55u32 << 20) | (10u32 << 8) | off_bit;
    let ctl3 = (48u32 << 8) | (3u32 << 4) | 10u32;
    (ctl1, ctl2, ctl3)
}

/// Voice / audio capture driver (DMIC or AMIC).
pub struct Voice<'d> {
    _adcc: Peri<'d, peripherals::ADCC>,
    is_dmic: bool,
    running: bool,
    pins: [Option<Peri<'d, AnyPin>>; 3],
}

impl<'d> Voice<'d> {
    /// Initializes digital microphone (DMIC) capture on `data_pin` (`FMUX_ADCC`)
    /// and `clk_pin` (`FMUX_CLK1P28M`). Call [`Self::start`] to begin streaming.
    pub fn new_dmic(
        adcc: Peri<'d, peripherals::ADCC>,
        _irq: impl Binding<ADCC, InterruptHandler> + 'd,
        data_pin: Peri<'d, impl Pin>,
        clk_pin: Peri<'d, impl Pin>,
        config: Config,
    ) -> Self {
        let data: Peri<'d, AnyPin> = data_pin.into();
        let clk: Peri<'d, AnyPin> = clk_pin.into();
        Self::init_hw(true, config);
        data.set_function(Fmux::ADCC);
        clk.set_function(Fmux::CLK1P28M);
        Self {
            _adcc: adcc,
            is_dmic: true,
            running: false,
            pins: [Some(data), Some(clk), None],
        }
    }

    /// Initializes analog microphone (AMIC) capture through the on-chip PGA on
    /// `P18` (`PGA+`), `P20` (`PGA-`), and `P15` (`MICBIAS`). Call [`Self::start`]
    /// to begin streaming.
    pub fn new_amic(
        adcc: Peri<'d, peripherals::ADCC>,
        _irq: impl Binding<ADCC, InterruptHandler> + 'd,
        pga_pos: Peri<'d, peripherals::P18>,
        pga_neg: Peri<'d, peripherals::P20>,
        mic_bias: Peri<'d, peripherals::P15>,
        config: Config,
    ) -> Self {
        let pos: Peri<'d, AnyPin> = pga_pos.into();
        let neg: Peri<'d, AnyPin> = pga_neg.into();
        let bias: Peri<'d, AnyPin> = mic_bias.into();
        Self::init_hw(false, config);
        pos.set_pull(Pull::None);
        neg.set_pull(Pull::None);
        bias.set_pull(Pull::None);
        bias.set_analog(true);
        Self {
            _adcc: adcc,
            is_dmic: false,
            running: false,
            pins: [Some(pos), Some(neg), Some(bias)],
        }
    }

    fn init_hw(is_dmic: bool, config: Config) {
        ADCC::disable();
        IRQ_STATE.reset();
        critical_section::with(|_| {
            pac::PCR.sw_clk().modify(|w| w.set_adcc(true));
            pac::PCR.sw_reset0().modify(|w| w.set_adcc(false));
            pac::PCR.sw_reset0().modify(|w| w.set_adcc(true));

            let aon = pac::AON;
            // Enable 1.28 MHz clock, 16 MHz XTAL output, DLL, 32 MHz ADC clock.
            aon.clksel().modify(|v| *v |= 1 << 6);
            aon.clkhf_ctl0().modify(|v| *v |= 1 << 18);
            aon.clkhf_ctl1()
                .modify(|v| *v = (*v | (1 << 7) | (1 << 13)) & !(1 << 21));
            aon.adc_ctl(4).modify(|v| *v |= 1 << 4); // manual mode

            if !is_dmic {
                // Connect ADC to PGA (ANA_CTL[7:5] = 0), set PGA gain in [22:19],
                // enable manual ADC clock = 320 kHz (ADC_CTL4[2:1] = 2, bit 0 = 1).
                let gain = u32::from(config.amic_gain & 0x0F) << 19;
                aon.ana_ctl()
                    .modify(|v| *v = (*v & !((0b111 << 5) | (0xF << 19))) | gain);
                aon.adc_ctl(4).modify(|v| *v = (*v & !(0b11 << 1)) | (2 << 1) | 1);
            }

            let adcc = pac::ADCC;
            adcc.enable().write_value(0);
            adcc.intr_mask().write_value(0);
            adcc.intr_clear().write_value(0x3FF);
            adcc.control(0).write_value(encode_control0(is_dmic, config));
            let (ctl1, ctl2, ctl3) = encode_amute_regs(config.auto_mute);
            adcc.control(1).write_value(ctl1);
            adcc.control(2).write_value(ctl2);
            adcc.control(3).write_value(ctl3);
        });
    }

    /// Starts audio capture and unmasks the half-full / full voice interrupts.
    pub fn start(&mut self) {
        if self.running {
            return;
        }
        IRQ_STATE.reset();
        critical_section::with(|_| {
            pac::PCR.sw_clk().modify(|w| w.set_adcc(true));
            if !self.is_dmic {
                // Power on PGA (16), ADC (3), analog LDO (0), MICBIAS (23).
                pac::AON
                    .ana_ctl()
                    .modify(|v| *v |= (1 << 16) | (1 << 3) | 1 | (1 << 23));
            }
            pac::ADCC.intr_clear().write_value(VOICE_IRQ_MASK);
            pac::ADCC.enable().modify(|v| *v |= 1);
            pac::ADCC.intr_mask().modify(|v| *v |= VOICE_IRQ_MASK);
        });
        ADCC::set_priority(Priority::P2);
        ADCC::unpend();
        unsafe { ADCC::enable() };
        self.running = true;
    }

    /// Stops audio capture and masks the voice interrupts.
    pub fn stop(&mut self) {
        if !self.running {
            return;
        }
        ADCC::disable();
        critical_section::with(|_| {
            pac::ADCC.intr_mask().modify(|v| *v &= !VOICE_IRQ_MASK);
            pac::ADCC.enable().modify(|v| *v &= !1);
            pac::ADCC.intr_clear().write_value(VOICE_IRQ_MASK);
            if !self.is_dmic {
                pac::AON
                    .ana_ctl()
                    .modify(|v| *v &= !((1 << 16) | (1 << 3) | 1 | (1 << 23)));
            }
        });
        IRQ_STATE.reset();
        self.running = false;
    }

    /// Reads the next 128-word (512-byte) half-buffer frame if one is ready.
    ///
    /// Returns `Ok(None)` if no interrupt has fired. On [`Overrun`], retry.
    pub fn try_read_frame(&mut self, dst: &mut [u32; HALF_WORDS]) -> Result<Option<ReadyHalf>, Overrun> {
        IRQ_STATE.take_half().map(|half| copy_half(half?, dst)).transpose()
    }

    /// Asynchronously waits for the next half-buffer interrupt and copies its
    /// [`HALF_WORDS`] 32-bit words (512 bytes) into `dst`.
    pub async fn read_frame_async(&mut self, dst: &mut [u32; HALF_WORDS]) -> Result<ReadyHalf, Overrun> {
        if !self.running {
            self.start();
        }
        let half = poll_fn(|cx| IRQ_STATE.poll_half(cx)).await?;
        copy_half(half, dst)
    }
}

fn copy_half(half: ReadyHalf, dst: &mut [u32; HALF_WORDS]) -> Result<ReadyHalf, Overrun> {
    let base = match half {
        ReadyHalf::First => VOICE_HALF0_BASE,
        ReadyHalf::Second => VOICE_HALF1_BASE,
    };
    for (i, slot) in dst.iter_mut().enumerate() {
        *slot = unsafe { read_volatile((base + i * 4) as *const u32) };
    }
    // An interrupt during the copy may have made this frame inconsistent.
    critical_section::with(|cs| {
        if IRQ_STATE.pending.borrow(cs).get() != 0
            || pac::ADCC.intr_status().read() & (VOICE_HALF_BIT | VOICE_FULL_BIT) != 0
        {
            Err(Overrun)
        } else {
            Ok(half)
        }
    })
}

impl Drop for Voice<'_> {
    fn drop(&mut self) {
        self.stop();
        critical_section::with(|_| {
            if sys::system_clock() != sys::SYS_CLK_DBL_32M {
                pac::AON.clkhf_ctl1().modify(|v| *v &= !(1 << 13));
            }
            pac::PCR.sw_reset0().modify(|w| w.set_adcc(false));
            pac::PCR.sw_reset0().modify(|w| w.set_adcc(true));
            pac::PCR.sw_clk().modify(|w| w.set_adcc(false));
        });
        for p in self.pins.iter().flatten() {
            p.set_analog(false);
            p.set_as_gpio();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::task::{Context, RawWaker, RawWakerVTable};

    #[test]
    fn control0_and_amute_bitfields_match_sdk() {
        let cfg = Config {
            encode: Encode::Bypass,
            sample_rate: SampleRate::Rate16k,
            notch: NotchFilter::Notch1,
            polarity: Polarity::Positive,
            voice_gain: 40,
            ..Config::default()
        };
        let ctl0 = encode_control0(true, cfg);
        assert_eq!(ctl0 & 1, 1); // DMIC
        assert_eq!((ctl0 >> 1) & 1, 0); // Positive polarity
        assert_eq!((ctl0 >> 2) & 3, 1); // Notch1
        assert_eq!((ctl0 >> 8) & 3, 2); // 16 kHz
        assert_eq!((ctl0 >> 12) & 3, 3); // Bypass
        assert_eq!((ctl0 >> 16) & 0x7F, 40);

        let (c1, c2_off, c3) = encode_amute_regs(false);
        let (_, c2_on, _) = encode_amute_regs(true);
        assert_eq!(c1, (64 << 20) | (6 << 16) | (9 << 8) | 1);
        assert_eq!(c2_off & 1, 1); // bit 0 = 1 disables auto-mute
        assert_eq!(c2_on & 1, 0); // bit 0 = 0 enables auto-mute
        assert_eq!(c3, (48 << 8) | (3 << 4) | 10);
    }

    #[test]
    fn ping_pong_irq_state_tracks_both_halves() {
        fn noop_waker() -> Waker {
            const VTABLE: RawWakerVTable = RawWakerVTable::new(|p| RawWaker::new(p, &VTABLE), |_| {}, |_| {}, |_| {});
            unsafe { Waker::from_raw(RawWaker::new(core::ptr::null(), &VTABLE)) }
        }
        let waker = noop_waker();
        let cx = Context::from_waker(&waker);

        let st = VoiceIrqState::new();
        assert_eq!(st.poll_half(&cx), Poll::Pending);
        st.notify(1);
        assert_eq!(st.poll_half(&cx), Poll::Ready(Ok(ReadyHalf::First)));
        assert_eq!(st.poll_half(&cx), Poll::Pending);
        st.notify(2);
        assert_eq!(st.poll_half(&cx), Poll::Ready(Ok(ReadyHalf::Second)));
        st.notify(3); // both halves pending
        assert_eq!(st.take_half(), Some(Err(Overrun)));
        st.notify(2);
        st.notify(1);
        assert_eq!(st.poll_half(&cx), Poll::Ready(Err(Overrun)));
        st.notify(2);
        assert_eq!(st.take_half(), Some(Ok(ReadyHalf::Second)));
        assert_eq!(st.take_half(), None);
    }
}
