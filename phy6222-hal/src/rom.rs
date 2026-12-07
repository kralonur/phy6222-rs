//! Mask ROM entry points and variables (addresses in `rom.x`). The radio
//! calibration and link-layer FIFO helpers live only in ROM.

#![allow(non_upper_case_globals, dead_code)]

unsafe extern "C" {
    // system
    pub fn drv_irq_init();
    pub fn clk_init(clk: u32) -> i32;
    pub fn clk_get_pclk() -> u32;
    pub fn WaitRTCCount(ticks: u32);
    pub fn disableSleep();
    pub fn enter_sleep_off_mode(mode: u8);
    pub fn read_current_fine_time() -> u32;
    pub fn rtc_get_counter() -> u32;
    pub static mut g_system_clk: u8;
    pub static mut m_in_critical_region: u32;

    // SPI flash controller
    pub fn spif_write(addr: u32, data: *mut u8, size: u32) -> i32;
    pub fn spif_set_deep_sleep();
    pub fn spif_release_deep_sleep();

    // RF PHY
    pub static mut g_rfPhyTxPower: u8;
    pub static mut g_rfPhyPktFmt: u8;
    pub static mut g_rfPhyFreqOffSet: i8;
    pub static g_rfPhyTpCal0: u8;
    pub static g_rfPhyTpCal1: u8;
    pub static mut g_rfPhyRxDcIQ: u32;
    pub fn rf_phy_ini();
    pub fn rf_phy_set_txPower(p: u8);
    pub fn rf_phy_ana_cfg();
    pub fn rf_tpCal_cfg_avg(chn: u8, cnt: u8);
    pub fn rf_rxDcoc_cfg(chn: u8, bw: u8, dc: *mut u32);
    pub fn rf_phy_get_pktFoot(rssi: *mut u8, foff: *mut u16, cs: *mut u8);
    pub fn zigbee_crc16_gen(data: *const u8, len: i32, seed: *const u8, crc: *mut u8);

    // link-layer hardware (baseband)
    pub fn ll_hw_set_timing(fmt: u8);
    pub fn ll_hw_set_tfifo_space(space: u16);
    pub fn ll_hw_set_irq(mask: u32);
    pub fn ll_hw_clr_irq();
    pub fn ll_hw_get_irq_status() -> u32;
    pub fn ll_hw_rst_rfifo();
    pub fn ll_hw_rst_tfifo();
    pub fn ll_hw_set_srx();
    pub fn ll_hw_set_stx();
    pub fn ll_hw_set_trx();
    pub fn ll_hw_trigger();
    pub fn ll_hw_ign_rfifo(ctrl: u8);
    pub fn ll_hw_set_crc_fmt(tx_fmt: u8, rx_fmt: u8);
    pub fn ll_hw_write_tfifo(p: *const u8, len: u16) -> u8;
    pub fn ll_hw_read_rfifo(p: *mut u8, len: *mut u16, f0: *mut u32, f1: *mut u32) -> u8;
    pub fn ll_hw_read_rfifo_zb(p: *mut u8, len: *mut u16, f0: *mut u32, f1: *mut u32) -> u8;
    pub fn calculate_whiten_seed();
    pub fn set_whiten_seed(channel: u32);
}

/// ROM boot init (Thumb), run once before the clock tree is set up.
pub const BOOT_INIT: usize = 0xa2e1;
