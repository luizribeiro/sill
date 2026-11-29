.intel_syntax noprefix
.code32
.section .text
.global _start
_start:
    cli
    cld
    mov ebx, [esi + 0x228]
find_driver:
    cmp byte ptr [ebx], 0
    je application
    mov edi, ebx
    mov esi, offset driver_argument
    mov ecx, driver_argument_end - driver_argument
    repe cmpsb
    je driver
    inc ebx
    jmp find_driver

application:
    mov esi, offset ready
    call print
command:
    hlt
    call receive
    cmp al, 'W'
    je dirty_page
    cmp al, 'R'
    je probe_pages
    cmp al, 'X'
    je terminal
    jmp command

dirty_page:
    mov dword ptr [0x02000000], 0x12345678
    mov dword ptr [0x02000ffc], 0x78563412
    mov esi, offset dirty
    call print
    jmp command

probe_pages:
    mov ebx, 0x02000000
    mov ebp, 112
probe:
    mov edi, ebx
    mov ecx, 1024
    xor eax, eax
    repe scasd
    jne failed
    mov dword ptr [ebx], 0xabcdef01
    add ebx, 4096
    dec ebp
    jnz probe
    mov esi, offset clean
    call print
    jmp command

driver:
    mov ecx, 256
driver_delay:
    hlt
    loop driver_delay
    call receive
    cmp al, 'X'
    je terminal
    mov esi, offset heartbeat
    call print
    jmp driver

receive:
    mov dx, 0x3fd
    in al, dx
    test al, 1
    jz no_byte
    mov dx, 0x3f8
    in al, dx
    ret
no_byte:
    xor al, al
    ret

print:
    mov dx, 0x3f8
next_byte:
    lodsb
    test al, al
    jz printed
    out dx, al
    jmp next_byte
printed:
    ret

failed:
    mov esi, offset exposed
    call print
terminal:
    ud2

driver_argument: .ascii "sill.role=driver "
driver_argument_end:
ready: .asciz "SILL_SHARED_FIXTURE_READY\n"
dirty: .asciz "SILL_SHARED_FIXTURE_DIRTY\n"
clean: .asciz "SILL_SHARED_FIXTURE_CLEAN\n"
exposed: .asciz "SILL_SHARED_FIXTURE_EXPOSED\n"
heartbeat: .asciz "SILL_SHARED_FIXTURE_DRIVER\n"
