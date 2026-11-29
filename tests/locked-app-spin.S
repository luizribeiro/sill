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
    mov dx, 0x61
    in al, dx
    cmp al, 0xff
    jne unexpected
    mov dx, 0x70
    mov al, 0x8a
    out dx, al
    in al, dx
    cmp al, 0x8a
    jne unexpected
    inc dx
    mov al, 0xff
    out dx, al
    in al, dx
    test al, al
    jne unexpected
    mov esi, offset spin_entered
    call print
spin:
    jmp spin

driver:
    mov dx, 0x61
    in al, dx
    cmp al, 0xff
    je unexpected
heartbeat_loop:
    mov esi, offset heartbeat
    call print
    jmp heartbeat_loop

unexpected:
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
invalid: .asciz "SILL_LOCKED_APP_PIO_INVALID\n"
