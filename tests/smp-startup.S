.intel_syntax noprefix
.code32
.section .text
.global _start

.equ pml4, 0x30000
.equ pdpt, 0x31000
.equ low_pd, 0x32000
.equ apic_pd, 0x33000
.equ shared_word, 0x34000
.equ stack_top, 0x36000
.equ ap_trampoline, 0x80000
.equ ap_vector, ap_trampoline >> 12
.equ lapic, 0xfee00000
.equ ap_ack, 0x53494c4c

_start:
    cli
    cld
    mov ebx, [esi + 0x228]
role:
    cmp byte ptr [ebx], 0
    je driver_idle
    mov edi, ebx
    mov esi, offset driver_arg
    mov ecx, driver_arg_end - driver_arg
    repe cmpsb
    je driver
    inc ebx
    jmp role

driver:
    mov esi, offset driver_ready
    mov dx, 0x3f8
driver_print:
    lodsb
    test al, al
    jz driver_idle
    out dx, al
    jmp driver_print
driver_idle:
    hlt
    jmp driver_idle

driver_arg: .ascii "sill.role=driver "
driver_arg_end:
driver_ready: .asciz "SILL_SMP_DRIVER_READY\n"
