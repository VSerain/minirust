@ Clignotement du rétroéclairage, autonome : n'attend rien de la mise en route de la carte.
@
@ Garde l'alimentation, ouvre toutes les horloges, puis alterne quatre phases de même durée :
@ PWM allumé (comme l'origine), éteint, broche en GPIO à 1, éteint. N'importe quelle lumière
@ prouve que ce code tourne, même si l'un des deux moyens d'allumer ne marche pas.
@ DELAY (--defsym) règle le rythme : deux rythmes permettent de savoir quelle copie a tourné.
    .syntax unified
    .cpu cortex-m3
    .thumb

    .equ GPIO2, 0x50030000          @ +0x00 niveau, +0x04 direction
    .equ GRF_GPIO2_LOW, 0x50010040  @ fonctions de GPIO2.0 à 2.7, écriture à masque
    .equ CRU, 0x40180000            @ portes d'horloge 0x80 à 0xA4, resets 0xC0 à 0xCC
    .equ PWM, 0x400F0000            @ +0 compteur, +4 période, +8 rapport, +0xC contrôle
    .equ HOLD, 1 << 6
    .equ LIGHT, 1 << 4

    .text
    .thumb_func
    .global light
light:
    cpsid i
    ldr r0, =GPIO2
    ldr r1, [r0]
    orr r1, r1, #HOLD
    str r1, [r0]
    ldr r1, [r0, #4]
    orr r1, r1, #(HOLD | LIGHT)
    str r1, [r0, #4]
    @ Toutes les portes d'horloge ouvertes : 1 = coupée, les 16 bits hauts servent de masque.
    ldr r2, =CRU + 0x80
    ldr r1, =0xFFFF0000
    movs r3, #10
1:  str r1, [r2], #4
    subs r3, r3, #1
    bne 1b
    @ Reset du PWM relâché, horloge du PWM ouverte comme l'origine.
    ldr r2, =CRU
    ldr r1, =0x00800000
    str r1, [r2, #0xC4]
    ldr r1, =0x00010000
    str r1, [r2, #0xA4]
    ldr r4, =PWM
    movs r1, #0
    str r1, [r4]
    ldr r1, =0x12C0
    str r1, [r4, #4]
    ldr r1, =0x0960                 @ moitié de la période : visible quel que soit le sens
    str r1, [r4, #8]
    ldr r5, =GRF_GPIO2_LOW
loop:
    ldr r1, =0x03000100             @ GPIO2.4 : fonction PWM
    str r1, [r5]
    ldr r1, =0x10003
    str r1, [r4, #0xC]              @ PWM en marche
    bl pause
    ldr r1, =0x10002
    str r1, [r4, #0xC]              @ PWM arrêté
    ldr r1, =0x03000000             @ GPIO2.4 : GPIO
    str r1, [r5]
    ldr r1, [r0]
    bic r1, r1, #LIGHT
    str r1, [r0]
    bl pause
    ldr r1, [r0]
    orr r1, r1, #LIGHT
    str r1, [r0]                    @ broche à 1
    bl pause
    ldr r1, [r0]
    bic r1, r1, #LIGHT
    str r1, [r0]
    bl pause
    b loop

    .thumb_func
pause:
    ldr r3, =DELAY
2:  subs r3, r3, #1
    bne 2b
    bx lr
    .ltorg
