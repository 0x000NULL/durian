/* Durian test programs: Neo Geo registers, system ROM calls and RAM (from the NeoGeo
 * Development Wiki, public domain). MIT, Copyright (c) 2026 Ethan Aldrich. */
#ifndef DURIAN_NEOGEO_H
#define DURIAN_NEOGEO_H

#include <stdint.h>

#define REG8(a) (*(volatile uint8_t *)(a))
#define REG16(a) (*(volatile uint16_t *)(a))

/* I/O */
#define REG_P1CNT REG8(0x300000)
#define REG_DIPSW REG8(0x300001) /* write: kick the watchdog */
#define REG_SOUND REG8(0x320000)
#define REG_STATUS_A REG8(0x320001)
#define REG_P2CNT REG8(0x340000)
#define REG_STATUS_B REG8(0x380000)

/* LSPC */
#define REG_VRAMADDR REG16(0x3C0000)
#define REG_VRAMRW REG16(0x3C0002)
#define REG_VRAMMOD REG16(0x3C0004)
#define REG_LSPCMODE REG16(0x3C0006)
#define REG_TIMERHIGH REG16(0x3C0008)
#define REG_TIMERLOW REG16(0x3C000A)
#define REG_IRQACK REG16(0x3C000C)

/* palettes: 256 x 16 colours; fix tiles use the first 16 */
#define PALETTES ((volatile uint16_t *)0x400000)
#define BACKDROP REG16(0x401FFE)

/* system ROM RAM */
#define BIOS_SYSTEM_MODE REG8(0x10FD80)
#define BIOS_MVS_FLAG REG8(0x10FD82)
#define BIOS_COUNTRY_CODE REG8(0x10FD83)
#define BIOS_P1CURRENT REG8(0x10FD96)
#define BIOS_P1CHANGE REG8(0x10FD97)
#define BIOS_STATCURNT REG8(0x10FDAC)
#define BIOS_STATCHANGE REG8(0x10FDAD)
#define BIOS_USER_REQUEST REG8(0x10FDAE)
#define BIOS_USER_MODE REG8(0x10FDAF)

/* VRAM */
#define FIXMAP 0x7000

/* crt0.S */
extern volatile uint32_t vblank_count; /* bumped by the cart's VBlank handler */
void wait_vblank(void);

/* common.c */
void fix_print(int x, int y, int pal, const char *s);
void fix_clear(void);
/* The self-check log (docs/COMPAT.md "Test programs"): a block of work RAM the harness reads,
 * "DLOG", a u16 length, then text lines; every line is also printed on the fix layer. */
void log_line(const char *s);
void check(int ok, const char *what);
void done(const char *name);

#endif
