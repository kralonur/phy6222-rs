//! SoC bring-up, reset, delays and factory data.

use crate::config::{RtcClock, SysClk};
use crate::{gpio, pac, rom};
use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::{AtomicU32, Ordering};

/// ROM jump table, placed at 0x1FFF0000 by `link.x`. The ROM's vectors
/// dispatch exception `n` through entry `204 + n` (IRQ `n` through `224 + n`).
#[unsafe(no_mangle)]
#[unsafe(link_section = ".jump_table")]
static mut jump_table_base: [u32; 256] = [0; 256];

/// ROM soft parameters, placed at 0x1FFF0400 by `link.x`.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".global_config")]
static mut global_config: [u32; 256] = [0; 256];

const JT_HARD_FAULT: usize = 220;
const JT_IRQ0: usize = 224;

// global_config indices
const MAX_SLEEP_TIME: usize = 5;
const MIN_SLEEP_TIME: usize = 6;
const WAKEUP_ADVANCE: usize = 7;
const WAKEUP_DELAY: usize = 8;
const CLOCK_SETTING: usize = 14;

/// The bootloader's r0 at entry, stored by the startup code.
pub(crate) static BOOT_INFO: AtomicU32 = AtomicU32::new(0);

/// The word the bootloader passed in r0 (slot and confirmation state).
pub fn boot_info() -> u32 {
    BOOT_INFO.load(Ordering::Relaxed)
}

unsafe extern "C" {
    /// The PAC's interrupt table: `bind_interrupts!` handlers, else `DefaultHandler`.
    static __INTERRUPTS: [usize; 32];
}

/// Unbound interrupt: mask it so it cannot fire again.
#[unsafe(no_mangle)]
#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
extern "C" fn DefaultHandler_() {
    let icsr = unsafe { (*cortex_m::peripheral::SCB::PTR).icsr.read() };
    let irq = (icsr & 0x1FF).wrapping_sub(16);
    if irq < 32 {
        unsafe { (*cortex_m::peripheral::NVIC::PTR).icer[0].write(1 << irq) };
    }
}

/// A fault resets the chip; an unconfirmed update slot then rolls back.
#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
extern "C" fn hard_fault() {
    reset()
}

/// Routes the ROM's vectors to the PAC's interrupt table.
fn init_jump_table() {
    let jt = &raw mut jump_table_base as *mut u32;
    unsafe {
        for i in 0..256 {
            write_volatile(jt.add(i), 0);
        }
        write_volatile(jt.add(JT_HARD_FAULT), hard_fault as *const () as u32);
        let irqs = &raw const __INTERRUPTS as *const usize;
        for n in 0..32 {
            let h = read_volatile(irqs.add(n));
            write_volatile(jt.add(JT_IRQ0 + n), h as u32);
        }
    }
}

fn init_global_config() {
    let gc = &raw mut global_config as *mut u32;
    unsafe {
        for i in 0..256 {
            write_volatile(gc.add(i), 0);
        }
        write_volatile(gc.add(MAX_SLEEP_TIME), 30_000_000);
        write_volatile(gc.add(MIN_SLEEP_TIME), 1600);
        write_volatile(gc.add(WAKEUP_ADVANCE), 1850);
        write_volatile(gc.add(WAKEUP_DELAY), 1000);
        write_volatile(
            gc.add(CLOCK_SETTING),
            u32::from(read_volatile(&raw const rom::g_system_clk)),
        );
    }
}

/// 16 MHz crystal load capacitance trim (0..=31).
pub fn xtal16m_cap(v: u8) {
    pac::AON.xtal_16m_ctrl().modify(|w| w.set_cap(v & 0x1f));
}

/// 16 MHz crystal drive current (0..=3).
pub fn xtal16m_current(v: u8) {
    pac::AON.xtal_16m_ctrl().modify(|w| w.set_current(v & 0x03));
}

