//! On-chip SPI NOR flash (512 KB).
//!
//! Reads go through the XIP window; [`read`] needs no driver instance, so
//! factory data can be read anywhere. Erase and program go through the SPIF
//! controller with interrupts disabled and XIP cache bypassed; under
//! `--features xip` all flash-busy routines are pinned in `.ramfunc` (SRAM)
//! and flush the XIP cache tags on exit.
//!
//! [`Flash`] implements the `embedded-storage` NOR flash traits. With `xip`,
//! only the top two data sectors may be programmed or erased.

use crate::pac;
use crate::{Peri, peripherals, rom};
use core::marker::PhantomData;
use core::ptr::{read_volatile, write_volatile};
use embedded_storage::nor_flash::{
    ErrorType, NorFlash, NorFlashError, NorFlashErrorKind, ReadNorFlash, check_erase, check_read, check_write,
};

/// Flash size in bytes.
pub const SIZE: u32 = 0x8_0000;
/// Erase unit.
pub const SECTOR: u32 = 0x1000;
const PAGE: u32 = 0x100;
/// XIP window base.
const XIP_BASE: u32 = 0x1100_0000;
/// `AP_CACHE->CTRL0` register address (cache tag flush & bypass control).
const CACHE_CTRL0: *mut u32 = 0x4000_C000 as *mut u32;

const CMD_RDSR: u8 = 0x05;
const CMD_WREN: u8 = 0x06;
const CMD_WRSR: u8 = 0x01;
const CMD_SE: u8 = 0x20;
const CMD_RDID: u8 = 0x9F;
const CMD_RUID: u8 = 0x4B;
const WIP: u8 = 1;
const WEL: u8 = 2;
const PROTECTION: u8 = 0x7C;

#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
fn wait_idle() -> Result<(), Error> {
    for _ in 0..100_000u32 {
        if pac::SPIF.config().read().idle() && !pac::SPIF.fcmd().read().busy() {
            return Ok(());
        }
    }
    Err(Error::Timeout)
}

#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
fn read_status() -> Result<u8, Error> {
    wait_idle()?;
    pac::SPIF.fcmd().write(|w| {
        w.set_opcode(CMD_RDSR);
        w.set_rden(true);
        w.set_execute(true);
    });
    wait_idle()?;
    Ok(pac::SPIF.fcmd_rddata(0).read() as u8)
}

#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
fn wait_status_clear(mask: u8) -> Result<u8, Error> {
    for _ in 0..400_000u32 {
        let sr = read_status()?;
        if sr & mask == 0 {
            return Ok(sr);
        }
    }
    Err(Error::Timeout)
}

#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
fn write_enable() -> Result<(), Error> {
    pac::SPIF.fcmd().write(|w| {
        w.set_opcode(CMD_WREN);
        w.set_execute(true);
    });
    if read_status()? & WEL == 0 {
        return Err(Error::WriteEnable);
    }
    Ok(())
}

/// Clears block protection if set.
#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
fn unlock() -> Result<(), Error> {
    if wait_status_clear(WIP)? & PROTECTION != 0 {
        write_enable()?;
        pac::SPIF.fcmd_wrdata(0).write_value(0);
        pac::SPIF.fcmd().write(|w| {
            w.set_opcode(CMD_WRSR);
            w.set_wren(true);
            w.set_execute(true);
        });
        if wait_status_clear(WIP)? & PROTECTION != 0 {
            return Err(Error::Protected);
        }
    }
    Ok(())
}

/// Interrupts off and cache bypassed while the flash is busy.
#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
#[inline(never)]
fn exclusive<R>(f: impl FnOnce() -> R) -> R {
    critical_section::with(|_| cache_bypassed(true, f))
}

#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
#[inline(never)]
fn cache_bypassed<R>(flush_on_exit: bool, f: impl FnOnce() -> R) -> R {
    let saved = pac::PCR.cache_bypass().read();
    if !saved.bypass() {
        unsafe { write_volatile(CACHE_CTRL0, 0x02) };
        pac::PCR.cache_rst().write_value(0x02);
        pac::PCR.cache_bypass().write(|w| w.set_bypass(true));
    }
    let r = f();
    if !saved.bypass() {
        if flush_on_exit {
            unsafe { write_volatile(CACHE_CTRL0, 0x02) };
            for _ in 0..8 {
                cortex_m::asm::nop();
            }
            unsafe { write_volatile(CACHE_CTRL0, 0x03) };
            for _ in 0..8 {
                cortex_m::asm::nop();
            }
        }
        unsafe { write_volatile(CACHE_CTRL0, 0x00) };
        pac::PCR.cache_rst().write_value(0x03);
        pac::PCR.cache_bypass().write_value(saved);
    }
    r
}

#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
fn xip_address(off: u32) -> u32 {
    XIP_BASE + (off & (SIZE - 1))
}

