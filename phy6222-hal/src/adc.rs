//! 12-bit SAR ADC: single-ended (6 pins + internal VDD) and differential
//! (3 pairs: `P23`/`P11`, `P14`/`P24`, `P20`/`P15`), one-shot.
//!
//! Analog inputs: P11, P23, P24, P14, P15, P20. A conversion fills 32 samples
//! in hardware; the first two are discarded and the rest averaged. Readings
//! in millivolts use the factory calibration at flash 0x1000 when present and
//! the vendor's per-pin attenuator gains (QFN32 package; TSOP16 differs by
//! under 1 %).
//!
//! The sequence follows THB2's battery measurement (`battery.c`) and the
//! vendor SDK `adc.c`.

use crate::gpio::{AnyPin, Pin, Pull, SealedPin};
use crate::interrupt::typelevel::{Binding, Interrupt};
use crate::{Peri, interrupt, pac, peripherals, sys};
use core::future::poll_fn;
use core::task::Poll;
use embassy_sync::waitqueue::AtomicWaker;

static WAKER: AtomicWaker = AtomicWaker::new();

/// Samples per conversion that are kept (32 minus 2 settling samples).
const SAMPLES: usize = 30;

/// Input range.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Range {
    /// Through the internal attenuator: about 0..3.6 V.
    #[default]
    Full,
    /// Direct: 0..0.8 V with finer resolution.
    Low,
}

/// ADC interrupt handler; bind it with [`crate::bind_interrupts!`].
pub struct InterruptHandler {
    _p: (),
}

impl interrupt::typelevel::Handler<interrupt::typelevel::ADCC> for InterruptHandler {
    unsafe fn on_interrupt() {
        // Ignore a stale IRQ from a cancelled conversion.
        if pac::ADCC.intr_status().read() & pac::ADCC.intr_mask().read() != 0 {
            pac::ADCC.intr_mask().write_value(0);
            WAKER.wake();
        }
    }
}

/// An analog input pin.
pub struct Channel<'d> {
    pin: Peri<'d, AnyPin>,
    /// Vendor channel number (2..=7).
    ch: u8,
    /// Bit in `PMCTL2_1` selecting this input's mode.
    aio: u8,
    /// Attenuator gain λ (full range).
    lambda: u32,
    range: Range,
    drive_high: bool,
}

/// An ADC-capable pin.
#[allow(private_bounds)]
pub trait AdcPin: Pin + SealedAdcPin {}

pub(crate) trait SealedAdcPin {
    /// (vendor channel, PMCTL2_1 bit, attenuator gain λ).
    const CH: (u8, u8, u32);
}

macro_rules! adc_pins {
    ($($pin:ident => $ch:expr, $aio:expr, $lambda:expr;)*) => {$(
        impl SealedAdcPin for peripherals::$pin {
            const CH: (u8, u8, u32) = ($ch, $aio, $lambda);
        }
        impl AdcPin for peripherals::$pin {}
    )*};
}

adc_pins! {
    P11 => 2, 0, 4_519_602;
    P23 => 3, 1, 4_308_639;
    P24 => 4, 2, 4_263_287;
    P14 => 5, 3, 4_482_718;
    P15 => 6, 4, 4_180_401;
    P20 => 7, 7, 4_072_069;
}

impl<'d> Channel<'d> {
    /// Samples the voltage on `pin`.
    pub fn new<P: AdcPin>(pin: Peri<'d, P>, range: Range) -> Self {
        let (ch, aio, lambda) = P::CH;
        Self {
            pin: pin.into(),
            ch,
            aio,
            lambda,
            range,
            drive_high: false,
        }
    }

    /// Measures the supply voltage by driving `pin` high and sampling it (the
    /// pad follows VDD). The pin must be unconnected or only lightly loaded.
    pub fn new_vdd<P: AdcPin>(pin: Peri<'d, P>) -> Self {
        let (ch, aio, lambda) = P::CH;
        Self {
            pin: pin.into(),
            ch,
            aio,
            lambda,
            range: Range::Full,
            drive_high: true,
        }
    }
}

