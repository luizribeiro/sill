.intel_syntax noprefix
.code32
.section .text
.global _start
_start:
    cli
    cld
    mov edi, 0x02000000
    mov ecx, 8
touch:
    test ecx, 1
    jnz write
    cmp dword ptr [edi], 0
    jne unexpected
write:
    mov dword ptr [edi], 0x12345678
    cmp dword ptr [edi], 0x12345678
    jne unexpected
    mov dword ptr [edi], 0x90abcdef
    cmp dword ptr [edi], 0x90abcdef
    jne unexpected
    cmp dword ptr [edi + 4092], 0
    jne unexpected
    add edi, 4096
    loop touch

    mov esi, offset done
    jmp print
unexpected:
    mov esi, offset invalid
print:
    mov dx, 0x3f8
next_byte:
    lodsb
    test al, al
    jz idle
    out dx, al
    jmp next_byte
idle:
    hlt
    jmp idle

done: .asciz "SILL_DEMAND_TOUCH_DONE\n"
invalid: .asciz "SILL_DEMAND_TOUCH_DATA_ERROR\n"
