//! Hardware AES-128 single-block encryption (ECB primitive).
//!
//! This is not a message encryption API; it provides neither a multi-block
//! mode nor authentication. It does not configure the baseband or use an
//! interrupt. The HAL's IEEE 802.15.4 radio driver does not use this engine.
//! External BLE/link-layer stacks and raw PAC/ROM integrations must ensure
//! exclusive access to the AES engine and its clock during each operation.
//!
//! On-device known-answer test (FIPS 197, Appendix C.1 in the original edition):
//!
//! ```ignore
//! use phy6222_hal::aes::Aes;
//!
//! let p = phy6222_hal::init(Default::default());
//! let mut aes = Aes::new(p.AES);
//! let key = [
//!     0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07,
//!     0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f,
//! ];
//! let plaintext = [
//!     0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77,
//!     0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff,
//! ];
//! assert_eq!(aes.encrypt_block(&key, &plaintext), [
//!     0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30,
//!     0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4, 0xc5, 0x5a,
//! ]);
//! ```

use crate::{Peri, pac, peripherals};

// PHY6222 SDK lib/ble_controller/ll_enc.c, LL_ENC_AES128_Encrypt0:
// single-block encryption, with the SDK's byte order within each word.
const ECB_ENCRYPT: u32 = 0xf10;
const WORD_ORDER: [usize; 4] = [3, 2, 1, 0];

fn pack_words(block: &[u8; 16]) -> impl Iterator<Item = (usize, u32)> {
    WORD_ORDER
        .into_iter()
        .zip(block.as_chunks::<4>().0.iter().copied().map(u32::from_be_bytes))
}

fn read_words(mut read: impl FnMut(usize) -> u32) -> [u8; 16] {
    let mut block = [0; 16];
    for (reg, bytes) in WORD_ORDER.into_iter().zip(block.as_chunks_mut::<4>().0) {
        *bytes = read(reg).to_be_bytes();
    }
    block
}

/// AES-128 block encryption engine.
pub struct Aes<'d> {
    _p: Peri<'d, peripherals::AES>,
}

impl<'d> Aes<'d> {
    /// Takes the AES peripheral. Its clock is enabled only as needed.
    pub fn new(p: Peri<'d, peripherals::AES>) -> Self {
        Self { _p: p }
    }

    /// Encrypts one 16-byte block with a 16-byte key in standard AES byte order.
    pub fn encrypt_block(&mut self, key: &[u8; 16], plaintext: &[u8; 16]) -> [u8; 16] {
        // SDK lib/rf/patch.c, LL_ENC_AES128_Encrypt1: clock the AES engine
        // around the operation. Preserve any prior clock enable and serialize
        // the shared PCR updates without masking the radio IRQ during AES.
        let clock = pac::PCR.sw_clk();
        let was_enabled = critical_section::with(|_| {
            let was_enabled = clock.read().aes();
            if !was_enabled {
                clock.modify(|w| w.set_aes(true));
            }
            was_enabled
        });

        let aes = pac::AES;
        aes.enable().write_value(0);
        for (reg, word) in pack_words(key) {
            aes.key(reg).write_value(word);
        }
        for (reg, word) in pack_words(plaintext) {
            aes.din(reg).write_value(word);
        }
        aes.mode().write_value(ECB_ENCRYPT);
        aes.int_en().write_value(0);
        aes.enable().write_value(1);

        // The SDK does not poll status for ECB; it calls for 10–20 cycles
        // and waits using a 20-iteration volatile loop. Allow a conservative
        // 160 CPU cycles before reading the ciphertext, still with AES on.
        cortex_m::asm::delay(160);
        let ciphertext = read_words(|reg| aes.dout(reg).read());
        aes.enable().write_value(0);

        // Clear the software-writable key and input registers while clocked.
        for reg in WORD_ORDER {
            aes.key(reg).write_value(0);
            aes.din(reg).write_value(0);
        }
        if !was_enabled {
            critical_section::with(|_| clock.modify(|w| w.set_aes(false)));
        }
        ciphertext
    }
}

#[cfg(test)]
mod tests {
    use super::{pack_words, read_words};

    #[test]
    fn pack_fips_key_in_register_write_order() {
        let key = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        assert!(pack_words(&key).eq([(3, 0x0001_0203), (2, 0x0405_0607), (1, 0x0809_0a0b), (0, 0x0c0d_0e0f),]));
    }

    #[test]
    fn unpack_fips_ciphertext_registers() {
        let dout = [0x70b4_c55a, 0xd8cd_b780, 0x6a7b_0430, 0x69c4_e0d8];
        assert_eq!(
            read_words(|reg| dout[reg]),
            [
                0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4, 0xc5, 0x5a
            ],
        );
    }
}
