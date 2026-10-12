/* hello: Durian's first test program and the app golden. The system ROM boots the cart
 * through USER; game_main prints on the fix layer and counts frames.
 * MIT, Copyright (c) 2026 Ethan Aldrich. */
#include "../common/neogeo.h"

/* Durian's colours (docs/branding/README.txt) as Neo Geo colour words. */
#define INK 0x7111
#define CREAM 0x3FED
#define SEED 0x3D32

static void hex4(char *out, uint32_t v)
{
    for (int i = 3; i >= 0; i--) {
        out[i] = "0123456789ABCDEF"[v & 15];
        v >>= 4;
    }
    out[4] = 0;
}

void game_main(void)
{
    PALETTES[0] = 0x8000; /* the reference colour: black */
    PALETTES[1] = CREAM;  /* fix palette 0: text */
    PALETTES[16 + 1] = SEED; /* fix palette 1: the title */
    BACKDROP = INK;
    fix_clear();
    fix_print(17, 2, 1, "DURIAN");
    check(BIOS_USER_REQUEST >= 2, "booted through USER (command 2 or 3)");
    check(vblank_count == 0 || vblank_count < 1000, "VBlank count sane");
    done("hello");
    fix_print(10, 27, 0, "Hello from Durian");
    char buf[8];
    for (;;) {
        wait_vblank();
        hex4(buf, vblank_count);
        fix_print(34, 27, 0, buf);
    }
}
