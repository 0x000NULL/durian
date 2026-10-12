/* dips: Durian's soft-DIP test program. Its header describes settings of every kind (a time, a
 * count, choices, a page break) and it logs the 16 bytes of BIOS_GAME_DIP the system ROM gave it.
 * The harness boots it with the defaults, with values changed in the backup RAM, and on an AES
 * (durian-test/tests/own_roms.rs).
 * MIT, Copyright (c) 2026 Ethan Aldrich. */
#include "../common/neogeo.h"

#define BIOS_GAME_DIP ((volatile uint8_t *)0x10FD84)

/* The header's soft-DIP table for every region (crt0's is weak): the name, the special settings
 * (TIMER 1:30, no second time; COUNTER 3, no second count), the simple settings (LIVES 4 choices
 * default 2; HOW TO PLAY 2 choices default 0; a page break; DIFFICULTY 3 choices default 1),
 * then the strings. */
__attribute__((aligned(2))) const char softdips[] =
    "DURIAN DIPS     "
    "\x01\x30\xFF\xFF\x03\xFF"
    "\x24\x02\x00\x13\x00\x00\x00\x00\x00\x00"
    "TIMER       "
    "COUNTER     "
    "LIVES       "
    "1           "
    "2           "
    "3           "
    "4           "
    "HOW TO PLAY "
    "WITH        "
    "WITHOUT     "
    "NEXT PAGE   "
    "DIFFICULTY  "
    "EASY        "
    "NORMAL      "
    "HARD        ";

void game_main(void)
{
    static const char hex[] = "0123456789ABCDEF";
    static const char head[] = "dips: ";
    char line[sizeof head + 32];
    unsigned n = 0;
    for (unsigned i = 0; i < sizeof head - 1; i++) {
        line[n++] = head[i];
    }
    for (int i = 0; i < 16; i++) {
        uint8_t v = BIOS_GAME_DIP[i];
        line[n++] = hex[v >> 4];
        line[n++] = hex[v & 15];
    }
    line[n] = 0;

    PALETTES[0] = 0x8000;
    PALETTES[1] = 0x7FFF;
    BACKDROP = 0x1311;
    fix_clear();
    fix_print(15, 2, 1, "DURIAN DIPS");
    fix_print(4, 6, 1, line);
    log_line(line);
    check(1, "logged");
    done("dips");
    for (;;) {
        wait_vblank();
    }
}
