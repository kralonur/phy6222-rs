#!/usr/bin/env python3
"""Standalone image packer and UART ROM flasher for PHY6222 / PHY6252.

Works with any ELF built against `phy6222-hal` with `--features rom-boot`
(zero external vendor SDK dependencies):

  # 1. Build a standalone SRAM image with the ROM vector header:
  cargo build --release --example blinky --features rom-boot

  # 2. Pack into a PHY6222 ROM-bootable Intel HEX (or flash directly):
  python3 tools/phy6222_flash.py pack \\
      ../target/thumbv6m-none-eabi/release/examples/blinky -o blinky.hex
  python3 tools/phy6222_flash.py flash \\
      ../target/thumbv6m-none-eabi/release/examples/blinky --port /dev/ttyUSB0
"""
from __future__ import annotations

import argparse
import struct
import sys
import time
from dataclasses import dataclass
from pathlib import Path

PHY_FLASH_BASE = 0x1100_0000
PHY_SRAM_BASE = 0x1FFF_0000
PHY_SRAM_END = 0x2000_0000
DEFAULT_ENTRY_ADDR = 0x1FFF_1838
BOOT_TABLE_FLASH_OFF = 0x002000
DEFAULT_PAYLOAD_FLASH_OFF = 0x005000
SECTOR_SIZE = 4096
DEFAULT_WRITE_BLOCK = 512

PT_LOAD = 1


@dataclass(frozen=True)
class Segment:
    load_addr: int
    data: bytes
    flash_off: int = 0


def parse_elf32_segments(elf_bytes: bytes) -> list[Segment]:
    """Extracts non-empty PT_LOAD segments from a 32-bit little-endian ARM ELF."""
    if len(elf_bytes) < 52 or elf_bytes[:4] != b"\x7fELF":
        raise ValueError("not an ELF file")
    ei_class, ei_data = elf_bytes[4], elf_bytes[5]
    if ei_class != 1 or ei_data != 1:
        raise ValueError("expected 32-bit little-endian ELF")
    e_phoff, _, _, _, e_phentsize, e_phnum = struct.unpack_from("<IIIHHH", elf_bytes, 28)
    segs: list[Segment] = []
    for i in range(e_phnum):
        off = e_phoff + i * e_phentsize
        p_type, p_offset, p_vaddr, p_paddr, p_filesz, _p_memsz, _flags, _align = struct.unpack_from(
            "<IIIIIIII", elf_bytes, off
        )
        if p_type != PT_LOAD or p_filesz == 0:
            continue
        addr = p_paddr if p_paddr != 0 else p_vaddr
        data = elf_bytes[p_offset : p_offset + p_filesz]
        if len(data) != p_filesz:
            raise ValueError(f"truncated PT_LOAD segment at 0x{addr:08x}")
        segs.append(Segment(load_addr=addr, data=data))
    if not segs:
        raise ValueError("ELF contains no non-empty PT_LOAD segments")
    return sorted(segs, key=lambda s: s.load_addr)


def validate_rom_boot_header(segments: list[Segment], entry_addr: int = DEFAULT_ENTRY_ADDR) -> None:
    """Verifies that `entry_addr` holds a Cortex-M `[initial_sp, reset_thumb]` header."""
    for seg in segments:
        if seg.load_addr <= entry_addr and entry_addr + 8 <= seg.load_addr + len(seg.data):
            rel = entry_addr - seg.load_addr
            sp, reset = struct.unpack_from("<II", seg.data, rel)
            if not (PHY_SRAM_BASE < sp <= PHY_SRAM_END and (sp & 3) == 0):
                raise ValueError(
                    f"invalid initial SP 0x{sp:08x} at 0x{entry_addr:08x} "
                    "(did you build with `--features rom-boot`?)"
                )
            reset_addr = reset & ~1
            in_any_seg = any(s.load_addr <= reset_addr < s.load_addr + len(s.data) for s in segments)
            if (reset & 1) == 0 or not in_any_seg:
                raise ValueError(
                    f"invalid reset vector 0x{reset:08x} at 0x{entry_addr + 4:08x} "
                    "(did you build with `--features rom-boot`?)"
                )
            return
    raise ValueError(f"no segment covers entry address 0x{entry_addr:08x}")


