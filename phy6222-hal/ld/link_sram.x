/* phy6222-hal: application image running entirely from SRAM.
 *
 * A second-stage bootloader copies the image to 0x1FFF1838 and jumps to
 * `_app_start` with r0 = boot info. The mask ROM owns 0x1FFF0800..0x1FFF1837
 * and dispatches every interrupt through `jump_table_base` (0x1FFF0000);
 * `init` fills it from the PAC's `__INTERRUPTS`.
 */
MEMORY
{
  jumptbl (rw)  : ORIGIN = 0x1FFF0000, LENGTH = 0x400
  gcfgtbl (rw)  : ORIGIN = 0x1FFF0400, LENGTH = 0x400
  sram    (rwx) : ORIGIN = 0x1FFF1838, LENGTH = 0xE7C8
}

INCLUDE rom.x

ENTRY(_app_start)
EXTERN(__INTERRUPTS);
PROVIDE(DefaultHandler = DefaultHandler_);

SECTIONS
{
    .jumptbl (NOLOAD) : { KEEP(*(.jump_table)) } > jumptbl
    .gcfgtbl (NOLOAD) : { KEEP(*(.global_config)) } > gcfgtbl

    .text :
    {
        KEEP(*(.rom_vectors))
        KEEP(*(.app_entry))
        *(.text .text.*)
        *(.rodata .rodata.*)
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

    /DISCARD/ : { *(.ARM.exidx*) *(.ARM.extab*) }
}

/* Weak defaults for unbound interrupts; must come after EXTERN(__INTERRUPTS). */
INCLUDE device.x
