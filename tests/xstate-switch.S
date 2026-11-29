.intel_syntax noprefix
.code32
.section .text
.global _start
_start:
    cli
    cld
    mov ebx, [esi + 0x228]
    mov ebp, 0x22
    mov edx, offset application_verified
find_role:
    cmp byte ptr [ebx], 0
    je prepare
    mov edi, ebx
    mov esi, offset driver_argument
    mov ecx, driver_argument_end - driver_argument
    repe cmpsb
    je driver
    inc ebx
    jmp find_role
driver:
    mov ebp, 0x11
    mov edx, offset driver_verified
prepare:
    push edx
    mov eax, 1
    cpuid
    mov ebx, cr4
    or ebx, 1 << 9
    bt ecx, 26
    jnc enable_sse
    or ebx, 1 << 18
    mov cr4, ebx
    xor ecx, ecx
    xor edx, edx
    mov eax, 3
    xsetbv
enable_sse:
    mov cr4, ebx
    fninit
    push ebp
    fild dword ptr [esp]
    movd xmm0, ebp
    mov edi, 32
check_switch:
    xor eax, eax
    cpuid
    movd eax, xmm0
    cmp eax, ebp
    jne mismatch
    fist dword ptr [esp]
    cmp [esp], ebp
    jne mismatch
    dec edi
    jnz check_switch
    add esp, 4
    pop esi
    jmp print
mismatch:
    mov esi, offset failed
print:
    mov dx, 0x3f8
1:
    lodsb
    test al, al
    jz 2f
    out dx, al
    jmp 1b
2:
    hlt
    jmp 2b

driver_argument: .ascii "sill.role=driver "
driver_argument_end:
driver_verified: .asciz "SILL_XSTATE_DRIVER_VERIFIED\n"
application_verified: .asciz "SILL_XSTATE_APPLICATION_VERIFIED\n"
failed: .asciz "SILL_XSTATE_MISMATCH\n"
