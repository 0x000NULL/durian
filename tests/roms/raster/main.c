/* raster: Durian's LSPC pipeline test program (M7). The wiki's "Rendering logic": a line's
 * sprites are parsed (which sprites cover it) two lines ahead and drawn into a line buffer the
 * line before it is shown; the fix layer is drawn in real time.
 *
 * Every frame a timer IRQ comes 40 pixels into active line 100 (counter $174), and the program
 * at once:
 *   - moves sprite 1, a full-height bar, from X 40 to X 120: line 100 was drawn already, so the
 *     move shows from line 101;
 *   - makes sprite 2, a full-height bar at X 200 with height 0 until then, visible: line 101 was
 *     parsed already, so it shows from line 102.
 * VBlank puts both back. The harness reads the picture (durian-test/tests/own_roms.rs); the log
 * holds the counter at the write. c.bin is a copy of tests/roms/lspc/c.bin (tile 16: solid
 * colour 1 framed in colour 15).
 * MIT, Copyright (c) 2026 Ethan Aldrich. */
#include "../common/neogeo.h"

extern volatile uint32_t timer_count;

#define SCB2 0x8000
#define SCB3 0x8200
#define SCB4 0x8400

#define MODE_IRQ 0x10
#define MODE_RELOAD_FRAME 0x40

/* SCB3 for a sprite whose first line is active line y (COMPAT "LSPC": Y counts from the top
 * border, 16 lines above the first active line). */
static uint16_t scb3(int y, int height)
{
    return (uint16_t)((((480 - y) & 511) << 7) | height);
}

static void vram(uint16_t addr, uint16_t v)
{
    REG_VRAMADDR = addr;
    REG_VRAMRW = v;
}

static void bar(int n, int x, int height)
{
    REG_VRAMMOD = 1;
    REG_VRAMADDR = n * 64;
    for (int t = 0; t < 32; t++) {
        REG_VRAMRW = 16;     /* tile 16 */
        REG_VRAMRW = 4 << 8; /* palette 4 */
    }
    vram(SCB2 + n, 0x0FFF);
    vram(SCB3 + n, scb3(0, height));
    vram(SCB4 + n, (uint16_t)((x & 511) << 7));
}

static void hex3(char *p, uint16_t v)
{
    static const char hex[] = "0123456789ABCDEF";
    p[0] = hex[(v >> 8) & 15];
    p[1] = hex[(v >> 4) & 15];
    p[2] = hex[v & 15];
}

void game_main(void)
{
    PALETTES[0] = 0x8000;
    PALETTES[1] = 0x7FFF;
    BACKDROP = 0x7111;
    PALETTES[4 * 16 + 1] = 0x4F00;  /* red */
    PALETTES[4 * 16 + 15] = 0x7FFF; /* white */
    fix_clear();
    fix_print(14, 2, 1, "DURIAN RASTER");
    bar(1, 40, 14);
    bar(2, 200, 0);

    /* the IRQ 106 + 40 lines and 40 pixels after the frame-start reload at counter $1F0:
     * 16 bottom-border lines, 24 sync and top-border lines, then active line 100 */
    uint32_t value = (16 + 24 + 100) * 384 + 40 - 1;
    REG_TIMERHIGH = (uint16_t)(value >> 16);
    REG_TIMERLOW = (uint16_t)value;
    REG_LSPCMODE = MODE_IRQ | MODE_RELOAD_FRAME;

    uint16_t at = 0;
    for (int frame = 0; frame < 3; frame++) {
        wait_vblank();
        vram(SCB4 + 1, 40 << 7);
        vram(SCB3 + 2, scb3(0, 0));
        uint32_t c = timer_count;
        while (timer_count == c) {
        }
        vram(SCB4 + 1, 120 << 7);
        vram(SCB3 + 2, scb3(0, 14));
        at = (uint16_t)(REG_LSPCMODE >> 7);
    }
    static char line[] = "raster: write in line 000";
    hex3(line + 22, at);
    log_line(line);
    check(at == 0x174, "the write lands in active line 100");
    done("raster");
    for (;;) {
        wait_vblank();
        vram(SCB4 + 1, 40 << 7);
        vram(SCB3 + 2, scb3(0, 0));
        uint32_t c = timer_count;
        while (timer_count == c) {
        }
        vram(SCB4 + 1, 120 << 7);
        vram(SCB3 + 2, scb3(0, 14));
    }
}
