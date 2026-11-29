.section .multiboot,"a"
.balign 4
multiboot_header:
    .long 0x1badb002
    .long 0x00010003
    .long -(0x1badb002 + 0x00010003)
    .long multiboot_header
    .long monitor_start
    .long monitor_load_end
    .long monitor_end
    .long boot32

.balign 8
multiboot2_header:
    .long 0xe85250d6
    .long 0
    .long multiboot2_end - multiboot2_header
    .long -(0xe85250d6 + multiboot2_end - multiboot2_header)
    .short 2, 0
    .long 24
    .long multiboot2_header
    .long monitor_start
    .long monitor_load_end
    .long monitor_end
    .short 3, 0
    .long 12
    .long boot32
    .balign 8
    .short 0, 0
    .long 8
multiboot2_end:

.section .text.boot,"ax"
.code32
.global boot32
boot32:
    cli
    cld
    mov edi, eax
    mov esi, ebx
    mov esp, offset boot_stack_end
    mov dword ptr [boot_pml4], offset boot_pdpt + 3
    mov dword ptr [boot_pdpt], offset boot_pd + 3

    xor ecx, ecx
1:
    mov eax, ecx
    shl eax, 21
    or eax, 0x83
    mov [boot_pd + ecx * 8], eax
    inc ecx
    cmp ecx, 512
    jne 1b

    mov eax, cr4
    or eax, 0x620
    mov cr4, eax
    mov eax, offset boot_pml4
    mov cr3, eax

    mov ecx, 0xc0000080
    rdmsr
    or eax, 1 << 8
    wrmsr

    mov eax, cr0
    and eax, ~(1 << 2)
    or eax, (1 << 31) | (1 << 1)
    mov cr0, eax
    lgdt [boot_gdtr]
    .byte 0xea
    .long boot64
    .word 8

.code64
boot64:
    mov ax, 16
    mov ds, ax
    mov es, ax
    mov ss, ax
    xor ebp, ebp
    call monitor_main
    ud2

.global map_quantum_apic
map_quantum_apic:
    mov eax, offset boot_apic_pd
    or eax, 3
    mov [rip + boot_pdpt + 3*8], rax
    mov eax, offset boot_apic_pt
    or eax, 3
    mov [rip + boot_apic_pd + 503*8], rax
    mov eax, 0xfee0001b
    mov [rip + boot_apic_pt], rax
    mov eax, 0xfee00000
    invlpg [rax]
    ret

.balign 8
boot_gdt:
    .quad 0
    .quad 0x00af9a000000ffff
    .quad 0x00cf92000000ffff
boot_gdt_end:
boot_gdtr:
    .word boot_gdt_end - boot_gdt - 1
    .long boot_gdt

.section .bss.boot,"aw",@nobits
.balign 4096
boot_pml4: .skip 4096
.global boot_pdpt
boot_pdpt: .skip 4096
boot_pd: .skip 4096
boot_apic_pd: .skip 4096
boot_apic_pt: .skip 4096
.balign 16
boot_stack: .skip 65536
boot_stack_end:
