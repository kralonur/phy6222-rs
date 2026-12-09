/* phy6222-hal: SRAM + XIP flash linker script (enabled via `--features xip`).
 *
 * Keeps startup vectors, `.ramfunc` (flash erase/program, sleep, reset),
 * interrupt vector table, `.data`, `.bss`, and the stack in SRAM
 * (`0x1FFF1838..0x20000000`), while placing `.text` and `.rodata` in the
 * hardware XIP flash window (`0x11010100..0x1107F000`, ~443 KB).
 *
 * Pack with `tools/phy6222_flash.py pack` (requires `--features xip`, which
 * implies `rom-boot`).
 */
MEMORY
{
  jumptbl (rw)  : ORIGIN = 0x1FFF0000, LENGTH = 0x400
  gcfgtbl (rw)  : ORIGIN = 0x1FFF0400, LENGTH = 0x400
  sram    (rwx) : ORIGIN = 0x1FFF1838, LENGTH = 0xE7C8
  flash   (rx)  : ORIGIN = 0x11010100, LENGTH = 0x6EF00
}

INCLUDE rom.x

ENTRY(_app_start)
EXTERN(__INTERRUPTS);
PROVIDE(DefaultHandler = DefaultHandler_);

SECTIONS
{
    .jumptbl (NOLOAD) : { KEEP(*(.jump_table)) } > jumptbl
    .gcfgtbl (NOLOAD) : { KEEP(*(.global_config)) } > gcfgtbl

    .text_ram :
    {
        KEEP(*(.rom_vectors))
        KEEP(*(.app_entry))
        *(.ramfunc .ramfunc.*)
        . = ALIGN(4);
        KEEP(*(.vector_table.interrupts))
        . = ALIGN(4);
    } > sram

    .data : { *(.data .data.*) . = ALIGN(4); } > sram

    .bss (NOLOAD) :
    {
        _sbss = .;
        *(.bss .bss.*)
        *(COMMON)
        . = ALIGN(4);
        _ebss = .;
    } > sram

    _app_stack_top = ORIGIN(sram) + LENGTH(sram) - 16;

    .text :
    {
        *(.text .text.*)
        *(.rodata .rodata.*)
        . = ALIGN(4);
    } > flash

    /DISCARD/ : { *(.ARM.exidx*) *(.ARM.extab*) }
}

/* Weak defaults for unbound interrupts; must come after EXTERN(__INTERRUPTS). */
INCLUDE device.x
