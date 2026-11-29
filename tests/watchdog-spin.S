.intel_syntax noprefix
.code32
.section .text
.global _start
_start:
    cli
    cld
    xor eax, eax
    mov dx, 0x441
    out dx, al
    mov dx, 0x443
    out dx, al
    mov esi, offset entered
    mov dx, 0x3f8
print:
    lodsb
    test al, al
    jz spin
    out dx, al
    jmp print
spin:
    jmp spin

entered: .asciz "SILL_WATCHDOG_SPIN_ENTERED\n"