def build_rom_boot_image(
    segments: list[Segment],
    entry_addr: int = DEFAULT_ENTRY_ADDR,
    payload_flash_off: int = DEFAULT_PAYLOAD_FLASH_OFF,
    check_vector: bool = True,
) -> tuple[bytes, list[Segment]]:
    """Builds the PHY6222 mask-ROM boot table (`0x002000`) and assigns flash offsets.

    Handles both pure-SRAM (`--features rom-boot`) and SRAM + XIP flash
    (`--features xip`) ELFs. When SRAM segments would collide with an XIP flash
    segment, SRAM copy data is automatically shifted right after the highest XIP
    segment (matching the PHY6222 mask ROM / `rdwr_phy62x2.py` layout).

    Returns `(boot_table_bytes, placed_segments)` where `boot_table_bytes` is
    flashed at `0x002000` and each placed segment is flashed at `seg.flash_off`.
    """
    if not segments:
        raise ValueError("at least one segment is required")
    if check_vector:
        validate_rom_boot_header(segments, entry_addr)

    header = bytearray(b"\xff" * 0x100)
    struct.pack_into("<I", header, 0, len(segments))
    struct.pack_into("<I", header, 8, entry_addr)

    sram_bytes = 0
    xip_min: int | None = None
    xip_max = 0
    for seg in segments:
        if PHY_SRAM_BASE <= seg.load_addr < PHY_SRAM_END:
            sram_bytes += (len(seg.data) + 3) & ~3
        elif PHY_FLASH_BASE <= seg.load_addr < PHY_FLASH_BASE + 0x0100_0000:
            off = seg.load_addr - PHY_FLASH_BASE
            end = off + len(seg.data)
            xip_min = off if xip_min is None else min(xip_min, off)
            xip_max = max(xip_max, end)
        else:
            raise ValueError(f"unsupported segment address 0x{seg.load_addr:08x}")

    next_off = payload_flash_off
    if xip_min is not None and (next_off + sram_bytes) > xip_min:
        next_off = (xip_max + 3) & ~3

    placed: list[Segment] = []
    for seg in segments:
        if PHY_SRAM_BASE <= seg.load_addr < PHY_SRAM_END:
            faddr = next_off
            next_off += (len(seg.data) + 3) & ~3
        else:
            faddr = seg.load_addr - PHY_FLASH_BASE
        # Reserve the last two sectors for BLE bonds, including when SRAM
        # copy data is relocated above XIP.
        if faddr + len(seg.data) > 0x7E000:
            raise ValueError("segment overlaps reserved bond storage or exceeds flash")
        placed.append(Segment(load_addr=seg.load_addr, data=seg.data, flash_off=faddr))
        header.extend(struct.pack("<IIII", faddr, len(seg.data), seg.load_addr, 0xFFFF_FFFF))

    return bytes(header), placed


def encode_ihex(chunks: list[tuple[int, bytes]]) -> str:
    """Encodes `(address, data)` chunks into standard Intel HEX."""
    lines: list[str] = []
    cur_upper: int | None = None

    def emit(rec_type: int, addr16: int, payload: bytes) -> None:
        raw = bytes([len(payload), (addr16 >> 8) & 0xFF, addr16 & 0xFF, rec_type]) + payload
        csum = (-sum(raw)) & 0xFF
        lines.append(":" + raw.hex().upper() + f"{csum:02X}")

    for base_addr, data in sorted(chunks, key=lambda c: c[0]):
        pos = 0
        while pos < len(data):
            addr = base_addr + pos
            upper = (addr >> 16) & 0xFFFF
            if upper != cur_upper:
                emit(0x04, 0, struct.pack(">H", upper))
                cur_upper = upper
            chunk_len = min(16, len(data) - pos, 0x10000 - (addr & 0xFFFF))
            emit(0x00, addr & 0xFFFF, data[pos : pos + chunk_len])
            pos += chunk_len

    emit(0x01, 0, b"")
    return "\n".join(lines) + "\n"


def load_input_segments(path: Path, bin_addr: int) -> list[Segment]:
    raw = path.read_bytes()
    if raw[:4] == b"\x7fELF":
        return parse_elf32_segments(raw)
    return [Segment(load_addr=bin_addr, data=raw)]


