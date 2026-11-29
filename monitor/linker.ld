ENTRY(boot32)

SECTIONS
{
    . = DEFINED(SILL_MONITOR_BASE) ? SILL_MONITOR_BASE : 1M;
    monitor_start = .;

    .text : ALIGN(4096) {
        KEEP(*(.multiboot))
        *(.text.boot)
        *(.text .text.*)
    }
    .rodata : ALIGN(4096) { *(.rodata .rodata.*) }
    .data : ALIGN(4096) { *(.data .data.* .got .got.*) }
    monitor_load_end = .;

    .bss (NOLOAD) : ALIGN(4096) {
        *(.bss.boot)
        *(.bss .bss.*)
        *(COMMON)
    }
    monitor_end = .;
    ASSERT(monitor_end <= 128M, "monitor overlaps guest RAM")

    /DISCARD/ : { *(.eh_frame .eh_frame_hdr .comment .note*) }
}
