import struct
import unittest
from pathlib import Path

import phy6222_flash as pf


class Phy6222FlashTests(unittest.TestCase):
    def test_rom_boot_table_layout(self):
        # Valid Cortex-M vector header: SP=0x1FFFFFF0, Reset=0x1FFF1841 (Thumb)
        payload = struct.pack("<II", 0x1FFF_FFF0, 0x1FFF_1841) + b"\x00\xbf" * 10
        seg = pf.Segment(load_addr=pf.DEFAULT_ENTRY_ADDR, data=payload)
        tbl, placed = pf.build_rom_boot_image([seg])

        self.assertEqual(len(tbl), 0x110)
        count, _, entry = struct.unpack_from("<III", tbl, 0)
        self.assertEqual(count, 1)
        self.assertEqual(entry, pf.DEFAULT_ENTRY_ADDR)

        faddr, size, load_addr, pad = struct.unpack_from("<IIII", tbl, 0x100)
        self.assertEqual(faddr, pf.DEFAULT_PAYLOAD_FLASH_OFF)
        self.assertEqual(size, len(payload))
        self.assertEqual(load_addr, pf.DEFAULT_ENTRY_ADDR)
        self.assertEqual(pad, 0xFFFF_FFFF)
        self.assertEqual(placed[0].flash_off, pf.DEFAULT_PAYLOAD_FLASH_OFF)

    def test_rejects_non_rom_boot_image(self):
        # Raw Thumb instructions (`cpsid i; mov r4, r0`) without [SP, Reset] vector header
        bad = b"\x72\xb6\x04\x46\x07\x49\x81\xf3"
        seg = pf.Segment(load_addr=pf.DEFAULT_ENTRY_ADDR, data=bad)
        with self.assertRaisesRegex(ValueError, "rom-boot"):
            pf.build_rom_boot_image([seg])

    def test_ihex_encoding_and_checksums(self):
        ihex = pf.encode_ihex([(0x1100_2000, b"\x01\x00\x00\x00")])
        lines = ihex.strip().splitlines()
        self.assertEqual(lines[0], ":020000041100E9")
        self.assertEqual(lines[1], ":0420000001000000DB")
        self.assertEqual(lines[2], ":00000001FF")
        for line in lines:
            raw = bytes.fromhex(line[1:])
            self.assertEqual(sum(raw) & 0xFF, 0)

    def test_parses_real_rom_boot_elf_if_present(self):
        elf = Path(__file__).resolve().parents[2] / "target/thumbv6m-none-eabi/release/examples/blinky"
        if not elf.exists():
            self.skipTest("blinky rom-boot ELF not built")
        segs = pf.parse_elf32_segments(elf.read_bytes())
        tbl, placed = pf.build_rom_boot_image(segs)
        self.assertGreaterEqual(len(placed), 1)
        self.assertEqual(struct.unpack_from("<I", tbl, 8)[0], pf.DEFAULT_ENTRY_ADDR)

    def test_reserves_both_bond_sectors(self):
        last = pf.Segment(load_addr=0x1107_DFFC, data=b"1234")
        pf.build_rom_boot_image([last], check_vector=False)
        for addr in (0x1107_DFFD, 0x1107_E000, 0x1107_F000):
            with self.assertRaisesRegex(ValueError, "bond storage"):
                pf.build_rom_boot_image([pf.Segment(load_addr=addr, data=b"1234")], check_vector=False)
        with self.assertRaisesRegex(ValueError, "bond storage"):
            pf.build_rom_boot_image([last, pf.Segment(load_addr=pf.DEFAULT_ENTRY_ADDR, data=b"abcd")],
                                    payload_flash_off=0x7DFFC, check_vector=False)

    def test_xip_and_sram_segments_pack_without_overlap(self):
        # Small SRAM segment fits below XIP 0x11010100 (offset 0x10100)
        sram = pf.Segment(
            load_addr=pf.DEFAULT_ENTRY_ADDR,
            data=struct.pack("<II", 0x1FFF_FFF0, 0x1FFF_1841) + b"\x00\xbf" * 8,
        )
        xip = pf.Segment(load_addr=0x1101_0100, data=b"\x70\x47" * 32)
        tbl, placed = pf.build_rom_boot_image([xip, sram])
        self.assertEqual(struct.unpack_from("<I", tbl, 0)[0], 2)
        by_load = {s.load_addr: s for s in placed}
        self.assertEqual(by_load[0x1101_0100].flash_off, 0x10100)
        self.assertEqual(by_load[pf.DEFAULT_ENTRY_ADDR].flash_off, pf.DEFAULT_PAYLOAD_FLASH_OFF)

        # Large SRAM segment (> 0x10100 - 0x5000) shifts after XIP end automatically
        big_sram = pf.Segment(
            load_addr=pf.DEFAULT_ENTRY_ADDR,
            data=struct.pack("<II", 0x1FFF_FFF0, 0x1FFF_1841) + b"\xAA" * 0xC000,
        )
        _, placed2 = pf.build_rom_boot_image([xip, big_sram])
        by_load2 = {s.load_addr: s for s in placed2}
        self.assertEqual(by_load2[0x1101_0100].flash_off, 0x10100)
        self.assertEqual(by_load2[pf.DEFAULT_ENTRY_ADDR].flash_off, 0x10100 + len(xip.data))


if __name__ == "__main__":
    unittest.main()
