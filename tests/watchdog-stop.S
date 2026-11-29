.intel_syntax noprefix
.code32
.section .text
.global _start
_start:
    cli
    lidt [empty_idt]
    int3
    ud2

empty_idt:
    .word 0
    .long 0
