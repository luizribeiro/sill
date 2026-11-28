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
    je bsp_setup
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

bsp_setup:
    xor eax, eax
    mov edi, pml4
    mov ecx, (stack_top - pml4) / 4
    rep stosd
    mov dword ptr [pml4], pdpt | 3
    mov dword ptr [pdpt], low_pd | 3
    mov dword ptr [pdpt + 3 * 8], apic_pd | 3
    mov dword ptr [low_pd], 0x83
    mov dword ptr [apic_pd + ((lapic - 0xc0000000) >> 21) * 8], lapic | 0x83

    mov esi, offset ap_start
    mov edi, ap_trampoline
    mov ecx, ap_end - ap_start
    rep movsb

    lgdt [bsp_gdtr]
    mov eax, cr4
    or eax, 1 << 5
    mov cr4, eax
    mov eax, pml4
    mov cr3, eax
    mov ecx, 0xc0000080
    rdmsr
    or eax, 1 << 8
    wrmsr
    mov eax, cr0
    or eax, 1 << 31
    mov cr0, eax
    .byte 0xea
    .long bsp64
    .word 8

.code64
bsp64:
    hlt
    jmp bsp64

.code16
ap_start:
    cli
    mov ax, cs
    cmp ax, ap_vector << 8
    jne ap_idle
    mov ax, shared_word >> 4
    mov ds, ax
    mov dword ptr [0], ap_ack
ap_idle:
    hlt
    jmp ap_idle
ap_end:

.balign 8
bsp_gdt:
    .quad 0
    .quad 0x00af9a000000ffff
    .quad 0x00cf92000000ffff
bsp_gdt_end:
bsp_gdtr:
    .word bsp_gdt_end - bsp_gdt - 1
    .long bsp_gdt

driver_arg: .ascii "sill.role=driver "
driver_arg_end:
driver_ready: .asciz "SILL_SMP_DRIVER_READY\n"
