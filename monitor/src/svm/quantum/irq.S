.section .text,"ax"
.global quantum_interrupt
quantum_interrupt:
    push rax
    mov eax, 0xfee000b0
    mov dword ptr [rax], 0
    lock inc dword ptr [rip + QUANTUM_ACKS]
    pop rax
    iretq

.global quantum_spurious
quantum_spurious:
    iretq

.global quantum_unhandled
quantum_unhandled:
    cli
1:
    hlt
    jmp 1b
