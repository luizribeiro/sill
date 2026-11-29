.intel_syntax noprefix
.code32
.section .text
.global _start
_start:
    cli
    cld
.ifndef SIMPLE_PREEMPTION_CAPSULE
    rdtsc
    mov ebx, eax
    mov ebp, edx
    rdtscp
    test ecx, ecx
    jnz invalid_tsc
    cmp edx, ebp
    jb invalid_tsc
    ja find_role
    cmp eax, ebx
    jb invalid_tsc

.endif
find_role:
    mov ebx, [esi + 0x228]
search:
    cmp byte ptr [ebx], 0
    je peer
    mov edi, ebx
    mov esi, offset driver_argument
    mov ecx, driver_argument_end - driver_argument
    repe cmpsb
    je driver
    inc ebx
    jmp search

driver:
    mov esi, offset spin_entered
    call print
spin:
    jmp spin

peer:
    mov esi, offset heartbeat
    call print
    jmp peer

invalid_tsc:
    mov esi, offset invalid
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

driver_argument: .ascii "sill.role=driver "
driver_argument_end:
spin_entered: .asciz "SILL_PREEMPT_SPIN_ENTERED\n"
heartbeat: .asciz "SILL_PREEMPT_PEER_HEARTBEAT\n"
invalid: .asciz "SILL_PREEMPT_TSC_INVALID\n"
