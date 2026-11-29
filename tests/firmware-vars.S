.intel_syntax noprefix
.code16
.section .text
.equ ROM_BASE, 0xfffe0000
.equ VARS, ROM_BASE - 8192

.org 0x10000
segment:
    cli
    xor ax, ax
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov sp, 0x7000
    cld
    mov di, 0x1000
    mov cx, 0x2000
    rep stosw

    mov dword ptr [0x1000], 0x2003
    mov dword ptr [0x2000], 0x4003
    mov dword ptr [0x2018], 0x3003
    mov dword ptr [0x3ff8], 0xffe00083
    mov dword ptr [0x4000], 0x83

    mov eax, cr4
    or eax, 1 << 5
    mov cr4, eax
    mov eax, 0x1000
    mov cr3, eax
    mov ecx, 0xc0000080
    rdmsr
    or eax, (1 << 8) | (1 << 11)
    wrmsr
    data32 lgdt cs:[gdtr - segment]
    mov eax, cr0
    or eax, 0x80000001
    mov cr0, eax
    .byte 0x66, 0xea
    .long ROM_BASE + 0x10000 + (long_entry - segment)
    .word 0x8

gdt:
    .quad 0
    .quad 0x00af9b000000ffff
gdtr:
    .word gdtr - gdt - 1
    .long ROM_BASE + 0x10000 + (gdt - segment)

.code64
long_entry:
    mov rsp, 0x7000
    mov ebx, VARS
    cmp byte ptr [rbx], 0x5a
    jne invalid
    mov byte ptr [rbx + 0x55], 0x98
    mov al, byte ptr [rbx + 0x10]
    cmp al, 'Q'
    jne invalid
    mov al, byte ptr [rbx + 0x11]
    cmp al, 'R'
    jne invalid
    mov al, byte ptr [rbx + 0x12]
    cmp al, 'Y'
    jne invalid
    mov byte ptr [rbx], 0xff
    cmp byte ptr [rbx], 0x5a
    jne invalid

    mov byte ptr [rbx + 1], 0x10
    mov al, 0x12
    mov byte ptr [rbx + 1], al
    mov al, byte ptr [rbx + 1]
    cmp al, 0x80
    jne invalid
    mov byte ptr [rbx], 0xff
    cmp byte ptr [rbx + 1], 0x12
    jne invalid

    mov byte ptr [rbx], 0x20
    mov byte ptr [rbx], 0xd0
    mov byte ptr [rbx], 0xff
    cmp byte ptr [rbx], 0xff
    jne invalid
    cmp byte ptr [rbx + 1], 0xff
    jne invalid
    cmp byte ptr [rbx + 4096], 0x5a
    jne invalid

    lea rax, [rip + print]
    mov r8b, byte ptr [rax]
    mov byte ptr [rax], 0x90
    cmp byte ptr [rax], r8b
    jne invalid
    mov dl, 0xcc
    mov byte ptr [rax], dl
    cmp byte ptr [rax], r8b
    jne invalid

    lea rsi, [rip + ready_marker]
    call print
.ifdef EXECUTE_VARS
    lea rax, [rbx + 4096]
    jmp rax
.else
.ifdef WRITE_ALIAS
    mov eax, 0xf0000
.else
    mov eax, VARS - 4096
.endif
    mov byte ptr [rax], 0x12
.endif

invalid:
    lea rsi, [rip + invalid_marker]
    call print
1:
    hlt
    jmp 1b

print:
    mov dx, 0x3f8
2:
    lodsb
    test al, al
    jz 3f
    out dx, al
    jmp 2b
3:
    ret

ready_marker: .asciz "SILL_FIRMWARE_VARIABLES_VERIFIED\n"
invalid_marker: .asciz "SILL_FIRMWARE_VARIABLES_FAILED\n"

.code16
.org 0x1fff0
    jmp segment
.org 0x20000