/// Brings the SoC up on the configured system and RTC clocks, with interrupts
/// enabled. Sleep stays disabled.
pub(crate) fn init(sys_clk: SysClk, rtc_clk: RtcClock) {
    unsafe { rom::drv_irq_init() };
    init_jump_table();
    init_global_config();

    crate::radio::set_phy_defaults();
    xtal16m_cap(0x09);
    xtal16m_current(0x01);
    pac::AON.pmctl0().modify(|w| {
        w.set_dcdc_config(0x0a);
        w.set_dcdc_ref_clk(true);
        w.set_dig_ldo_current(1);
    });

    // eFuse controller idle
    pac::AON.efuse_cfg().write_value(0);
    pac::AON.efuse_prog(0).write_value(0);
    pac::AON.efuse_prog(1).write_value(0);

    unsafe {
        let boot_init: extern "C" fn() = core::mem::transmute(rom::BOOT_INIT);
        boot_init();
        write_volatile(&raw mut rom::g_system_clk, sys_clk as u8);
        write_volatile(
            (&raw mut global_config as *mut u32).add(CLOCK_SETTING),
            u32::from(sys_clk as u8),
        );
        rom::clk_init(u32::from(sys_clk as u8));
    }

    match rtc_clk {
        RtcClock::Rc32k => {
            // Internal 32 kHz RC oscillator for the RTC
            pac::AON.pmctl0().modify(|w| w.set_clk32k_cfg(0x05));
            pac::AON.pmctl2_0().modify(|w| {
                w.set_rc32k_trim(0x3fb);
                w.set_sw_clk32k(true);
            });
        }
        RtcClock::Xtal32k => {
            // External 32.768 kHz crystal on P16/P17 (matches SDK `hal_rtc_clock_config`)
            gpio::set_pull_raw(gpio::PIN_P16, gpio::Pull::None);
            gpio::set_pull_raw(gpio::PIN_P17, gpio::Pull::None);
            let pmctl2_0 =
                unsafe { pac::common::Reg::<u32, pac::common::RW>::from_ptr(pac::AON.pmctl2_0().as_ptr().cast()) };
            pmctl2_0.modify(|v| *v = (*v & !(1 << 6)) | (0x3 << 8));
            pac::AON.pmctl0().modify(|w| w.set_clk32k_cfg(0x16));
        }
    }

    unsafe { rom::disableSleep() };

    // No pin interrupts or wakeups
    pac::GPIO.inten().write_value(0);
    pac::GPIO.intmask().write_value(0);
    pac::AON.wakeup_mask(0).write_value(0);
    pac::AON.wakeup_mask(1).write_value(0);

    // WFI/WFE: plain sleep, never deep sleep
    unsafe { (*cortex_m::peripheral::SCB::PTR).scr.modify(|v| v & !(1 << 2)) };

    pac::PCR.sw_clk1().modify(|w| {
        w.set_bb(true);
        w.set_bbreg(true);
    });
    unsafe { cortex_m::interrupt::enable() };
}

/// Free-running 22-bit microsecond counter.
pub fn fine_time() -> u32 {
    unsafe { rom::read_current_fine_time() }
}

const FINE_TIME_PERIOD: u32 = 1 << 22;

/// Microseconds from `start` to `now` on the [`fine_time`] counter.
pub fn fine_delta(now: u32, start: u32) -> u32 {
    now.wrapping_sub(start) & (FINE_TIME_PERIOD - 1)
}

/// Busy-waits `us` microseconds.
pub fn delay_us(us: u32) {
    delay_with(us, fine_time);
}

fn delay_with(mut us: u32, mut now: impl FnMut() -> u32) {
    while us != 0 {
        // Leave room to observe the deadline before the counter wraps again.
        let chunk = us.min(FINE_TIME_PERIOD / 2);
        let t0 = now();
        while fine_delta(now(), t0) <= chunk {}
        us -= chunk;
    }
}

/// Blocking delay on the [`fine_time`] counter, for `embedded-hal` drivers.
#[derive(Clone, Copy, Default)]
pub struct Delay;

