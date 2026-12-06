//! Host-side tests: check address calculations without touching MMIO.

use phy6222_pac::{kscan, qdec, DMAC, KSCAN, QDEC, TIMS};

#[test]
fn dmac_addresses() {
    let ch0 = DMAC.ch(0);
    assert_eq!(ch0.sar().as_ptr() as usize, 0x4001_0000);
    assert_eq!(ch0.dar().as_ptr() as usize, 0x4001_0008);
    assert_eq!(ch0.llp().as_ptr() as usize, 0x4001_0010);
    assert_eq!(ch0.ctl().as_ptr() as usize, 0x4001_0018);
    assert_eq!(ch0.ctl_h().as_ptr() as usize, 0x4001_001c);
    assert_eq!(ch0.cfg().as_ptr() as usize, 0x4001_0040);
    assert_eq!(ch0.cfg_h().as_ptr() as usize, 0x4001_0044);
    assert_eq!(DMAC.ch(3).sar().as_ptr() as usize, 0x4001_0108);
    assert_eq!(DMAC.raw_tfr().as_ptr() as usize, 0x4001_02c0);
    assert_eq!(DMAC.raw_err().as_ptr() as usize, 0x4001_02e0);
    assert_eq!(DMAC.mask_tfr().as_ptr() as usize, 0x4001_0310);
    assert_eq!(DMAC.mask_err().as_ptr() as usize, 0x4001_0330);
    assert_eq!(DMAC.clear_tfr().as_ptr() as usize, 0x4001_0338);
    assert_eq!(DMAC.clear_err().as_ptr() as usize, 0x4001_0358);
    assert_eq!(DMAC.cfg().as_ptr() as usize, 0x4001_0398);
    assert_eq!(DMAC.ch_en().as_ptr() as usize, 0x4001_03a0);
}

#[test]
fn qdec_layout() {
    assert_eq!(QDEC.int_status().as_ptr() as usize, 0x4000_b00c);
    assert_eq!(QDEC.ch(0).mode().as_ptr() as usize, 0x4000_b010);
    assert_eq!(QDEC.ch(2).index_count().as_ptr() as usize, 0x4000_b048);

    let mut mode = qdec::regs::Mode::default();
    mode.set_quadrature(qdec::vals::QuadratureMode::X4);
    mode.set_index(qdec::vals::IndexMode::FallingEdge);
    assert_eq!(mode.0, (2 << 16) | 3);

    let mut enable = qdec::regs::IntEnable::default();
    enable.set_quadrature(2, true);
    enable.set_index_mode(1, qdec::vals::IntMode::Match);
    enable.set_zero_to_f(2, true);
    assert_eq!(enable.0, (1 << 29) | (1 << 16) | (1 << 14));
}

#[test]
fn kscan_layout() {
    assert_eq!(KSCAN.ctrl0().as_ptr() as usize, 0x4000_d0c0);
    assert_eq!(KSCAN.mk_in_en().as_ptr() as usize, 0x4000_d0c8);
    assert_eq!(KSCAN.mkc(5).as_ptr() as usize, 0x4000_d0e0);

    let mut ctrl = kscan::regs::Ctrl0::default();
    ctrl.set_enable(true);
    ctrl.set_column_enable(11, true);
    ctrl.set_sense(kscan::vals::Sense::Low);
    ctrl.set_interval(0xab);
    assert_eq!(ctrl.0, 0xab80_2001);
    let result = kscan::regs::Mkc(0x0123_0456);
    assert_eq!(result.first_column(), 0x456);
    assert_eq!(result.second_column(), 0x123);
}

#[test]
fn combined_timer_layout() {
    assert_eq!(TIMS.eoi().as_ptr() as usize, 0x4000_10a4);
    assert_eq!(TIMS.version().as_ptr() as usize, 0x4000_10ac);
}
