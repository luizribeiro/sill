.intel_syntax noprefix
.code32
.section .text
.global _start
_start:
    cli
    cld
    mov ebx, [esi + 0x228]
search:
    cmp byte ptr [ebx], 0
    je application
    mov edi, ebx
    mov esi, offset driver_argument
    mov ecx, driver_argument_end - driver_argument
    repe cmpsb
    je driver
    inc ebx
    jmp search

driver:
    mov esi, offset driver_ready
    call print
driver_spin:
    jmp driver_spin

application:
.ifdef SCHEDULE_EXITS
    xor eax, eax
    cpuid
    mov esi, offset app_exit_ready
    call print
app_exit:
    xor eax, eax
    cpuid
    jmp app_exit
.else
    mov esi, offset app_spin_ready
    call print
app_spin:
    jmp app_spin
.endif

print:
    mov dx, 0x3f8
1:
    lodsb
    test al, al
    jz 2f
    out dx, al
    jmp 1b
2:
    ret

driver_argument: .ascii "sill.role=driver "
driver_argument_end:
driver_ready: .asciz "SILL_SCHED_DRIVER_SPIN\n"
app_spin_ready: .asciz "SILL_SCHED_APP_SPIN\n"
app_exit_ready: .asciz "SILL_SCHED_APP_CPUID\n"
