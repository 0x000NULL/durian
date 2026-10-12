/* rtc: Durian's calendar test program (MVS). Through the system ROM it reads the calendar
 * (READ_CALENDAR), watches it count, sets it (SETUP_CALENDAR) across a year end; through the raw
 * uPD4990A lines (REG_RTCCTRL out, REG_STATUS_A bits 6-7 in) it reads the time, sets it, and sees
 * the time pulse. The harness boots it on an MVS with the fixed test date, Monday 2026-10-12
 * 12:00:00 (durian-test/tests/own_roms.rs).
 * MIT, Copyright (c) 2026 Ethan Aldrich. */
#include "../common/neogeo.h"

#define REG_RTCCTRL REG8(0x380051)
#define BIOS_YEAR ((volatile uint8_t *)0x10FDD2) /* year month day weekday hour minute second */

#define READ_CALENDAR 0xC0045C
#define SETUP_CALENDAR 0xC00462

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

static uint8_t cal[7];

static void read_calendar(void)
{
    bios(READ_CALENDAR);
    for (int i = 0; i < 7; i++) {
        cal[i] = BIOS_YEAR[i];
    }
}

static int bcd(uint8_t v)
{
    return (v >> 4) * 10 + (v & 15);
}

static void wait_frames(int n)
{
    while (n--) {
        wait_vblank();
    }
}

/* The uPD4990A's serial lines: bit 0 DATA IN, bit 1 CLK, bit 2 STB. */
static void rtc_bit(int d)
{
    REG_RTCCTRL = (uint8_t)(d & 1);
    REG_RTCCTRL = (uint8_t)((d & 1) | 2);
    REG_RTCCTRL = (uint8_t)(d & 1);
}

static void rtc_command(int c)
{
    for (int i = 0; i < 4; i++) {
        rtc_bit(c >> i);
    }
    REG_RTCCTRL = 4;
    REG_RTCCTRL = 0;
}

/* The 48-bit time register as six bytes: second minute hour day (weekday | month << 4) year. */
static uint8_t raw[6];

static void rtc_read(void)
{
    rtc_command(3); /* time read */
    rtc_command(1); /* register shift */
    for (int i = 0; i < 6; i++) {
        uint8_t v = 0;
        for (int b = 0; b < 8; b++) {
            v |= (uint8_t)(((REG_STATUS_A >> 7) & 1) << b);
            REG_RTCCTRL = 2;
            REG_RTCCTRL = 0;
        }
        raw[i] = v;
    }
    rtc_command(0);
}

static void rtc_write(void)
{
    rtc_command(1);
    for (int i = 0; i < 6; i++) {
        for (int b = 0; b < 8; b++) {
            rtc_bit(raw[i] >> b);
        }
    }
    rtc_command(2); /* time set: its 4 bits end the 52-bit chain */
    rtc_command(0);
}

void game_main(void)
{
    PALETTES[0] = 0x8000;
    PALETTES[1] = 0x7FFF;
    BACKDROP = 0x1113;
    fix_clear();
    fix_print(15, 2, 1, "DURIAN RTC");

    /* READ_CALENDAR: the test date */
    read_calendar();
    check(cal[0] == 0x26 && cal[1] == 0x10 && cal[2] == 0x12 && cal[3] == 1 && cal[4] == 0x12,
          "READ_CALENDAR: Monday 2026-10-12, 12h");

    /* it counts: 180 frames are 3.04 s */
    int s0 = bcd(cal[6]) + 60 * bcd(cal[5]);
    wait_frames(180);
    read_calendar();
    int d = bcd(cal[6]) + 60 * bcd(cal[5]) - s0;
    check(d == 3 || d == 4, "the calendar counts seconds");

    /* the raw lines read what READ_CALENDAR does */
    read_calendar();
    rtc_read();
    check(raw[5] == cal[0] && (raw[4] >> 4) == bcd(cal[1]) && (raw[4] & 15) == cal[3] && raw[3] == cal[2] &&
              raw[2] == cal[4] && raw[1] == cal[5],
          "a raw time read");

    /* a raw time set: Friday 2031-07-04 09:30:15 */
    raw[0] = 0x15;
    raw[1] = 0x30;
    raw[2] = 0x09;
    raw[3] = 0x04;
    raw[4] = 5 | 7 << 4;
    raw[5] = 0x31;
    rtc_write();
    read_calendar();
    check(cal[0] == 0x31 && cal[1] == 0x07 && cal[2] == 0x04 && cal[3] == 5 && cal[4] == 0x09 && cal[5] == 0x30 &&
              (cal[6] == 0x15 || cal[6] == 0x16),
          "a raw time set");

    /* SETUP_CALENDAR across a year end: Friday 1999-12-31 23:59:59, then 2 s */
    static const uint8_t eve[7] = {0x99, 0x12, 0x31, 5, 0x23, 0x59, 0x59};
    for (int i = 0; i < 7; i++) {
        BIOS_YEAR[i] = eve[i];
    }
    bios(SETUP_CALENDAR);
    wait_frames(120);
    read_calendar();
    check(cal[0] == 0x00 && cal[1] == 0x01 && cal[2] == 0x01 && cal[3] == 6 && cal[4] == 0 && cal[5] == 0 &&
              (cal[6] == 0x01 || cal[6] == 0x02),
          "SETUP_CALENDAR, then a new year");

    /* the time pulse (64 Hz at power-on) changes within a frame */
    int changes = 0;
    uint8_t last = REG_STATUS_A & 0x40;
    for (int i = 0; i < 8000; i++) {
        uint8_t tp = REG_STATUS_A & 0x40;
        changes += tp != last;
        last = tp;
    }
    check(changes >= 2, "the time pulse");

    done("rtc");
    for (;;) {
        wait_vblank();
    }
}
