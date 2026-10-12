/* Durian test programs: the cart's vector table, program header, USER dispatch and VBlank
 * handler. Written for Durian from the NeoGeo Development Wiki ("68k program header",
 * "USER subroutine", "68k interrupts"); no devkit runtime is linked.
 * MIT, Copyright (c) 2026 Ethan Aldrich. */

        .set SYS_INT1,          0xC00438
        .set SYS_RETURN,        0xC00444
        .set BIOS_SYSTEM_MODE,  0x10FD80
        .set BIOS_USER_REQUEST, 0x10FDAE
        .set BIOS_USER_MODE,    0x10FDAF
        .set REG_DIPSW,         0x300001
        .set REG_IRQACK,        0x3C000C
        /* crt state: after the log ($10E000) and the backup block ($10E800-$10E80F), clear of the stack */
        .set CRT_MAGIC,         0x10E810

        .section .vectors, "ax"
        .long   0x0010F300              /* initial SSP */
        .long   0x00C00402              /* initial PC: the system ROM */
        .rept   23                      /* bus error .. spurious */
        .long   trap_loop
        .endr
        .long   vblank                  /* $64: level 1, VBlank */
        .long   timer                   /* $68: level 2, timer */
        .long   irq3                    /* $6C: level 3, pending after reset */
        .rept   36
        .long   trap_loop
        .endr

        /* $100: the program header */
        .ascii  "NEO-GEO"
        .byte   0                       /* system version: cart */
        .word   NGH                     /* NGH number, BCD (from the program's Makefile) */
        .long   P_SIZE                  /* P ROM size */
        .long   0x0010E800              /* backup RAM block pointer */
        .word   0x0010                  /* backup RAM block size */
        .byte   2                       /* eye-catcher: none */
        .byte   0                       /* eye-catcher sprite bank */
        .long   softdips                /* Japan */
        .long   softdips                /* USA */
        .long   softdips                /* Europe */
        jmp     user                    /* $122 */
        jmp     player_start            /* $128 */
        jmp     demo_end                /* $12E */
        jmp     coin_sound              /* $134 */

        .org    0x182
        .long   security_code
        .long   0
        .long   0
        .long   softdips                /* Spain */

        /* The second cartridge recognition code, as printed on the wiki's "68k program header". */
security_code:
        .long   0x76004A6D,0x0A146600,0x003C206D,0x0A043E2D
        .long   0x0A0813C0,0x00300001,0x32100C01,0x00FF671A
        .long   0x30280002,0xB02D0ACE,0x66103028,0x0004B02D
        .long   0x0ACF6606,0xB22D0AD0,0x67085088,0x51CFFFD4
        .long   0x36074E75,0x206D0A04,0x3E2D0A08,0x3210E049
        .long   0x0C0100FF,0x671A3010,0xB02D0ACE,0x66123028
        .long   0x0002E048,0xB02D0ACF,0x6606B22D,0x0AD06708
        .long   0x588851CF,0xFFD83607
        .word   0x4E75

        /* Soft DIPs layout: a 16-character name, no special settings, no options. Weak: a program
           with settings of its own defines `softdips` (tests/roms/dips). */
        .weak   softdips
softdips:
        .ascii  "DURIAN TEST     "
        .byte   0xFF,0xFF,0xFF,0xFF,0xFF,0xFF
        .byte   0,0,0,0,0,0,0,0,0,0

        .text
        .even
/* USER: the system ROM jumps here with a command in BIOS_USER_REQUEST. */
        .global user
user:
        move.b  %d0,REG_DIPSW
        bsr     crt_init
        moveq   #0,%d0
        move.b  BIOS_USER_REQUEST,%d0
        cmp.b   #2,%d0
        bcs.s   1f                      /* 0 init, 1 eye-catcher: nothing to do */
        move.b  #2,BIOS_USER_MODE       /* game mode */
        move.w  #0x2000,%sr             /* interrupts on */
        jsr     game_main
1:      jmp     SYS_RETURN

/* Zero .bss and copy .data the first time the system ROM enters the cart. */
crt_init:
        cmp.l   #0x44555249,CRT_MAGIC   /* "DURI" */
        beq.s   3f
        lea     __bss_start,%a0
        lea     __bss_end,%a1
1:      cmp.l   %a1,%a0
        bcc.s   2f
        clr.b   (%a0)+
        bra.s   1b
2:      lea     __data_load,%a0
        lea     __data_start,%a1
        lea     __data_end,%a2
4:      cmp.l   %a2,%a1
        bcc.s   5f
        move.b  (%a0)+,(%a1)+
        bra.s   4b
5:      move.l  #0x44555249,CRT_MAGIC
3:      rts

player_start:
demo_end:
        jmp     SYS_RETURN

coin_sound:
        rts

/* VBlank: the system ROM's while it owns the machine (BIOS_SYSTEM_MODE bit 7 clear), else ours. */
vblank:
        btst    #7,BIOS_SYSTEM_MODE
        bne.s   1f
        jmp     SYS_INT1
1:      move.w  #4,REG_IRQACK
        move.b  %d0,REG_DIPSW
        addq.l  #1,vblank_count
        rte

timer:
        move.w  #2,REG_IRQACK
        addq.l  #1,timer_count
        rte

irq3:
        move.w  #1,REG_IRQACK
        rte

trap_loop:
        move.b  %d0,REG_DIPSW
        bra.s   trap_loop

        .global wait_vblank
wait_vblank:
        move.l  vblank_count,%d0
1:      move.b  %d0,REG_DIPSW
        cmp.l   vblank_count,%d0
        beq.s   1b
        rts

        .bss
        .even
        .global vblank_count
vblank_count:
        .space  4
        .global timer_count
timer_count:
        .space  4