class PhyRomFlasher:
    """Minimal PHY6222 mask-ROM UART flasher (`UXTDWU` -> `cmd>>:`)."""

    def __init__(self, port_name: str, baud: int = 115200, tm: bool = False, write_block: int = DEFAULT_WRITE_BLOCK):
        try:
            import serial  # type: ignore
        except ImportError as exc:
            raise RuntimeError("pyserial is required for `flash` (pip install pyserial)") from exc
        self._port = serial.Serial(port_name, baud, timeout=0.2)
        self._tm = tm
        self._write_block = write_block
        self.flash_size = 0x80000
        self.chip = "PHY6222"
        self._cpbin = 0
        self._erased_sectors: set[int] = set()

    def close(self) -> None:
        self._port.close()

    def _cmd(self, text: str, timeout: float = 0.5) -> bool:
        self._port.timeout = timeout
        self._port.write(text.encode("ascii"))
        return self._port.read(6) == b"#OK>>:"

    def _write_reg(self, addr: int, val: int) -> bool:
        return self._cmd(f"wrreg{addr:08x} {val:08x} ")

    def _wr_flash_cmd(self, cmd: int, data: int = 0, wrlen: int = 0) -> bool:
        regcmd = cmd << 24
        if wrlen > 0:
            regcmd |= 0x8000 | ((wrlen - 1) << 12)
            if not self._write_reg(0x4000_C8A8, data):
                return False
        if not self._write_reg(0x4000_C890, regcmd | 1):
            return False
        return True

    def connect(self, wait_s: float = 15.0) -> None:
        self._port.timeout = 0.1
        self._port.reset_input_buffer()
        self._port.write(b"rdrev+ ")
        time.sleep(0.1)
        if b"#OK>>:" not in self._port.read(64):
            deadline = time.monotonic() + wait_s
            synced = False
            while time.monotonic() < deadline:
                self._port.write(b"UXTDWU")
                if b"cmd>>:" in self._port.read(16):
                    synced = True
                    break
            if not synced:
                raise RuntimeError("timed out waiting for PHY6222 ROM prompt (UXTDWU)")

        self._port.timeout = 0.2
        self._port.write(b"rdrev+ ")
        rev = self._port.read(26)
        if len(rev) == 26 and rev.startswith(b"0x") and rev.endswith(b"#OK>>:"):
            flash_id = int(rev[2:10], 16)
            self.flash_size = 1 << (flash_id & 0xFF)
            self.chip = rev[11:19].decode("ascii", errors="replace").strip()

        if not (self._wr_flash_cmd(0x06) and self._wr_flash_cmd(0x01, 0, 1)):
            raise RuntimeError("flash unlock failed")
        for reg in (0x4000_F054, 0x4000_F140, 0x4000_F144):
            if not self._write_reg(reg, 0):
                raise RuntimeError(f"failed to clear register 0x{reg:08x}")
        if self._tm:
            ok = self._cmd("cpnum ffffffff ")
        else:
            ok = self._cmd("spifs 0 1 3 0 ") and self._cmd("sfmod 2 2 ") and self._cmd("cpnum ffffffff ")
        if not ok:
            raise RuntimeError("SPIF init failed")
        if not self._write_reg(0x1FFF_0898, 0x0080_0000):
            raise RuntimeError("failed to configure extended flash window")

    def erase_range(self, offset: int, size: int) -> None:
        start = offset & ~(SECTOR_SIZE - 1)
        end = (offset + size + SECTOR_SIZE - 1) & ~(SECTOR_SIZE - 1)
        for sec in range(start, end, SECTOR_SIZE):
            if sec in self._erased_sectors:
                continue
            if not self._cmd(f"era4k {sec | self.flash_size:X}", timeout=0.5):
                raise RuntimeError(f"sector erase failed at 0x{sec:06x}")
            self._erased_sectors.add(sec)

    def write_flash(self, offset: int, data: bytes) -> None:
        self.erase_range(offset, len(data))
        pos = 0
        while pos < len(data):
            chunk = data[pos : pos + self._write_block]
            cur = offset + pos
            self._port.timeout = 2.0
            cmd = f"cpbin c{self._cpbin} {cur | self.flash_size:X} {len(chunk):X} {PHY_SRAM_BASE + cur:X}"
            self._port.write(cmd.encode("ascii"))
            if self._port.read(12) != b"by hex mode:":
                raise RuntimeError(f"cpbin rejected at 0x{cur:06x}")
            for i in range(0, len(chunk), 64):
                self._port.write(chunk[i : i + 64])
                self._port.flush()
                time.sleep(0.008)
            reply = self._port.read(23)
            if not reply.startswith(b"checksum is: 0x"):
                raise RuntimeError(f"missing checksum at 0x{cur:06x}: {reply!r}")
            self._port.write(reply[15:])
            if self._port.read(6) != b"#OK>>:":
                raise RuntimeError(f"checksum not acknowledged at 0x{cur:06x}")
            self._cpbin += 1
            pos += len(chunk)

    def reset(self) -> None:
        self._port.write(b"reset ")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="PHY6222/PHY6252 ROM image packer and UART flasher")
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_pack = sub.add_parser("pack", help="Convert a `rom-boot` ELF/bin into a flashable Intel HEX")
    p_pack.add_argument("input", type=Path, help="Input ARM ELF or raw binary")
    p_pack.add_argument("-o", "--output", type=Path, required=True, help="Output Intel HEX path")
    p_pack.add_argument("--entry", type=lambda s: int(s, 0), default=DEFAULT_ENTRY_ADDR)
    p_pack.add_argument("--flash-offset", type=lambda s: int(s, 0), default=DEFAULT_PAYLOAD_FLASH_OFF)
    p_pack.add_argument("--no-check-vector", action="store_true")

    p_flash = sub.add_parser("flash", help="Pack and flash a `rom-boot` ELF/bin over UART")
    p_flash.add_argument("input", type=Path, help="Input ARM ELF or raw binary")
    p_flash.add_argument("--port", "-p", required=True, help="Serial port (e.g. /dev/ttyUSB0)")
    p_flash.add_argument("--baud", "-b", type=int, default=115200)
    p_flash.add_argument("--tm", action="store_true", help="TM pin held high (programming mode)")
    p_flash.add_argument("--reset", action="store_true", help="Send ROM `reset` after flashing")
    p_flash.add_argument("--entry", type=lambda s: int(s, 0), default=DEFAULT_ENTRY_ADDR)
    p_flash.add_argument("--flash-offset", type=lambda s: int(s, 0), default=DEFAULT_PAYLOAD_FLASH_OFF)
    p_flash.add_argument("--no-check-vector", action="store_true")

    args = ap.parse_args(argv)
    segs = load_input_segments(args.input, args.entry)
    boot_tbl, placed = build_rom_boot_image(
        segs,
        entry_addr=args.entry,
        payload_flash_off=args.flash_offset,
        check_vector=not args.no_check_vector,
    )

    if args.cmd == "pack":
        chunks = [(PHY_FLASH_BASE + BOOT_TABLE_FLASH_OFF, boot_tbl)]
        chunks.extend((PHY_FLASH_BASE + s.flash_off, s.data) for s in placed)
        args.output.write_text(encode_ihex(chunks), encoding="ascii")
        total = sum(len(s.data) for s in placed)
        print(f"Packed {len(placed)} segment(s) ({total} B) -> {args.output} (entry=0x{args.entry:08x})")
        return 0

    flasher = PhyRomFlasher(args.port, baud=args.baud, tm=args.tm)
    try:
        t0 = time.monotonic()
        flasher.connect()
        print(f"Connected: {flasher.chip} (flash={flasher.flash_size // 1024} KB)")
        print(f"Flashing ROM boot table ({len(boot_tbl)} B) at 0x{BOOT_TABLE_FLASH_OFF:06x}...")
        flasher.write_flash(BOOT_TABLE_FLASH_OFF, boot_tbl)
        for seg in placed:
            print(f"Flashing {len(seg.data)} B -> flash 0x{seg.flash_off:06x} (load 0x{seg.load_addr:08x})...")
            flasher.write_flash(seg.flash_off, seg.data)
        if args.reset:
            flasher.reset()
        print(f"Done in {time.monotonic() - t0:.2f}s.")
    finally:
        flasher.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