/// A differential ADC input pair (`V+ - V-`).
///
/// The PHY6222 supports three calibrated differential pin pairs:
/// - [`DiffChannel::new_ch1`]: `P23(+)` and `P11(-)`
/// - [`DiffChannel::new_ch2`]: `P14(+)` and `P24(-)`
/// - [`DiffChannel::new_ch3`]: `P20(+)` and `P15(-)`
pub struct DiffChannel<'d> {
    pos: Peri<'d, AnyPin>,
    neg: Peri<'d, AnyPin>,
    /// Vendor positive channel number (`3`, `5`, or `7`).
    ch: u8,
    /// `ANA_CTL[7:5]` differential mux select (`2`, `3`, or `4`).
    chn_sel: u8,
    /// `PMCTL2_1` AIO bit for the positive pin.
    aio_pos: u8,
    /// `PMCTL2_1` AIO bit for the negative pin.
    aio_neg: u8,
    /// Attenuator gain λ for full-range mode.
    lambda: u32,
    range: Range,
}

impl<'d> DiffChannel<'d> {
    /// Differential channel 1: `P23(+)` minus `P11(-)`.
    pub fn new_ch1(pos: Peri<'d, peripherals::P23>, neg: Peri<'d, peripherals::P11>, range: Range) -> Self {
        let (ch, aio_pos, lambda) = <peripherals::P23 as SealedAdcPin>::CH;
        let (_, aio_neg, _) = <peripherals::P11 as SealedAdcPin>::CH;
        Self {
            pos: pos.into(),
            neg: neg.into(),
            ch,
            chn_sel: 2,
            aio_pos,
            aio_neg,
            lambda,
            range,
        }
    }

    /// Differential channel 2: `P14(+)` minus `P24(-)`.
    pub fn new_ch2(pos: Peri<'d, peripherals::P14>, neg: Peri<'d, peripherals::P24>, range: Range) -> Self {
        let (ch, aio_pos, lambda) = <peripherals::P14 as SealedAdcPin>::CH;
        let (_, aio_neg, _) = <peripherals::P24 as SealedAdcPin>::CH;
        Self {
            pos: pos.into(),
            neg: neg.into(),
            ch,
            chn_sel: 3,
            aio_pos,
            aio_neg,
            lambda,
            range,
        }
    }

    /// Differential channel 3: `P20(+)` minus `P15(-)`.
    pub fn new_ch3(pos: Peri<'d, peripherals::P20>, neg: Peri<'d, peripherals::P15>, range: Range) -> Self {
        let (ch, aio_pos, lambda) = <peripherals::P20 as SealedAdcPin>::CH;
        let (_, aio_neg, _) = <peripherals::P15 as SealedAdcPin>::CH;
        Self {
            pos: pos.into(),
            neg: neg.into(),
            ch,
            chn_sel: 4,
            aio_pos,
            aio_neg,
            lambda,
            range,
        }
    }
}

/// The ADC did not complete within the blocking poll budget.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Timeout;

fn wait_for_samples(channel: u8, mut status: impl FnMut() -> u32) -> Result<(), Timeout> {
    let bit = 1 << (channel ^ 1);
    for _ in 0..100_000 {
        if status() & bit != 0 {
            return Ok(());
        }
    }
    Err(Timeout)
}

/// ADC driver.
pub struct Adc<'d> {
    _p: Peri<'d, peripherals::ADCC>,
    cal: Option<(u16, u16)>,
}

impl<'d> Adc<'d> {
    /// Takes the ADC.
    pub fn new(
        p: Peri<'d, peripherals::ADCC>,
        _irq: impl Binding<interrupt::typelevel::ADCC, InterruptHandler> + 'd,
    ) -> Self {
        interrupt::typelevel::ADCC::disable();
        interrupt::typelevel::ADCC::set_priority(interrupt::Priority::P3);
        Self {
            _p: p,
            cal: sys::factory_adc_cal(),
        }
    }

