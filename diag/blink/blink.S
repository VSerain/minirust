@ Sonde minimale pour le vrai lecteur : dit si la puce lance notre code (voir light.S).
    .syntax unified
    .cpu cortex-m3
    .thumb
    .equ STACK_TOP, 0x0307A000

    @ Pile et point d'entrée au début du code, comme l'origine.
    .section .vectors, "a"
    .word STACK_TOP
    .word light + 1

    @ Les mêmes au début des données, là où les lit l'émulateur.
    .section .entry, "aw"
    .word STACK_TOP
    .word light + 1

    .bss
    .word 0
