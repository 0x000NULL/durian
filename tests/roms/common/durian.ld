/* Durian test programs: P ROM at $000000 (the first bank), work RAM at $100000 below the log
 * ($10E000) and the system ROM's RAM ($10F300). MIT, Copyright (c) 2026 Ethan Aldrich. */
OUTPUT_FORMAT("elf32-m68k")
ENTRY(user)

MEMORY
{
    rom (rx) : ORIGIN = 0x000000, LENGTH = 1M
    ram (rw) : ORIGIN = 0x100000, LENGTH = 0xE000
}

SECTIONS
{
    .text : {
        KEEP(*(.vectors))
        *(.text .text.*)
        *(.rodata .rodata.*)
        . = ALIGN(2);
    } > rom

    .data : {
        __data_start = .;
        *(.data .data.*)
        . = ALIGN(2);
        __data_end = .;
    } > ram AT > rom
    __data_load = LOADADDR(.data);

    .bss (NOLOAD) : {
        __bss_start = .;
        *(.bss .bss.* COMMON)
        . = ALIGN(2);
        __bss_end = .;
    } > ram

    /DISCARD/ : { *(.comment) *(.note*) *(.eh_frame*) }
}
