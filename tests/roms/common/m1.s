; Durian test programs: a minimal M1 (Z80) program. It answers the system ROM's commands
; $01 (prepare switch) and $03 (reset) the way the NeoGeo Development Wiki's
; "68k/Z80 communication" page describes, and echoes every other command back with bit 7 set.
; MIT, Copyright (c) 2026 Ethan Aldrich. Assembled with sdasz80.

        .area   M1 (ABS)

        .org    0x0000
        di
        im      1
        ld      sp, #0xFFFC
        jp      start

        .org    0x0038                  ; IM 1: the YM2610's IRQ (unused)
        ei
        reti

        .org    0x0066                  ; NMI: a command from the 68k
        push    af
        in      a, (0x00)               ; read the command (acknowledges the NMI)
        cp      #0x01
        jr      z, cmd01
        cp      #0x03
        jr      z, cmd03
        or      #0x80
        out     (0x0C), a               ; reply: the command with bit 7 set
        pop     af
        retn

cmd01:
        pop     af
        di
        xor     a
        out     (0x0C), a
        out     (0x00), a
        ld      sp, #0xFFFC
        ld      hl, #stayinram
        push    hl
        retn
stayinram:
        ld      hl, #0xFFFD
        ld      (hl), #0xC3             ; JP $FFFD in RAM
        ld      (0xFFFE), hl
        ei
        ld      a, #0x01
        out     (0x0C), a               ; ready for the slot switch
        jp      0xFFFD

cmd03:
        pop     af
        di
        ld      sp, #0xFFFF
        ld      hl, #0
        push    hl
        retn

start:
        xor     a
        out     (0x0C), a
        out     (0x08), a               ; enable NMIs
        ei
idle:
        jr      idle