    /// Converts and returns the sum of 30 raw 12-bit samples.
    /// Cancelling the conversion powers down the ADC and releases the pin.
    pub async fn read_raw_sum(&mut self, ch: &mut Channel<'_>) -> u32 {
        let conversion = start(ch);
        // The binding in new() installs our handler; the peripheral is now powered.
        unsafe { interrupt::typelevel::ADCC::enable() };
        poll_fn(|cx| {
            WAKER.register(cx.waker());
            if pac::ADCC.intr_mask().read() == 0 {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
        conversion.sum()
    }

    /// Converts and returns the average 12-bit sample.
    pub async fn read_raw(&mut self, ch: &mut Channel<'_>) -> u16 {
        (self.read_raw_sum(ch).await / SAMPLES as u32) as u16
    }

    /// Converts and returns the input voltage in millivolts.
    pub async fn read_mv(&mut self, ch: &mut Channel<'_>) -> u16 {
        let sum = self.read_raw_sum(ch).await;
        self.to_mv(ch, sum)
    }

    /// Blocking [`read_mv`](Self::read_mv). Polls the hardware directly, even
    /// when interrupts are masked. Releases the pin on success or timeout.
    pub fn blocking_read_mv(&mut self, ch: &mut Channel<'_>) -> Result<u16, Timeout> {
        let conversion = start(ch);
        wait_for_samples(ch.ch, || pac::ADCC.intr_status().read())?;
        Ok(self.to_mv(ch, conversion.sum()))
    }

    /// Converts a differential pair and returns the sum of 30 raw 12-bit samples
    /// (mid-scale `2048 * 30` corresponds to `0 mV`).
    pub async fn read_diff_raw_sum(&mut self, ch: &mut DiffChannel<'_>) -> u32 {
        let conversion = start_diff(ch);
        unsafe { interrupt::typelevel::ADCC::enable() };
        poll_fn(|cx| {
            WAKER.register(cx.waker());
            if pac::ADCC.intr_mask().read() == 0 {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
        conversion.sum()
    }

    /// Converts a differential pair and returns the average 12-bit sample.
    pub async fn read_diff_raw(&mut self, ch: &mut DiffChannel<'_>) -> u16 {
        (self.read_diff_raw_sum(ch).await / SAMPLES as u32) as u16
    }

    /// Converts a differential pair and returns the signed voltage `V+ - V-` in
    /// millivolts (`-800..=+800 mV` in [`Range::Low`], ~`-3600..=+3600 mV` in
    /// [`Range::Full`]).
    pub async fn read_diff_mv(&mut self, ch: &mut DiffChannel<'_>) -> i16 {
        let sum = self.read_diff_raw_sum(ch).await;
        diff_sum_to_mv(self.cal, ch.range, ch.lambda, sum)
    }

    /// Blocking [`read_diff_mv`](Self::read_diff_mv). Polls hardware directly.
    pub fn blocking_read_diff_mv(&mut self, ch: &mut DiffChannel<'_>) -> Result<i16, Timeout> {
        let conversion = start_diff(ch);
        wait_for_samples(ch.ch, || pac::ADCC.intr_status().read())?;
        Ok(diff_sum_to_mv(self.cal, ch.range, ch.lambda, conversion.sum()))
    }

    /// Vendor `hal_adc_value_cal`, single-ended, in integer math.
    fn to_mv(&self, ch: &Channel<'_>, sum: u32) -> u16 {
        single_sum_to_mv(self.cal, ch.ch, ch.range, ch.lambda, sum)
    }
}

/// Vendor `hal_adc_value_cal` (single-ended) in integer math.
fn single_sum_to_mv(cal: Option<(u16, u16)>, ch: u8, range: Range, lambda: u32, sum: u32) -> u16 {
    let n = SAMPLES as i64;
    // Normalised value x = num / den in 0..1.
    let (num, den) = match cal {
        Some((neg, pos)) => {
            // x = (avg ∓ (pos - neg) / 2) / (pos + neg)
            let d = (i64::from(pos) - i64::from(neg)) * n;
            let num = 2 * i64::from(sum) + if ch & 1 == 1 { -d } else { d };
            (num, 2 * n * (i64::from(pos) + i64::from(neg)))
        }
        None => (i64::from(sum), n * 4096),
    };
    let mv = match range {
        Range::Low => num * 800 / den,
        // x · λ · 0.8 / 1000
        Range::Full => num * i64::from(lambda) * 4 / (den * 5000),
    };
    mv.clamp(0, i64::from(u16::MAX)) as u16
}

/// Vendor `hal_adc_value_cal` (differential) in signed integer math.
fn diff_sum_to_mv(cal: Option<(u16, u16)>, range: Range, lambda: u32, sum: u32) -> i16 {
    let n = SAMPLES as i64;
    // Normalised signed value x = num / den in -1..+1.
    let (num, den) = match cal {
        Some((neg, pos)) => {
            // x = (avg - 2048 - (pos - neg) / 2) * 2 / (pos + neg)
            let d = (i64::from(pos) - i64::from(neg)) * n;
            let num = 2 * (i64::from(sum) - 2048 * n) - d;
            (num, n * (i64::from(pos) + i64::from(neg)))
        }
        None => (i64::from(sum) - 2048 * n, 2048 * n),
    };
    let mv = match range {
        Range::Low => num * 800 / den,
        Range::Full => num * i64::from(lambda) * 4 / (den * 5000),
    };
    mv.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16
}

/// Powers the ADC up on `ch` and starts a conversion with its interrupt.
fn start<'a, 'd>(ch: &'a Channel<'d>) -> Conversion<'a, 'd> {
    interrupt::typelevel::ADCC::disable();
    // Keep shared PCR, AON and GPIO read-modify-writes atomic, not the conversion.
    critical_section::with(|_| {
        let aon = pac::AON;
        aon.pmctl2_1().write_value(0);
        aon.ana_ctl().modify(|v| *v &= !0b1001); // ADC off, analog LDO off
        pac::PCR.sw_clk().modify(|w| w.set_adcc(false));
        pac::PCR.sw_reset0().modify(|w| w.set_adcc(false));
        pac::PCR.sw_reset0().modify(|w| w.set_adcc(true));
        pac::PCR.sw_clk().modify(|w| w.set_adcc(true));

        aon.clksel().modify(|v| *v |= 1 << 6);
        aon.clkhf_ctl0().modify(|v| *v |= 1 << 18);
        aon.clkhf_ctl1()
            .modify(|v| *v = (*v | (1 << 7) | (1 << 13)) & !(1 << 21));
        aon.adc_ctl(4).modify(|v| *v = (*v & !(1 << 4)) | 1); // auto mode
        let mode_bit = match ch.range {
            Range::Full => ch.aio + 8,
            Range::Low => ch.aio,
        };
        aon.pmctl2_1().write_value(1 << mode_bit);
        for i in 0..4 {
            aon.adc_ctl(i).modify(|v| *v &= !((1 << 20) | (1 << 4)));
        }
        aon.ana_ctl().modify(|v| *v &= !(1 << 23)); // mic bias off

        let pin = &ch.pin;
        if ch.drive_high {
            pin.set_as_gpio();
            pin.set_pull(Pull::UpStrong);
            pac::GPIO.swporta_dr().modify(|v| *v |= pin.bit());
            pac::GPIO.swporta_ddr().modify(|v| *v |= pin.bit());
            pac::IOMUX.pad_ps0().modify(|v| *v |= pin.bit()); // strong drive
        } else {
            pin.set_pull(Pull::None);
            pac::GPIO.swporta_ddr().modify(|v| *v &= !pin.bit());
            pin.set_analog(true);
        }

        let (ctl, bit) = (usize::from(ch.ch / 2), if ch.ch & 1 == 0 { 20 } else { 4 });
        aon.adc_ctl(ctl).modify(|v| *v |= 1 << bit);
        aon.ana_ctl().modify(|v| *v |= 0b1001);
        // Channel pairs are swapped in the sample buffers and interrupt bits.
        pac::ADCC.intr_clear().write_value(0x1FF);
        interrupt::typelevel::ADCC::unpend();
        pac::ADCC.intr_mask().write_value(1 << (ch.ch ^ 1));
    });
    Conversion(ch)
}

struct Conversion<'a, 'd>(&'a Channel<'d>);

impl Conversion<'_, '_> {
    fn sum(self) -> u32 {
        let base = usize::from(self.0.ch ^ 1) * 32;
        (2..32).map(|i| pac::ADCC.sample(base + i).read() & 0xFFF).sum()
    }
}

impl Drop for Conversion<'_, '_> {
    fn drop(&mut self) {
        interrupt::typelevel::ADCC::disable();
        critical_section::with(|_| {
            let aon = pac::AON;
            pac::ADCC.intr_mask().write_value(0);
            pac::ADCC.intr_clear().write_value(0x1FF);
            interrupt::typelevel::ADCC::unpend();
            aon.pmctl2_1().write_value(0);
            aon.ana_ctl().modify(|v| *v &= !0b1001);
            if sys::system_clock() != sys::SYS_CLK_DBL_32M {
                aon.clkhf_ctl1().modify(|v| *v &= !(1 << 13));
            }
            let pin = &self.0.pin;
            if self.0.drive_high {
                pac::GPIO.swporta_ddr().modify(|v| *v &= !pin.bit());
                pac::IOMUX.pad_ps0().modify(|v| *v &= !pin.bit());
                pin.set_pull(Pull::None);
            } else {
                pin.set_analog(false);
            }
            pac::PCR.sw_reset0().modify(|w| w.set_adcc(false));
            pac::PCR.sw_reset0().modify(|w| w.set_adcc(true));
            pac::PCR.sw_clk().modify(|w| w.set_adcc(false));
        });
    }
}

impl Drop for Channel<'_> {
    fn drop(&mut self) {
        self.pin.set_analog(false);
    }
}

/// Powers the ADC up in differential mode on `ch` and starts a conversion.
fn start_diff<'a, 'd>(ch: &'a DiffChannel<'d>) -> DiffConversion<'a, 'd> {
    interrupt::typelevel::ADCC::disable();
    critical_section::with(|_| {
        let aon = pac::AON;
        aon.pmctl2_1().write_value(0);
        aon.ana_ctl().modify(|v| *v &= !0b1001);
        pac::PCR.sw_clk().modify(|w| w.set_adcc(false));
        pac::PCR.sw_reset0().modify(|w| w.set_adcc(false));
        pac::PCR.sw_reset0().modify(|w| w.set_adcc(true));
        pac::PCR.sw_clk().modify(|w| w.set_adcc(true));

        aon.clksel().modify(|v| *v |= 1 << 6);
        aon.clkhf_ctl0().modify(|v| *v |= 1 << 18);
        aon.clkhf_ctl1()
            .modify(|v| *v = (*v | (1 << 7) | (1 << 13)) & !(1 << 21));
        // Differential mode uses manual mode (bit 4 set) + bit 0 enabled.
        aon.adc_ctl(4).modify(|v| *v |= (1 << 4) | 1);
        let shift = match ch.range {
            Range::Full => 8,
            Range::Low => 0,
        };
        aon.pmctl2_1()
            .write_value((1 << (ch.aio_pos + shift)) | (1 << (ch.aio_neg + shift)));
        for i in 0..4 {
            aon.adc_ctl(i).modify(|v| *v &= !((1 << 20) | (1 << 4)));
        }
        // Select differential pair in ANA_CTL[7:5], clear single-ended bits [8],[11] & mic bias [23].
        aon.ana_ctl()
            .modify(|v| *v = (*v & !((0b111 << 5) | (1 << 8) | (1 << 11) | (1 << 23))) | (u32::from(ch.chn_sel) << 5));

        for pin in [&ch.pos, &ch.neg] {
            pin.set_pull(Pull::None);
            pac::GPIO.swporta_ddr().modify(|v| *v &= !pin.bit());
            pin.set_analog(true);
        }

        let ctl = usize::from(ch.ch / 2);
        aon.adc_ctl(ctl).modify(|v| *v |= 1 << 4);
        aon.ana_ctl().modify(|v| *v |= 0b1001);
        pac::ADCC.intr_clear().write_value(0x1FF);
        interrupt::typelevel::ADCC::unpend();
        pac::ADCC.intr_mask().write_value(1 << (ch.ch ^ 1));
    });
    DiffConversion(ch)
}

struct DiffConversion<'a, 'd>(&'a DiffChannel<'d>);

impl DiffConversion<'_, '_> {
    fn sum(self) -> u32 {
        let base = usize::from(self.0.ch ^ 1) * 32;
        (2..32).map(|i| pac::ADCC.sample(base + i).read() & 0xFFF).sum()
    }
}

impl Drop for DiffConversion<'_, '_> {
    fn drop(&mut self) {
        interrupt::typelevel::ADCC::disable();
        critical_section::with(|_| {
            let aon = pac::AON;
            pac::ADCC.intr_mask().write_value(0);
            pac::ADCC.intr_clear().write_value(0x1FF);
            interrupt::typelevel::ADCC::unpend();
            aon.pmctl2_1().write_value(0);
            aon.ana_ctl().modify(|v| *v &= !0b1001);
            if sys::system_clock() != sys::SYS_CLK_DBL_32M {
                aon.clkhf_ctl1().modify(|v| *v &= !(1 << 13));
            }
            self.0.pos.set_analog(false);
            self.0.neg.set_analog(false);
            pac::PCR.sw_reset0().modify(|w| w.set_adcc(false));
            pac::PCR.sw_reset0().modify(|w| w.set_adcc(true));
            pac::PCR.sw_clk().modify(|w| w.set_adcc(false));
        });
    }
}

impl Drop for DiffChannel<'_> {
    fn drop(&mut self) {
        self.pos.set_analog(false);
        self.neg.set_analog(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocking_read_polls_the_swapped_channel_without_an_isr() {
        for ch in 2..=7 {
            let mut status = [0, 1 << ch, 1 << (ch ^ 1)].into_iter();
            assert_eq!(wait_for_samples(ch, || status.next().unwrap()), Ok(()));
            assert_eq!(status.len(), 0);
        }
    }

    #[test]
    fn stuck_adc_times_out() {
        assert_eq!(wait_for_samples(2, || 0), Err(Timeout));
    }

    #[test]
    fn differential_voltage_math_handles_positive_zero_and_negative_inputs() {
        // Uncalibrated, Range::Low (±800 mV)
        assert_eq!(diff_sum_to_mv(None, Range::Low, 4_308_639, 2048 * SAMPLES as u32), 0);
        assert_eq!(diff_sum_to_mv(None, Range::Low, 4_308_639, 3072 * SAMPLES as u32), 400);
        assert_eq!(diff_sum_to_mv(None, Range::Low, 4_308_639, 1024 * SAMPLES as u32), -400);

        // Calibrated symmetric (neg=2048, pos=2048) matches uncalibrated
        assert_eq!(
            diff_sum_to_mv(Some((2048, 2048)), Range::Low, 4_308_639, 3072 * SAMPLES as u32),
            400
        );
        // Full range scales by lambda * 0.8 / 1000 (~3446 mV full-scale on P23)
        let full_half = diff_sum_to_mv(None, Range::Full, 4_308_639, 3072 * SAMPLES as u32);
        assert!((1720..=1726).contains(&full_half));
        assert_eq!(
            diff_sum_to_mv(None, Range::Full, 4_308_639, 1024 * SAMPLES as u32),
            -full_half
        );
    }
}
