/* cardui: Durian's test program for the system ROM's memory card screens (CARD_ERROR). On a
 * blank card it loads (no data: a message), saves 64 bytes (an unformatted card: formatted, after
 * a question on an AES), then saves 27 blocks, more than the card has left (the full-card menu,
 * where deleting the first save makes room). It logs each answer after CARD_ERROR; the harness
 * presses the buttons (durian-test/tests/own_roms.rs).
 * MIT, Copyright (c) 2026 Ethan Aldrich. */
#include "../common/neogeo.h"

#define BIOS_CARD_COMMAND REG8(0x10FDC4)
#define BIOS_CARD_ANSWER REG8(0x10FDC6)
#define BIOS_CARD_START (*(volatile uint32_t *)0x10FDC8)
#define BIOS_CARD_SIZE REG16(0x10FDCC)
#define BIOS_CARD_FCB REG16(0x10FDCE)
#define BIOS_CARD_SUB REG16(0x10FDD0)

#define CARD 0xC00468
#define CARD_ERROR 0xC0046E

/* 27 blocks: the whole data area of a 2 KiB card. Its first 20 bytes are the data title. */
static uint8_t data[27 * 64];

/* System ROM calls do not preserve registers. */
static void bios(uint32_t addr)
{
    __asm__ volatile("movem.l %%d0-%%d7/%%a0-%%a6,-(%%sp)\n\t"
                     "move.l %0,%%a0\n\t"
                     "jsr (%%a0)\n\t"
                     "movem.l (%%sp)+,%%d0-%%d7/%%a0-%%a6"
                     :
                     : "g"(addr)
                     : "memory", "cc");
}

/* A CARD call, then CARD_ERROR on an error, as games do; the answer after both. */
static uint8_t card(uint8_t cmd, uint8_t sub, uint16_t size)
{
    BIOS_CARD_COMMAND = cmd;
    BIOS_CARD_FCB = NGH;
    BIOS_CARD_SUB = (uint16_t)(sub << 8);
    BIOS_CARD_START = (uint32_t)data;
    BIOS_CARD_SIZE = size;
    bios(CARD);
    if (BIOS_CARD_ANSWER & 0x80) {
        bios(CARD_ERROR);
    }
    return BIOS_CARD_ANSWER;
}

static void say(const char *what, uint8_t v)
{
    static const char hex[] = "0123456789ABCDEF";
    char line[24];
    unsigned n = 0;
    while (*what) {
        line[n++] = *what++;
    }
    line[n++] = ':';
    line[n++] = ' ';
    line[n++] = hex[v >> 4];
    line[n++] = hex[v & 15];
    line[n] = 0;
    log_line(line);
}

void game_main(void)
{
    PALETTES[0] = 0x8000;
    PALETTES[1] = 0x7FFF;
    BACKDROP = 0x3111;
    fix_clear();
    fix_print(14, 2, 1, "DURIAN CARD UI");
    for (int i = 0; i < 20; i++) {
        data[i] = (uint8_t)"DURIAN CARD UI      "[i];
    }

    say("cardui load", card(2, 0, 64));
    say("cardui save", card(3, 0, 64));
    say("cardui big", card(3, 1, sizeof data));
    check(1, "ran");
    done("cardui");
    for (;;) {
        wait_vblank();
    }
}
