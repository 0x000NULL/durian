/* timer: Durian's timer-interrupt test program (M7). The wiki's "Timer interrupt" page: the
 * LSPC's counter runs on the 6 MHz pixel clock, 384 pixels a line; it reloads at the start of
 * the frame's first VBlank line (REG_LSPCMODE bit 6), on a REG_TIMERLOW write (bit 5) and when it
 * reaches 0 (bit 7), and IRQ2 comes when it reaches 0.
 *
 * 1. Frame-start reload with 106 lines + 40 pixels: the IRQ comes 40 pixels into the 107th line
 *    after the reload line ($1F0), counter $152 (the wiki's Neo Turf Masters example, moved 40
 *    pixels into the line so the poll below reads the counter in the same line).
 * 2. Then a reload-on-write of 767 in repeat mode: an IRQ every 768 pixels, two lines apart.
 *
 * The cart's IRQ2 handler (common/crt0.S) only acknowledges and counts; the program polls the
 * count and reads the raster counter right after each IRQ. The harness checks the log
 * (durian-test/tests/own_roms.rs).
 * MIT, Copyright (c) 2026 Ethan Aldrich. */
#include "../common/neogeo.h"

extern volatile uint32_t timer_count;

#define MODE_IRQ 0x10
#define MODE_RELOAD_WRITE 0x20
#define MODE_RELOAD_FRAME 0x40
#define MODE_RELOAD_ZERO 0x80

static uint16_t counter(void)
{
    return REG_LSPCMODE >> 7;
}

/* Waits for the next timer IRQ; returns the raster counter just after it. */
static uint16_t next_irq(void)
{
    uint32_t c = timer_count;
    while (timer_count == c) {
    }
    return counter();
}

static void hex3(char *p, uint16_t v)
{
    static const char hex[] = "0123456789ABCDEF";
    p[0] = hex[(v >> 8) & 15];
    p[1] = hex[(v >> 4) & 15];
    p[2] = hex[v & 15];
}

static uint16_t lines[6];

void game_main(void)
{
    PALETTES[0] = 0x8000;
    PALETTES[1] = 0x7FFF;
    BACKDROP = 0x1311;
    fix_clear();
    fix_print(14, 2, 1, "DURIAN TIMER");

    /* 1: armed during active display, so the reload is the next frame's first VBlank line */
    wait_vblank();
    wait_vblank();
    uint32_t value = 106 * 384 + 40 - 1; /* the IRQ comes value + 1 pixels after the reload */
    REG_TIMERHIGH = (uint16_t)(value >> 16);
    REG_TIMERLOW = (uint16_t)value;
    REG_LSPCMODE = MODE_IRQ | MODE_RELOAD_FRAME;
    lines[0] = next_irq();

    /* 2: two lines apart from here */
    REG_LSPCMODE = MODE_IRQ | MODE_RELOAD_WRITE | MODE_RELOAD_ZERO;
    REG_TIMERHIGH = 0;
    REG_TIMERLOW = 767;
    for (int i = 1; i < 6; i++) {
        lines[i] = next_irq();
    }
    REG_LSPCMODE = 0;

    static char line[32];
    static const char head[] = "timer:";
    unsigned n = 0;
    for (unsigned i = 0; i < sizeof head - 1; i++) {
        line[n++] = head[i];
    }
    for (int i = 0; i < 6; i++) {
        line[n++] = ' ';
        hex3(line + n, lines[i]);
        n += 3;
    }
    line[n] = 0;
    log_line(line);
    check(lines[0] == 0x152, "frame-start reload: IRQ in line $152");
    int apart = 1;
    for (int i = 2; i < 6; i++) {
        apart &= lines[i] == lines[i - 1] + 2;
    }
    check(lines[1] == 0x154 && apart, "repeat 768 pixels: two lines apart");
    done("timer");
    for (;;) {
        wait_vblank();
    }
}