/// Reads `dst.len()` bytes at flash offset `off` (wrapping at [`SIZE`]).
#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
pub fn read(off: u32, dst: &mut [u8]) {
    critical_section::with(|_| {
        cache_bypassed(false, || {
            for (i, d) in dst.iter_mut().enumerate() {
                // Keep every volatile read inside the XIP window, including at a wrap.
                let src = xip_address(off.wrapping_add(i as u32)) as *const u8;
                *d = unsafe { read_volatile(src) };
            }
        });
    });
}

#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
fn erase_sector(off: u32) -> Result<(), Error> {
    exclusive(|| {
        unlock()?;
        write_enable()?;
        pac::SPIF.fcmd_addr().write_value(off);
        pac::SPIF.fcmd().write(|w| {
            w.set_opcode(CMD_SE);
            w.set_addren(true);
            w.set_addrlen(2); // Three address bytes.
            w.set_execute(true);
        });
        wait_status_clear(WIP | WEL)?;
        Ok(())
    })
}

#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
fn program(mut off: u32, mut src: &[u8]) -> Result<(), Error> {
    exclusive(|| {
        unlock()?;
        while !src.is_empty() {
            // never cross a page boundary in one program
            let n = (src.len() as u32).min(PAGE - (off & (PAGE - 1)));
            let status = unsafe { rom::spif_write(XIP_BASE | off, src.as_ptr() as *mut u8, n) };
            wait_status_clear(WIP)?;
            if status != 0 {
                return Err(Error::Program(status));
            }
            off += n;
            src = &src[n as usize..];
        }
        Ok(())
    })
}

/// Flash operation error.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// An unaligned or out-of-bounds request.
    Request(NorFlashErrorKind),
    /// The controller or flash stayed busy.
    Timeout,
    /// The flash did not set its write-enable latch.
    WriteEnable,
    /// The request overlaps the XIP image region or the flash refused to unlock.
    Protected,
    /// The ROM program routine returned a nonzero status.
    Program(i32),
}

#[cfg(feature = "defmt")]
impl defmt::Format for Error {
    fn format(&self, f: defmt::Formatter) {
        match *self {
            Self::Request(NorFlashErrorKind::NotAligned) => defmt::write!(f, "Request(NotAligned)"),
            Self::Request(NorFlashErrorKind::OutOfBounds) => defmt::write!(f, "Request(OutOfBounds)"),
            Self::Request(_) => defmt::write!(f, "Request(Other)"),
            Self::Timeout => defmt::write!(f, "Timeout"),
            Self::WriteEnable => defmt::write!(f, "WriteEnable"),
            Self::Protected => defmt::write!(f, "Protected"),
            Self::Program(code) => defmt::write!(f, "Program({})", code),
        }
    }
}

impl NorFlashError for Error {
    fn kind(&self) -> NorFlashErrorKind {
        match *self {
            Self::Request(kind) => kind,
            _ => NorFlashErrorKind::Other,
        }
    }
}

fn decode_jedec_id(word0: u32) -> [u8; 3] {
    let b = word0.to_le_bytes();
    [b[0], b[1], b[2]]
}

fn decode_unique_id(word0: u32, word1: u32) -> [u8; 8] {
    let lo = word0.to_le_bytes();
    let hi = word1.to_le_bytes();
    [lo[0], lo[1], lo[2], lo[3], hi[0], hi[1], hi[2], hi[3]]
}

#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
fn read_jedec_id_raw() -> Result<[u8; 3], Error> {
    critical_section::with(|_| {
        cache_bypassed(false, || {
            wait_idle()?;
            pac::SPIF.fcmd().write(|w| {
                w.set_opcode(CMD_RDID);
                w.set_rden(true);
                w.set_rdlen(2); // 3 bytes (rdlen = N - 1)
                w.set_execute(true);
            });
            wait_idle()?;
            Ok(decode_jedec_id(pac::SPIF.fcmd_rddata(0).read()))
        })
    })
}

#[cfg_attr(all(target_arch = "arm", feature = "xip"), unsafe(link_section = ".ramfunc"))]
fn read_unique_id_raw() -> Result<[u8; 8], Error> {
    critical_section::with(|_| {
        cache_bypassed(false, || {
            wait_idle()?;
            pac::SPIF.fcmd_addr().write_value(0);
            pac::SPIF.fcmd().write(|w| {
                w.set_opcode(CMD_RUID);
                w.set_addren(true);
                w.set_addrlen(3); // 4 dummy bytes after 0x4B
                w.set_rden(true);
                w.set_rdlen(7); // 8 bytes (rdlen = N - 1)
                w.set_execute(true);
            });
            wait_idle()?;
            let w0 = pac::SPIF.fcmd_rddata(0).read();
            let w1 = pac::SPIF.fcmd_rddata(1).read();
            Ok(decode_unique_id(w0, w1))
        })
    })
}

