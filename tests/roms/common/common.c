/* Durian test programs: fix-layer text and the self-check log.
 * MIT, Copyright (c) 2026 Ethan Aldrich. */
#include "neogeo.h"

/* The log block the harness reads (durian-test: `durian_test::guest_log`). */
#define LOG_BASE 0x10E000
#define LOG_MAX 0x7F0
static int log_y = 4;
static int passed, total;

void fix_print(int x, int y, int pal, const char *s)
{
    /* the fix map is column-major: address = $7000 + x * 32 + y */
    REG_VRAMMOD = 32;
    REG_VRAMADDR = FIXMAP + x * 32 + y;
    while (*s) {
        REG_VRAMRW = (uint16_t)((pal << 12) | (uint8_t)*s++);
    }
}

void fix_clear(void)
{
    REG_VRAMMOD = 1;
    REG_VRAMADDR = FIXMAP;
    for (int i = 0; i < 40 * 32; i++) {
        REG_VRAMRW = 0x0020; /* palette 0, tile ' ' */
    }
}

void log_line(const char *s)
{
    volatile uint8_t *log = (volatile uint8_t *)LOG_BASE;
    uint16_t len = (uint16_t)((log[4] << 8) | log[5]);
    if (log[0] != 'D' || log[1] != 'L' || log[2] != 'O' || log[3] != 'G') {
        log[0] = 'D';
        log[1] = 'L';
        log[2] = 'O';
        log[3] = 'G';
        len = 0;
    }
    for (const char *p = s; *p && len < LOG_MAX; p++) {
        log[6 + len++] = (uint8_t)*p;
    }
    if (len < LOG_MAX) {
        log[6 + len++] = '\n';
    }
    log[4] = (uint8_t)(len >> 8);
    log[5] = (uint8_t)len;
    if (log_y < 29) {
        fix_print(1, log_y++, 0, s);
    }
}

static void append(char **p, const char *s)
{
    while (*s) {
        *(*p)++ = *s++;
    }
}

static void append_num(char **p, int n)
{
    char tmp[12];
    int i = 0;
    do {
        tmp[i++] = (char)('0' + n % 10);
        n /= 10;
    } while (n);
    while (i) {
        *(*p)++ = tmp[--i];
    }
}

void check(int ok, const char *what)
{
    char line[64], *p = line;
    total++;
    if (ok) {
        passed++;
    }
    append(&p, ok ? "ok - " : "FAIL - ");
    append(&p, what);
    *p = 0;
    log_line(line);
}

void done(const char *name)
{
    char line[64], *p = line;
    append(&p, name);
    append(&p, ": ");
    append_num(&p, passed);
    append(&p, "/");
    append_num(&p, total);
    append(&p, " passed");
    *p = 0;
    log_line(line);
}
