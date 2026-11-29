.intel_syntax noprefix
.code16
.section .text

.macro rtc_read index
    mov al, \index
    out 0x70, al
    in al, 0x71
.endm

.macro rtc_write index, value
    mov al, \index
    out 0x70, al
    mov al, \value
    out 0x71, al
.endm

.org 0x10000
segment:
    cli
    xor ax, ax
    mov ss, ax
    mov sp, 0x7000

    rtc_read 0x0d
    cmp al, 0x80
    jne invalid
    rtc_write 0x0d, 0
    rtc_read 0x0d
    cmp al, 0x80
    jne invalid
    rtc_read 0x09
    cmp al, 0x24
    jne invalid
    rtc_read 0x06
    cmp al, 2
    jne invalid

    rtc_write 0x0b, 0xff
    rtc_read 0x0b
    cmp al, 0x86
    jne invalid
    rtc_read 0x0c
    test al, al
    jne invalid

    rtc_write 0, 14
    rtc_read 0
    cmp al, 14
    jne invalid
    rtc_write 0x0b, 0x82
    rtc_read 0
    cmp al, 0x14
    jne invalid
    rtc_read 0x0a
    cmp al, 0x26
    jne invalid
    rtc_write 0x0b, 0x02
1:
    rtc_read 0
    cmp al, 0x14
    je 1b
    cmp al, 0x60
    jae invalid

    mov si, good_marker - segment
    jmp print
invalid:
    mov si, invalid_marker - segment

print:
    mov dx, 0x3f8
2:
    mov al, byte ptr cs:[si]
    inc si
    test al, al
    jz 3f
    out dx, al
    jmp 2b
3:
    hlt
    jmp 3b

good_marker: .asciz "SILL_FIRMWARE_RTC_VERIFIED\n"
invalid_marker: .asciz "SILL_FIRMWARE_RTC_FAILED\n"

.org 0x1fff0
    jmp segment
.org 0x20000
