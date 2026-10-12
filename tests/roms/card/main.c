/* card: Durian's memory card test program. Through the system ROM's CARD call it looks for its
 * own save (NGH 0997, sub 0), loads it if there is one, counts one more boot and saves it back,
 * formatting a blank card through CARD_ERROR as the system ROM does. The harness boots it
 * twice with the same card (durian-test/tests/states.rs): the second boot must find count 1.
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

static const char MAGIC[8] = "DURIANCD";

/* The 64-byte save: a 20-byte data title, the magic, the boot count. */
static uint8_t save[64];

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

static uint8_t card(uint8_t cmd)
{
    BIOS_CARD_COMMAND = cmd;
    BIOS_CARD_FCB = NGH;
    BIOS_CARD_SUB = 0;
    BIOS_CARD_START = (uint32_t)save;
    BIOS_CARD_SIZE = sizeof save;
    bios(CARD);
    return BIOS_CARD_ANSWER;
}

static void say_count(int n)
{
    static const char text[] = "card: boot count 0";
    char line[sizeof text];
    for (unsigned i = 0; i < sizeof text; i++) {
        line[i] = text[i];
    }
    line[sizeof text - 2] = (char)('0' + n % 10);
    log_line(line);
}

void game_main(void)
{
    PALETTES[0] = 0x8000;
    PALETTES[1] = 0x3FED;
    PALETTES[16 + 1] = 0x3D32;
    BACKDROP = 0x7111;
    fix_clear();
    fix_print(15, 2, 1, "DURIAN CARD");

    int count = 0;
    uint8_t found = card(1);
    if (found == 0 && (BIOS_CARD_SUB & 1)) {
        check(card(2) == 0, "load sub 0");
        int ok = 1;
        for (int i = 0; i < 8; i++) {
            ok &= save[20 + i] == (uint8_t)MAGIC[i];
        }
        check(ok, "the save is Durian's");
        count = save[28];
    } else {
        check(found == 0x81 || found == 0x82, "no save yet (blank or empty card)");
    }
    say_count(count);

    for (int i = 0; i < 20; i++) {
        save[i] = (uint8_t)"DURIAN CARD TEST    "[i];
    }
    for (int i = 0; i < 8; i++) {
        save[20 + i] = (uint8_t)MAGIC[i];
    }
    save[28] = (uint8_t)(count + 1);
    uint8_t answer = card(3);
    if (answer & 0x80) {
        /* a blank card: the system ROM formats it and saves again */
        bios(CARD_ERROR);
        answer = BIOS_CARD_ANSWER;
    }
    check(answer == 0, "saved");
    done("card");
    for (;;) {
        wait_vblank();
    }
}
