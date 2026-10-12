/* lspc: Durian's LSPC test program. The screen is the golden (sprites, flips, a sticky chain,
 * both shrinks, auto-animation, palettes with the dark bit, the fix layer); the log checks
 * what the 68000 can measure (the VRAM ports, the raster counter, auto-animation, the timer IRQ).
 * MIT, Copyright (c) 2026 Ethan Aldrich. */
#include "../common/neogeo.h"

extern volatile uint32_t timer_count; /* crt0.S: bumped by the timer IRQ */

#define SCB2 0x8000
#define SCB3 0x8200
#define SCB4 0x8400

/* A sprite whose first line is at active line y (Durian's model: Y counts from the top border,
 * 16 lines above the first active line; COMPAT "LSPC"). */
static void sprite(int n, int x, int y, int height, uint16_t tile, uint16_t attr, uint16_t shrink)
{
    REG_VRAMMOD = 1;
    REG_VRAMADDR = n * 64;
    for (int t = 0; t < 32; t++) {
        /* tiles past the height stay blank, so a vertically shrunk sprite shows as shorter */
        REG_VRAMRW = t < height ? tile : 0;
        REG_VRAMRW = attr;
    }
    REG_VRAMADDR = SCB2 + n;
    REG_VRAMRW = shrink;
    REG_VRAMADDR = SCB3 + n;
    REG_VRAMRW = (uint16_t)((((480 - y) & 511) << 7) | height);
    REG_VRAMADDR = SCB4 + n;
    REG_VRAMRW = (uint16_t)((x & 511) << 7);
}

static void sticky(int n, uint16_t tile, uint16_t attr, uint16_t shrink)
{
    REG_VRAMMOD = 1;
    REG_VRAMADDR = n * 64;
    for (int t = 0; t < 32; t++) {
        REG_VRAMRW = tile;
        REG_VRAMRW = attr;
    }
    REG_VRAMADDR = SCB2 + n;
    REG_VRAMRW = shrink;
    REG_VRAMADDR = SCB3 + n;
    REG_VRAMRW = 0x40;
}

static uint16_t rgb(int r, int g, int b)
{
    /* 5-bit components, dark bit clear */
    return (uint16_t)(((r & 1) << 14) | ((g & 1) << 13) | ((b & 1) << 12) | ((r >> 1) << 8) | ((g >> 1) << 4) | (b >> 1));
}

static void palettes(void)
{
    PALETTES[0] = 0x8000;
    BACKDROP = 0x7111;
    /* fix palettes 0-2: cream, seed red, grey */
    PALETTES[1] = 0x3FED;
    PALETTES[16 + 1] = 0x3D32;
    PALETTES[32 + 1] = 0x7888;
    /* sprite palette 4: a 15-colour wheel */
    static const uint8_t wheel[15][3] = {
        {31, 0, 0}, {31, 15, 0}, {31, 31, 0}, {15, 31, 0}, {0, 31, 0}, {0, 31, 15}, {0, 31, 31}, {0, 15, 31},
        {0, 0, 31}, {15, 0, 31}, {31, 0, 31}, {31, 0, 15}, {20, 20, 20}, {10, 10, 10}, {31, 31, 31},
    };
    for (int i = 0; i < 15; i++) {
        PALETTES[4 * 16 + 1 + i] = rgb(wheel[i][0], wheel[i][1], wheel[i][2]);
    }
    /* sprite palette 5: the same grey with and without the dark bit (checkerboard tile 26) */
    PALETTES[5 * 16 + 1] = 0x0888;
    PALETTES[5 * 16 + 2] = 0x8888;
    /* sprite palette 6: pure red with and without the dark bit */
    PALETTES[6 * 16 + 1] = 0x4F00;
    PALETTES[6 * 16 + 2] = 0xCF00;
}

static uint16_t lspc_counter(void)
{
    return (uint16_t)(REG_LSPCMODE >> 7);
}