impl embedded_hal::delay::DelayNs for Delay {
    fn delay_ns(&mut self, ns: u32) {
        delay_us(ns.div_ceil(1000))
    }
}

/// Full SoC reset (RF, baseband and crystal too, unlike SYSRESETREQ).
#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
pub fn reset() -> ! {
    cortex_m::interrupt::disable();
    unsafe {
        let c = &raw mut rom::m_in_critical_region;
        write_volatile(c, read_volatile(c) + 1);
    }
    pac::AON.sleep_r(0).write_value(4); // warm reset cause
    pac::AON.sleep_r(1).write_value(0); // clear crystal tracking and calibration
    pac::PCR.sw_reset1().write_value(0);
    loop {
        cortex_m::asm::nop();
    }
}

/// `g_system_clk` value for the 32 MHz doubler clock.
pub(crate) const SYS_CLK_DBL_32M: u8 = 1;

/// The ROM's system clock selection (`g_system_clk`).
pub(crate) fn system_clock() -> u8 {
    unsafe { read_volatile(&raw const rom::g_system_clk) }
}

/// Active system clock (`HCLK`) selection.
pub fn sys_clk() -> SysClk {
    SysClk::from_raw(system_clock())
}

/// Nominal CPU clock (`HCLK`) frequency in hertz.
pub fn hclk_hz() -> u32 {
    sys_clk().hz()
}

/// Active APB peripheral clock (`PCLK`) frequency in hertz.
pub fn pclk_hz() -> u32 {
    unsafe { rom::clk_get_pclk() }
}

/// Factory BLE MAC, if programmed.
///
/// Stored at flash 0x900 as six one-hot words (last byte first): the high half
/// has one bit set for the upper nibble, the low half one bit for the lower.
pub fn factory_mac() -> Option<[u8; 6]> {
    let mut raw = [0u8; 24];
    crate::flash::read(0x900, &mut raw);
    let mut mac = [0u8; 6];
    for (i, w) in raw.as_chunks::<4>().0.iter().enumerate() {
        let w = u32::from_le_bytes(*w);
        let (hi, lo) = ((w >> 16) as u16, w as u16);
        if hi.count_ones() != 1 || lo.count_ones() != 1 {
            return None;
        }
        mac[5 - i] = ((hi.trailing_zeros() << 4) | lo.trailing_zeros()) as u8;
    }
    Some(mac)
}

/// Factory 16 MHz crystal trim from flash 0x1E0C, if programmed.
pub fn factory_xtal_cap() -> Option<u8> {
    let mut b = [0u8; 4];
    crate::flash::read(0x1E0C, &mut b);
    let cap = u32::from_le_bytes(b);
    (cap <= 0x1F).then_some(cap as u8)
}

/// Factory ADC gain calibration from flash 0x1000 as `(negative, positive)`.
///
/// Values outside the vendor's accepted window `0x733..=0x8CC` are rejected.
pub fn factory_adc_cal() -> Option<(u16, u16)> {
    let mut b = [0u8; 4];
    crate::flash::read(0x1000, &mut b);
    let w = u32::from_le_bytes(b);
    let (neg, pos) = ((w & 0xFFF) as u16, ((w >> 16) & 0xFFF) as u16);
    let ok = |v| (0x733..=0x8CC).contains(&v);
    (ok(neg) && ok(pos)).then_some((neg, pos))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_survive_multiple_counter_wraps() {
        assert_eq!(fine_delta(2, FINE_TIME_PERIOD - 1), 3);
        for us in [0, 1, FINE_TIME_PERIOD - 1, FINE_TIME_PERIOD, u32::MAX] {
            let mut elapsed = 0u64;
            delay_with(us, || {
                elapsed += 1024;
                // Bound the simulation so a wrap regression fails rather than hanging CI.
                assert!(elapsed < u64::from(us) + 10_000_000);
                (elapsed as u32).wrapping_sub(2048) & (FINE_TIME_PERIOD - 1)
            });
            assert!(elapsed.saturating_sub(1024) >= u64::from(us));
        }
    }
}
