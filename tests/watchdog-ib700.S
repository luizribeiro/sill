.code16
.section .text
.global _start

_start:
    cli
    xor %ax, %ax
    mov %ax, %ds
    mov %ax, %ss
    mov $0x7c00, %sp
    cld
    sti

    mov $0x3fb, %dx
    mov $0x80, %al
    out %al, %dx
    mov $0x3f8, %dx
    mov $1, %al
    out %al, %dx
    inc %dx
    xor %al, %al
    out %al, %dx
    mov $0x3fb, %dx
    mov $3, %al
    out %al, %dx

    mov $boot_message, %si
    call serial
    call feed
    mov $4, %di
1:  call wait_ticks
    call feed
    dec %di
    jnz 1b
    mov $stall_message, %si
    call serial
    cli
2:  hlt
    jmp 2b

feed:
    mov $0x443, %dx
    mov $0x0e, %al
    out %al, %dx
    ret

wait_ticks:
    # Four waits at 14 BIOS ticks each span more than the two-second watchdog.
    xor %ah, %ah
    int $0x1a
    mov %dx, %bp
1:  xor %ah, %ah
    int $0x1a
    sub %bp, %dx
    cmp $14, %dx
    jb 1b
    ret

serial:
1:  lodsb
    test %al, %al
    jz 3f
    mov %al, %bl
    mov $0x3fd, %dx
2:  in %dx, %al
    test $0x20, %al
    jz 2b
    mov $0x3f8, %dx
    mov %bl, %al
    out %al, %dx
    jmp 1b
3:  ret

boot_message: .asciz "SILL_WATCHDOG_BOOT\n"
stall_message: .asciz "SILL_WATCHDOG_STALL\n"
.org 510
.word 0xaa55