void game_main(void)
{
    REG_IRQACK = 7;
    palettes();
    fix_clear();
    fix_print(14, 2, 1, "DURIAN LSPC");

    /* row 1 (y 96, below the log): plain, h-flip, v-flip, both; a sticky chain of 4 */
    sprite(1, 16, 96, 1, 1, 0x0400, 0x0FFF);
    sprite(2, 40, 96, 1, 1, 0x0401, 0x0FFF);
    sprite(3, 64, 96, 1, 1, 0x0402, 0x0FFF);
    sprite(4, 88, 96, 1, 1, 0x0403, 0x0FFF);
    sprite(5, 120, 96, 2, 24, 0x0400, 0x0FFF);
    sticky(6, 25, 0x0400, 0x0FFF);
    sticky(7, 1, 0x0400, 0x07FF); /* half width: the next one sits 8 pixels on */
    sticky(8, 24, 0x0400, 0x0FFF);
    /* row 2 (y 136): horizontal shrink 0-15 of the ramp */
    for (int h = 0; h < 16; h++) {
        sprite(10 + h, 12 + h * 19, 136, 1, 24, 0x0400, (uint16_t)((h << 8) | 0xFF));
    }
    /* row 3 (y 160): vertical shrink $FF, $DF ... $1F of a 2-tile ramp */
    for (int v = 0; v < 8; v++) {
        sprite(30 + v, 12 + v * 24, 160, 2, 25, 0x0400, (uint16_t)(0x0F00 | (0xFF - v * 0x20)));
    }
    /* row 4 (y 200): auto-animation, 8-tile and 4-tile; dark-bit swatches */
    sprite(40, 16, 200, 1, 16, 0x0408, 0x0FFF);
    sprite(41, 40, 200, 1, 16, 0x0404, 0x0FFF);
    sprite(42, 64, 200, 1, 16, 0x0400, 0x0FFF);
    sprite(43, 100, 200, 1, 26, 0x0500, 0x0FFF);
    sprite(44, 124, 200, 1, 26, 0x0600, 0x0FFF);

    /* checks: the VRAM ports (the free fast zone $8700-$87FF) */
    REG_VRAMMOD = 1;
    REG_VRAMADDR = 0x8700;
    for (int i = 0; i < 16; i++) {
        REG_VRAMRW = (uint16_t)(0xA500 + i);
    }
    int ok = 1;
    for (int i = 0; i < 16; i++) {
        REG_VRAMADDR = (uint16_t)(0x8700 + i);
        __asm__ volatile("nop; nop; nop; nop");
        if (REG_VRAMRW != (uint16_t)(0xA500 + i)) {
            ok = 0;
        }
    }
    check(ok, "VRAM ports, modulo 1");
    REG_VRAMMOD = 0x20;
    check(REG_VRAMMOD == 0x20, "REG_VRAMMOD reads back");

    /* the raster counter counts up through the frame, and VBlank comes at the bottom border */
    wait_vblank();
    uint16_t at_vbl = lspc_counter();
    check(at_vbl >= 0x1F0 && at_vbl <= 0x1FF, "VBlank at line $1F0-$1FF");
    uint16_t a = lspc_counter();
    for (volatile int d = 0; d < 300; d++) {
    }
    uint16_t b = lspc_counter();
    check(b != a, "the raster counter moves");

    /* auto-animation: speed 0 ticks every frame (once the old speed's frame counter, up to 255
     * frames from the system ROM's setting, has run out) */
    REG_LSPCMODE = 0x0000;
    for (int f = 0; f < 260; f++) {
        wait_vblank();
    }
    uint16_t c0 = REG_LSPCMODE & 7;
    wait_vblank();
    uint16_t c1 = REG_LSPCMODE & 7;
    check(((c1 - c0) & 7) == 1, "auto-animation: 1 step a frame");

    /* the timer: every 16 lines (16 * 384 pixels), repeating */
    timer_count = 0;
    REG_TIMERHIGH = 0;
    REG_LSPCMODE = 0x0010 | 0x0020 | 0x0080;
    REG_TIMERLOW = 16 * 384 - 1;
    for (int f = 0; f < 10; f++) {
        wait_vblank();
    }
    uint32_t n = timer_count;
    REG_LSPCMODE = 0x0700; /* timer off; auto-animation every 8 frames from here */
    REG_IRQACK = 2;
    check(n >= 160 && n <= 170, "timer IRQ every 16 lines");
    done("lspc");
    for (;;) {
        wait_vblank();
    }
}
