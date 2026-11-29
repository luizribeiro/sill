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

application:
    xor ebp, ebp
    mov dword ptr [0x02000000], 0x12345678
    mov esi, offset stopping
    jmp print

driver:
    .ifdef SILL_RETIRE_NO_DRIVER
    ud2
    .endif
    mov ecx, 128
driver_delay:
    hlt
    loop driver_delay
    mov ebp, 1
    mov esi, offset heartbeat
print:
    mov dx, 0x3f8
next_byte:
    lodsb
    test al, al
    jz printed
    out dx, al
    jmp next_byte
printed:
    test ebp, ebp
    jz stopped
    .ifdef SILL_RETIRE_EXHAUST_APP
    cmp ebp, 2
    je failed
    .endif
    jmp driver
stopped:
    .ifdef SILL_RETIRE_EXHAUST_APP
    cmp dword ptr [0x02000000], 0x12345678
    jne invalid_budget
    inc dword ptr [0x02000000]
    cmp dword ptr [0x02000000], 0x12345679
    jne invalid_budget
    mov dword ptr [0x02001000], 1
invalid_budget:
    mov ebp, 2
    mov esi, offset invalid_budget_message
    jmp print
failed:
    ud2
invalid_budget_message: .asciz "SILL_DEMAND_TEST_BUDGET_INVALID\n"
    .else
    ud2
    .endif

driver_argument: .ascii "sill.role=driver "
driver_argument_end:
heartbeat: .asciz "SILL_RETIRE_DRIVER_HEARTBEAT\n"
stopping: .asciz "SILL_RETIRE_APPLICATION_STOPPING\n"
