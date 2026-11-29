.intel_syntax noprefix
.code16
.section .text

.org 0x10000
segment:
.org 0x10040
rom_byte: .byte 0xa7

high_entry:
    cli
    xor ax, ax
    mov ss, ax
    mov sp, 0x7000
    mov ds, ax
    mov word ptr [0x6000], 0x58bc
    cmp word ptr [0x6000], 0x58bc
    jne invalid
    in al, 0x61
    cmp al, 0xff
    jne invalid
    mov ax, cs
    cmp ax, 0xf000
    jne invalid
    cmp byte ptr cs:[rom_byte - segment], 0xa7
    jne invalid
    mov si, high_marker - segment
    call print
.ifdef WRITE_ALIAS
    ljmp 0xf000, low_entry - segment
.else
    mov byte ptr cs:[rom_byte - segment], 0
    jmp invalid
.endif

.ifdef WRITE_ALIAS
low_entry:
    cmp byte ptr cs:[rom_byte - segment], 0xa7
    jne invalid
    mov si, low_marker - segment
    call print
    mov byte ptr cs:[rom_byte - segment], 0
.endif

invalid:
    mov si, invalid_marker - segment
    call print
1:
    hlt
    jmp 1b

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
    ret

high_marker: .asciz "SILL_FIRMWARE_RESET_EXECUTED\n"
low_marker: .asciz "SILL_FIRMWARE_LEGACY_ALIAS_EXECUTED\n"
invalid_marker: .asciz "SILL_FIRMWARE_ROM_CONTROL_FAILED\n"

.org 0x1fff0
    jmp high_entry
.org 0x20000