// link_xip.x and the ROM packer reserve the last two sectors for data.
// Check the entire request before issuing any command, including an unlock.
fn check_writable(offset: u32) -> Result<(), Error> {
    if cfg!(feature = "xip") && offset < SIZE - 2 * SECTOR {
        return Err(Error::Protected);
    }
    Ok(())
}

/// The flash driver. Offsets are from the start of flash. Writes clear bits
/// (1 -> 0), erase is per 4 KB sector. With `xip`, offsets below `0x7E000`
/// are read-only, including the boot table and SRAM load image.
pub struct Flash<'d> {
    _p: PhantomData<&'d mut ()>,
}

impl<'d> Flash<'d> {
    /// Takes the flash. Block protection is cleared on first erase/write.
    pub fn new(_flash: Peri<'d, peripherals::FLASH>) -> Self {
        Self { _p: PhantomData }
    }

    /// Reads the 3-byte JEDEC ID (`[manufacturer, memory_type, capacity]`)
    /// using SPI NOR command `0x9F`.
    pub fn jedec_id(&mut self) -> Result<[u8; 3], Error> {
        read_jedec_id_raw()
    }

    /// Reads the 64-bit factory Unique ID (`RUID`, SPI NOR command `0x4B` with
    /// 4 dummy bytes).
    pub fn unique_id(&mut self) -> Result<[u8; 8], Error> {
        read_unique_id_raw()
    }
}

impl ErrorType for Flash<'_> {
    type Error = Error;
}

impl ReadNorFlash for Flash<'_> {
    const READ_SIZE: usize = 1;

    fn read(&mut self, offset: u32, bytes: &mut [u8]) -> Result<(), Error> {
        check_read(self, offset, bytes.len()).map_err(Error::Request)?;
        read(offset, bytes);
        Ok(())
    }

    fn capacity(&self) -> usize {
        SIZE as usize
    }
}

impl NorFlash for Flash<'_> {
    const WRITE_SIZE: usize = 1;
    const ERASE_SIZE: usize = SECTOR as usize;

    fn erase(&mut self, from: u32, to: u32) -> Result<(), Error> {
        check_erase(self, from, to).map_err(Error::Request)?;
        if from != to {
            check_writable(from)?;
        }
        for s in (from..to).step_by(SECTOR as usize) {
            erase_sector(s)?;
        }
        Ok(())
    }

    fn write(&mut self, offset: u32, bytes: &[u8]) -> Result<(), Error> {
        check_write(self, offset, bytes.len()).map_err(Error::Request)?;
        if bytes.is_empty() {
            return Ok(());
        }
        check_writable(offset)?;
        program(offset, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_reads_wrap_but_nor_traits_reject_out_of_range_requests() {
        assert_eq!(xip_address(SIZE - 1), XIP_BASE + SIZE - 1);
        assert_eq!(xip_address(SIZE), XIP_BASE);
        assert_eq!(xip_address(u32::MAX), XIP_BASE + SIZE - 1);
        let flash = Flash { _p: PhantomData };
        assert_eq!(check_read(&flash, SIZE - 1, 2), Err(NorFlashErrorKind::OutOfBounds));
        assert_eq!(check_write(&flash, u32::MAX, 1), Err(NorFlashErrorKind::OutOfBounds));
        assert_eq!(check_erase(&flash, SIZE - 1, SIZE), Err(NorFlashErrorKind::NotAligned));
        assert_eq!(check_erase(&flash, SIZE - SECTOR, SIZE), Ok(()));
    }

    // Link the actual NorFlash methods on hosts without the chip's mask ROM.
    #[cfg(all(feature = "xip", not(target_arch = "arm")))]
    #[unsafe(no_mangle)]
    extern "C" fn spif_write(_: u32, _: *mut u8, _: u32) -> i32 {
        unreachable!("protected writes must not reach the ROM")
    }

    #[cfg(feature = "xip")]
    #[test]
    fn xip_rejects_entire_mutation_before_accessing_hardware() {
        let mut flash = Flash { _p: PhantomData };
        assert_eq!(flash.write(0x10100, &[0]), Err(Error::Protected));
        assert_eq!(flash.write(0x7dfff, &[0, 0]), Err(Error::Protected));
        assert_eq!(flash.erase(0, SIZE), Err(Error::Protected));
        assert_eq!(flash.erase(0x7d000, 0x7f000), Err(Error::Protected));
        assert_eq!(flash.erase(0, 0), Ok(()));
        assert_eq!(flash.write(0, &[]), Ok(()));
        assert_eq!(check_writable(0x7e000), Ok(()));
        assert_eq!(check_writable(SIZE - 1), Ok(()));
    }

    #[test]
    fn jedec_and_unique_id_decoding_preserves_byte_order() {
        assert_eq!(decode_jedec_id(0x0013_6085), [0x85, 0x60, 0x13]);
        assert_eq!(
            decode_unique_id(0x4433_2211, 0x8877_6655),
            [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]
        );
    }
}
