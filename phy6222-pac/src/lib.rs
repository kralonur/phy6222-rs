#![allow(clippy::identity_op, clippy::missing_safety_doc)]
#![allow(non_camel_case_types)]
#![allow(non_snake_case)]
#![allow(non_upper_case_globals)]
#![doc = "Peripheral access API (generated using chiptool v0.1.0 (f93815b 2026-11-19))"]
#![no_std]
#[derive(Copy, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "debug", derive(Debug))]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Interrupt {
    #[doc = "4 - Baseband"]
    BB = 4,
    #[doc = "5 - KSCAN"]
    KSCAN = 5,
    #[doc = "6 - RTC"]
    RTC = 6,
    #[doc = "10 - WDT"]
    WDT = 10,
    #[doc = "11 - UART0"]
    UART0 = 11,
    #[doc = "12 - I2C0"]
    I2C0 = 12,
    #[doc = "13 - I2C1"]
    I2C1 = 13,
    #[doc = "14 - SPI0"]
    SPI0 = 14,
    #[doc = "15 - SPI1"]
    SPI1 = 15,
    #[doc = "16 - GPIO"]
    GPIO = 16,
    #[doc = "17 - UART1"]
    UART1 = 17,
    #[doc = "18 - SPIF"]
    SPIF = 18,
    #[doc = "19 - DMAC"]
    DMAC = 19,
    #[doc = "20 - TIM1"]
    TIM1 = 20,
    #[doc = "21 - TIM2"]
    TIM2 = 21,
    #[doc = "22 - TIM3"]
    TIM3 = 22,
    #[doc = "23 - TIM4"]
    TIM4 = 23,
    #[doc = "24 - TIM5"]
    TIM5 = 24,
    #[doc = "25 - TIM6"]
    TIM6 = 25,
    #[doc = "28 - AES"]
    AES = 28,
    #[doc = "29 - ADCC"]
    ADCC = 29,
    #[doc = "30 - QDEC"]
    QDEC = 30,
    #[doc = "31 - RNG"]
    RNG = 31,
}
unsafe impl cortex_m::interrupt::InterruptNumber for Interrupt {
    #[inline(always)]
    fn number(self) -> u16 {
        self as u16
    }
}
#[cfg(feature = "rt")]
mod _vectors {
    unsafe extern "C" {
        fn BB();
        fn KSCAN();
        fn RTC();
        fn WDT();
        fn UART0();
        fn I2C0();
        fn I2C1();
        fn SPI0();
        fn SPI1();
        fn GPIO();
        fn UART1();
        fn SPIF();
        fn DMAC();
        fn TIM1();
        fn TIM2();
        fn TIM3();
        fn TIM4();
        fn TIM5();
        fn TIM6();
        fn AES();
        fn ADCC();
        fn QDEC();
        fn RNG();
    }
    pub union Vector {
        _handler: unsafe extern "C" fn(),
        _reserved: u32,
    }
    #[unsafe(link_section = ".vector_table.interrupts")]
    #[unsafe(no_mangle)]
    pub static __INTERRUPTS: [Vector; 32] = [
        Vector { _reserved: 0 },
        Vector { _reserved: 0 },
        Vector { _reserved: 0 },
        Vector { _reserved: 0 },
        Vector { _handler: BB },
        Vector { _handler: KSCAN },
        Vector { _handler: RTC },
        Vector { _reserved: 0 },
        Vector { _reserved: 0 },
        Vector { _reserved: 0 },
        Vector { _handler: WDT },
        Vector { _handler: UART0 },
        Vector { _handler: I2C0 },
        Vector { _handler: I2C1 },
        Vector { _handler: SPI0 },
        Vector { _handler: SPI1 },
        Vector { _handler: GPIO },
        Vector { _handler: UART1 },
        Vector { _handler: SPIF },
        Vector { _handler: DMAC },
        Vector { _handler: TIM1 },
        Vector { _handler: TIM2 },
        Vector { _handler: TIM3 },
        Vector { _handler: TIM4 },
        Vector { _handler: TIM5 },
        Vector { _handler: TIM6 },
        Vector { _reserved: 0 },
        Vector { _reserved: 0 },
        Vector { _handler: AES },
        Vector { _handler: ADCC },
        Vector { _handler: QDEC },
        Vector { _handler: RNG },
    ];
}
#[doc = "Clock gating and resets."]
pub const PCR: pcr::Pcr = unsafe { pcr::Pcr::from_ptr(0x4000_0000usize as _) };
pub const TIM1: timer::Timer = unsafe { timer::Timer::from_ptr(0x4000_1000usize as _) };
pub const TIM2: timer::Timer = unsafe { timer::Timer::from_ptr(0x4000_1014usize as _) };
pub const TIM3: timer::Timer = unsafe { timer::Timer::from_ptr(0x4000_1028usize as _) };
pub const TIM4: timer::Timer = unsafe { timer::Timer::from_ptr(0x4000_103cusize as _) };
pub const TIM5: timer::Timer = unsafe { timer::Timer::from_ptr(0x4000_1050usize as _) };
pub const TIM6: timer::Timer = unsafe { timer::Timer::from_ptr(0x4000_1064usize as _) };
#[doc = "Combined timer status and interrupt acknowledgement."]
pub const TIMS: timer::Timers = unsafe { timer::Timers::from_ptr(0x4000_10a0usize as _) };
pub const WDT: wdt::Wdt = unsafe { wdt::Wdt::from_ptr(0x4000_2000usize as _) };
pub const COM: com::Com = unsafe { com::Com::from_ptr(0x4000_3000usize as _) };
#[doc = "Pin function multiplexing."]
pub const IOMUX: iomux::Iomux = unsafe { iomux::Iomux::from_ptr(0x4000_3800usize as _) };
pub const UART0: uart::Uart = unsafe { uart::Uart::from_ptr(0x4000_4000usize as _) };
pub const I2C0: i2c::I2c = unsafe { i2c::I2c::from_ptr(0x4000_5000usize as _) };
pub const I2C1: i2c::I2c = unsafe { i2c::I2c::from_ptr(0x4000_5800usize as _) };
pub const SPI0: spi::Spi = unsafe { spi::Spi::from_ptr(0x4000_6000usize as _) };
pub const SPI1: spi::Spi = unsafe { spi::Spi::from_ptr(0x4000_7000usize as _) };
pub const GPIO: gpio::Gpio = unsafe { gpio::Gpio::from_ptr(0x4000_8000usize as _) };
pub const UART1: uart::Uart = unsafe { uart::Uart::from_ptr(0x4000_9000usize as _) };
#[doc = "Quadrature decoder."]
pub const QDEC: qdec::Qdec = unsafe { qdec::Qdec::from_ptr(0x4000_b000usize as _) };
#[doc = "SPI flash controller (XIP at 0x11000000)."]
pub const SPIF: spif::Spif = unsafe { spif::Spif::from_ptr(0x4000_c800usize as _) };
#[doc = "Keyboard matrix scanner."]
pub const KSCAN: kscan::Kscan = unsafe { kscan::Kscan::from_ptr(0x4000_d0c0usize as _) };
pub const PWM: pwm::Pwm = unsafe { pwm::Pwm::from_ptr(0x4000_e000usize as _) };
#[doc = "Always-on domain - power, 32 kHz clocks, RTC, pads, retention."]
pub const AON: aon::Aon = unsafe { aon::Aon::from_ptr(0x4000_f000usize as _) };
#[doc = "Direct memory access controller."]
pub const DMAC: dmac::Dmac = unsafe { dmac::Dmac::from_ptr(0x4001_0000usize as _) };
#[doc = "2.4 GHz baseband and RF PHY."]
pub const BB: bb::Bb = unsafe { bb::Bb::from_ptr(0x4003_0000usize as _) };
#[doc = "Link-layer packet engine of the baseband."]
pub const LL: ll::Ll = unsafe { ll::Ll::from_ptr(0x4003_1000usize as _) };
#[doc = "Link-layer AES-128 engine."]
pub const AES: aes::Aes = unsafe { aes::Aes::from_ptr(0x4004_0000usize as _) };
#[doc = "ADC controller."]
pub const ADCC: adcc::Adcc = unsafe { adcc::Adcc::from_ptr(0x4005_0000usize as _) };
#[doc = r" Number available in the NVIC for configuring priority"]
#[cfg(feature = "rt")]
pub const NVIC_PRIO_BITS: u8 = 2;
#[cfg(feature = "rt")]
pub use Interrupt as interrupt;
pub mod adcc {
    #[doc = "ADC controller. Each channel fills 32 samples at `sample\\[ch * 32 ..\\]`; channel n's samples land in the buffer of n ^ 1 (pairs are swapped)."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Adcc {
        ptr: *mut u8,
    }
    unsafe impl Send for Adcc {}
    unsafe impl Sync for Adcc {}
    impl Adcc {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[inline(always)]
        pub const fn enable(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[inline(always)]
        pub const fn control(self, n: usize) -> crate::common::Reg<u32, crate::common::RW> {
            assert!(n < 4usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0cusize + n * 4usize) as _)
            }
        }
        #[inline(always)]
        pub const fn compare_reset(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x1cusize) as _) }
        }
        #[inline(always)]
        pub const fn int_pointer(self, n: usize) -> crate::common::Reg<u32, crate::common::RW> {
            assert!(n < 2usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x20usize + n * 4usize) as _)
            }
        }
        #[inline(always)]
        pub const fn intr_mask(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x34usize) as _) }
        }
        #[inline(always)]
        pub const fn intr_clear(self) -> crate::common::Reg<u32, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x38usize) as _) }
        }
        #[inline(always)]
        pub const fn intr_status(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x3cusize) as _) }
        }
        #[inline(always)]
        pub const fn compare_cfg(self, n: usize) -> crate::common::Reg<u32, crate::common::RW> {
            assert!(n < 8usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x40usize + n * 4usize) as _)
            }
        }
        #[doc = "12-bit samples (low 12 bits)."]
        #[inline(always)]
        pub const fn sample(self, n: usize) -> crate::common::Reg<u32, crate::common::R> {
            assert!(n < 256usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0400usize + n * 4usize) as _)
            }
        }
    }
}
pub mod aes {
    #[doc = "AES-128 engine of the link layer (ECB single-block and CCM modes). Words are most significant first."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Aes {
        ptr: *mut u8,
    }
    unsafe impl Send for Aes {}
    unsafe impl Sync for Aes {}
    impl Aes {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[inline(always)]
        pub const fn enable(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[inline(always)]
        pub const fn mode(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[doc = "CCM payload length and header."]
        #[inline(always)]
        pub const fn len(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0cusize) as _) }
        }
        #[inline(always)]
        pub const fn int_en(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x10usize) as _) }
        }
        #[inline(always)]
        pub const fn int_status(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x14usize) as _) }
        }
        #[doc = "Key; word 3 holds bytes 0..4."]
        #[inline(always)]
        pub const fn key(self, n: usize) -> crate::common::Reg<u32, crate::common::RW> {
            assert!(n < 4usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x20usize + n * 4usize) as _)
            }
        }
        #[doc = "Input block; word 3 holds bytes 0..4."]
        #[inline(always)]
        pub const fn din(self, n: usize) -> crate::common::Reg<u32, crate::common::RW> {
            assert!(n < 4usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x30usize + n * 4usize) as _)
            }
        }
        #[doc = "Output block; word 3 holds bytes 0..4."]
        #[inline(always)]
        pub const fn dout(self, n: usize) -> crate::common::Reg<u32, crate::common::R> {
            assert!(n < 4usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x50usize + n * 4usize) as _)
            }
        }
        #[doc = "CCM data FIFO."]
        #[inline(always)]
        pub const fn fifo(self, n: usize) -> crate::common::Reg<u32, crate::common::RW> {
            assert!(n < 64usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0100usize + n * 4usize) as _)
            }
        }
    }
}
pub mod aon {
    #[doc = "Always-on domain - power management, 32 kHz clocks, RTC, pad pulls, retention registers."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Aon {
        ptr: *mut u8,
    }
    unsafe impl Send for Aon {}
    unsafe impl Sync for Aon {}
    impl Aon {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[doc = "0x5a5a_a5a5 enters system off."]
        #[inline(always)]
        pub const fn pwroff(self) -> crate::common::Reg<u32, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[doc = "0xa5a5_5a5a enters system sleep."]
        #[inline(always)]
        pub const fn pwrslp(self) -> crate::common::Reg<u32, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[doc = "Pad pulls, 2 bits per pin (see `Pull`)."]
        #[inline(always)]
        pub const fn ioctl(self, n: usize) -> crate::common::Reg<u32, crate::common::RW> {
            assert!(n < 3usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize + n * 4usize) as _)
            }
        }
        #[inline(always)]
        pub const fn pmctl0(self) -> crate::common::Reg<regs::Pmctl0, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x14usize) as _) }
        }
        #[inline(always)]
        pub const fn pmctl1(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x18usize) as _) }
        }
        #[inline(always)]
        pub const fn pmctl2_0(self) -> crate::common::Reg<regs::Pmctl20, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x1cusize) as _) }
        }
        #[inline(always)]
        pub const fn pmctl2_1(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x20usize) as _) }
        }
        #[inline(always)]
        pub const fn rtcctl(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x24usize) as _) }
        }
        #[doc = "RTC counter (24 bits, 32.768 kHz)."]
        #[inline(always)]
        pub const fn rtccnt(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x28usize) as _) }
        }
        #[doc = "RTC compare values."]
        #[inline(always)]
        pub const fn rtccc(self, n: usize) -> crate::common::Reg<u32, crate::common::RW> {
            assert!(n < 3usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x2cusize + n * 4usize) as _)
            }
        }
        #[inline(always)]
        pub const fn rtcflag(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x38usize) as _) }
        }
        #[inline(always)]
        pub const fn clksel(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x3cusize) as _) }
        }
        #[inline(always)]
        pub const fn clkhf_ctl0(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x40usize) as _) }
        }
        #[inline(always)]
        pub const fn clkhf_ctl1(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x44usize) as _) }
        }
        #[inline(always)]
        pub const fn ana_ctl(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x48usize) as _) }
        }
        #[inline(always)]
        pub const fn efuse_cfg(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x54usize) as _) }
        }
        #[inline(always)]
        pub const fn cal_rw(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x5cusize) as _) }
        }
        #[inline(always)]
        pub const fn cal_ro(self, n: usize) -> crate::common::Reg<u32, crate::common::R> {
            assert!(n < 3usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x60usize + n * 4usize) as _)
            }
        }
        #[doc = "ADC analog control (PCRM ADC_CTL0..4)."]
        #[inline(always)]
        pub const fn adc_ctl(self, n: usize) -> crate::common::Reg<u32, crate::common::RW> {
            assert!(n < 5usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x6cusize + n * 4usize) as _)
            }
        }
        #[doc = "Pin wakeup masks (P0..P31, P32..P34)."]
        #[inline(always)]
        pub const fn wakeup_mask(self, n: usize) -> crate::common::Reg<u32, crate::common::RW> {
            assert!(n < 2usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xa0usize + n * 4usize) as _)
            }
        }
        #[inline(always)]
        pub const fn sleep_flag(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xa8usize) as _) }
        }
        #[inline(always)]
        pub const fn idle_reg(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xacusize) as _) }
        }
        #[inline(always)]
        pub const fn gpio_wakeup_src(self, n: usize) -> crate::common::Reg<u32, crate::common::RW> {
            assert!(n < 2usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xb0usize + n * 4usize) as _)
            }
        }
        #[inline(always)]
        pub const fn pclk_clk_gate(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xb8usize) as _) }
        }
        #[inline(always)]
        pub const fn xtal_16m_ctrl(
            self,
        ) -> crate::common::Reg<regs::Xtal16mCtrl, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xbcusize) as _) }
        }
        #[doc = "Retained across sleep and warm reset."]
        #[inline(always)]
        pub const fn sleep_r(self, n: usize) -> crate::common::Reg<u32, crate::common::RW> {
            assert!(n < 4usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xc0usize + n * 4usize) as _)
            }
        }
        #[inline(always)]
        pub const fn efuse_prog(self, n: usize) -> crate::common::Reg<u32, crate::common::RW> {
            assert!(n < 2usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0140usize + n * 4usize) as _)
            }
        }
    }
    pub mod regs {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Pmctl0(pub u32);
        impl Pmctl0 {
            #[must_use]
            #[inline(always)]
            pub const fn dcdc_config(&self) -> u8 {
                let val = (self.0 >> 15usize) & 0x0f;
                val as u8
            }
            #[inline(always)]
            pub const fn set_dcdc_config(&mut self, val: u8) {
                self.0 = (self.0 & !(0x0f << 15usize)) | (((val as u32) & 0x0f) << 15usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn dig_ldo_current(&self) -> u8 {
                let val = (self.0 >> 21usize) & 0x03;
                val as u8
            }
            #[inline(always)]
            pub const fn set_dig_ldo_current(&mut self, val: u8) {
                self.0 = (self.0 & !(0x03 << 21usize)) | (((val as u32) & 0x03) << 21usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn dcdc_ref_clk(&self) -> bool {
                let val = (self.0 >> 25usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_dcdc_ref_clk(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 25usize)) | (((val as u32) & 0x01) << 25usize);
            }
            #[doc = "32 kHz source setup (0x05 RC, 0x16 crystal)."]
            #[must_use]
            #[inline(always)]
            pub const fn clk32k_cfg(&self) -> u8 {
                let val = (self.0 >> 27usize) & 0x1f;
                val as u8
            }
            #[doc = "32 kHz source setup (0x05 RC, 0x16 crystal)."]
            #[inline(always)]
            pub const fn set_clk32k_cfg(&mut self, val: u8) {
                self.0 = (self.0 & !(0x1f << 27usize)) | (((val as u32) & 0x1f) << 27usize);
            }
        }
        impl Default for Pmctl0 {
            #[inline(always)]
            fn default() -> Pmctl0 {
                Pmctl0(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Pmctl0 {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Pmctl0")
                    .field("dcdc_config", &self.dcdc_config())
                    .field("dig_ldo_current", &self.dig_ldo_current())
                    .field("dcdc_ref_clk", &self.dcdc_ref_clk())
                    .field("clk32k_cfg", &self.clk32k_cfg())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Pmctl0 {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Pmctl0 {{ dcdc_config: {=u8:?}, dig_ldo_current: {=u8:?}, dcdc_ref_clk: {=bool:?}, clk32k_cfg: {=u8:?} }}" , self . dcdc_config () , self . dig_ldo_current () , self . dcdc_ref_clk () , self . clk32k_cfg ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Pmctl20(pub u32);
        impl Pmctl20 {
            #[doc = "Software control of the 32 kHz clock."]
            #[must_use]
            #[inline(always)]
            pub const fn sw_clk32k(&self) -> bool {
                let val = (self.0 >> 6usize) & 0x01;
                val != 0
            }
            #[doc = "Software control of the 32 kHz clock."]
            #[inline(always)]
            pub const fn set_sw_clk32k(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 6usize)) | (((val as u32) & 0x01) << 6usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn rc32k_trim(&self) -> u16 {
                let val = (self.0 >> 7usize) & 0x03ff;
                val as u16
            }
            #[inline(always)]
            pub const fn set_rc32k_trim(&mut self, val: u16) {
                self.0 = (self.0 & !(0x03ff << 7usize)) | (((val as u32) & 0x03ff) << 7usize);
            }
        }
        impl Default for Pmctl20 {
            #[inline(always)]
            fn default() -> Pmctl20 {
                Pmctl20(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Pmctl20 {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Pmctl20")
                    .field("sw_clk32k", &self.sw_clk32k())
                    .field("rc32k_trim", &self.rc32k_trim())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Pmctl20 {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "Pmctl20 {{ sw_clk32k: {=bool:?}, rc32k_trim: {=u16:?} }}",
                    self.sw_clk32k(),
                    self.rc32k_trim()
                )
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Xtal16mCtrl(pub u32);
        impl Xtal16mCtrl {
            #[doc = "Load capacitance trim."]
            #[must_use]
            #[inline(always)]
            pub const fn cap(&self) -> u8 {
                let val = (self.0 >> 0usize) & 0x1f;
                val as u8
            }
            #[doc = "Load capacitance trim."]
            #[inline(always)]
            pub const fn set_cap(&mut self, val: u8) {
                self.0 = (self.0 & !(0x1f << 0usize)) | (((val as u32) & 0x1f) << 0usize);
            }
            #[doc = "Drive current."]
            #[must_use]
            #[inline(always)]
            pub const fn current(&self) -> u8 {
                let val = (self.0 >> 5usize) & 0x03;
                val as u8
            }
            #[doc = "Drive current."]
            #[inline(always)]
            pub const fn set_current(&mut self, val: u8) {
                self.0 = (self.0 & !(0x03 << 5usize)) | (((val as u32) & 0x03) << 5usize);
            }
        }
        impl Default for Xtal16mCtrl {
            #[inline(always)]
            fn default() -> Xtal16mCtrl {
                Xtal16mCtrl(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Xtal16mCtrl {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Xtal16mCtrl")
                    .field("cap", &self.cap())
                    .field("current", &self.current())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Xtal16mCtrl {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "Xtal16mCtrl {{ cap: {=u8:?}, current: {=u8:?} }}",
                    self.cap(),
                    self.current()
                )
            }
        }
    }
}
pub mod bb {
    #[doc = "2.4 GHz baseband and RF PHY."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Bb {
        ptr: *mut u8,
    }
    unsafe impl Send for Bb {}
    unsafe impl Sync for Bb {}
    impl Bb {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[doc = "Max packet length (bits 7:0); CTE RX supplement (15:8)."]
        #[inline(always)]
        pub const fn pkt_len(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0cusize) as _) }
        }
        #[inline(always)]
        pub const fn tpcal(self) -> crate::common::Reg<regs::Tpcal, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x94usize) as _) }
        }
        #[doc = "PLL auto override: 0x0e forces, 0 releases."]
        #[inline(always)]
        pub const fn pll_ctrl(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xa0usize) as _) }
        }
        #[doc = "TX auto, TP modulation (bit 6), PA ramp (bit 8)."]
        #[inline(always)]
        pub const fn tx_ctrl(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xa4usize) as _) }
        }
        #[inline(always)]
        pub const fn rf_chn(self) -> crate::common::Reg<regs::RfChn, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xb4usize) as _) }
        }
        #[inline(always)]
        pub const fn trx_settle(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xbcusize) as _) }
        }
        #[inline(always)]
        pub const fn spur_ctrl(self) -> crate::common::Reg<regs::SpurCtrl, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x011cusize) as _) }
        }
        #[inline(always)]
        pub const fn crc_fmt(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0124usize) as _) }
        }
    }
    pub mod regs {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct RfChn(pub u32);
        impl RfChn {
            #[doc = "RF channel, 2400 + chn MHz."]
            #[must_use]
            #[inline(always)]
            pub const fn chn(&self) -> u8 {
                let val = (self.0 >> 0usize) & 0xff;
                val as u8
            }
            #[doc = "RF channel, 2400 + chn MHz."]
            #[inline(always)]
            pub const fn set_chn(&mut self, val: u8) {
                self.0 = (self.0 & !(0xff << 0usize)) | (((val as u32) & 0xff) << 0usize);
            }
            #[doc = "Frequency offset trim (two copies, same value)."]
            #[must_use]
            #[inline(always)]
            pub const fn foff(&self, n: usize) -> u8 {
                assert!(n < 2usize);
                let offs = 8usize + n * 8usize;
                let val = (self.0 >> offs) & 0xff;
                val as u8
            }
            #[doc = "Frequency offset trim (two copies, same value)."]
            #[inline(always)]
            pub const fn set_foff(&mut self, n: usize, val: u8) {
                assert!(n < 2usize);
                let offs = 8usize + n * 8usize;
                self.0 = (self.0 & !(0xff << offs)) | (((val as u32) & 0xff) << offs);
            }
        }
        impl Default for RfChn {
            #[inline(always)]
            fn default() -> RfChn {
                RfChn(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for RfChn {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("RfChn")
                    .field("chn", &self.chn())
                    .field("foff[0]", &self.foff(0usize))
                    .field("foff[1]", &self.foff(1usize))
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for RfChn {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "RfChn {{ chn: {=u8:?}, foff[0]: {=u8:?}, foff[1]: {=u8:?} }}",
                    self.chn(),
                    self.foff(0usize),
                    self.foff(1usize)
                )
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct SpurCtrl(pub u32);
        impl SpurCtrl {
            #[doc = "Spur notch filter (3 on 16 MHz harmonics)."]
            #[must_use]
            #[inline(always)]
            pub const fn notch(&self) -> u8 {
                let val = (self.0 >> 8usize) & 0x0f;
                val as u8
            }
            #[doc = "Spur notch filter (3 on 16 MHz harmonics)."]
            #[inline(always)]
            pub const fn set_notch(&mut self, val: u8) {
                self.0 = (self.0 & !(0x0f << 8usize)) | (((val as u32) & 0x0f) << 8usize);
            }
        }
        impl Default for SpurCtrl {
            #[inline(always)]
            fn default() -> SpurCtrl {
                SpurCtrl(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for SpurCtrl {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("SpurCtrl")
                    .field("notch", &self.notch())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for SpurCtrl {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(f, "SpurCtrl {{ notch: {=u8:?} }}", self.notch())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Tpcal(pub u32);
        impl Tpcal {
            #[doc = "Two-point modulation calibration for the channel."]
            #[must_use]
            #[inline(always)]
            pub const fn cal(&self) -> u8 {
                let val = (self.0 >> 0usize) & 0xff;
                val as u8
            }
            #[doc = "Two-point modulation calibration for the channel."]
            #[inline(always)]
            pub const fn set_cal(&mut self, val: u8) {
                self.0 = (self.0 & !(0xff << 0usize)) | (((val as u32) & 0xff) << 0usize);
            }
        }
        impl Default for Tpcal {
            #[inline(always)]
            fn default() -> Tpcal {
                Tpcal(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Tpcal {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Tpcal").field("cal", &self.cal()).finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Tpcal {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(f, "Tpcal {{ cal: {=u8:?} }}", self.cal())
            }
        }
    }
}
pub mod com {
    #[doc = "Inter-core mailbox and peripheral role selection."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Com {
        ptr: *mut u8,
    }
    unsafe impl Send for Com {}
    unsafe impl Sync for Com {}
    impl Com {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[doc = "SPIn master: set bits n and n + 4."]
        #[inline(always)]
        pub const fn peri_master_select(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x2cusize) as _) }
        }
    }
}
pub mod common {
    use core::marker::PhantomData;
    #[derive(Copy, Clone, PartialEq, Eq)]
    pub struct RW;
    #[derive(Copy, Clone, PartialEq, Eq)]
    pub struct R;
    #[derive(Copy, Clone, PartialEq, Eq)]
    pub struct W;
    mod sealed {
        use super::*;
        pub trait Access {}
        impl Access for R {}
        impl Access for W {}
        impl Access for RW {}
    }
    pub trait Access: sealed::Access + Copy {}
    impl Access for R {}
    impl Access for W {}
    impl Access for RW {}
    pub trait Read: Access {}
    impl Read for RW {}
    impl Read for R {}
    pub trait Write: Access {}
    impl Write for RW {}
    impl Write for W {}
    #[derive(Copy, Clone, PartialEq, Eq)]
    pub struct Reg<T: Copy, A: Access> {
        ptr: *mut u8,
        phantom: PhantomData<*mut (T, A)>,
    }
    unsafe impl<T: Copy, A: Access> Send for Reg<T, A> {}
    unsafe impl<T: Copy, A: Access> Sync for Reg<T, A> {}
    impl<T: Copy, A: Access> Reg<T, A> {
        #[allow(clippy::missing_safety_doc)]
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut T) -> Self {
            Self {
                ptr: ptr as _,
                phantom: PhantomData,
            }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut T {
            self.ptr as _
        }
    }
    impl<T: Copy, A: Read> Reg<T, A> {
        #[inline(always)]
        pub fn read(&self) -> T {
            unsafe { (self.ptr as *mut T).read_volatile() }
        }
    }
    impl<T: Copy, A: Write> Reg<T, A> {
        #[inline(always)]
        pub fn write_value(&self, val: T) {
            unsafe { (self.ptr as *mut T).write_volatile(val) }
        }
    }
    impl<T: Default + Copy, A: Write> Reg<T, A> {
        #[inline(always)]
        pub fn write(&self, f: impl FnOnce(&mut T)) {
            let mut val = Default::default();
            f(&mut val);
            self.write_value(val);
        }
    }
    impl<T: Copy, A: Read + Write> Reg<T, A> {
        #[inline(always)]
        pub fn modify(&self, f: impl FnOnce(&mut T)) {
            let mut val = self.read();
            f(&mut val);
            self.write_value(val);
        }
    }
}
pub mod dmac {
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Channel {
        ptr: *mut u8,
    }
    unsafe impl Send for Channel {}
    unsafe impl Sync for Channel {}
    impl Channel {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[doc = "Source address."]
        #[inline(always)]
        pub const fn sar(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[doc = "Destination address."]
        #[inline(always)]
        pub const fn dar(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[doc = "Linked-list pointer."]
        #[inline(always)]
        pub const fn llp(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x10usize) as _) }
        }
        #[doc = "Channel control (low word)."]
        #[inline(always)]
        pub const fn ctl(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x18usize) as _) }
        }
        #[doc = "Channel control (high word); transfer count starts at bit 0."]
        #[inline(always)]
        pub const fn ctl_h(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x1cusize) as _) }
        }
        #[doc = "Channel configuration (low word)."]
        #[inline(always)]
        pub const fn cfg(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x40usize) as _) }
        }
        #[doc = "Channel configuration (high word)."]
        #[inline(always)]
        pub const fn cfg_h(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x44usize) as _) }
        }
    }
    #[doc = "Direct memory access controller."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Dmac {
        ptr: *mut u8,
    }
    unsafe impl Send for Dmac {}
    unsafe impl Sync for Dmac {}
    impl Dmac {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[inline(always)]
        pub const fn ch(self, n: usize) -> Channel {
            assert!(n < 4usize);
            unsafe { Channel::from_ptr(self.ptr.wrapping_add(0x0usize + n * 88usize) as _) }
        }
        #[inline(always)]
        pub const fn raw_tfr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x02c0usize) as _) }
        }
        #[inline(always)]
        pub const fn raw_block(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x02c8usize) as _) }
        }
        #[inline(always)]
        pub const fn raw_src_tran(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x02d0usize) as _) }
        }
        #[inline(always)]
        pub const fn raw_dst_tran(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x02d8usize) as _) }
        }
        #[inline(always)]
        pub const fn raw_err(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x02e0usize) as _) }
        }
        #[inline(always)]
        pub const fn status_tfr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x02e8usize) as _) }
        }
        #[inline(always)]
        pub const fn status_block(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x02f0usize) as _) }
        }
        #[inline(always)]
        pub const fn status_src_tran(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x02f8usize) as _) }
        }
        #[inline(always)]
        pub const fn status_dst_tran(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0300usize) as _) }
        }
        #[inline(always)]
        pub const fn status_err(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0308usize) as _) }
        }
        #[doc = "Interrupt mask (1 unmasks). Write bit 8+n to update channel n."]
        #[inline(always)]
        pub const fn mask_tfr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0310usize) as _) }
        }
        #[inline(always)]
        pub const fn mask_block(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0318usize) as _) }
        }
        #[inline(always)]
        pub const fn mask_src_tran(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0320usize) as _) }
        }
        #[inline(always)]
        pub const fn mask_dst_tran(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0328usize) as _) }
        }
        #[doc = "Interrupt mask (1 unmasks). Write bit 8+n to update channel n."]
        #[inline(always)]
        pub const fn mask_err(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0330usize) as _) }
        }
        #[doc = "Write one to clear the corresponding channel interrupt."]
        #[inline(always)]
        pub const fn clear_tfr(self) -> crate::common::Reg<u32, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0338usize) as _) }
        }
        #[inline(always)]
        pub const fn clear_block(self) -> crate::common::Reg<u32, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0340usize) as _) }
        }
        #[inline(always)]
        pub const fn clear_src_tran(self) -> crate::common::Reg<u32, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0348usize) as _) }
        }
        #[inline(always)]
        pub const fn clear_dst_tran(self) -> crate::common::Reg<u32, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0350usize) as _) }
        }
        #[doc = "Write one to clear the corresponding channel interrupt."]
        #[inline(always)]
        pub const fn clear_err(self) -> crate::common::Reg<u32, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0358usize) as _) }
        }
        #[inline(always)]
        pub const fn status_int(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0360usize) as _) }
        }
        #[doc = "Controller enable at bit 0."]
        #[inline(always)]
        pub const fn cfg(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0398usize) as _) }
        }
        #[doc = "Channel enable. Write bit 8+n to update channel n."]
        #[inline(always)]
        pub const fn ch_en(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x03a0usize) as _) }
        }
        #[inline(always)]
        pub const fn id(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x03a8usize) as _) }
        }
    }
}
pub mod gpio {
    #[doc = "DesignWare APB GPIO, port A. Bit n is dense pin index n."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Gpio {
        ptr: *mut u8,
    }
    unsafe impl Send for Gpio {}
    unsafe impl Sync for Gpio {}
    impl Gpio {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[doc = "Output data."]
        #[inline(always)]
        pub const fn swporta_dr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[doc = "Direction, 1 = output."]
        #[inline(always)]
        pub const fn swporta_ddr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[inline(always)]
        pub const fn swporta_ctl(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[inline(always)]
        pub const fn inten(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x30usize) as _) }
        }
        #[inline(always)]
        pub const fn intmask(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x34usize) as _) }
        }
        #[inline(always)]
        pub const fn inttype_level(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x38usize) as _) }
        }
        #[inline(always)]
        pub const fn int_polarity(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x3cusize) as _) }
        }
        #[inline(always)]
        pub const fn int_status(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x40usize) as _) }
        }
        #[inline(always)]
        pub const fn raw_intstatus(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x44usize) as _) }
        }
        #[inline(always)]
        pub const fn debounce(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x48usize) as _) }
        }
        #[inline(always)]
        pub const fn porta_eoi(self) -> crate::common::Reg<u32, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x4cusize) as _) }
        }
        #[doc = "Input levels."]
        #[inline(always)]
        pub const fn ext_porta(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x50usize) as _) }
        }
        #[inline(always)]
        pub const fn ls_sync(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x60usize) as _) }
        }
        #[inline(always)]
        pub const fn id_code(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x64usize) as _) }
        }
        #[inline(always)]
        pub const fn ver_id_code(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x6cusize) as _) }
        }
        #[inline(always)]
        pub const fn config_reg2(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x70usize) as _) }
        }
        #[inline(always)]
        pub const fn config_reg1(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x74usize) as _) }
        }
    }
}
pub mod i2c {
    #[doc = "DesignWare APB I2C (8-entry FIFOs). A STOP is sent when the TX FIFO runs empty in master mode."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct I2c {
        ptr: *mut u8,
    }
    unsafe impl Send for I2c {}
    unsafe impl Sync for I2c {}
    impl I2c {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[inline(always)]
        pub const fn con(self) -> crate::common::Reg<regs::Con, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[doc = "Target address (write with ENABLE = 0)."]
        #[inline(always)]
        pub const fn tar(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[inline(always)]
        pub const fn sar(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[inline(always)]
        pub const fn data_cmd(self) -> crate::common::Reg<regs::DataCmd, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x10usize) as _) }
        }
        #[inline(always)]
        pub const fn ss_scl_hcnt(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x14usize) as _) }
        }
        #[inline(always)]
        pub const fn ss_scl_lcnt(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x18usize) as _) }
        }
        #[inline(always)]
        pub const fn fs_scl_hcnt(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x1cusize) as _) }
        }
        #[inline(always)]
        pub const fn fs_scl_lcnt(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x20usize) as _) }
        }
        #[inline(always)]
        pub const fn intr_stat(self) -> crate::common::Reg<regs::Intr, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x2cusize) as _) }
        }
        #[inline(always)]
        pub const fn intr_mask(self) -> crate::common::Reg<regs::Intr, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x30usize) as _) }
        }
        #[inline(always)]
        pub const fn raw_intr_stat(self) -> crate::common::Reg<regs::Intr, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x34usize) as _) }
        }
        #[inline(always)]
        pub const fn rx_tl(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x38usize) as _) }
        }
        #[inline(always)]
        pub const fn tx_tl(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x3cusize) as _) }
        }
        #[doc = "Reading clears all interrupts."]
        #[inline(always)]
        pub const fn clr_intr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x40usize) as _) }
        }
        #[inline(always)]
        pub const fn clr_rx_under(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x44usize) as _) }
        }
        #[inline(always)]
        pub const fn clr_rx_over(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x48usize) as _) }
        }
        #[inline(always)]
        pub const fn clr_tx_over(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x4cusize) as _) }
        }
        #[inline(always)]
        pub const fn clr_rd_req(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x50usize) as _) }
        }
        #[inline(always)]
        pub const fn clr_tx_abrt(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x54usize) as _) }
        }
        #[inline(always)]
        pub const fn clr_rx_done(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x58usize) as _) }
        }
        #[inline(always)]
        pub const fn clr_activity(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x5cusize) as _) }
        }
        #[inline(always)]
        pub const fn clr_stop_det(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x60usize) as _) }
        }
        #[inline(always)]
        pub const fn clr_start_det(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x64usize) as _) }
        }
        #[inline(always)]
        pub const fn clr_gen_call(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x68usize) as _) }
        }
        #[inline(always)]
        pub const fn enable(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x6cusize) as _) }
        }
        #[inline(always)]
        pub const fn status(self) -> crate::common::Reg<regs::Status, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x70usize) as _) }
        }
        #[inline(always)]
        pub const fn txflr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x74usize) as _) }
        }
        #[inline(always)]
        pub const fn rxflr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x78usize) as _) }
        }
        #[inline(always)]
        pub const fn sda_hold(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x7cusize) as _) }
        }
        #[inline(always)]
        pub const fn tx_abrt_source(
            self,
        ) -> crate::common::Reg<regs::TxAbrtSource, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x80usize) as _) }
        }
        #[inline(always)]
        pub const fn dma_cr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x88usize) as _) }
        }
        #[doc = "DMA transmit data level."]
        #[inline(always)]
        pub const fn dma_tdlr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x8cusize) as _) }
        }
        #[doc = "DMA receive data level."]
        #[inline(always)]
        pub const fn dma_rdlr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x90usize) as _) }
        }
        #[inline(always)]
        pub const fn enable_status(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x9cusize) as _) }
        }
    }
    pub mod regs {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Con(pub u32);
        impl Con {
            #[must_use]
            #[inline(always)]
            pub const fn master_mode(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_master_mode(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn speed(&self) -> super::vals::Speed {
                let val = (self.0 >> 1usize) & 0x03;
                super::vals::Speed::from_bits(val as u8)
            }
            #[inline(always)]
            pub const fn set_speed(&mut self, val: super::vals::Speed) {
                self.0 = (self.0 & !(0x03 << 1usize)) | (((val.to_bits() as u32) & 0x03) << 1usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn restart_en(&self) -> bool {
                let val = (self.0 >> 5usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_restart_en(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 5usize)) | (((val as u32) & 0x01) << 5usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn slave_disable(&self) -> bool {
                let val = (self.0 >> 6usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_slave_disable(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 6usize)) | (((val as u32) & 0x01) << 6usize);
            }
        }
        impl Default for Con {
            #[inline(always)]
            fn default() -> Con {
                Con(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Con {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Con")
                    .field("master_mode", &self.master_mode())
                    .field("speed", &self.speed())
                    .field("restart_en", &self.restart_en())
                    .field("slave_disable", &self.slave_disable())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Con {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Con {{ master_mode: {=bool:?}, speed: {:?}, restart_en: {=bool:?}, slave_disable: {=bool:?} }}" , self . master_mode () , self . speed () , self . restart_en () , self . slave_disable ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct DataCmd(pub u32);
        impl DataCmd {
            #[must_use]
            #[inline(always)]
            pub const fn dat(&self) -> u8 {
                let val = (self.0 >> 0usize) & 0xff;
                val as u8
            }
            #[inline(always)]
            pub const fn set_dat(&mut self, val: u8) {
                self.0 = (self.0 & !(0xff << 0usize)) | (((val as u32) & 0xff) << 0usize);
            }
            #[doc = "1 = read."]
            #[must_use]
            #[inline(always)]
            pub const fn cmd(&self) -> bool {
                let val = (self.0 >> 8usize) & 0x01;
                val != 0
            }
            #[doc = "1 = read."]
            #[inline(always)]
            pub const fn set_cmd(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 8usize)) | (((val as u32) & 0x01) << 8usize);
            }
        }
        impl Default for DataCmd {
            #[inline(always)]
            fn default() -> DataCmd {
                DataCmd(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for DataCmd {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("DataCmd")
                    .field("dat", &self.dat())
                    .field("cmd", &self.cmd())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for DataCmd {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "DataCmd {{ dat: {=u8:?}, cmd: {=bool:?} }}",
                    self.dat(),
                    self.cmd()
                )
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Intr(pub u32);
        impl Intr {
            #[must_use]
            #[inline(always)]
            pub const fn rx_under(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_rx_under(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn rx_over(&self) -> bool {
                let val = (self.0 >> 1usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_rx_over(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 1usize)) | (((val as u32) & 0x01) << 1usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn rx_full(&self) -> bool {
                let val = (self.0 >> 2usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_rx_full(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 2usize)) | (((val as u32) & 0x01) << 2usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn tx_over(&self) -> bool {
                let val = (self.0 >> 3usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_tx_over(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 3usize)) | (((val as u32) & 0x01) << 3usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn tx_empty(&self) -> bool {
                let val = (self.0 >> 4usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_tx_empty(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 4usize)) | (((val as u32) & 0x01) << 4usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn rd_req(&self) -> bool {
                let val = (self.0 >> 5usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_rd_req(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 5usize)) | (((val as u32) & 0x01) << 5usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn tx_abrt(&self) -> bool {
                let val = (self.0 >> 6usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_tx_abrt(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 6usize)) | (((val as u32) & 0x01) << 6usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn rx_done(&self) -> bool {
                let val = (self.0 >> 7usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_rx_done(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 7usize)) | (((val as u32) & 0x01) << 7usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn activity(&self) -> bool {
                let val = (self.0 >> 8usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_activity(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 8usize)) | (((val as u32) & 0x01) << 8usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn stop_det(&self) -> bool {
                let val = (self.0 >> 9usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_stop_det(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 9usize)) | (((val as u32) & 0x01) << 9usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn start_det(&self) -> bool {
                let val = (self.0 >> 10usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_start_det(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 10usize)) | (((val as u32) & 0x01) << 10usize);
            }
        }
        impl Default for Intr {
            #[inline(always)]
            fn default() -> Intr {
                Intr(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Intr {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Intr")
                    .field("rx_under", &self.rx_under())
                    .field("rx_over", &self.rx_over())
                    .field("rx_full", &self.rx_full())
                    .field("tx_over", &self.tx_over())
                    .field("tx_empty", &self.tx_empty())
                    .field("rd_req", &self.rd_req())
                    .field("tx_abrt", &self.tx_abrt())
                    .field("rx_done", &self.rx_done())
                    .field("activity", &self.activity())
                    .field("stop_det", &self.stop_det())
                    .field("start_det", &self.start_det())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Intr {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Intr {{ rx_under: {=bool:?}, rx_over: {=bool:?}, rx_full: {=bool:?}, tx_over: {=bool:?}, tx_empty: {=bool:?}, rd_req: {=bool:?}, tx_abrt: {=bool:?}, rx_done: {=bool:?}, activity: {=bool:?}, stop_det: {=bool:?}, start_det: {=bool:?} }}" , self . rx_under () , self . rx_over () , self . rx_full () , self . tx_over () , self . tx_empty () , self . rd_req () , self . tx_abrt () , self . rx_done () , self . activity () , self . stop_det () , self . start_det ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Status(pub u32);
        impl Status {
            #[must_use]
            #[inline(always)]
            pub const fn activity(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_activity(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[doc = "TX FIFO not full."]
            #[must_use]
            #[inline(always)]
            pub const fn tfnf(&self) -> bool {
                let val = (self.0 >> 1usize) & 0x01;
                val != 0
            }
            #[doc = "TX FIFO not full."]
            #[inline(always)]
            pub const fn set_tfnf(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 1usize)) | (((val as u32) & 0x01) << 1usize);
            }
            #[doc = "TX FIFO empty."]
            #[must_use]
            #[inline(always)]
            pub const fn tfe(&self) -> bool {
                let val = (self.0 >> 2usize) & 0x01;
                val != 0
            }
            #[doc = "TX FIFO empty."]
            #[inline(always)]
            pub const fn set_tfe(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 2usize)) | (((val as u32) & 0x01) << 2usize);
            }
            #[doc = "RX FIFO not empty."]
            #[must_use]
            #[inline(always)]
            pub const fn rfne(&self) -> bool {
                let val = (self.0 >> 3usize) & 0x01;
                val != 0
            }
            #[doc = "RX FIFO not empty."]
            #[inline(always)]
            pub const fn set_rfne(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 3usize)) | (((val as u32) & 0x01) << 3usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn mst_activity(&self) -> bool {
                let val = (self.0 >> 5usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_mst_activity(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 5usize)) | (((val as u32) & 0x01) << 5usize);
            }
        }
        impl Default for Status {
            #[inline(always)]
            fn default() -> Status {
                Status(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Status {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Status")
                    .field("activity", &self.activity())
                    .field("tfnf", &self.tfnf())
                    .field("tfe", &self.tfe())
                    .field("rfne", &self.rfne())
                    .field("mst_activity", &self.mst_activity())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Status {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Status {{ activity: {=bool:?}, tfnf: {=bool:?}, tfe: {=bool:?}, rfne: {=bool:?}, mst_activity: {=bool:?} }}" , self . activity () , self . tfnf () , self . tfe () , self . rfne () , self . mst_activity ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct TxAbrtSource(pub u32);
        impl TxAbrtSource {
            #[must_use]
            #[inline(always)]
            pub const fn addr7_noack(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_addr7_noack(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn txdata_noack(&self) -> bool {
                let val = (self.0 >> 3usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_txdata_noack(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 3usize)) | (((val as u32) & 0x01) << 3usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn arb_lost(&self) -> bool {
                let val = (self.0 >> 12usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_arb_lost(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 12usize)) | (((val as u32) & 0x01) << 12usize);
            }
        }
        impl Default for TxAbrtSource {
            #[inline(always)]
            fn default() -> TxAbrtSource {
                TxAbrtSource(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for TxAbrtSource {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("TxAbrtSource")
                    .field("addr7_noack", &self.addr7_noack())
                    .field("txdata_noack", &self.txdata_noack())
                    .field("arb_lost", &self.arb_lost())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for TxAbrtSource {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "TxAbrtSource {{ addr7_noack: {=bool:?}, txdata_noack: {=bool:?}, arb_lost: {=bool:?} }}" , self . addr7_noack () , self . txdata_noack () , self . arb_lost ())
            }
        }
    }
    pub mod vals {
        #[repr(u8)]
        #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
        #[cfg_attr(feature = "debug", derive(Debug))]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub enum Speed {
            _RESERVED_0 = 0x0,
            #[doc = "100 kHz."]
            STANDARD = 0x01,
            #[doc = "400 kHz."]
            FAST = 0x02,
            _RESERVED_3 = 0x03,
        }
        impl Speed {
            #[inline(always)]
            pub const fn from_bits(val: u8) -> Speed {
                unsafe { core::mem::transmute(val & 0x03) }
            }
            #[inline(always)]
            pub const fn to_bits(self) -> u8 {
                unsafe { core::mem::transmute(self) }
            }
        }
        impl From<u8> for Speed {
            #[inline(always)]
            fn from(val: u8) -> Speed {
                Speed::from_bits(val)
            }
        }
        impl From<Speed> for u8 {
            #[inline(always)]
            fn from(val: Speed) -> u8 {
                Speed::to_bits(val)
            }
        }
    }
}
pub mod iomux {
    #[doc = "Pin function multiplexing. Pin bits use the dense pin index (P0..P3, P7, P9, ...)."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Iomux {
        ptr: *mut u8,
    }
    unsafe impl Send for Iomux {}
    unsafe impl Sync for Iomux {}
    impl Iomux {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[doc = "Analog function of P11..P25 (bit 0 = P11)."]
        #[inline(always)]
        pub const fn analog_io_en(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[inline(always)]
        pub const fn spi_debug_en(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[inline(always)]
        pub const fn debug_mux_en(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[doc = "Pin driven by its `gpio_sel` function instead of GPIO."]
        #[inline(always)]
        pub const fn full_mux0_en(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0cusize) as _) }
        }
        #[inline(always)]
        pub const fn full_mux1_en(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x10usize) as _) }
        }
        #[inline(always)]
        pub const fn gpio_pad_en(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x14usize) as _) }
        }
        #[doc = "Function of pins 4n..4n+3."]
        #[inline(always)]
        pub const fn gpio_sel(
            self,
            n: usize,
        ) -> crate::common::Reg<regs::GpioSel, crate::common::RW> {
            assert!(n < 9usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x18usize + n * 4usize) as _)
            }
        }
        #[inline(always)]
        pub const fn pad_pe0(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x3cusize) as _) }
        }
        #[inline(always)]
        pub const fn pad_pe1(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x40usize) as _) }
        }
        #[inline(always)]
        pub const fn pad_ps0(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x44usize) as _) }
        }
        #[inline(always)]
        pub const fn pad_ps1(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x48usize) as _) }
        }
        #[inline(always)]
        pub const fn keyscan_in_en(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x4cusize) as _) }
        }
        #[inline(always)]
        pub const fn keyscan_out_en(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x50usize) as _) }
        }
    }
    pub mod regs {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct GpioSel(pub u32);
        impl GpioSel {
            #[must_use]
            #[inline(always)]
            pub const fn sel(&self, n: usize) -> super::vals::Fmux {
                assert!(n < 4usize);
                let offs = 0usize + n * 8usize;
                let val = (self.0 >> offs) & 0x3f;
                super::vals::Fmux::from_bits(val as u8)
            }
            #[inline(always)]
            pub const fn set_sel(&mut self, n: usize, val: super::vals::Fmux) {
                assert!(n < 4usize);
                let offs = 0usize + n * 8usize;
                self.0 = (self.0 & !(0x3f << offs)) | (((val.to_bits() as u32) & 0x3f) << offs);
            }
        }
        impl Default for GpioSel {
            #[inline(always)]
            fn default() -> GpioSel {
                GpioSel(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for GpioSel {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("GpioSel")
                    .field("sel[0]", &self.sel(0usize))
                    .field("sel[1]", &self.sel(1usize))
                    .field("sel[2]", &self.sel(2usize))
                    .field("sel[3]", &self.sel(3usize))
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for GpioSel {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "GpioSel {{ sel[0]: {:?}, sel[1]: {:?}, sel[2]: {:?}, sel[3]: {:?} }}",
                    self.sel(0usize),
                    self.sel(1usize),
                    self.sel(2usize),
                    self.sel(3usize)
                )
            }
        }
    }
    pub mod vals {
        #[repr(u8)]
        #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
        #[cfg_attr(feature = "debug", derive(Debug))]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub enum Fmux {
            I2C0_SCL = 0x0,
            I2C0_SDA = 0x01,
            I2C1_SCL = 0x02,
            I2C1_SDA = 0x03,
            UART0_TX = 0x04,
            UART0_RX = 0x05,
            RF_RX_EN = 0x06,
            RF_TX_EN = 0x07,
            UART1_TX = 0x08,
            UART1_RX = 0x09,
            PWM0 = 0x0a,
            PWM1 = 0x0b,
            PWM2 = 0x0c,
            PWM3 = 0x0d,
            PWM4 = 0x0e,
            PWM5 = 0x0f,
            SPI0_SCK = 0x10,
            SPI0_SSN = 0x11,
            SPI0_TX = 0x12,
            SPI0_RX = 0x13,
            SPI1_SCK = 0x14,
            SPI1_SSN = 0x15,
            SPI1_TX = 0x16,
            SPI1_RX = 0x17,
            CHAX = 0x18,
            CHBX = 0x19,
            CHIX = 0x1a,
            CHAY = 0x1b,
            CHBY = 0x1c,
            CHIY = 0x1d,
            CHAZ = 0x1e,
            CHBZ = 0x1f,
            CHIZ = 0x20,
            CLK1P28M = 0x21,
            ADCC = 0x22,
            ANT_SEL_0 = 0x23,
            ANT_SEL_1 = 0x24,
            ANT_SEL_2 = 0x25,
            _RESERVED_26 = 0x26,
            _RESERVED_27 = 0x27,
            _RESERVED_28 = 0x28,
            _RESERVED_29 = 0x29,
            _RESERVED_2a = 0x2a,
            _RESERVED_2b = 0x2b,
            _RESERVED_2c = 0x2c,
            _RESERVED_2d = 0x2d,
            _RESERVED_2e = 0x2e,
            _RESERVED_2f = 0x2f,
            _RESERVED_30 = 0x30,
            _RESERVED_31 = 0x31,
            _RESERVED_32 = 0x32,
            _RESERVED_33 = 0x33,
            _RESERVED_34 = 0x34,
            _RESERVED_35 = 0x35,
            _RESERVED_36 = 0x36,
            _RESERVED_37 = 0x37,
            _RESERVED_38 = 0x38,
            _RESERVED_39 = 0x39,
            _RESERVED_3a = 0x3a,
            _RESERVED_3b = 0x3b,
            _RESERVED_3c = 0x3c,
            _RESERVED_3d = 0x3d,
            _RESERVED_3e = 0x3e,
            _RESERVED_3f = 0x3f,
        }
        impl Fmux {
            #[inline(always)]
            pub const fn from_bits(val: u8) -> Fmux {
                unsafe { core::mem::transmute(val & 0x3f) }
            }
            #[inline(always)]
            pub const fn to_bits(self) -> u8 {
                unsafe { core::mem::transmute(self) }
            }
        }
        impl From<u8> for Fmux {
            #[inline(always)]
            fn from(val: u8) -> Fmux {
                Fmux::from_bits(val)
            }
        }
        impl From<Fmux> for u8 {
            #[inline(always)]
            fn from(val: Fmux) -> u8 {
                Fmux::to_bits(val)
            }
        }
    }
}
pub mod kscan {
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Kscan {
        ptr: *mut u8,
    }
    unsafe impl Send for Kscan {}
    unsafe impl Sync for Kscan {}
    impl Kscan {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[inline(always)]
        pub const fn ctrl0(self) -> crate::common::Reg<regs::Ctrl0, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[inline(always)]
        pub const fn ctrl1(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[inline(always)]
        pub const fn mk_in_en(self) -> crate::common::Reg<regs::MkInEn, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[inline(always)]
        pub const fn mkc(self, n: usize) -> crate::common::Reg<regs::Mkc, crate::common::R> {
            assert!(n < 6usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0cusize + n * 4usize) as _)
            }
        }
    }
    pub mod regs {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Ctrl0(pub u32);
        impl Ctrl0 {
            #[must_use]
            #[inline(always)]
            pub const fn enable(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_enable(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn interrupt_enable(&self) -> bool {
                let val = (self.0 >> 1usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_interrupt_enable(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 1usize)) | (((val as u32) & 0x01) << 1usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn column_enable(&self, n: usize) -> bool {
                assert!(n < 12usize);
                let offs = 2usize + n * 1usize;
                let val = (self.0 >> offs) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_column_enable(&mut self, n: usize, val: bool) {
                assert!(n < 12usize);
                let offs = 2usize + n * 1usize;
                self.0 = (self.0 & !(0x01 << offs)) | (((val as u32) & 0x01) << offs);
            }
            #[must_use]
            #[inline(always)]
            pub const fn ignore_multiple_keys(&self) -> bool {
                let val = (self.0 >> 20usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_ignore_multiple_keys(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 20usize)) | (((val as u32) & 0x01) << 20usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn sense(&self) -> super::vals::Sense {
                let val = (self.0 >> 23usize) & 0x01;
                super::vals::Sense::from_bits(val as u8)
            }
            #[inline(always)]
            pub const fn set_sense(&mut self, val: super::vals::Sense) {
                self.0 =
                    (self.0 & !(0x01 << 23usize)) | (((val.to_bits() as u32) & 0x01) << 23usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn interval(&self) -> u8 {
                let val = (self.0 >> 24usize) & 0xff;
                val as u8
            }
            #[inline(always)]
            pub const fn set_interval(&mut self, val: u8) {
                self.0 = (self.0 & !(0xff << 24usize)) | (((val as u32) & 0xff) << 24usize);
            }
        }
        impl Default for Ctrl0 {
            #[inline(always)]
            fn default() -> Ctrl0 {
                Ctrl0(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Ctrl0 {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Ctrl0")
                    .field("enable", &self.enable())
                    .field("interrupt_enable", &self.interrupt_enable())
                    .field("column_enable[0]", &self.column_enable(0usize))
                    .field("column_enable[1]", &self.column_enable(1usize))
                    .field("column_enable[2]", &self.column_enable(2usize))
                    .field("column_enable[3]", &self.column_enable(3usize))
                    .field("column_enable[4]", &self.column_enable(4usize))
                    .field("column_enable[5]", &self.column_enable(5usize))
                    .field("column_enable[6]", &self.column_enable(6usize))
                    .field("column_enable[7]", &self.column_enable(7usize))
                    .field("column_enable[8]", &self.column_enable(8usize))
                    .field("column_enable[9]", &self.column_enable(9usize))
                    .field("column_enable[10]", &self.column_enable(10usize))
                    .field("column_enable[11]", &self.column_enable(11usize))
                    .field("ignore_multiple_keys", &self.ignore_multiple_keys())
                    .field("sense", &self.sense())
                    .field("interval", &self.interval())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Ctrl0 {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Ctrl0 {{ enable: {=bool:?}, interrupt_enable: {=bool:?}, column_enable[0]: {=bool:?}, column_enable[1]: {=bool:?}, column_enable[2]: {=bool:?}, column_enable[3]: {=bool:?}, column_enable[4]: {=bool:?}, column_enable[5]: {=bool:?}, column_enable[6]: {=bool:?}, column_enable[7]: {=bool:?}, column_enable[8]: {=bool:?}, column_enable[9]: {=bool:?}, column_enable[10]: {=bool:?}, column_enable[11]: {=bool:?}, ignore_multiple_keys: {=bool:?}, sense: {:?}, interval: {=u8:?} }}" , self . enable () , self . interrupt_enable () , self . column_enable (0usize) , self . column_enable (1usize) , self . column_enable (2usize) , self . column_enable (3usize) , self . column_enable (4usize) , self . column_enable (5usize) , self . column_enable (6usize) , self . column_enable (7usize) , self . column_enable (8usize) , self . column_enable (9usize) , self . column_enable (10usize) , self . column_enable (11usize) , self . ignore_multiple_keys () , self . sense () , self . interval ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct MkInEn(pub u32);
        impl MkInEn {
            #[must_use]
            #[inline(always)]
            pub const fn row_enable(&self, n: usize) -> bool {
                assert!(n < 11usize);
                let offs = 0usize + n * 1usize;
                let val = (self.0 >> offs) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_row_enable(&mut self, n: usize, val: bool) {
                assert!(n < 11usize);
                let offs = 0usize + n * 1usize;
                self.0 = (self.0 & !(0x01 << offs)) | (((val as u32) & 0x01) << offs);
            }
        }
        impl Default for MkInEn {
            #[inline(always)]
            fn default() -> MkInEn {
                MkInEn(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for MkInEn {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("MkInEn")
                    .field("row_enable[0]", &self.row_enable(0usize))
                    .field("row_enable[1]", &self.row_enable(1usize))
                    .field("row_enable[2]", &self.row_enable(2usize))
                    .field("row_enable[3]", &self.row_enable(3usize))
                    .field("row_enable[4]", &self.row_enable(4usize))
                    .field("row_enable[5]", &self.row_enable(5usize))
                    .field("row_enable[6]", &self.row_enable(6usize))
                    .field("row_enable[7]", &self.row_enable(7usize))
                    .field("row_enable[8]", &self.row_enable(8usize))
                    .field("row_enable[9]", &self.row_enable(9usize))
                    .field("row_enable[10]", &self.row_enable(10usize))
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for MkInEn {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "MkInEn {{ row_enable[0]: {=bool:?}, row_enable[1]: {=bool:?}, row_enable[2]: {=bool:?}, row_enable[3]: {=bool:?}, row_enable[4]: {=bool:?}, row_enable[5]: {=bool:?}, row_enable[6]: {=bool:?}, row_enable[7]: {=bool:?}, row_enable[8]: {=bool:?}, row_enable[9]: {=bool:?}, row_enable[10]: {=bool:?} }}" , self . row_enable (0usize) , self . row_enable (1usize) , self . row_enable (2usize) , self . row_enable (3usize) , self . row_enable (4usize) , self . row_enable (5usize) , self . row_enable (6usize) , self . row_enable (7usize) , self . row_enable (8usize) , self . row_enable (9usize) , self . row_enable (10usize))
            }
        }
        #[doc = "Scan result for two successive columns."]
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Mkc(pub u32);
        impl Mkc {
            #[must_use]
            #[inline(always)]
            pub const fn first_column(&self) -> u16 {
                let val = (self.0 >> 0usize) & 0xffff;
                val as u16
            }
            #[inline(always)]
            pub const fn set_first_column(&mut self, val: u16) {
                self.0 = (self.0 & !(0xffff << 0usize)) | (((val as u32) & 0xffff) << 0usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn second_column(&self) -> u16 {
                let val = (self.0 >> 16usize) & 0xffff;
                val as u16
            }
            #[inline(always)]
            pub const fn set_second_column(&mut self, val: u16) {
                self.0 = (self.0 & !(0xffff << 16usize)) | (((val as u32) & 0xffff) << 16usize);
            }
        }
        impl Default for Mkc {
            #[inline(always)]
            fn default() -> Mkc {
                Mkc(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Mkc {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Mkc")
                    .field("first_column", &self.first_column())
                    .field("second_column", &self.second_column())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Mkc {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "Mkc {{ first_column: {=u16:?}, second_column: {=u16:?} }}",
                    self.first_column(),
                    self.second_column()
                )
            }
        }
    }
    pub mod vals {
        #[repr(u8)]
        #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
        #[cfg_attr(feature = "debug", derive(Debug))]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub enum Sense {
            High = 0x0,
            Low = 0x01,
        }
        impl Sense {
            #[inline(always)]
            pub const fn from_bits(val: u8) -> Sense {
                unsafe { core::mem::transmute(val & 0x01) }
            }
            #[inline(always)]
            pub const fn to_bits(self) -> u8 {
                unsafe { core::mem::transmute(self) }
            }
        }
        impl From<u8> for Sense {
            #[inline(always)]
            fn from(val: u8) -> Sense {
                Sense::from_bits(val)
            }
        }
        impl From<Sense> for u8 {
            #[inline(always)]
            fn from(val: Sense) -> u8 {
                Sense::to_bits(val)
            }
        }
    }
}
pub mod ll {
    #[doc = "Link-layer packet engine of the baseband."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Ll {
        ptr: *mut u8,
    }
    unsafe impl Send for Ll {}
    unsafe impl Sync for Ll {}
    impl Ll {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[doc = "Write 1 to start the configured mode."]
        #[inline(always)]
        pub const fn trigger(self) -> crate::common::Reg<u32, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[inline(always)]
        pub const fn mode(self) -> crate::common::Reg<regs::Mode, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[inline(always)]
        pub const fn int_mask(self) -> crate::common::Reg<regs::Irq, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0cusize) as _) }
        }
        #[inline(always)]
        pub const fn int_status(self) -> crate::common::Reg<regs::Irq, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x10usize) as _) }
        }
        #[inline(always)]
        pub const fn int_clear(self) -> crate::common::Reg<regs::Irq, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x14usize) as _) }
        }
        #[inline(always)]
        pub const fn tx_rx_interval(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x18usize) as _) }
        }
        #[inline(always)]
        pub const fn rx_tx_interval(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x1cusize) as _) }
        }
        #[inline(always)]
        pub const fn tx_rx_release(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x20usize) as _) }
        }
        #[doc = "First RX window, us."]
        #[inline(always)]
        pub const fn rx_timeout_1st(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x24usize) as _) }
        }
        #[doc = "Following RX windows, us."]
        #[inline(always)]
        pub const fn rx_timeout(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x28usize) as _) }
        }
        #[inline(always)]
        pub const fn empty_head(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x2cusize) as _) }
        }
        #[inline(always)]
        pub const fn rx_pkt_stats(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x30usize) as _) }
        }
        #[inline(always)]
        pub const fn bypass(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x38usize) as _) }
        }
        #[inline(always)]
        pub const fn md_sn_nesn(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x3cusize) as _) }
        }
        #[inline(always)]
        pub const fn tfifo_info(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x50usize) as _) }
        }
        #[inline(always)]
        pub const fn rfifo_info(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x54usize) as _) }
        }
        #[inline(always)]
        pub const fn fifo_reset(self) -> crate::common::Reg<regs::FifoReset, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x58usize) as _) }
        }
        #[inline(always)]
        pub const fn rd_cnt_last(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x5cusize) as _) }
        }
        #[inline(always)]
        pub const fn loop_timeout(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x60usize) as _) }
        }
        #[inline(always)]
        pub const fn loop_nack_num(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x64usize) as _) }
        }
        #[inline(always)]
        pub const fn ign_rfifo(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x68usize) as _) }
        }
        #[inline(always)]
        pub const fn fifo_space(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x74usize) as _) }
        }
    }
    pub mod regs {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct FifoReset(pub u32);
        impl FifoReset {
            #[must_use]
            #[inline(always)]
            pub const fn tfifo(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_tfifo(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn rfifo(&self) -> bool {
                let val = (self.0 >> 8usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_rfifo(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 8usize)) | (((val as u32) & 0x01) << 8usize);
            }
        }
        impl Default for FifoReset {
            #[inline(always)]
            fn default() -> FifoReset {
                FifoReset(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for FifoReset {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("FifoReset")
                    .field("tfifo", &self.tfifo())
                    .field("rfifo", &self.rfifo())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for FifoReset {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "FifoReset {{ tfifo: {=bool:?}, rfifo: {=bool:?} }}",
                    self.tfifo(),
                    self.rfifo()
                )
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Irq(pub u32);
        impl Irq {
            #[doc = "Mode done."]
            #[must_use]
            #[inline(always)]
            pub const fn md(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[doc = "Mode done."]
            #[inline(always)]
            pub const fn set_md(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[doc = "CRC error."]
            #[must_use]
            #[inline(always)]
            pub const fn cerr(&self) -> bool {
                let val = (self.0 >> 1usize) & 0x01;
                val != 0
            }
            #[doc = "CRC error."]
            #[inline(always)]
            pub const fn set_cerr(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 1usize)) | (((val as u32) & 0x01) << 1usize);
            }
            #[doc = "RX timeout."]
            #[must_use]
            #[inline(always)]
            pub const fn rto(&self) -> bool {
                let val = (self.0 >> 2usize) & 0x01;
                val != 0
            }
            #[doc = "RX timeout."]
            #[inline(always)]
            pub const fn set_rto(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 2usize)) | (((val as u32) & 0x01) << 2usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn rfull(&self) -> bool {
                let val = (self.0 >> 3usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_rfull(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 3usize)) | (((val as u32) & 0x01) << 3usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn rhalf(&self) -> bool {
                let val = (self.0 >> 4usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_rhalf(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 4usize)) | (((val as u32) & 0x01) << 4usize);
            }
            #[doc = "TX done."]
            #[must_use]
            #[inline(always)]
            pub const fn td(&self) -> bool {
                let val = (self.0 >> 8usize) & 0x01;
                val != 0
            }
            #[doc = "TX done."]
            #[inline(always)]
            pub const fn set_td(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 8usize)) | (((val as u32) & 0x01) << 8usize);
            }
            #[doc = "RX done."]
            #[must_use]
            #[inline(always)]
            pub const fn rd(&self) -> bool {
                let val = (self.0 >> 9usize) & 0x01;
                val != 0
            }
            #[doc = "RX done."]
            #[inline(always)]
            pub const fn set_rd(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 9usize)) | (((val as u32) & 0x01) << 9usize);
            }
            #[doc = "CRC ok."]
            #[must_use]
            #[inline(always)]
            pub const fn cok(&self) -> bool {
                let val = (self.0 >> 10usize) & 0x01;
                val != 0
            }
            #[doc = "CRC ok."]
            #[inline(always)]
            pub const fn set_cok(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 10usize)) | (((val as u32) & 0x01) << 10usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn cerr2(&self) -> bool {
                let val = (self.0 >> 11usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_cerr2(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 11usize)) | (((val as u32) & 0x01) << 11usize);
            }
            #[doc = "Loop timeout."]
            #[must_use]
            #[inline(always)]
            pub const fn lto(&self) -> bool {
                let val = (self.0 >> 12usize) & 0x01;
                val != 0
            }
            #[doc = "Loop timeout."]
            #[inline(always)]
            pub const fn set_lto(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 12usize)) | (((val as u32) & 0x01) << 12usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn nack(&self) -> bool {
                let val = (self.0 >> 13usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_nack(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 13usize)) | (((val as u32) & 0x01) << 13usize);
            }
        }
        impl Default for Irq {
            #[inline(always)]
            fn default() -> Irq {
                Irq(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Irq {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Irq")
                    .field("md", &self.md())
                    .field("cerr", &self.cerr())
                    .field("rto", &self.rto())
                    .field("rfull", &self.rfull())
                    .field("rhalf", &self.rhalf())
                    .field("td", &self.td())
                    .field("rd", &self.rd())
                    .field("cok", &self.cok())
                    .field("cerr2", &self.cerr2())
                    .field("lto", &self.lto())
                    .field("nack", &self.nack())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Irq {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Irq {{ md: {=bool:?}, cerr: {=bool:?}, rto: {=bool:?}, rfull: {=bool:?}, rhalf: {=bool:?}, td: {=bool:?}, rd: {=bool:?}, cok: {=bool:?}, cerr2: {=bool:?}, lto: {=bool:?}, nack: {=bool:?} }}" , self . md () , self . cerr () , self . rto () , self . rfull () , self . rhalf () , self . td () , self . rd () , self . cok () , self . cerr2 () , self . lto () , self . nack ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Mode(pub u32);
        impl Mode {
            #[must_use]
            #[inline(always)]
            pub const fn mode(&self) -> super::vals::Mode {
                let val = (self.0 >> 0usize) & 0xff;
                super::vals::Mode::from_bits(val as u8)
            }
            #[inline(always)]
            pub const fn set_mode(&mut self, val: super::vals::Mode) {
                self.0 = (self.0 & !(0xff << 0usize)) | (((val.to_bits() as u32) & 0xff) << 0usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn tx_num(&self) -> u8 {
                let val = (self.0 >> 8usize) & 0xff;
                val as u8
            }
            #[inline(always)]
            pub const fn set_tx_num(&mut self, val: u8) {
                self.0 = (self.0 & !(0xff << 8usize)) | (((val as u32) & 0xff) << 8usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn rx_num(&self) -> u8 {
                let val = (self.0 >> 16usize) & 0xff;
                val as u8
            }
            #[inline(always)]
            pub const fn set_rx_num(&mut self, val: u8) {
                self.0 = (self.0 & !(0xff << 16usize)) | (((val as u32) & 0xff) << 16usize);
            }
        }
        impl Default for Mode {
            #[inline(always)]
            fn default() -> Mode {
                Mode(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Mode {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Mode")
                    .field("mode", &self.mode())
                    .field("tx_num", &self.tx_num())
                    .field("rx_num", &self.rx_num())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Mode {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "Mode {{ mode: {:?}, tx_num: {=u8:?}, rx_num: {=u8:?} }}",
                    self.mode(),
                    self.tx_num(),
                    self.rx_num()
                )
            }
        }
    }
    pub mod vals {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
        pub struct Mode(u8);
        impl Mode {
            #[doc = "Single TX."]
            pub const STX: Self = Self(0x0);
            #[doc = "Single RX."]
            pub const SRX: Self = Self(0x01);
            #[doc = "TX then RX."]
            pub const TRX: Self = Self(0x02);
            #[doc = "RX then TX."]
            pub const RTX: Self = Self(0x03);
            #[doc = "TX/RX loop."]
            pub const TRLP: Self = Self(0x04);
            #[doc = "RX/TX loop."]
            pub const RTLP: Self = Self(0x05);
        }
        impl Mode {
            pub const fn from_bits(val: u8) -> Mode {
                Self(val & 0xff)
            }
            pub const fn to_bits(self) -> u8 {
                self.0
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Mode {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                match self.0 {
                    0x0 => f.write_str("STX"),
                    0x01 => f.write_str("SRX"),
                    0x02 => f.write_str("TRX"),
                    0x03 => f.write_str("RTX"),
                    0x04 => f.write_str("TRLP"),
                    0x05 => f.write_str("RTLP"),
                    other => core::write!(f, "0x{:02X}", other),
                }
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Mode {
            fn format(&self, f: defmt::Formatter) {
                match self.0 {
                    0x0 => defmt::write!(f, "STX"),
                    0x01 => defmt::write!(f, "SRX"),
                    0x02 => defmt::write!(f, "TRX"),
                    0x03 => defmt::write!(f, "RTX"),
                    0x04 => defmt::write!(f, "TRLP"),
                    0x05 => defmt::write!(f, "RTLP"),
                    other => defmt::write!(f, "0x{:02X}", other),
                }
            }
        }
        impl From<u8> for Mode {
            #[inline(always)]
            fn from(val: u8) -> Mode {
                Mode::from_bits(val)
            }
        }
        impl From<Mode> for u8 {
            #[inline(always)]
            fn from(val: Mode) -> u8 {
                Mode::to_bits(val)
            }
        }
    }
}
pub mod pcr {
    #[doc = "Clock gating and resets (PCR)."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Pcr {
        ptr: *mut u8,
    }
    unsafe impl Send for Pcr {}
    unsafe impl Sync for Pcr {}
    impl Pcr {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[doc = "APB peripheral resets; a bit low holds the module in reset."]
        #[inline(always)]
        pub const fn sw_reset0(self) -> crate::common::Reg<regs::Reset0, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[doc = "Writing 0 resets the whole SoC."]
        #[inline(always)]
        pub const fn sw_reset1(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[doc = "APB peripheral clock gates."]
        #[inline(always)]
        pub const fn sw_clk(self) -> crate::common::Reg<regs::Clk, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[doc = "Core-side module resets."]
        #[inline(always)]
        pub const fn sw_reset2(self) -> crate::common::Reg<regs::Reset2, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0cusize) as _) }
        }
        #[inline(always)]
        pub const fn sw_reset3(self) -> crate::common::Reg<regs::Reset3, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x10usize) as _) }
        }
        #[doc = "Core-side module clock gates."]
        #[inline(always)]
        pub const fn sw_clk1(self) -> crate::common::Reg<regs::Clk1, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x14usize) as _) }
        }
        #[inline(always)]
        pub const fn apb_clk(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x18usize) as _) }
        }
        #[inline(always)]
        pub const fn apb_clk_update(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x1cusize) as _) }
        }
        #[inline(always)]
        pub const fn cache_clock_gate(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x20usize) as _) }
        }
        #[inline(always)]
        pub const fn cache_rst(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x24usize) as _) }
        }
        #[inline(always)]
        pub const fn cache_bypass(
            self,
        ) -> crate::common::Reg<regs::CacheBypass, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x28usize) as _) }
        }
    }
    pub mod regs {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct CacheBypass(pub u32);
        impl CacheBypass {
            #[doc = "Bypass the XIP cache."]
            #[must_use]
            #[inline(always)]
            pub const fn bypass(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[doc = "Bypass the XIP cache."]
            #[inline(always)]
            pub const fn set_bypass(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
        }
        impl Default for CacheBypass {
            #[inline(always)]
            fn default() -> CacheBypass {
                CacheBypass(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for CacheBypass {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("CacheBypass")
                    .field("bypass", &self.bypass())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for CacheBypass {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(f, "CacheBypass {{ bypass: {=bool:?} }}", self.bypass())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Clk(pub u32);
        impl Clk {
            #[must_use]
            #[inline(always)]
            pub const fn dma(&self) -> bool {
                let val = (self.0 >> 3usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_dma(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 3usize)) | (((val as u32) & 0x01) << 3usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn aes(&self) -> bool {
                let val = (self.0 >> 4usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_aes(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 4usize)) | (((val as u32) & 0x01) << 4usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn iomux(&self) -> bool {
                let val = (self.0 >> 7usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_iomux(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 7usize)) | (((val as u32) & 0x01) << 7usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn uart0(&self) -> bool {
                let val = (self.0 >> 8usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_uart0(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 8usize)) | (((val as u32) & 0x01) << 8usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn i2c0(&self) -> bool {
                let val = (self.0 >> 9usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_i2c0(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 9usize)) | (((val as u32) & 0x01) << 9usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn i2c1(&self) -> bool {
                let val = (self.0 >> 10usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_i2c1(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 10usize)) | (((val as u32) & 0x01) << 10usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn spi0(&self) -> bool {
                let val = (self.0 >> 11usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_spi0(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 11usize)) | (((val as u32) & 0x01) << 11usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn spi1(&self) -> bool {
                let val = (self.0 >> 12usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_spi1(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 12usize)) | (((val as u32) & 0x01) << 12usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn gpio(&self) -> bool {
                let val = (self.0 >> 13usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_gpio(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 13usize)) | (((val as u32) & 0x01) << 13usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn qdec(&self) -> bool {
                let val = (self.0 >> 15usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_qdec(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 15usize)) | (((val as u32) & 0x01) << 15usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn adcc(&self) -> bool {
                let val = (self.0 >> 17usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_adcc(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 17usize)) | (((val as u32) & 0x01) << 17usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn pwm(&self) -> bool {
                let val = (self.0 >> 18usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_pwm(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 18usize)) | (((val as u32) & 0x01) << 18usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn spif(&self) -> bool {
                let val = (self.0 >> 19usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_spif(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 19usize)) | (((val as u32) & 0x01) << 19usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn voc(&self) -> bool {
                let val = (self.0 >> 20usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_voc(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 20usize)) | (((val as u32) & 0x01) << 20usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn timer5(&self) -> bool {
                let val = (self.0 >> 21usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_timer5(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 21usize)) | (((val as u32) & 0x01) << 21usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn timer6(&self) -> bool {
                let val = (self.0 >> 22usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_timer6(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 22usize)) | (((val as u32) & 0x01) << 22usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn uart1(&self) -> bool {
                let val = (self.0 >> 25usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_uart1(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 25usize)) | (((val as u32) & 0x01) << 25usize);
            }
        }
        impl Default for Clk {
            #[inline(always)]
            fn default() -> Clk {
                Clk(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Clk {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Clk")
                    .field("dma", &self.dma())
                    .field("aes", &self.aes())
                    .field("iomux", &self.iomux())
                    .field("uart0", &self.uart0())
                    .field("i2c0", &self.i2c0())
                    .field("i2c1", &self.i2c1())
                    .field("spi0", &self.spi0())
                    .field("spi1", &self.spi1())
                    .field("gpio", &self.gpio())
                    .field("qdec", &self.qdec())
                    .field("adcc", &self.adcc())
                    .field("pwm", &self.pwm())
                    .field("spif", &self.spif())
                    .field("voc", &self.voc())
                    .field("timer5", &self.timer5())
                    .field("timer6", &self.timer6())
                    .field("uart1", &self.uart1())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Clk {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Clk {{ dma: {=bool:?}, aes: {=bool:?}, iomux: {=bool:?}, uart0: {=bool:?}, i2c0: {=bool:?}, i2c1: {=bool:?}, spi0: {=bool:?}, spi1: {=bool:?}, gpio: {=bool:?}, qdec: {=bool:?}, adcc: {=bool:?}, pwm: {=bool:?}, spif: {=bool:?}, voc: {=bool:?}, timer5: {=bool:?}, timer6: {=bool:?}, uart1: {=bool:?} }}" , self . dma () , self . aes () , self . iomux () , self . uart0 () , self . i2c0 () , self . i2c1 () , self . spi0 () , self . spi1 () , self . gpio () , self . qdec () , self . adcc () , self . pwm () , self . spif () , self . voc () , self . timer5 () , self . timer6 () , self . uart1 ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Clk1(pub u32);
        impl Clk1 {
            #[doc = "Baseband."]
            #[must_use]
            #[inline(always)]
            pub const fn bb(&self) -> bool {
                let val = (self.0 >> 3usize) & 0x01;
                val != 0
            }
            #[doc = "Baseband."]
            #[inline(always)]
            pub const fn set_bb(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 3usize)) | (((val as u32) & 0x01) << 3usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn timer(&self) -> bool {
                let val = (self.0 >> 4usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_timer(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 4usize)) | (((val as u32) & 0x01) << 4usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn wdt(&self) -> bool {
                let val = (self.0 >> 5usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_wdt(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 5usize)) | (((val as u32) & 0x01) << 5usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn com(&self) -> bool {
                let val = (self.0 >> 6usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_com(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 6usize)) | (((val as u32) & 0x01) << 6usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn kscan(&self) -> bool {
                let val = (self.0 >> 7usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_kscan(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 7usize)) | (((val as u32) & 0x01) << 7usize);
            }
            #[doc = "Baseband registers."]
            #[must_use]
            #[inline(always)]
            pub const fn bbreg(&self) -> bool {
                let val = (self.0 >> 9usize) & 0x01;
                val != 0
            }
            #[doc = "Baseband registers."]
            #[inline(always)]
            pub const fn set_bbreg(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 9usize)) | (((val as u32) & 0x01) << 9usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn timer1(&self) -> bool {
                let val = (self.0 >> 21usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_timer1(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 21usize)) | (((val as u32) & 0x01) << 21usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn timer2(&self) -> bool {
                let val = (self.0 >> 22usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_timer2(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 22usize)) | (((val as u32) & 0x01) << 22usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn timer3(&self) -> bool {
                let val = (self.0 >> 23usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_timer3(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 23usize)) | (((val as u32) & 0x01) << 23usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn timer4(&self) -> bool {
                let val = (self.0 >> 24usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_timer4(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 24usize)) | (((val as u32) & 0x01) << 24usize);
            }
        }
        impl Default for Clk1 {
            #[inline(always)]
            fn default() -> Clk1 {
                Clk1(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Clk1 {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Clk1")
                    .field("bb", &self.bb())
                    .field("timer", &self.timer())
                    .field("wdt", &self.wdt())
                    .field("com", &self.com())
                    .field("kscan", &self.kscan())
                    .field("bbreg", &self.bbreg())
                    .field("timer1", &self.timer1())
                    .field("timer2", &self.timer2())
                    .field("timer3", &self.timer3())
                    .field("timer4", &self.timer4())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Clk1 {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Clk1 {{ bb: {=bool:?}, timer: {=bool:?}, wdt: {=bool:?}, com: {=bool:?}, kscan: {=bool:?}, bbreg: {=bool:?}, timer1: {=bool:?}, timer2: {=bool:?}, timer3: {=bool:?}, timer4: {=bool:?} }}" , self . bb () , self . timer () , self . wdt () , self . com () , self . kscan () , self . bbreg () , self . timer1 () , self . timer2 () , self . timer3 () , self . timer4 ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Reset0(pub u32);
        impl Reset0 {
            #[must_use]
            #[inline(always)]
            pub const fn dma(&self) -> bool {
                let val = (self.0 >> 3usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_dma(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 3usize)) | (((val as u32) & 0x01) << 3usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn aes(&self) -> bool {
                let val = (self.0 >> 4usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_aes(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 4usize)) | (((val as u32) & 0x01) << 4usize);
            }
            #[doc = "TIMER5 and TIMER6 share one reset."]
            #[must_use]
            #[inline(always)]
            pub const fn timer5_6(&self) -> bool {
                let val = (self.0 >> 5usize) & 0x01;
                val != 0
            }
            #[doc = "TIMER5 and TIMER6 share one reset."]
            #[inline(always)]
            pub const fn set_timer5_6(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 5usize)) | (((val as u32) & 0x01) << 5usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn iomux(&self) -> bool {
                let val = (self.0 >> 7usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_iomux(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 7usize)) | (((val as u32) & 0x01) << 7usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn uart0(&self) -> bool {
                let val = (self.0 >> 8usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_uart0(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 8usize)) | (((val as u32) & 0x01) << 8usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn i2c0(&self) -> bool {
                let val = (self.0 >> 9usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_i2c0(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 9usize)) | (((val as u32) & 0x01) << 9usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn i2c1(&self) -> bool {
                let val = (self.0 >> 10usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_i2c1(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 10usize)) | (((val as u32) & 0x01) << 10usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn spi0(&self) -> bool {
                let val = (self.0 >> 11usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_spi0(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 11usize)) | (((val as u32) & 0x01) << 11usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn spi1(&self) -> bool {
                let val = (self.0 >> 12usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_spi1(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 12usize)) | (((val as u32) & 0x01) << 12usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn gpio(&self) -> bool {
                let val = (self.0 >> 13usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_gpio(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 13usize)) | (((val as u32) & 0x01) << 13usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn qdec(&self) -> bool {
                let val = (self.0 >> 15usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_qdec(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 15usize)) | (((val as u32) & 0x01) << 15usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn adcc(&self) -> bool {
                let val = (self.0 >> 17usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_adcc(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 17usize)) | (((val as u32) & 0x01) << 17usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn pwm(&self) -> bool {
                let val = (self.0 >> 18usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_pwm(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 18usize)) | (((val as u32) & 0x01) << 18usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn spif(&self) -> bool {
                let val = (self.0 >> 19usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_spif(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 19usize)) | (((val as u32) & 0x01) << 19usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn voc(&self) -> bool {
                let val = (self.0 >> 20usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_voc(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 20usize)) | (((val as u32) & 0x01) << 20usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn uart1(&self) -> bool {
                let val = (self.0 >> 25usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_uart1(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 25usize)) | (((val as u32) & 0x01) << 25usize);
            }
        }
        impl Default for Reset0 {
            #[inline(always)]
            fn default() -> Reset0 {
                Reset0(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Reset0 {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Reset0")
                    .field("dma", &self.dma())
                    .field("aes", &self.aes())
                    .field("timer5_6", &self.timer5_6())
                    .field("iomux", &self.iomux())
                    .field("uart0", &self.uart0())
                    .field("i2c0", &self.i2c0())
                    .field("i2c1", &self.i2c1())
                    .field("spi0", &self.spi0())
                    .field("spi1", &self.spi1())
                    .field("gpio", &self.gpio())
                    .field("qdec", &self.qdec())
                    .field("adcc", &self.adcc())
                    .field("pwm", &self.pwm())
                    .field("spif", &self.spif())
                    .field("voc", &self.voc())
                    .field("uart1", &self.uart1())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Reset0 {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Reset0 {{ dma: {=bool:?}, aes: {=bool:?}, timer5_6: {=bool:?}, iomux: {=bool:?}, uart0: {=bool:?}, i2c0: {=bool:?}, i2c1: {=bool:?}, spi0: {=bool:?}, spi1: {=bool:?}, gpio: {=bool:?}, qdec: {=bool:?}, adcc: {=bool:?}, pwm: {=bool:?}, spif: {=bool:?}, voc: {=bool:?}, uart1: {=bool:?} }}" , self . dma () , self . aes () , self . timer5_6 () , self . iomux () , self . uart0 () , self . i2c0 () , self . i2c1 () , self . spi0 () , self . spi1 () , self . gpio () , self . qdec () , self . adcc () , self . pwm () , self . spif () , self . voc () , self . uart1 ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Reset2(pub u32);
        impl Reset2 {
            #[must_use]
            #[inline(always)]
            pub const fn bb(&self) -> bool {
                let val = (self.0 >> 3usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_bb(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 3usize)) | (((val as u32) & 0x01) << 3usize);
            }
            #[doc = "TIMER1..TIMER4 share one reset."]
            #[must_use]
            #[inline(always)]
            pub const fn timer1_4(&self) -> bool {
                let val = (self.0 >> 4usize) & 0x01;
                val != 0
            }
            #[doc = "TIMER1..TIMER4 share one reset."]
            #[inline(always)]
            pub const fn set_timer1_4(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 4usize)) | (((val as u32) & 0x01) << 4usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn wdt(&self) -> bool {
                let val = (self.0 >> 5usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_wdt(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 5usize)) | (((val as u32) & 0x01) << 5usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn com(&self) -> bool {
                let val = (self.0 >> 6usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_com(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 6usize)) | (((val as u32) & 0x01) << 6usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn kscan(&self) -> bool {
                let val = (self.0 >> 7usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_kscan(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 7usize)) | (((val as u32) & 0x01) << 7usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn bbreg(&self) -> bool {
                let val = (self.0 >> 9usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_bbreg(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 9usize)) | (((val as u32) & 0x01) << 9usize);
            }
            #[doc = "Baseband link layer."]
            #[must_use]
            #[inline(always)]
            pub const fn bbll(&self) -> bool {
                let val = (self.0 >> 10usize) & 0x01;
                val != 0
            }
            #[doc = "Baseband link layer."]
            #[inline(always)]
            pub const fn set_bbll(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 10usize)) | (((val as u32) & 0x01) << 10usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn bbtx(&self) -> bool {
                let val = (self.0 >> 11usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_bbtx(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 11usize)) | (((val as u32) & 0x01) << 11usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn bbrx(&self) -> bool {
                let val = (self.0 >> 12usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_bbrx(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 12usize)) | (((val as u32) & 0x01) << 12usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn bbmix(&self) -> bool {
                let val = (self.0 >> 13usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_bbmix(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 13usize)) | (((val as u32) & 0x01) << 13usize);
            }
        }
        impl Default for Reset2 {
            #[inline(always)]
            fn default() -> Reset2 {
                Reset2(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Reset2 {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Reset2")
                    .field("bb", &self.bb())
                    .field("timer1_4", &self.timer1_4())
                    .field("wdt", &self.wdt())
                    .field("com", &self.com())
                    .field("kscan", &self.kscan())
                    .field("bbreg", &self.bbreg())
                    .field("bbll", &self.bbll())
                    .field("bbtx", &self.bbtx())
                    .field("bbrx", &self.bbrx())
                    .field("bbmix", &self.bbmix())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Reset2 {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Reset2 {{ bb: {=bool:?}, timer1_4: {=bool:?}, wdt: {=bool:?}, com: {=bool:?}, kscan: {=bool:?}, bbreg: {=bool:?}, bbll: {=bool:?}, bbtx: {=bool:?}, bbrx: {=bool:?}, bbmix: {=bool:?} }}" , self . bb () , self . timer1_4 () , self . wdt () , self . com () , self . kscan () , self . bbreg () , self . bbll () , self . bbtx () , self . bbrx () , self . bbmix ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Reset3(pub u32);
        impl Reset3 {
            #[doc = "M0 system reset pulse."]
            #[must_use]
            #[inline(always)]
            pub const fn sys_reset(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[doc = "M0 system reset pulse."]
            #[inline(always)]
            pub const fn set_sys_reset(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[doc = "M0 CPU reset pulse."]
            #[must_use]
            #[inline(always)]
            pub const fn cpu_reset(&self) -> bool {
                let val = (self.0 >> 1usize) & 0x01;
                val != 0
            }
            #[doc = "M0 CPU reset pulse."]
            #[inline(always)]
            pub const fn set_cpu_reset(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 1usize)) | (((val as u32) & 0x01) << 1usize);
            }
        }
        impl Default for Reset3 {
            #[inline(always)]
            fn default() -> Reset3 {
                Reset3(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Reset3 {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Reset3")
                    .field("sys_reset", &self.sys_reset())
                    .field("cpu_reset", &self.cpu_reset())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Reset3 {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "Reset3 {{ sys_reset: {=bool:?}, cpu_reset: {=bool:?} }}",
                    self.sys_reset(),
                    self.cpu_reset()
                )
            }
        }
    }
}
pub mod pwm {
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Channel {
        ptr: *mut u8,
    }
    unsafe impl Send for Channel {}
    unsafe impl Sync for Channel {}
    impl Channel {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[inline(always)]
        pub const fn ctrl0(self) -> crate::common::Reg<regs::Ctrl0, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[inline(always)]
        pub const fn ctrl1(self) -> crate::common::Reg<regs::Ctrl1, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
    }
    #[doc = "Six PWM channels, 16-bit counters on the 16 MHz clock."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Pwm {
        ptr: *mut u8,
    }
    unsafe impl Send for Pwm {}
    unsafe impl Sync for Pwm {}
    impl Pwm {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[doc = "Global enable: bits 0 and 4."]
        #[inline(always)]
        pub const fn pwmen(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[inline(always)]
        pub const fn ch(self, n: usize) -> Channel {
            assert!(n < 6usize);
            unsafe { Channel::from_ptr(self.ptr.wrapping_add(0x04usize + n * 12usize) as _) }
        }
    }
    pub mod regs {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Ctrl0(pub u32);
        impl Ctrl0 {
            #[must_use]
            #[inline(always)]
            pub const fn en(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_en(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn pol(&self) -> bool {
                let val = (self.0 >> 4usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_pol(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 4usize)) | (((val as u32) & 0x01) << 4usize);
            }
            #[doc = "0 = count up, 1 = up and down."]
            #[must_use]
            #[inline(always)]
            pub const fn updown(&self) -> bool {
                let val = (self.0 >> 8usize) & 0x01;
                val != 0
            }
            #[doc = "0 = count up, 1 = up and down."]
            #[inline(always)]
            pub const fn set_updown(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 8usize)) | (((val as u32) & 0x01) << 8usize);
            }
            #[doc = "Prescaler 2^div."]
            #[must_use]
            #[inline(always)]
            pub const fn div(&self) -> u8 {
                let val = (self.0 >> 12usize) & 0x07;
                val as u8
            }
            #[doc = "Prescaler 2^div."]
            #[inline(always)]
            pub const fn set_div(&mut self, val: u8) {
                self.0 = (self.0 & !(0x07 << 12usize)) | (((val as u32) & 0x07) << 12usize);
            }
            #[doc = "Load CTRL1 at the end of the period."]
            #[must_use]
            #[inline(always)]
            pub const fn load(&self) -> bool {
                let val = (self.0 >> 16usize) & 0x01;
                val != 0
            }
            #[doc = "Load CTRL1 at the end of the period."]
            #[inline(always)]
            pub const fn set_load(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 16usize)) | (((val as u32) & 0x01) << 16usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn instant_load(&self) -> bool {
                let val = (self.0 >> 31usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_instant_load(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 31usize)) | (((val as u32) & 0x01) << 31usize);
            }
        }
        impl Default for Ctrl0 {
            #[inline(always)]
            fn default() -> Ctrl0 {
                Ctrl0(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Ctrl0 {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Ctrl0")
                    .field("en", &self.en())
                    .field("pol", &self.pol())
                    .field("updown", &self.updown())
                    .field("div", &self.div())
                    .field("load", &self.load())
                    .field("instant_load", &self.instant_load())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Ctrl0 {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Ctrl0 {{ en: {=bool:?}, pol: {=bool:?}, updown: {=bool:?}, div: {=u8:?}, load: {=bool:?}, instant_load: {=bool:?} }}" , self . en () , self . pol () , self . updown () , self . div () , self . load () , self . instant_load ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Ctrl1(pub u32);
        impl Ctrl1 {
            #[must_use]
            #[inline(always)]
            pub const fn top(&self) -> u16 {
                let val = (self.0 >> 0usize) & 0xffff;
                val as u16
            }
            #[inline(always)]
            pub const fn set_top(&mut self, val: u16) {
                self.0 = (self.0 & !(0xffff << 0usize)) | (((val as u32) & 0xffff) << 0usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn cmp(&self) -> u16 {
                let val = (self.0 >> 16usize) & 0xffff;
                val as u16
            }
            #[inline(always)]
            pub const fn set_cmp(&mut self, val: u16) {
                self.0 = (self.0 & !(0xffff << 16usize)) | (((val as u32) & 0xffff) << 16usize);
            }
        }
        impl Default for Ctrl1 {
            #[inline(always)]
            fn default() -> Ctrl1 {
                Ctrl1(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Ctrl1 {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Ctrl1")
                    .field("top", &self.top())
                    .field("cmp", &self.cmp())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Ctrl1 {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "Ctrl1 {{ top: {=u16:?}, cmp: {=u16:?} }}",
                    self.top(),
                    self.cmp()
                )
            }
        }
    }
}
pub mod qdec {
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Channel {
        ptr: *mut u8,
    }
    unsafe impl Send for Channel {}
    unsafe impl Sync for Channel {}
    impl Channel {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[inline(always)]
        pub const fn mode(self) -> crate::common::Reg<regs::Mode, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[doc = "Quadrature count match value."]
        #[inline(always)]
        pub const fn quadrature_hit(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[doc = "Index count match value."]
        #[inline(always)]
        pub const fn index_hit(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[inline(always)]
        pub const fn quadrature_count(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0cusize) as _) }
        }
        #[inline(always)]
        pub const fn index_count(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x10usize) as _) }
        }
    }
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Qdec {
        ptr: *mut u8,
    }
    unsafe impl Send for Qdec {}
    unsafe impl Sync for Qdec {}
    impl Qdec {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[inline(always)]
        pub const fn enable(self) -> crate::common::Reg<regs::Enable, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[inline(always)]
        pub const fn int_enable(self) -> crate::common::Reg<regs::IntEnable, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[doc = "Write one to clear the corresponding interrupt."]
        #[inline(always)]
        pub const fn int_clear(self) -> crate::common::Reg<regs::IntFlags, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[inline(always)]
        pub const fn int_status(self) -> crate::common::Reg<regs::IntFlags, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0cusize) as _) }
        }
        #[inline(always)]
        pub const fn ch(self, n: usize) -> Channel {
            assert!(n < 3usize);
            unsafe { Channel::from_ptr(self.ptr.wrapping_add(0x10usize + n * 20usize) as _) }
        }
    }
    pub mod regs {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Enable(pub u32);
        impl Enable {
            #[must_use]
            #[inline(always)]
            pub const fn channel(&self, n: usize) -> bool {
                assert!(n < 3usize);
                let offs = 0usize + n * 4usize;
                let val = (self.0 >> offs) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_channel(&mut self, n: usize, val: bool) {
                assert!(n < 3usize);
                let offs = 0usize + n * 4usize;
                self.0 = (self.0 & !(0x01 << offs)) | (((val as u32) & 0x01) << offs);
            }
        }
        impl Default for Enable {
            #[inline(always)]
            fn default() -> Enable {
                Enable(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Enable {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Enable")
                    .field("channel[0]", &self.channel(0usize))
                    .field("channel[1]", &self.channel(1usize))
                    .field("channel[2]", &self.channel(2usize))
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Enable {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Enable {{ channel[0]: {=bool:?}, channel[1]: {=bool:?}, channel[2]: {=bool:?} }}" , self . channel (0usize) , self . channel (1usize) , self . channel (2usize))
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct IntEnable(pub u32);
        impl IntEnable {
            #[must_use]
            #[inline(always)]
            pub const fn quadrature(&self, n: usize) -> bool {
                assert!(n < 3usize);
                let offs = 0usize + n * 8usize;
                let val = (self.0 >> offs) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_quadrature(&mut self, n: usize, val: bool) {
                assert!(n < 3usize);
                let offs = 0usize + n * 8usize;
                self.0 = (self.0 & !(0x01 << offs)) | (((val as u32) & 0x01) << offs);
            }
            #[must_use]
            #[inline(always)]
            pub const fn quadrature_mode(&self, n: usize) -> super::vals::IntMode {
                assert!(n < 3usize);
                let offs = 2usize + n * 8usize;
                let val = (self.0 >> offs) & 0x01;
                super::vals::IntMode::from_bits(val as u8)
            }
            #[inline(always)]
            pub const fn set_quadrature_mode(&mut self, n: usize, val: super::vals::IntMode) {
                assert!(n < 3usize);
                let offs = 2usize + n * 8usize;
                self.0 = (self.0 & !(0x01 << offs)) | (((val.to_bits() as u32) & 0x01) << offs);
            }
            #[must_use]
            #[inline(always)]
            pub const fn index(&self, n: usize) -> bool {
                assert!(n < 3usize);
                let offs = 4usize + n * 8usize;
                let val = (self.0 >> offs) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_index(&mut self, n: usize, val: bool) {
                assert!(n < 3usize);
                let offs = 4usize + n * 8usize;
                self.0 = (self.0 & !(0x01 << offs)) | (((val as u32) & 0x01) << offs);
            }
            #[must_use]
            #[inline(always)]
            pub const fn index_mode(&self, n: usize) -> super::vals::IntMode {
                assert!(n < 3usize);
                let offs = 6usize + n * 8usize;
                let val = (self.0 >> offs) & 0x01;
                super::vals::IntMode::from_bits(val as u8)
            }
            #[inline(always)]
            pub const fn set_index_mode(&mut self, n: usize, val: super::vals::IntMode) {
                assert!(n < 3usize);
                let offs = 6usize + n * 8usize;
                self.0 = (self.0 & !(0x01 << offs)) | (((val.to_bits() as u32) & 0x01) << offs);
            }
            #[doc = "Quadrature counter wraps from all ones to zero."]
            #[must_use]
            #[inline(always)]
            pub const fn f20(&self, n: usize) -> bool {
                assert!(n < 3usize);
                let offs = 24usize + n * 2usize;
                let val = (self.0 >> offs) & 0x01;
                val != 0
            }
            #[doc = "Quadrature counter wraps from all ones to zero."]
            #[inline(always)]
            pub const fn set_f20(&mut self, n: usize, val: bool) {
                assert!(n < 3usize);
                let offs = 24usize + n * 2usize;
                self.0 = (self.0 & !(0x01 << offs)) | (((val as u32) & 0x01) << offs);
            }
            #[doc = "Quadrature counter wraps from zero to all ones."]
            #[must_use]
            #[inline(always)]
            pub const fn zero_to_f(&self, n: usize) -> bool {
                assert!(n < 3usize);
                let offs = 25usize + n * 2usize;
                let val = (self.0 >> offs) & 0x01;
                val != 0
            }
            #[doc = "Quadrature counter wraps from zero to all ones."]
            #[inline(always)]
            pub const fn set_zero_to_f(&mut self, n: usize, val: bool) {
                assert!(n < 3usize);
                let offs = 25usize + n * 2usize;
                self.0 = (self.0 & !(0x01 << offs)) | (((val as u32) & 0x01) << offs);
            }
        }
        impl Default for IntEnable {
            #[inline(always)]
            fn default() -> IntEnable {
                IntEnable(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for IntEnable {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("IntEnable")
                    .field("quadrature[0]", &self.quadrature(0usize))
                    .field("quadrature[1]", &self.quadrature(1usize))
                    .field("quadrature[2]", &self.quadrature(2usize))
                    .field("quadrature_mode[0]", &self.quadrature_mode(0usize))
                    .field("quadrature_mode[1]", &self.quadrature_mode(1usize))
                    .field("quadrature_mode[2]", &self.quadrature_mode(2usize))
                    .field("index[0]", &self.index(0usize))
                    .field("index[1]", &self.index(1usize))
                    .field("index[2]", &self.index(2usize))
                    .field("index_mode[0]", &self.index_mode(0usize))
                    .field("index_mode[1]", &self.index_mode(1usize))
                    .field("index_mode[2]", &self.index_mode(2usize))
                    .field("f20[0]", &self.f20(0usize))
                    .field("f20[1]", &self.f20(1usize))
                    .field("f20[2]", &self.f20(2usize))
                    .field("zero_to_f[0]", &self.zero_to_f(0usize))
                    .field("zero_to_f[1]", &self.zero_to_f(1usize))
                    .field("zero_to_f[2]", &self.zero_to_f(2usize))
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for IntEnable {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "IntEnable {{ quadrature[0]: {=bool:?}, quadrature[1]: {=bool:?}, quadrature[2]: {=bool:?}, quadrature_mode[0]: {:?}, quadrature_mode[1]: {:?}, quadrature_mode[2]: {:?}, index[0]: {=bool:?}, index[1]: {=bool:?}, index[2]: {=bool:?}, index_mode[0]: {:?}, index_mode[1]: {:?}, index_mode[2]: {:?}, f20[0]: {=bool:?}, f20[1]: {=bool:?}, f20[2]: {=bool:?}, zero_to_f[0]: {=bool:?}, zero_to_f[1]: {=bool:?}, zero_to_f[2]: {=bool:?} }}" , self . quadrature (0usize) , self . quadrature (1usize) , self . quadrature (2usize) , self . quadrature_mode (0usize) , self . quadrature_mode (1usize) , self . quadrature_mode (2usize) , self . index (0usize) , self . index (1usize) , self . index (2usize) , self . index_mode (0usize) , self . index_mode (1usize) , self . index_mode (2usize) , self . f20 (0usize) , self . f20 (1usize) , self . f20 (2usize) , self . zero_to_f (0usize) , self . zero_to_f (1usize) , self . zero_to_f (2usize))
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct IntFlags(pub u32);
        impl IntFlags {
            #[must_use]
            #[inline(always)]
            pub const fn quadrature(&self, n: usize) -> bool {
                assert!(n < 3usize);
                let offs = 0usize + n * 8usize;
                let val = (self.0 >> offs) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_quadrature(&mut self, n: usize, val: bool) {
                assert!(n < 3usize);
                let offs = 0usize + n * 8usize;
                self.0 = (self.0 & !(0x01 << offs)) | (((val as u32) & 0x01) << offs);
            }
            #[must_use]
            #[inline(always)]
            pub const fn index(&self, n: usize) -> bool {
                assert!(n < 3usize);
                let offs = 4usize + n * 8usize;
                let val = (self.0 >> offs) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_index(&mut self, n: usize, val: bool) {
                assert!(n < 3usize);
                let offs = 4usize + n * 8usize;
                self.0 = (self.0 & !(0x01 << offs)) | (((val as u32) & 0x01) << offs);
            }
            #[doc = "Quadrature counter wraps from all ones to zero."]
            #[must_use]
            #[inline(always)]
            pub const fn f20(&self, n: usize) -> bool {
                assert!(n < 3usize);
                let offs = 24usize + n * 2usize;
                let val = (self.0 >> offs) & 0x01;
                val != 0
            }
            #[doc = "Quadrature counter wraps from all ones to zero."]
            #[inline(always)]
            pub const fn set_f20(&mut self, n: usize, val: bool) {
                assert!(n < 3usize);
                let offs = 24usize + n * 2usize;
                self.0 = (self.0 & !(0x01 << offs)) | (((val as u32) & 0x01) << offs);
            }
            #[doc = "Quadrature counter wraps from zero to all ones."]
            #[must_use]
            #[inline(always)]
            pub const fn zero_to_f(&self, n: usize) -> bool {
                assert!(n < 3usize);
                let offs = 25usize + n * 2usize;
                let val = (self.0 >> offs) & 0x01;
                val != 0
            }
            #[doc = "Quadrature counter wraps from zero to all ones."]
            #[inline(always)]
            pub const fn set_zero_to_f(&mut self, n: usize, val: bool) {
                assert!(n < 3usize);
                let offs = 25usize + n * 2usize;
                self.0 = (self.0 & !(0x01 << offs)) | (((val as u32) & 0x01) << offs);
            }
        }
        impl Default for IntFlags {
            #[inline(always)]
            fn default() -> IntFlags {
                IntFlags(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for IntFlags {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("IntFlags")
                    .field("quadrature[0]", &self.quadrature(0usize))
                    .field("quadrature[1]", &self.quadrature(1usize))
                    .field("quadrature[2]", &self.quadrature(2usize))
                    .field("index[0]", &self.index(0usize))
                    .field("index[1]", &self.index(1usize))
                    .field("index[2]", &self.index(2usize))
                    .field("f20[0]", &self.f20(0usize))
                    .field("f20[1]", &self.f20(1usize))
                    .field("f20[2]", &self.f20(2usize))
                    .field("zero_to_f[0]", &self.zero_to_f(0usize))
                    .field("zero_to_f[1]", &self.zero_to_f(1usize))
                    .field("zero_to_f[2]", &self.zero_to_f(2usize))
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for IntFlags {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "IntFlags {{ quadrature[0]: {=bool:?}, quadrature[1]: {=bool:?}, quadrature[2]: {=bool:?}, index[0]: {=bool:?}, index[1]: {=bool:?}, index[2]: {=bool:?}, f20[0]: {=bool:?}, f20[1]: {=bool:?}, f20[2]: {=bool:?}, zero_to_f[0]: {=bool:?}, zero_to_f[1]: {=bool:?}, zero_to_f[2]: {=bool:?} }}" , self . quadrature (0usize) , self . quadrature (1usize) , self . quadrature (2usize) , self . index (0usize) , self . index (1usize) , self . index (2usize) , self . f20 (0usize) , self . f20 (1usize) , self . f20 (2usize) , self . zero_to_f (0usize) , self . zero_to_f (1usize) , self . zero_to_f (2usize))
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Mode(pub u32);
        impl Mode {
            #[must_use]
            #[inline(always)]
            pub const fn quadrature(&self) -> super::vals::QuadratureMode {
                let val = (self.0 >> 0usize) & 0x03;
                super::vals::QuadratureMode::from_bits(val as u8)
            }
            #[inline(always)]
            pub const fn set_quadrature(&mut self, val: super::vals::QuadratureMode) {
                self.0 = (self.0 & !(0x03 << 0usize)) | (((val.to_bits() as u32) & 0x03) << 0usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn index(&self) -> super::vals::IndexMode {
                let val = (self.0 >> 16usize) & 0x03;
                super::vals::IndexMode::from_bits(val as u8)
            }
            #[inline(always)]
            pub const fn set_index(&mut self, val: super::vals::IndexMode) {
                self.0 =
                    (self.0 & !(0x03 << 16usize)) | (((val.to_bits() as u32) & 0x03) << 16usize);
            }
        }
        impl Default for Mode {
            #[inline(always)]
            fn default() -> Mode {
                Mode(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Mode {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Mode")
                    .field("quadrature", &self.quadrature())
                    .field("index", &self.index())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Mode {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "Mode {{ quadrature: {:?}, index: {:?} }}",
                    self.quadrature(),
                    self.index()
                )
            }
        }
    }
    pub mod vals {
        #[repr(u8)]
        #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
        #[cfg_attr(feature = "debug", derive(Debug))]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub enum IndexMode {
            HighLevel = 0x0,
            RisingEdge = 0x01,
            FallingEdge = 0x02,
            BothEdges = 0x03,
        }
        impl IndexMode {
            #[inline(always)]
            pub const fn from_bits(val: u8) -> IndexMode {
                unsafe { core::mem::transmute(val & 0x03) }
            }
            #[inline(always)]
            pub const fn to_bits(self) -> u8 {
                unsafe { core::mem::transmute(self) }
            }
        }
        impl From<u8> for IndexMode {
            #[inline(always)]
            fn from(val: u8) -> IndexMode {
                IndexMode::from_bits(val)
            }
        }
        impl From<IndexMode> for u8 {
            #[inline(always)]
            fn from(val: IndexMode) -> u8 {
                IndexMode::to_bits(val)
            }
        }
        #[repr(u8)]
        #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
        #[cfg_attr(feature = "debug", derive(Debug))]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub enum IntMode {
            Change = 0x0,
            Match = 0x01,
        }
        impl IntMode {
            #[inline(always)]
            pub const fn from_bits(val: u8) -> IntMode {
                unsafe { core::mem::transmute(val & 0x01) }
            }
            #[inline(always)]
            pub const fn to_bits(self) -> u8 {
                unsafe { core::mem::transmute(self) }
            }
        }
        impl From<u8> for IntMode {
            #[inline(always)]
            fn from(val: u8) -> IntMode {
                IntMode::from_bits(val)
            }
        }
        impl From<IntMode> for u8 {
            #[inline(always)]
            fn from(val: IntMode) -> u8 {
                IntMode::to_bits(val)
            }
        }
        #[repr(u8)]
        #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
        #[cfg_attr(feature = "debug", derive(Debug))]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub enum QuadratureMode {
            _RESERVED_0 = 0x0,
            X1 = 0x01,
            X2 = 0x02,
            X4 = 0x03,
        }
        impl QuadratureMode {
            #[inline(always)]
            pub const fn from_bits(val: u8) -> QuadratureMode {
                unsafe { core::mem::transmute(val & 0x03) }
            }
            #[inline(always)]
            pub const fn to_bits(self) -> u8 {
                unsafe { core::mem::transmute(self) }
            }
        }
        impl From<u8> for QuadratureMode {
            #[inline(always)]
            fn from(val: u8) -> QuadratureMode {
                QuadratureMode::from_bits(val)
            }
        }
        impl From<QuadratureMode> for u8 {
            #[inline(always)]
            fn from(val: QuadratureMode) -> u8 {
                QuadratureMode::to_bits(val)
            }
        }
    }
}
pub mod spi {
    #[doc = "DesignWare APB SSI (8-entry FIFOs)."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Spi {
        ptr: *mut u8,
    }
    unsafe impl Send for Spi {}
    unsafe impl Sync for Spi {}
    impl Spi {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[inline(always)]
        pub const fn cr0(self) -> crate::common::Reg<regs::Cr0, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[inline(always)]
        pub const fn cr1(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[doc = "1 = enabled; configure while 0."]
        #[inline(always)]
        pub const fn ssienr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[doc = "Slave select enable."]
        #[inline(always)]
        pub const fn ser(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x10usize) as _) }
        }
        #[doc = "SCK = pclk / BAUDR (even, >= 2)."]
        #[inline(always)]
        pub const fn baudr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x14usize) as _) }
        }
        #[inline(always)]
        pub const fn txftlr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x18usize) as _) }
        }
        #[inline(always)]
        pub const fn rxftlr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x1cusize) as _) }
        }
        #[inline(always)]
        pub const fn txflr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x20usize) as _) }
        }
        #[inline(always)]
        pub const fn rxflr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x24usize) as _) }
        }
        #[inline(always)]
        pub const fn sr(self) -> crate::common::Reg<regs::Sr, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x28usize) as _) }
        }
        #[inline(always)]
        pub const fn imr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x2cusize) as _) }
        }
        #[inline(always)]
        pub const fn isr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x30usize) as _) }
        }
        #[inline(always)]
        pub const fn risr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x34usize) as _) }
        }
        #[doc = "Reading clears the TX overflow interrupt."]
        #[inline(always)]
        pub const fn txoicr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x38usize) as _) }
        }
        #[doc = "Reading clears the RX overflow interrupt."]
        #[inline(always)]
        pub const fn rxoicr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x3cusize) as _) }
        }
        #[doc = "Reading clears the RX underflow interrupt."]
        #[inline(always)]
        pub const fn rxuicr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x40usize) as _) }
        }
        #[doc = "Reading clears the multi-master interrupt."]
        #[inline(always)]
        pub const fn msticr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x44usize) as _) }
        }
        #[doc = "Reading clears the error interrupts."]
        #[inline(always)]
        pub const fn icr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x48usize) as _) }
        }
        #[inline(always)]
        pub const fn dmacr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x4cusize) as _) }
        }
        #[doc = "DMA transmit data level."]
        #[inline(always)]
        pub const fn dmatdlr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x50usize) as _) }
        }
        #[doc = "DMA receive data level."]
        #[inline(always)]
        pub const fn dmardlr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x54usize) as _) }
        }
        #[inline(always)]
        pub const fn dr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x60usize) as _) }
        }
    }
    pub mod regs {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Cr0(pub u32);
        impl Cr0 {
            #[doc = "Frame size minus one."]
            #[must_use]
            #[inline(always)]
            pub const fn dfs(&self) -> u8 {
                let val = (self.0 >> 0usize) & 0x0f;
                val as u8
            }
            #[doc = "Frame size minus one."]
            #[inline(always)]
            pub const fn set_dfs(&mut self, val: u8) {
                self.0 = (self.0 & !(0x0f << 0usize)) | (((val as u32) & 0x0f) << 0usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn scph(&self) -> bool {
                let val = (self.0 >> 6usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_scph(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 6usize)) | (((val as u32) & 0x01) << 6usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn scpol(&self) -> bool {
                let val = (self.0 >> 7usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_scpol(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 7usize)) | (((val as u32) & 0x01) << 7usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn tmod(&self) -> super::vals::Tmod {
                let val = (self.0 >> 8usize) & 0x03;
                super::vals::Tmod::from_bits(val as u8)
            }
            #[inline(always)]
            pub const fn set_tmod(&mut self, val: super::vals::Tmod) {
                self.0 = (self.0 & !(0x03 << 8usize)) | (((val.to_bits() as u32) & 0x03) << 8usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn slv_oe(&self) -> bool {
                let val = (self.0 >> 10usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_slv_oe(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 10usize)) | (((val as u32) & 0x01) << 10usize);
            }
        }
        impl Default for Cr0 {
            #[inline(always)]
            fn default() -> Cr0 {
                Cr0(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Cr0 {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Cr0")
                    .field("dfs", &self.dfs())
                    .field("scph", &self.scph())
                    .field("scpol", &self.scpol())
                    .field("tmod", &self.tmod())
                    .field("slv_oe", &self.slv_oe())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Cr0 {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Cr0 {{ dfs: {=u8:?}, scph: {=bool:?}, scpol: {=bool:?}, tmod: {:?}, slv_oe: {=bool:?} }}" , self . dfs () , self . scph () , self . scpol () , self . tmod () , self . slv_oe ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Sr(pub u32);
        impl Sr {
            #[must_use]
            #[inline(always)]
            pub const fn busy(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_busy(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn tfnf(&self) -> bool {
                let val = (self.0 >> 1usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_tfnf(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 1usize)) | (((val as u32) & 0x01) << 1usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn tfe(&self) -> bool {
                let val = (self.0 >> 2usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_tfe(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 2usize)) | (((val as u32) & 0x01) << 2usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn rfne(&self) -> bool {
                let val = (self.0 >> 3usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_rfne(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 3usize)) | (((val as u32) & 0x01) << 3usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn rff(&self) -> bool {
                let val = (self.0 >> 4usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_rff(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 4usize)) | (((val as u32) & 0x01) << 4usize);
            }
        }
        impl Default for Sr {
            #[inline(always)]
            fn default() -> Sr {
                Sr(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Sr {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Sr")
                    .field("busy", &self.busy())
                    .field("tfnf", &self.tfnf())
                    .field("tfe", &self.tfe())
                    .field("rfne", &self.rfne())
                    .field("rff", &self.rff())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Sr {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Sr {{ busy: {=bool:?}, tfnf: {=bool:?}, tfe: {=bool:?}, rfne: {=bool:?}, rff: {=bool:?} }}" , self . busy () , self . tfnf () , self . tfe () , self . rfne () , self . rff ())
            }
        }
    }
    pub mod vals {
        #[repr(u8)]
        #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
        #[cfg_attr(feature = "debug", derive(Debug))]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub enum Tmod {
            TX_RX = 0x0,
            TX = 0x01,
            RX = 0x02,
            EEPROM = 0x03,
        }
        impl Tmod {
            #[inline(always)]
            pub const fn from_bits(val: u8) -> Tmod {
                unsafe { core::mem::transmute(val & 0x03) }
            }
            #[inline(always)]
            pub const fn to_bits(self) -> u8 {
                unsafe { core::mem::transmute(self) }
            }
        }
        impl From<u8> for Tmod {
            #[inline(always)]
            fn from(val: u8) -> Tmod {
                Tmod::from_bits(val)
            }
        }
        impl From<Tmod> for u8 {
            #[inline(always)]
            fn from(val: Tmod) -> u8 {
                Tmod::to_bits(val)
            }
        }
    }
}
pub mod spif {
    #[doc = "SPI flash controller (Cadence QSPI). Erase and program go through `fcmd`."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Spif {
        ptr: *mut u8,
    }
    unsafe impl Send for Spif {}
    unsafe impl Sync for Spif {}
    impl Spif {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[inline(always)]
        pub const fn config(self) -> crate::common::Reg<regs::Config, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[inline(always)]
        pub const fn read_instr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[inline(always)]
        pub const fn write_instr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[inline(always)]
        pub const fn delay(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0cusize) as _) }
        }
        #[inline(always)]
        pub const fn rddata_capture(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x10usize) as _) }
        }
        #[inline(always)]
        pub const fn dev_size(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x14usize) as _) }
        }
        #[inline(always)]
        pub const fn sram_part(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x18usize) as _) }
        }
        #[inline(always)]
        pub const fn indirect_ahb_addr_trig(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x1cusize) as _) }
        }
        #[inline(always)]
        pub const fn dma_peripheral(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x20usize) as _) }
        }
        #[inline(always)]
        pub const fn remap(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x24usize) as _) }
        }
        #[inline(always)]
        pub const fn mode_bit(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x28usize) as _) }
        }
        #[inline(always)]
        pub const fn sram_fill_level(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x2cusize) as _) }
        }
        #[inline(always)]
        pub const fn tx_threshold(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x30usize) as _) }
        }
        #[inline(always)]
        pub const fn rx_threshold(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x34usize) as _) }
        }
        #[inline(always)]
        pub const fn wr_completion_ctrl(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x38usize) as _) }
        }
        #[inline(always)]
        pub const fn poll_expire(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x3cusize) as _) }
        }
        #[inline(always)]
        pub const fn int_status(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x40usize) as _) }
        }
        #[inline(always)]
        pub const fn int_mask(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x44usize) as _) }
        }
        #[inline(always)]
        pub const fn low_wr_protection(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x50usize) as _) }
        }
        #[inline(always)]
        pub const fn up_wr_protection(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x54usize) as _) }
        }
        #[inline(always)]
        pub const fn wr_protection(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x58usize) as _) }
        }
        #[inline(always)]
        pub const fn indirect_rd(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x60usize) as _) }
        }
        #[inline(always)]
        pub const fn indirect_rd_watermark(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x64usize) as _) }
        }
        #[inline(always)]
        pub const fn indirect_rd_start_addr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x68usize) as _) }
        }
        #[inline(always)]
        pub const fn indirect_rd_num(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x6cusize) as _) }
        }
        #[inline(always)]
        pub const fn indirect_wr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x70usize) as _) }
        }
        #[inline(always)]
        pub const fn indirect_wr_watermark(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x74usize) as _) }
        }
        #[inline(always)]
        pub const fn indirect_wr_start_addr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x78usize) as _) }
        }
        #[inline(always)]
        pub const fn indirect_wr_cnt(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x7cusize) as _) }
        }
        #[inline(always)]
        pub const fn indirect_ahb_trig_addr_range(
            self,
        ) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x80usize) as _) }
        }
        #[doc = "Flash command."]
        #[inline(always)]
        pub const fn fcmd(self) -> crate::common::Reg<regs::Fcmd, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x90usize) as _) }
        }
        #[inline(always)]
        pub const fn fcmd_addr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x94usize) as _) }
        }
        #[inline(always)]
        pub const fn fcmd_rddata(self, n: usize) -> crate::common::Reg<u32, crate::common::R> {
            assert!(n < 2usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xa0usize + n * 4usize) as _)
            }
        }
        #[inline(always)]
        pub const fn fcmd_wrdata(self, n: usize) -> crate::common::Reg<u32, crate::common::RW> {
            assert!(n < 2usize);
            unsafe {
                crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xa8usize + n * 4usize) as _)
            }
        }
        #[inline(always)]
        pub const fn poll_fstatus(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xb0usize) as _) }
        }
    }
    pub mod regs {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Config(pub u32);
        impl Config {
            #[must_use]
            #[inline(always)]
            pub const fn enable(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_enable(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[doc = "Controller idle."]
            #[must_use]
            #[inline(always)]
            pub const fn idle(&self) -> bool {
                let val = (self.0 >> 31usize) & 0x01;
                val != 0
            }
            #[doc = "Controller idle."]
            #[inline(always)]
            pub const fn set_idle(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 31usize)) | (((val as u32) & 0x01) << 31usize);
            }
        }
        impl Default for Config {
            #[inline(always)]
            fn default() -> Config {
                Config(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Config {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Config")
                    .field("enable", &self.enable())
                    .field("idle", &self.idle())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Config {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "Config {{ enable: {=bool:?}, idle: {=bool:?} }}",
                    self.enable(),
                    self.idle()
                )
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Fcmd(pub u32);
        impl Fcmd {
            #[doc = "Start the command."]
            #[must_use]
            #[inline(always)]
            pub const fn execute(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[doc = "Start the command."]
            #[inline(always)]
            pub const fn set_execute(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[doc = "Command in progress."]
            #[must_use]
            #[inline(always)]
            pub const fn busy(&self) -> bool {
                let val = (self.0 >> 1usize) & 0x01;
                val != 0
            }
            #[doc = "Command in progress."]
            #[inline(always)]
            pub const fn set_busy(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 1usize)) | (((val as u32) & 0x01) << 1usize);
            }
            #[doc = "Dummy cycles."]
            #[must_use]
            #[inline(always)]
            pub const fn dummy(&self) -> u8 {
                let val = (self.0 >> 7usize) & 0x1f;
                val as u8
            }
            #[doc = "Dummy cycles."]
            #[inline(always)]
            pub const fn set_dummy(&mut self, val: u8) {
                self.0 = (self.0 & !(0x1f << 7usize)) | (((val as u32) & 0x1f) << 7usize);
            }
            #[doc = "Write data bytes - 1."]
            #[must_use]
            #[inline(always)]
            pub const fn wrlen(&self) -> u8 {
                let val = (self.0 >> 12usize) & 0x07;
                val as u8
            }
            #[doc = "Write data bytes - 1."]
            #[inline(always)]
            pub const fn set_wrlen(&mut self, val: u8) {
                self.0 = (self.0 & !(0x07 << 12usize)) | (((val as u32) & 0x07) << 12usize);
            }
            #[doc = "Command has write data."]
            #[must_use]
            #[inline(always)]
            pub const fn wren(&self) -> bool {
                let val = (self.0 >> 15usize) & 0x01;
                val != 0
            }
            #[doc = "Command has write data."]
            #[inline(always)]
            pub const fn set_wren(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 15usize)) | (((val as u32) & 0x01) << 15usize);
            }
            #[doc = "Address bytes - 1."]
            #[must_use]
            #[inline(always)]
            pub const fn addrlen(&self) -> u8 {
                let val = (self.0 >> 16usize) & 0x03;
                val as u8
            }
            #[doc = "Address bytes - 1."]
            #[inline(always)]
            pub const fn set_addrlen(&mut self, val: u8) {
                self.0 = (self.0 & !(0x03 << 16usize)) | (((val as u32) & 0x03) << 16usize);
            }
            #[doc = "Command has an address."]
            #[must_use]
            #[inline(always)]
            pub const fn addren(&self) -> bool {
                let val = (self.0 >> 19usize) & 0x01;
                val != 0
            }
            #[doc = "Command has an address."]
            #[inline(always)]
            pub const fn set_addren(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 19usize)) | (((val as u32) & 0x01) << 19usize);
            }
            #[doc = "Read data bytes - 1."]
            #[must_use]
            #[inline(always)]
            pub const fn rdlen(&self) -> u8 {
                let val = (self.0 >> 20usize) & 0x07;
                val as u8
            }
            #[doc = "Read data bytes - 1."]
            #[inline(always)]
            pub const fn set_rdlen(&mut self, val: u8) {
                self.0 = (self.0 & !(0x07 << 20usize)) | (((val as u32) & 0x07) << 20usize);
            }
            #[doc = "Command reads data."]
            #[must_use]
            #[inline(always)]
            pub const fn rden(&self) -> bool {
                let val = (self.0 >> 23usize) & 0x01;
                val != 0
            }
            #[doc = "Command reads data."]
            #[inline(always)]
            pub const fn set_rden(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 23usize)) | (((val as u32) & 0x01) << 23usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn opcode(&self) -> u8 {
                let val = (self.0 >> 24usize) & 0xff;
                val as u8
            }
            #[inline(always)]
            pub const fn set_opcode(&mut self, val: u8) {
                self.0 = (self.0 & !(0xff << 24usize)) | (((val as u32) & 0xff) << 24usize);
            }
        }
        impl Default for Fcmd {
            #[inline(always)]
            fn default() -> Fcmd {
                Fcmd(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Fcmd {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Fcmd")
                    .field("execute", &self.execute())
                    .field("busy", &self.busy())
                    .field("dummy", &self.dummy())
                    .field("wrlen", &self.wrlen())
                    .field("wren", &self.wren())
                    .field("addrlen", &self.addrlen())
                    .field("addren", &self.addren())
                    .field("rdlen", &self.rdlen())
                    .field("rden", &self.rden())
                    .field("opcode", &self.opcode())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Fcmd {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Fcmd {{ execute: {=bool:?}, busy: {=bool:?}, dummy: {=u8:?}, wrlen: {=u8:?}, wren: {=bool:?}, addrlen: {=u8:?}, addren: {=bool:?}, rdlen: {=u8:?}, rden: {=bool:?}, opcode: {=u8:?} }}" , self . execute () , self . busy () , self . dummy () , self . wrlen () , self . wren () , self . addrlen () , self . addren () , self . rdlen () , self . rden () , self . opcode ())
            }
        }
    }
}
pub mod timer {
    #[doc = "DesignWare APB timer channel (32-bit down counter, 4 MHz)."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Timer {
        ptr: *mut u8,
    }
    unsafe impl Send for Timer {}
    unsafe impl Sync for Timer {}
    impl Timer {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[inline(always)]
        pub const fn load_count(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[inline(always)]
        pub const fn current_count(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[inline(always)]
        pub const fn control(self) -> crate::common::Reg<regs::Control, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[doc = "Reading clears the interrupt."]
        #[inline(always)]
        pub const fn eoi(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0cusize) as _) }
        }
        #[inline(always)]
        pub const fn int_status(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x10usize) as _) }
        }
    }
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Timers {
        ptr: *mut u8,
    }
    unsafe impl Send for Timers {}
    unsafe impl Sync for Timers {}
    impl Timers {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[inline(always)]
        pub const fn int_status(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[doc = "Reading clears the timer interrupts."]
        #[inline(always)]
        pub const fn eoi(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[inline(always)]
        pub const fn unmasked_int_status(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[inline(always)]
        pub const fn version(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0cusize) as _) }
        }
    }
    pub mod regs {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Control(pub u32);
        impl Control {
            #[must_use]
            #[inline(always)]
            pub const fn enable(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_enable(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn mode(&self) -> super::vals::Mode {
                let val = (self.0 >> 1usize) & 0x01;
                super::vals::Mode::from_bits(val as u8)
            }
            #[inline(always)]
            pub const fn set_mode(&mut self, val: super::vals::Mode) {
                self.0 = (self.0 & !(0x01 << 1usize)) | (((val.to_bits() as u32) & 0x01) << 1usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn int_mask(&self) -> bool {
                let val = (self.0 >> 2usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_int_mask(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 2usize)) | (((val as u32) & 0x01) << 2usize);
            }
        }
        impl Default for Control {
            #[inline(always)]
            fn default() -> Control {
                Control(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Control {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Control")
                    .field("enable", &self.enable())
                    .field("mode", &self.mode())
                    .field("int_mask", &self.int_mask())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Control {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "Control {{ enable: {=bool:?}, mode: {:?}, int_mask: {=bool:?} }}",
                    self.enable(),
                    self.mode(),
                    self.int_mask()
                )
            }
        }
    }
    pub mod vals {
        #[repr(u8)]
        #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
        #[cfg_attr(feature = "debug", derive(Debug))]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub enum Mode {
            #[doc = "Counts down from 0xFFFF_FFFF after expiry."]
            FreeRunning = 0x0,
            #[doc = "Reloads `load_count` after expiry."]
            UserDefined = 0x01,
        }
        impl Mode {
            #[inline(always)]
            pub const fn from_bits(val: u8) -> Mode {
                unsafe { core::mem::transmute(val & 0x01) }
            }
            #[inline(always)]
            pub const fn to_bits(self) -> u8 {
                unsafe { core::mem::transmute(self) }
            }
        }
        impl From<u8> for Mode {
            #[inline(always)]
            fn from(val: u8) -> Mode {
                Mode::from_bits(val)
            }
        }
        impl From<Mode> for u8 {
            #[inline(always)]
            fn from(val: Mode) -> u8 {
                Mode::to_bits(val)
            }
        }
    }
}
pub mod uart {
    #[doc = "DesignWare APB UART (16550-compatible, 16-byte FIFOs)."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Uart {
        ptr: *mut u8,
    }
    unsafe impl Send for Uart {}
    unsafe impl Sync for Uart {}
    impl Uart {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[doc = "Divisor latch low (LCR.DLAB = 1)."]
        #[inline(always)]
        pub const fn dll(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[doc = "Receive buffer (LCR.DLAB = 0)."]
        #[inline(always)]
        pub const fn rbr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[doc = "Transmit holding (LCR.DLAB = 0)."]
        #[inline(always)]
        pub const fn thr(self) -> crate::common::Reg<u32, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[doc = "Divisor latch high (LCR.DLAB = 1)."]
        #[inline(always)]
        pub const fn dlh(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[doc = "Interrupt enable (LCR.DLAB = 0)."]
        #[inline(always)]
        pub const fn ier(self) -> crate::common::Reg<regs::Ier, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[inline(always)]
        pub const fn fcr(self) -> crate::common::Reg<regs::Fcr, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[inline(always)]
        pub const fn iir(self) -> crate::common::Reg<regs::Iir, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[inline(always)]
        pub const fn lcr(self) -> crate::common::Reg<regs::Lcr, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0cusize) as _) }
        }
        #[inline(always)]
        pub const fn mcr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x10usize) as _) }
        }
        #[inline(always)]
        pub const fn lsr(self) -> crate::common::Reg<regs::Lsr, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x14usize) as _) }
        }
        #[inline(always)]
        pub const fn msr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x18usize) as _) }
        }
        #[inline(always)]
        pub const fn scr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x1cusize) as _) }
        }
        #[inline(always)]
        pub const fn usr(self) -> crate::common::Reg<regs::Usr, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x7cusize) as _) }
        }
        #[doc = "TX FIFO level."]
        #[inline(always)]
        pub const fn tfl(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x80usize) as _) }
        }
        #[doc = "RX FIFO level."]
        #[inline(always)]
        pub const fn rfl(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x84usize) as _) }
        }
        #[inline(always)]
        pub const fn srr(self) -> crate::common::Reg<u32, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x88usize) as _) }
        }
        #[inline(always)]
        pub const fn htx(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xa4usize) as _) }
        }
        #[inline(always)]
        pub const fn cpr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xf4usize) as _) }
        }
        #[inline(always)]
        pub const fn ucv(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xf8usize) as _) }
        }
        #[inline(always)]
        pub const fn ctr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0xfcusize) as _) }
        }
    }
    pub mod regs {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Fcr(pub u32);
        impl Fcr {
            #[doc = "FIFO enable."]
            #[must_use]
            #[inline(always)]
            pub const fn fifoe(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[doc = "FIFO enable."]
            #[inline(always)]
            pub const fn set_fifoe(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[doc = "RX FIFO reset."]
            #[must_use]
            #[inline(always)]
            pub const fn rfifor(&self) -> bool {
                let val = (self.0 >> 1usize) & 0x01;
                val != 0
            }
            #[doc = "RX FIFO reset."]
            #[inline(always)]
            pub const fn set_rfifor(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 1usize)) | (((val as u32) & 0x01) << 1usize);
            }
            #[doc = "TX FIFO reset."]
            #[must_use]
            #[inline(always)]
            pub const fn xfifor(&self) -> bool {
                let val = (self.0 >> 2usize) & 0x01;
                val != 0
            }
            #[doc = "TX FIFO reset."]
            #[inline(always)]
            pub const fn set_xfifor(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 2usize)) | (((val as u32) & 0x01) << 2usize);
            }
            #[doc = "TX empty trigger."]
            #[must_use]
            #[inline(always)]
            pub const fn tet(&self) -> u8 {
                let val = (self.0 >> 4usize) & 0x03;
                val as u8
            }
            #[doc = "TX empty trigger."]
            #[inline(always)]
            pub const fn set_tet(&mut self, val: u8) {
                self.0 = (self.0 & !(0x03 << 4usize)) | (((val as u32) & 0x03) << 4usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn rt(&self) -> super::vals::RxTrigger {
                let val = (self.0 >> 6usize) & 0x03;
                super::vals::RxTrigger::from_bits(val as u8)
            }
            #[inline(always)]
            pub const fn set_rt(&mut self, val: super::vals::RxTrigger) {
                self.0 = (self.0 & !(0x03 << 6usize)) | (((val.to_bits() as u32) & 0x03) << 6usize);
            }
        }
        impl Default for Fcr {
            #[inline(always)]
            fn default() -> Fcr {
                Fcr(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Fcr {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Fcr")
                    .field("fifoe", &self.fifoe())
                    .field("rfifor", &self.rfifor())
                    .field("xfifor", &self.xfifor())
                    .field("tet", &self.tet())
                    .field("rt", &self.rt())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Fcr {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Fcr {{ fifoe: {=bool:?}, rfifor: {=bool:?}, xfifor: {=bool:?}, tet: {=u8:?}, rt: {:?} }}" , self . fifoe () , self . rfifor () , self . xfifor () , self . tet () , self . rt ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Ier(pub u32);
        impl Ier {
            #[doc = "Received data available."]
            #[must_use]
            #[inline(always)]
            pub const fn erbfi(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[doc = "Received data available."]
            #[inline(always)]
            pub const fn set_erbfi(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[doc = "Transmit holding empty."]
            #[must_use]
            #[inline(always)]
            pub const fn etbei(&self) -> bool {
                let val = (self.0 >> 1usize) & 0x01;
                val != 0
            }
            #[doc = "Transmit holding empty."]
            #[inline(always)]
            pub const fn set_etbei(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 1usize)) | (((val as u32) & 0x01) << 1usize);
            }
            #[doc = "Receiver line status."]
            #[must_use]
            #[inline(always)]
            pub const fn elsi(&self) -> bool {
                let val = (self.0 >> 2usize) & 0x01;
                val != 0
            }
            #[doc = "Receiver line status."]
            #[inline(always)]
            pub const fn set_elsi(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 2usize)) | (((val as u32) & 0x01) << 2usize);
            }
            #[doc = "Modem status."]
            #[must_use]
            #[inline(always)]
            pub const fn edssi(&self) -> bool {
                let val = (self.0 >> 3usize) & 0x01;
                val != 0
            }
            #[doc = "Modem status."]
            #[inline(always)]
            pub const fn set_edssi(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 3usize)) | (((val as u32) & 0x01) << 3usize);
            }
            #[doc = "Programmable THRE mode."]
            #[must_use]
            #[inline(always)]
            pub const fn ptime(&self) -> bool {
                let val = (self.0 >> 7usize) & 0x01;
                val != 0
            }
            #[doc = "Programmable THRE mode."]
            #[inline(always)]
            pub const fn set_ptime(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 7usize)) | (((val as u32) & 0x01) << 7usize);
            }
        }
        impl Default for Ier {
            #[inline(always)]
            fn default() -> Ier {
                Ier(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Ier {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Ier")
                    .field("erbfi", &self.erbfi())
                    .field("etbei", &self.etbei())
                    .field("elsi", &self.elsi())
                    .field("edssi", &self.edssi())
                    .field("ptime", &self.ptime())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Ier {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Ier {{ erbfi: {=bool:?}, etbei: {=bool:?}, elsi: {=bool:?}, edssi: {=bool:?}, ptime: {=bool:?} }}" , self . erbfi () , self . etbei () , self . elsi () , self . edssi () , self . ptime ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Iir(pub u32);
        impl Iir {
            #[must_use]
            #[inline(always)]
            pub const fn iid(&self) -> super::vals::Iid {
                let val = (self.0 >> 0usize) & 0x0f;
                super::vals::Iid::from_bits(val as u8)
            }
            #[inline(always)]
            pub const fn set_iid(&mut self, val: super::vals::Iid) {
                self.0 = (self.0 & !(0x0f << 0usize)) | (((val.to_bits() as u32) & 0x0f) << 0usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn fifose(&self) -> u8 {
                let val = (self.0 >> 6usize) & 0x03;
                val as u8
            }
            #[inline(always)]
            pub const fn set_fifose(&mut self, val: u8) {
                self.0 = (self.0 & !(0x03 << 6usize)) | (((val as u32) & 0x03) << 6usize);
            }
        }
        impl Default for Iir {
            #[inline(always)]
            fn default() -> Iir {
                Iir(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Iir {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Iir")
                    .field("iid", &self.iid())
                    .field("fifose", &self.fifose())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Iir {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "Iir {{ iid: {:?}, fifose: {=u8:?} }}",
                    self.iid(),
                    self.fifose()
                )
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Lcr(pub u32);
        impl Lcr {
            #[must_use]
            #[inline(always)]
            pub const fn dls(&self) -> super::vals::DataBits {
                let val = (self.0 >> 0usize) & 0x03;
                super::vals::DataBits::from_bits(val as u8)
            }
            #[inline(always)]
            pub const fn set_dls(&mut self, val: super::vals::DataBits) {
                self.0 = (self.0 & !(0x03 << 0usize)) | (((val.to_bits() as u32) & 0x03) << 0usize);
            }
            #[doc = "0 = 1 stop bit, 1 = 2 (1.5 with 5 data bits)."]
            #[must_use]
            #[inline(always)]
            pub const fn stop(&self) -> bool {
                let val = (self.0 >> 2usize) & 0x01;
                val != 0
            }
            #[doc = "0 = 1 stop bit, 1 = 2 (1.5 with 5 data bits)."]
            #[inline(always)]
            pub const fn set_stop(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 2usize)) | (((val as u32) & 0x01) << 2usize);
            }
            #[doc = "Parity enable."]
            #[must_use]
            #[inline(always)]
            pub const fn pen(&self) -> bool {
                let val = (self.0 >> 3usize) & 0x01;
                val != 0
            }
            #[doc = "Parity enable."]
            #[inline(always)]
            pub const fn set_pen(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 3usize)) | (((val as u32) & 0x01) << 3usize);
            }
            #[doc = "Even parity."]
            #[must_use]
            #[inline(always)]
            pub const fn eps(&self) -> bool {
                let val = (self.0 >> 4usize) & 0x01;
                val != 0
            }
            #[doc = "Even parity."]
            #[inline(always)]
            pub const fn set_eps(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 4usize)) | (((val as u32) & 0x01) << 4usize);
            }
            #[doc = "Break control."]
            #[must_use]
            #[inline(always)]
            pub const fn bc(&self) -> bool {
                let val = (self.0 >> 6usize) & 0x01;
                val != 0
            }
            #[doc = "Break control."]
            #[inline(always)]
            pub const fn set_bc(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 6usize)) | (((val as u32) & 0x01) << 6usize);
            }
            #[doc = "Divisor latch access."]
            #[must_use]
            #[inline(always)]
            pub const fn dlab(&self) -> bool {
                let val = (self.0 >> 7usize) & 0x01;
                val != 0
            }
            #[doc = "Divisor latch access."]
            #[inline(always)]
            pub const fn set_dlab(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 7usize)) | (((val as u32) & 0x01) << 7usize);
            }
        }
        impl Default for Lcr {
            #[inline(always)]
            fn default() -> Lcr {
                Lcr(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Lcr {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Lcr")
                    .field("dls", &self.dls())
                    .field("stop", &self.stop())
                    .field("pen", &self.pen())
                    .field("eps", &self.eps())
                    .field("bc", &self.bc())
                    .field("dlab", &self.dlab())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Lcr {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Lcr {{ dls: {:?}, stop: {=bool:?}, pen: {=bool:?}, eps: {=bool:?}, bc: {=bool:?}, dlab: {=bool:?} }}" , self . dls () , self . stop () , self . pen () , self . eps () , self . bc () , self . dlab ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Lsr(pub u32);
        impl Lsr {
            #[doc = "Data ready."]
            #[must_use]
            #[inline(always)]
            pub const fn dr(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[doc = "Data ready."]
            #[inline(always)]
            pub const fn set_dr(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[doc = "Overrun error."]
            #[must_use]
            #[inline(always)]
            pub const fn oe(&self) -> bool {
                let val = (self.0 >> 1usize) & 0x01;
                val != 0
            }
            #[doc = "Overrun error."]
            #[inline(always)]
            pub const fn set_oe(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 1usize)) | (((val as u32) & 0x01) << 1usize);
            }
            #[doc = "Parity error."]
            #[must_use]
            #[inline(always)]
            pub const fn pe(&self) -> bool {
                let val = (self.0 >> 2usize) & 0x01;
                val != 0
            }
            #[doc = "Parity error."]
            #[inline(always)]
            pub const fn set_pe(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 2usize)) | (((val as u32) & 0x01) << 2usize);
            }
            #[doc = "Framing error."]
            #[must_use]
            #[inline(always)]
            pub const fn fe(&self) -> bool {
                let val = (self.0 >> 3usize) & 0x01;
                val != 0
            }
            #[doc = "Framing error."]
            #[inline(always)]
            pub const fn set_fe(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 3usize)) | (((val as u32) & 0x01) << 3usize);
            }
            #[doc = "Break interrupt."]
            #[must_use]
            #[inline(always)]
            pub const fn bi(&self) -> bool {
                let val = (self.0 >> 4usize) & 0x01;
                val != 0
            }
            #[doc = "Break interrupt."]
            #[inline(always)]
            pub const fn set_bi(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 4usize)) | (((val as u32) & 0x01) << 4usize);
            }
            #[must_use]
            #[inline(always)]
            pub const fn thre(&self) -> bool {
                let val = (self.0 >> 5usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_thre(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 5usize)) | (((val as u32) & 0x01) << 5usize);
            }
            #[doc = "Transmitter empty."]
            #[must_use]
            #[inline(always)]
            pub const fn temt(&self) -> bool {
                let val = (self.0 >> 6usize) & 0x01;
                val != 0
            }
            #[doc = "Transmitter empty."]
            #[inline(always)]
            pub const fn set_temt(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 6usize)) | (((val as u32) & 0x01) << 6usize);
            }
            #[doc = "Receiver FIFO error."]
            #[must_use]
            #[inline(always)]
            pub const fn rfe(&self) -> bool {
                let val = (self.0 >> 7usize) & 0x01;
                val != 0
            }
            #[doc = "Receiver FIFO error."]
            #[inline(always)]
            pub const fn set_rfe(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 7usize)) | (((val as u32) & 0x01) << 7usize);
            }
        }
        impl Default for Lsr {
            #[inline(always)]
            fn default() -> Lsr {
                Lsr(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Lsr {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Lsr")
                    .field("dr", &self.dr())
                    .field("oe", &self.oe())
                    .field("pe", &self.pe())
                    .field("fe", &self.fe())
                    .field("bi", &self.bi())
                    .field("thre", &self.thre())
                    .field("temt", &self.temt())
                    .field("rfe", &self.rfe())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Lsr {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Lsr {{ dr: {=bool:?}, oe: {=bool:?}, pe: {=bool:?}, fe: {=bool:?}, bi: {=bool:?}, thre: {=bool:?}, temt: {=bool:?}, rfe: {=bool:?} }}" , self . dr () , self . oe () , self . pe () , self . fe () , self . bi () , self . thre () , self . temt () , self . rfe ())
            }
        }
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Usr(pub u32);
        impl Usr {
            #[must_use]
            #[inline(always)]
            pub const fn busy(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_busy(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[doc = "TX FIFO not full."]
            #[must_use]
            #[inline(always)]
            pub const fn tfnf(&self) -> bool {
                let val = (self.0 >> 1usize) & 0x01;
                val != 0
            }
            #[doc = "TX FIFO not full."]
            #[inline(always)]
            pub const fn set_tfnf(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 1usize)) | (((val as u32) & 0x01) << 1usize);
            }
            #[doc = "TX FIFO empty."]
            #[must_use]
            #[inline(always)]
            pub const fn tfe(&self) -> bool {
                let val = (self.0 >> 2usize) & 0x01;
                val != 0
            }
            #[doc = "TX FIFO empty."]
            #[inline(always)]
            pub const fn set_tfe(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 2usize)) | (((val as u32) & 0x01) << 2usize);
            }
            #[doc = "RX FIFO not empty."]
            #[must_use]
            #[inline(always)]
            pub const fn rfne(&self) -> bool {
                let val = (self.0 >> 3usize) & 0x01;
                val != 0
            }
            #[doc = "RX FIFO not empty."]
            #[inline(always)]
            pub const fn set_rfne(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 3usize)) | (((val as u32) & 0x01) << 3usize);
            }
            #[doc = "RX FIFO full."]
            #[must_use]
            #[inline(always)]
            pub const fn rff(&self) -> bool {
                let val = (self.0 >> 4usize) & 0x01;
                val != 0
            }
            #[doc = "RX FIFO full."]
            #[inline(always)]
            pub const fn set_rff(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 4usize)) | (((val as u32) & 0x01) << 4usize);
            }
        }
        impl Default for Usr {
            #[inline(always)]
            fn default() -> Usr {
                Usr(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Usr {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Usr")
                    .field("busy", &self.busy())
                    .field("tfnf", &self.tfnf())
                    .field("tfe", &self.tfe())
                    .field("rfne", &self.rfne())
                    .field("rff", &self.rff())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Usr {
            fn format(&self, f: defmt::Formatter) {
                defmt :: write ! (f , "Usr {{ busy: {=bool:?}, tfnf: {=bool:?}, tfe: {=bool:?}, rfne: {=bool:?}, rff: {=bool:?} }}" , self . busy () , self . tfnf () , self . tfe () , self . rfne () , self . rff ())
            }
        }
    }
    pub mod vals {
        #[repr(u8)]
        #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
        #[cfg_attr(feature = "debug", derive(Debug))]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub enum DataBits {
            BITS5 = 0x0,
            BITS6 = 0x01,
            BITS7 = 0x02,
            BITS8 = 0x03,
        }
        impl DataBits {
            #[inline(always)]
            pub const fn from_bits(val: u8) -> DataBits {
                unsafe { core::mem::transmute(val & 0x03) }
            }
            #[inline(always)]
            pub const fn to_bits(self) -> u8 {
                unsafe { core::mem::transmute(self) }
            }
        }
        impl From<u8> for DataBits {
            #[inline(always)]
            fn from(val: u8) -> DataBits {
                DataBits::from_bits(val)
            }
        }
        impl From<DataBits> for u8 {
            #[inline(always)]
            fn from(val: DataBits) -> u8 {
                DataBits::to_bits(val)
            }
        }
        #[repr(u8)]
        #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
        #[cfg_attr(feature = "debug", derive(Debug))]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub enum Iid {
            MODEM_STATUS = 0x0,
            NO_INTERRUPT = 0x01,
            THR_EMPTY = 0x02,
            _RESERVED_3 = 0x03,
            RECEIVED_DATA = 0x04,
            _RESERVED_5 = 0x05,
            LINE_STATUS = 0x06,
            BUSY_DETECT = 0x07,
            _RESERVED_8 = 0x08,
            _RESERVED_9 = 0x09,
            _RESERVED_a = 0x0a,
            _RESERVED_b = 0x0b,
            CHARACTER_TIMEOUT = 0x0c,
            _RESERVED_d = 0x0d,
            _RESERVED_e = 0x0e,
            _RESERVED_f = 0x0f,
        }
        impl Iid {
            #[inline(always)]
            pub const fn from_bits(val: u8) -> Iid {
                unsafe { core::mem::transmute(val & 0x0f) }
            }
            #[inline(always)]
            pub const fn to_bits(self) -> u8 {
                unsafe { core::mem::transmute(self) }
            }
        }
        impl From<u8> for Iid {
            #[inline(always)]
            fn from(val: u8) -> Iid {
                Iid::from_bits(val)
            }
        }
        impl From<Iid> for u8 {
            #[inline(always)]
            fn from(val: Iid) -> u8 {
                Iid::to_bits(val)
            }
        }
        #[repr(u8)]
        #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
        #[cfg_attr(feature = "debug", derive(Debug))]
        #[cfg_attr(feature = "defmt", derive(defmt::Format))]
        pub enum RxTrigger {
            ONE = 0x0,
            QUARTER = 0x01,
            HALF = 0x02,
            FULL_MINUS_2 = 0x03,
        }
        impl RxTrigger {
            #[inline(always)]
            pub const fn from_bits(val: u8) -> RxTrigger {
                unsafe { core::mem::transmute(val & 0x03) }
            }
            #[inline(always)]
            pub const fn to_bits(self) -> u8 {
                unsafe { core::mem::transmute(self) }
            }
        }
        impl From<u8> for RxTrigger {
            #[inline(always)]
            fn from(val: u8) -> RxTrigger {
                RxTrigger::from_bits(val)
            }
        }
        impl From<RxTrigger> for u8 {
            #[inline(always)]
            fn from(val: RxTrigger) -> u8 {
                RxTrigger::to_bits(val)
            }
        }
    }
}
pub mod wdt {
    #[doc = "DesignWare APB watchdog, clocked from the 32 kHz oscillator. Cannot be stopped once enabled."]
    #[derive(Copy, Clone, Eq, PartialEq)]
    pub struct Wdt {
        ptr: *mut u8,
    }
    unsafe impl Send for Wdt {}
    unsafe impl Sync for Wdt {}
    impl Wdt {
        #[inline(always)]
        pub const unsafe fn from_ptr(ptr: *mut ()) -> Self {
            Self { ptr: ptr as _ }
        }
        #[inline(always)]
        pub const fn as_ptr(&self) -> *mut () {
            self.ptr as _
        }
        #[inline(always)]
        pub const fn cr(self) -> crate::common::Reg<regs::Cr, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0usize) as _) }
        }
        #[doc = "Timeout 2 s << n (n = 0..=7)."]
        #[inline(always)]
        pub const fn torr(self) -> crate::common::Reg<u32, crate::common::RW> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x04usize) as _) }
        }
        #[inline(always)]
        pub const fn ccvr(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x08usize) as _) }
        }
        #[doc = "Write 0x76 to restart the counter."]
        #[inline(always)]
        pub const fn crr(self) -> crate::common::Reg<u32, crate::common::W> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x0cusize) as _) }
        }
        #[inline(always)]
        pub const fn stat(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x10usize) as _) }
        }
        #[inline(always)]
        pub const fn eoi(self) -> crate::common::Reg<u32, crate::common::R> {
            unsafe { crate::common::Reg::from_ptr(self.ptr.wrapping_add(0x14usize) as _) }
        }
    }
    pub mod regs {
        #[repr(transparent)]
        #[derive(Copy, Clone, Eq, PartialEq)]
        pub struct Cr(pub u32);
        impl Cr {
            #[must_use]
            #[inline(always)]
            pub const fn wdt_en(&self) -> bool {
                let val = (self.0 >> 0usize) & 0x01;
                val != 0
            }
            #[inline(always)]
            pub const fn set_wdt_en(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 0usize)) | (((val as u32) & 0x01) << 0usize);
            }
            #[doc = "0 = reset on timeout, 1 = interrupt first."]
            #[must_use]
            #[inline(always)]
            pub const fn rmod(&self) -> bool {
                let val = (self.0 >> 1usize) & 0x01;
                val != 0
            }
            #[doc = "0 = reset on timeout, 1 = interrupt first."]
            #[inline(always)]
            pub const fn set_rmod(&mut self, val: bool) {
                self.0 = (self.0 & !(0x01 << 1usize)) | (((val as u32) & 0x01) << 1usize);
            }
            #[doc = "Reset pulse length."]
            #[must_use]
            #[inline(always)]
            pub const fn rpl(&self) -> u8 {
                let val = (self.0 >> 2usize) & 0x07;
                val as u8
            }
            #[doc = "Reset pulse length."]
            #[inline(always)]
            pub const fn set_rpl(&mut self, val: u8) {
                self.0 = (self.0 & !(0x07 << 2usize)) | (((val as u32) & 0x07) << 2usize);
            }
        }
        impl Default for Cr {
            #[inline(always)]
            fn default() -> Cr {
                Cr(0)
            }
        }
        #[cfg(feature = "debug")]
        impl core::fmt::Debug for Cr {
            fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
                f.debug_struct("Cr")
                    .field("wdt_en", &self.wdt_en())
                    .field("rmod", &self.rmod())
                    .field("rpl", &self.rpl())
                    .finish()
            }
        }
        #[cfg(feature = "defmt")]
        impl defmt::Format for Cr {
            fn format(&self, f: defmt::Formatter) {
                defmt::write!(
                    f,
                    "Cr {{ wdt_en: {=bool:?}, rmod: {=bool:?}, rpl: {=u8:?} }}",
                    self.wdt_en(),
                    self.rmod(),
                    self.rpl()
                )
            }
        }
    }
}
