/* howto: Durian's HOW_TO_PLAY test program. It writes a command list at $10F300 (text lines
 * through MESS_OUT's 8x16 text, the arrows blinking, button A blinking, all four buttons), calls
 * HOW_TO_PLAY, and logs how many frames the call took (its list waits 4 + 4 x 16 + 4 + 4 x 16 + 30
 * = 166 frames). The harness checks the log and the screens (durian-test/tests/own_roms.rs).
 * MIT, Copyright (c) 2026 Ethan Aldrich. */
#include "../common/neogeo.h"

#define HOW_TO_PLAY 0xC00474
#define LIST ((volatile uint16_t *)0x10F300)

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

/* MESS_OUT command lists in RAM (a list pointer must be above $FFFF to read as one). */
static uint16_t text[2][48];

/* A MESS_OUT list writing two 8x16 lines in the text box (fix columns 5-, lines 22 and 24). */
static void text_list(uint16_t *t, const char *l1, const char *l2)
{
    unsigned n = 0;
    const char *lines[2] = {l1, l2};
    for (int k = 0; k < 2; k++) {
        t[n++] = 0x0003;                         /* the VRAM address */
        t[n++] = (uint16_t)(0x7000 + 5 * 32 + 22 + 2 * k);
        t[n++] = 0x9908;                         /* 8x16 text, palette 9, pages 9/$A */
        const char *s = lines[k];
        unsigned c = 0;
        uint8_t bytes[32];
        while (s[c]) {
            bytes[c] = (uint8_t)s[c];
            c++;
        }
        bytes[c++] = 0xFF;
        if (c & 1) {
            bytes[c++] = 0;
        }
        for (unsigned i = 0; i < c; i += 2) {
            t[n++] = (uint16_t)(bytes[i] << 8 | bytes[i + 1]);
        }
    }
    t[n++] = 0x0000;
}

static unsigned at;

static void cmd(uint32_t v)
{
    LIST[at++] = (uint16_t)(v >> 16);
    LIST[at++] = (uint16_t)v;
}

static void wait(uint16_t frames)
{
    LIST[at++] = frames;
}

void game_main(void)
{
    PALETTES[0] = 0x8000;
    PALETTES[1] = 0x7FFF;
    BACKDROP = 0x1133;
    fix_clear();
    fix_print(14, 2, 1, "DURIAN HOWTO");

    text_list(text[0], "DURIAN HOWTO          ", "MOVE THE JOYSTICK     ");
    text_list(text[1], "BUTTON A              ", "IS THE ONE TO PRESS   ");
    at = 0;
    cmd(0x0200);                /* buttons released */
    cmd(0x01FF);                /* all arrows lit */
    cmd((uint32_t)text[0]);     /* the first lines */
    wait(4);
    cmd(0x0004);                /* 4 times: */
    cmd(0x0100);                /*   arrows off, 8 frames */
    cmd(0);
    wait(8);
    cmd(0x01FF);                /*   arrows on, 8 frames */
    cmd(0);
    wait(8);
    cmd(0x00FF);
    cmd(0x0100);                /* arrows off */
    cmd((uint32_t)text[1]);
    wait(4);
    cmd(0x0004);                /* 4 times: */
    cmd(0x0201);                /*   A lit, 8 frames */
    cmd(0);
    wait(8);
    cmd(0x0200);                /*   A off, 8 frames */
    cmd(0);
    wait(8);
    cmd(0x00FF);
    cmd(0x020F);                /* all four, 30 frames */
    cmd(0);
    wait(30);
    cmd(0);                     /* the end */

    uint32_t before = vblank_count;
    bios(HOW_TO_PLAY);
    uint32_t took = vblank_count - before;

    static const char head[] = "howto: took ";
    char line[24];
    unsigned n = 0;
    for (unsigned i = 0; i < sizeof head - 1; i++) {
        line[n++] = head[i];
    }
    line[n++] = (char)('0' + took / 100 % 10);
    line[n++] = (char)('0' + took / 10 % 10);
    line[n++] = (char)('0' + took % 10);
    line[n] = 0;
    log_line(line);
    check(took >= 164 && took <= 170, "HOW_TO_PLAY ran its list");
    done("howto");
    for (;;) {
        wait_vblank();
    }
}
