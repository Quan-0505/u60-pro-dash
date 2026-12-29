/*
 * ui_main.c - 60 FPS Pure Native Frosted-Glass Touchscreen UI for U60 Pro (OpenWrt 25.12.7)
 *             FreeType Vector Typography + Starry Earth Horizon + 5 Main Pages + 11 Subpages
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
#include "gfx.h"
#include "state.h"
#include <ctype.h>
#include <errno.h>
#include <fcntl.h>
#include <math.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
#define NUM_PAGES 3
#define MAX_NOTIFS 24
#define MAX_DISMISSED_NOTIFS 192
#define MAX_READ_SMS 256
#define NOTIF_KEY_CAP 64
#define NET_TRAF_MAX_SCROLL 148
enum {
    SUB_NONE       = 0,
    SUB_CLIENTS    = 1,
    SUB_WIFI_CFG   = 2,
    SUB_NBR        = 3,
    SUB_BANDLOCK   = 4,
    SUB_CARRIERS   = 5,
    SUB_BATTERY    = 6,
    SUB_SPEEDTEST  = 8,
    SUB_SMS        = 9,
    SUB_CHARTS     = 10,
    SUB_SCREEN     = 11,
    SUB_TRAFFIC    = 12,
    SUB_IPCHECK    = 13,
    SUB_BARK       = 14,
    SUB_TOOLS      = 15,
    SUB_SETTINGS   = 16,
    SUB_SMS_DETAIL = 17,
    SUB_VOICE_LOG  = 18,
    SUB_NETMODE    = 19,
    SUB_NETCTL     = 20,
    SUB_WIFI_CHAN  = 21,
    SUB_LATENCY    = 22,
    SUB_WIFI_REP   = 23,
};

enum {
    ACT_NONE = 0,
    ACT_GOTO_PAGE,
    ACT_OPEN_SUB,
    ACT_BACK_MAIN,
    ACT_EXIT_COVER,
    ACT_COVER_NOTIF_TAP,
    ACT_DATA_TOGGLE,
    ACT_AIRPLANE_TOGGLE,
    ACT_REV_CHG_CYCLE,
    ACT_REV_CHG_SET,
    ACT_SHADE_THEME_TOGGLE,
    ACT_SHADE_OPEN_SETTINGS,
    ACT_SHADE_BRIGHT,
    ACT_NOTIF_CLEAR_ALL,
    ACT_SHADE_NOTIF_TAP,
    ACT_CLOSE_SHADE,
    ACT_QR_MODAL,
    ACT_CLOSE_MODAL,
    ACT_REVEAL_KEY,
    ACT_WIFI_TAB_PREV,
    ACT_WIFI_TAB_NEXT,
    ACT_WIFI_MASTER,
    ACT_WIFI_BAND,
    ACT_NFC_TOGGLE,
    ACT_ADB_USB_TOGGLE,
    ACT_ADB_WIFI_TOGGLE,
    ACT_WIFI_TXP,
    ACT_WIFI_CC,
    ACT_REFRESH_AMBR,
    ACT_NBR_LOCK,
    ACT_NBR_SWEEP,
    ACT_NBR_FILTER,
    ACT_CELL_UNLOCK,
    ACT_MODEM_MODE,
    ACT_BAND_TOGGLE_NR,
    ACT_BAND_TOGGLE_LTE,
    ACT_BAND_ALL_NR,
    ACT_BAND_ALL_LTE,
    ACT_BAND_APPLY,
    ACT_BAND_RESET,
    ACT_OC_TOGGLE,
    ACT_OC_MODE,
    ACT_OC_NODE,
    ACT_OC_TEST,
    ACT_SPEEDTEST_TOGGLE,
    ACT_SPEEDTEST_SELECT,
    ACT_SPEEDTEST_MODE,
    ACT_SPEEDTEST_DUR,
    ACT_TRAF_QUOTA_STEP,
    ACT_TRAF_QUOTA_PRESET,
    ACT_TRAF_DAY_STEP,
    ACT_TRAF_WARN_STEP,
    ACT_TRAF_RESET_USED,
    ACT_IPCHK_REFRESH,
    ACT_LATENCY_REFRESH,
    ACT_BARK_TEST,
    ACT_BARK_TOGGLE_SMS_READ,
    ACT_BARK_TOGGLE_MC_READ,
    ACT_SMS_SELECT,
    ACT_SMS_OPEN,
    ACT_SMS_READ_ALL,
    ACT_SMS_TOGGLE_READ,
    ACT_CHG_SUSPEND,
    ACT_CHG_POLICY_SET,
    ACT_MOB_RECONNECT,
    ACT_SIM_SET,
    ACT_LOCK_TOGGLE,
    ACT_UNIT_TOGGLE,
    ACT_COVER_TOGGLE,
    ACT_DT2W_TOGGLE,
    ACT_BATPCT_TOGGLE,
    ACT_CLEAN_MEM,
    ACT_THEME_SET,
    ACT_THEME_CYCLE,
    ACT_BRIGHT_STEP,
    ACT_BRIGHT_BAR,
    ACT_TIMEOUT_SET,
    ACT_POWER_MENU,
    ACT_PWR_SLEEP,
    ACT_PWR_REBOOT,
    ACT_PWR_STOCK,
    ACT_PWR_OFF,
    ACT_PIN_DIGIT,
    ACT_PIN_DEL,
    ACT_PIN_EDIT,
    ACT_PIN_CANCEL,
    ACT_VOICE_TOGGLE,
    ACT_VOICE_ANSWER,
    ACT_VOICE_DIVERT_VM,
    ACT_VOICE_HANGUP,
    ACT_VOICE_MUTE,
    ACT_VOICE_VM_READ,
    ACT_VOICE_CLEAR_BADGES,
    ACT_PLMN_AUTO,
    ACT_PLMN_SCAN,
    ACT_PLMN_SELECT,
    ACT_APN_PRESET,
    ACT_APN_PDP,
    ACT_APN_OPEN_KB,
    ACT_APN_KB_CHAR,
    ACT_APN_KB_QUICK,
    ACT_APN_KB_CASE,
    ACT_APN_KB_DEL,
    ACT_APN_KB_CLR,
    ACT_APN_KB_SAVE,
    ACT_APN_KB_CANCEL,
    ACT_CHPROBE_SCAN,
    ACT_CHPROBE_TAB,
    ACT_CHPROBE_APPLY_BEST,
    ACT_CHPROBE_SELECT_CH,
    ACT_REP_TOGGLE,
    ACT_REP_SCAN,
    ACT_REP_AP_BAND,
    ACT_REP_NET_TAP,
    ACT_REP_KB_CHAR,
    ACT_REP_KB_MODE,
    ACT_REP_KB_EYE,
    ACT_REP_KB_DEL,
    ACT_REP_KB_CLR,
    ACT_REP_KB_FORGET,
    ACT_REP_KB_SAVE,
    ACT_REP_KB_CANCEL,
};

static const int NR_BAND_LIST[]  = { 1, 3, 5, 8, 20, 28, 38, 40, 41, 77, 78, 79 };
static const int LTE_BAND_LIST[] = { 1, 3, 5, 7, 8, 20, 28, 34, 38, 39, 40, 41 };
#define NR_BAND_CNT  ((int)(sizeof(NR_BAND_LIST) / sizeof(NR_BAND_LIST[0])))
#define LTE_BAND_CNT ((int)(sizeof(LTE_BAND_LIST) / sizeof(LTE_BAND_LIST[0])))
typedef struct {
    int      page;
    int      subpage;
    int      parent_sub;
    int      scroll_y;
    int      max_scroll_y;
    int      in_cover;
    float    cover_y;
    int      cover_anim; /* 0=none, 1=slide-out unlock, -1=spring-back */
    int      has_cover_target;
    int      cover_unlock_target;
    char     cover_tapped_key[NOTIF_KEY_CAP];
    int      cover_tapped_sms_idx;
    int      cover_notif_idx;
    int      cover_notif_cnt;
    char     dismissed_notifs[MAX_DISMISSED_NOTIFS][NOTIF_KEY_CAP];
    int      dismissed_n;
    char     read_sms_keys[MAX_READ_SMS][NOTIF_KEY_CAP];
    int      read_sms_n;
    int      in_shade;
    float    shade_y;    /* -GFX_H = closed, 0 = fully open */
    int      shade_anim; /* 0=none, 1=open-down, -1=close-up */
    int      shade_scroll_y;
    int      shade_max_scroll;
    int      shade_swipe_idx;
    int      shade_notif_dx;
    int      locked;
    int      pin_edit;
    char     pin_buf[8];
    int      pin_err;
    int      qr_modal;
    int      wifi_band_tab; /* 0=2.4G, 1=5G, 2=6G */
    int      chprobe_band_tab; /* 0=2.4G, 1=5G, 2=6G */
    int      pwr_sheet;
    int      sleep_req;
    int      pwr_arm_act;
    uint32_t pwr_arm_until;
    int      pwr_exec_act;
    uint32_t pwr_exec_since;
    int      reveal_key;
    int      nbr_arm_nr;
    int      nbr_arm_pci;
    long     nbr_arm_arfcn;
    uint32_t nbr_arm_until;
    int      nbr_filter; /* 0=all, 1=inter+scc, 2=intra */
    int      sms_sel_idx;
    int      sms_list_scroll_y;
    int      sms_return_parent;
    int      net_traf_scroll_x;
    uint32_t nr_mask;
    uint32_t lte_mask;
    int      bands_seeded;
    int      plmn_manual_tab;
    int      plmn_arm_idx;
    uint32_t plmn_arm_until;
    int      apn_kb_open;
    int      apn_kb_upper;
    char     apn_edit_buf[64];
    int      rep_kb_open;
    int      rep_kb_mode;
    int      rep_kb_reveal;
    int      rep_kb_saved;
    char     rep_kb_ssid[36];
    char     rep_kb_bssid[20];
    char     rep_kb_band[8];
    char     rep_kb_enc[16];
    char     rep_edit_buf[68];
    char     toast[96];
    uint32_t toast_until;
} ui_nav_t;

static uint32_t mono_ms(void)
{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint32_t)(ts.tv_sec * 1000 + ts.tv_nsec / 1000000);
}

static uint64_t mono_sec(void)
{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec;
}

static void show_toast(ui_nav_t *nv, const char *msg, uint32_t now_ms)
{
    snprintf(nv->toast, sizeof(nv->toast), "%s", msg);
    nv->toast_until = ms_deadline(now_ms, 2200);
}

static size_t utf8_safe_clen(const char *s)
{
    unsigned char c = (unsigned char)s[0];
    if (c == 0) return 0;
    if (c < 0x80) return 1;
    size_t want = ((c & 0xE0) == 0xC0) ? 2 : (((c & 0xF0) == 0xE0) ? 3 : (((c & 0xF8) == 0xF0) ? 4 : 1));
    for (size_t k = 1; k < want; k++) {
        if (((unsigned char)s[k] & 0xC0) != 0x80)
            return 1;
    }
    if (want == 4 && c == 0xF0 && (unsigned char)s[1] == 0x9F && (unsigned char)s[2] == 0x87 &&
        (unsigned char)s[4] == 0xF0 && (unsigned char)s[5] == 0x9F && (unsigned char)s[6] == 0x87 &&
        ((unsigned char)s[7] & 0xC0) == 0x80) {
        return 8; /* Keep valid 2-codepoint Regional Indicator flag pair atomic */
    }
    return want;
}

/* UTF-8 character-boundary safe pixel-width truncation */
static void utf8_fit_px(char *dst, size_t cap, const char *src, int font, int size_px, int max_px)
{
    char alias_tmp[256];
    if (!src || !*src || cap == 0) { if (cap) dst[0] = 0; return; }
    if (dst == src) {
        size_t sl = strlen(src);
        if (sl >= sizeof(alias_tmp)) sl = sizeof(alias_tmp) - 1;
        memcpy(alias_tmp, src, sl);
        alias_tmp[sl] = 0;
        src = alias_tmp;
    }
    if (gfx_text_width(font, size_px, src) <= max_px) {
        snprintf(dst, cap, "%s", src);
        return;
    }
    if (cap < 4) { dst[0] = 0; return; }
    size_t i = 0, last_good = 0;
    while (src[i]) {
        size_t clen = utf8_safe_clen(src + i);
        if (clen == 0 || i + clen >= cap - 3) break;
        memcpy(dst, src, i + clen);
        strcpy(dst + i + clen, "...");
        if (gfx_text_width(font, size_px, dst) > max_px) break;
        last_good = i + clen;
        i += clen;
    }
    memcpy(dst, src, last_good);
    strcpy(dst + last_good, "...");
}

/* UTF-8 character-boundary & ASCII-word-friendly multi-line pixel wrapper */
static int utf8_wrap_lines(const char *src, int font, int size_px, int max_px,
                           char lines[][128], int max_lines)
{
    if (!src || !*src || max_lines <= 0) return 0;
    int n = 0;
    const char *p = src;
    while (*p && n < max_lines) {
        while (*p == ' ' || *p == '\n' || *p == '\r') p++;
        if (!*p) break;
        if (n == max_lines - 1) {
            utf8_fit_px(lines[n], 128, p, font, size_px, max_px);
            n++;
            break;
        }
        size_t i = 0, last_good = 0, last_break = 0;
        while (p[i] && p[i] != '\n') {
            size_t clen = utf8_safe_clen(p + i);
            if (clen == 0 || i + clen >= 124) break;
            memcpy(lines[n], p, i + clen);
            lines[n][i + clen] = '\0';
            if (gfx_text_width(font, size_px, lines[n]) > max_px && last_good > 0)
                break;
            last_good = i + clen;
            unsigned char ch = (unsigned char)p[i];
            unsigned char nxt = (unsigned char)p[i + clen];
            if (clen > 1 || ch == ' ' || ch == '-' || ch == '/' || ch == ':' ||
                ch == ',' || ch == ';' || nxt >= 0x80 || nxt == '\0' || nxt == '\n') {
                last_break = last_good;
            }
            i += clen;
        }
        size_t take = last_good;
        if (p[take] && p[take] != '\n' && last_break > 0 && (last_good - last_break) <= 14)
            take = last_break;
        if (take == 0) break;
        memcpy(lines[n], p, take);
        lines[n][take] = '\0';
        p += take;
        n++;
    }
    return n;
}

/* Authentic 3GPP Operator Name Display (UE-Logo / NITZ / SPN / EONS) without synthetic translations */
static const char *short_carrier(const u60_state_t *s)
{
    if (s->operator_short[0]) return s->operator_short;
    if (s->operator_zh[0]) return s->operator_zh;
    if (s->spn[0]) return s->spn;
    if (s->plmn_name[0]) return s->plmn_name;
    return "5G";
}

static const char *clean_carrier(const u60_state_t *s)
{
    if (s->operator_zh[0]) return s->operator_zh;
    if (s->spn[0]) return s->spn;
    if (s->plmn_name[0]) return s->plmn_name;
    return "未知运营商";
}

/* Crisp compact 'R' badge for cellular roaming (high contrast on both dark & light themes) */
static int draw_roam_r(gfx_ctx_t *g, int x_left, int cy)
{
    gfx_round_rect(g, x_left, cy - 7, 14, 14, 4, RGB(217, 119, 6), 225, RGB(251, 191, 36), 120);
    gfx_text_vcenter(g, FONT_NUM, 11, x_left + 7, cy, "R", RGB(255, 255, 255), 255, ALIGN_CENTER);
    return 14;
}

/* 0=battery, 1=charging, 2=direct bypass/chg_suspend, 3=OTG reverse power */
static int power_mode_kind(const u60_state_t *s)
{
    if (s->otg_out || !strcmp(s->power_mode, "otg")) return 3;
    if (!strcmp(s->power_mode, "direct") || (s->plugged && (s->chg_suspend || !s->charging))) return 2;
    if (s->charging || !strcmp(s->power_mode, "charging")) return 1;
    return 0;
}

static int traffic_used_pct(const u60_state_t *s)
{
    if (s->quota_gb <= 0) return 0;
    double q_bytes = (double)s->quota_gb * 1073741824.0;
    int pct = (int)(((double)s->month_bytes * 100.0) / q_bytes);
    if (pct < 0) pct = 0;
    if (pct > 999) pct = 999;
    return pct;
}

static int is_traffic_warn(const u60_state_t *s)
{
    if (s->quota_gb <= 0) return 0;
    int wp = (s->warn_pct >= 10 && s->warn_pct <= 100) ? s->warn_pct : 80;
    return traffic_used_pct(s) >= wp;
}

static void count_rat_carriers(const u60_state_t *s, int *out_nr, int *out_lte)
{
    int nr = 0, lte = 0;
    for (int i = 0; i < s->carrier_n; i++) {
        const char *r = s->carriers[i].rat;
        const char *b = s->carriers[i].band;
        if (strstr(r, "5g") || strstr(r, "NR") || b[0] == 'n')
            nr++;
        else if (strstr(r, "lte") || strstr(r, "LTE") || b[0] == 'B')
            lte++;
    }
    if (out_nr)  *out_nr  = nr;
    if (out_lte) *out_lte = lte;
}

/*
 * Canonical Cellular RAT label for the 320x480 screen:
 *   - "4G"     : 4G LTE
 *   - "5G NSA" : 5G Non-Standalone (EN-DC: LTE anchor + single NR carrier)
 *   - "5G"     : 5G SA Single Carrier (1CC)
 *   - "5G+"    : 5G Dual-Carrier Aggregation (2CC)
 *   - "5GA"    : 5G Three-Carrier (or more) Aggregation (3CC+)
 *   - "无网"   : Unregistered / No service
 */
static const char *norm_rat_label(const u60_state_t *s)
{
    if (!s->registered && (!s->rat[0] || strstr(s->rat, "无") || strstr(s->rat, "搜")))
        return "无网";

    int nr_cc = 0, lte_cc = 0;
    count_rat_carriers(s, &nr_cc, &lte_cc);

    int has_5g  = (nr_cc > 0) || (strstr(s->rat, "5G") != NULL);
    int has_nsa = (strstr(s->rat, "NSA") != NULL) || (nr_cc > 0 && lte_cc > 0);
    int has_lte = (lte_cc > 0) || (strstr(s->rat, "4G") != NULL) || (strstr(s->rat, "LTE") != NULL);

    if (has_5g) {
        if (nr_cc >= 3 || strstr(s->rat, "5GA") || strstr(s->rat, "5G-A"))
            return "5GA";
        if (nr_cc == 2 || strstr(s->rat, "5G+"))
            return "5G+";
        if (has_nsa)
            return "5G NSA";
        return "5G";
    }
    if (has_lte)
        return "4G";
    return s->registered ? "4G" : "无网";
}

/* Estimate single-carrier 3GPP channel width (MHz) when live QMI bandwidth TLV is 0 */
static int est_band_bw_mhz(const char *band, int mcc)
{
    if (!band || !*band) return 0;
    char pfx = (char)toupper((unsigned char)band[0]);
    int num = atoi(band + ((isalpha((unsigned char)band[0])) ? 1 : 0));
    if (pfx == 'N') {
        if (num == 41 || num == 77 || num == 78 || num == 79 || num == 48)
            return (mcc == 454 || mcc == 450) ? 80 : 100;
        if (num == 38 || num == 40) return 50;
        if (num == 28) return 30;
        if (num == 1 || num == 3 || num == 7 || num == 25 || num == 66 || num == 75) return 20;
        if (num == 5 || num == 8 || num == 12 || num == 20 || num == 26 || num == 71) return 15;
        return 40;
    }
    if (pfx == 'B') {
        if (num == 1 || num == 3 || num == 4 || num == 7 ||
            (num >= 38 && num <= 43) || num == 48 || num == 66) return 20;
        return 10;
    }
    return 10;
}

/*
 * 3GPP Rel-15..18 + Operator-Spectrum-Calibrated Carrier Bandwidth Progress (0..100%):
 *   - Supports 4G / 4G+ / 5G / 5G NSA / 5G+ / 5GA on Qualcomm SDX75 (up to 300 MHz Sub-6GHz FR1)
 *   - Serving-PLMN aware (roaming-accurate):
 *       * CMCC / CBN (460-00/02/04/07/08/13/15/20): 200 MHz macro ceiling (N41 160M + N28 30M = 190M -> 96%),
 *         auto-expanding to 260/300 MHz when 4.9GHz N79 (100M) or 4CC is aggregated.
 *       * CU / CT (460-01/03/05/06/09/11/12): 240 MHz 3CC ceiling (N78 200M + N1 40/50M -> 100%),
 *         auto-expanding to 300 MHz on 3x N78 (3.3G+3.5G).
 *       * US / CA / JP (310..316, 302, 440, 441): 240..300 MHz multi-band ceiling.
 *       * HK / MO / TW / KR / SG / EU / UK / AU & Global (454, 455, 466, 450, 525, 2xx, etc.): 200..300 MHz.
 *   - Smooth 2-segment monotonic curve:
 *       * 0..40 MHz (4G / 4G+ 2CC / FDD 5G): 8%..28% so narrowband 4G (5/10/20M) is crisp & proportional.
 *       * 40..ref_max MHz (5G 1CC / 5G NSA / 5G+ 2CC / 5GA 3CC+): 28%..100%.
 */
static int calc_carrier_bw_pct(const u60_state_t *s)
{
    if (!s->registered) return 0;

    int mcc = s->mcc[0] ? atoi(s->mcc) : 0;
    int mnc = s->mnc[0] ? atoi(s->mnc) : -1;
    if (mcc == 0 && strlen(s->imsi) >= 5 &&
        isdigit((unsigned char)s->imsi[0]) && isdigit((unsigned char)s->imsi[1]) && isdigit((unsigned char)s->imsi[2])) {
        char mb[4] = { s->imsi[0], s->imsi[1], s->imsi[2], 0 };
        char nb[3] = { s->imsi[3], s->imsi[4], 0 };
        mcc = atoi(mb);
        if (isdigit((unsigned char)nb[0]) && isdigit((unsigned char)nb[1]))
            mnc = atoi(nb);
    }

    int has_n79 = 0;
    int est_bw = 0;
    if (s->carrier_n > 0) {
        for (int i = 0; i < s->carrier_n; i++) {
            const char *cb = s->carriers[i].band;
            if ((cb[0] == 'n' || cb[0] == 'N') && atoi(cb + 1) == 79)
                has_n79 = 1;
            est_bw += (s->carriers[i].bw_mhz > 0) ? s->carriers[i].bw_mhz : est_band_bw_mhz(cb, mcc);
        }
    } else if (s->band[0] && strcmp(s->band, "--") != 0) {
        const char *p = s->band;
        while (*p) {
            while (*p == '+' || *p == ' ') p++;
            if (!*p) break;
            char tok[16];
            size_t ti = 0;
            while (*p && *p != '+' && *p != ' ' && ti + 1 < sizeof(tok))
                tok[ti++] = *p++;
            tok[ti] = 0;
            while (*p && *p != '+') p++;
            if ((tok[0] == 'n' || tok[0] == 'N') && atoi(tok + 1) == 79)
                has_n79 = 1;
            est_bw += est_band_bw_mhz(tok, mcc);
        }
    }

    int bw = (s->bw_mhz > 0) ? s->bw_mhz : est_bw;
    if (bw <= 0)
        bw = (strstr(s->rat, "5G") != NULL) ? 80 : 20;

    int is_cmcc_cbn = 0, is_cu_ct = 0;
    if (mcc == 460) {
        if (mnc == 0 || mnc == 2 || mnc == 4 || mnc == 7 || mnc == 8 || mnc == 13 || mnc == 15 || mnc == 20)
            is_cmcc_cbn = 1;
        else if (mnc == 1 || mnc == 3 || mnc == 5 || mnc == 6 || mnc == 9 || mnc == 11 || mnc == 12)
            is_cu_ct = 1;
    }
    if (!is_cmcc_cbn && !is_cu_ct && (mcc == 460 || mcc == 0)) {
        if (strstr(s->operator_zh, "移动") || strstr(s->operator_zh, "广电") || strstr(s->spn, "CMCC"))
            is_cmcc_cbn = 1;
        else if (strstr(s->operator_zh, "联通") || strstr(s->operator_zh, "电信"))
            is_cu_ct = 1;
    }

    int ref_max = 200;
    if (is_cmcc_cbn) {
        if (has_n79 || bw > 200)
            ref_max = (bw > 260) ? 300 : 260;
        else
            ref_max = 200;
    } else if (is_cu_ct) {
        ref_max = (bw > 250) ? 300 : 240;
    } else if ((mcc >= 310 && mcc <= 316) || mcc == 302 || mcc == 440 || mcc == 441) {
        ref_max = (bw > 240) ? 300 : 240;
    } else {
        ref_max = (bw > 200) ? ((bw > 250) ? 300 : 250) : 200;
    }

    int pct;
    if (bw <= 40) {
        pct = 6 + (bw * 22 + 20) / 40;
    } else if (bw >= ref_max) {
        pct = 100;
    } else {
        pct = 28 + ((bw - 40) * 72 + (ref_max - 40) / 2) / (ref_max - 40);
    }
    if (pct < 8) pct = 8;
    if (pct > 100) pct = 100;
    return pct;
}

/* Format uppercase band aggregation string for Lockscreen Ring 2, e.g. "N41 + N41 + N28" */
static void fmt_cover_band_label(const u60_state_t *s, int spaced, char *out, size_t cap)
{
    if (!out || cap == 0) return;
    out[0] = 0;
    if (!s->registered) {
        snprintf(out, cap, "%s", (!strcmp(s->sim_state, "absent") || !s->iccid[0]) ? "无 SIM 卡" : "无信号");
        return;
    }

    const char *sep = spaced ? " + " : "+";
    size_t pos = 0;
    int added = 0;

    if (s->carrier_n > 0) {
        for (int i = 0; i < s->carrier_n; i++) {
            const char *cb = s->carriers[i].band;
            if (!cb || !*cb || !strcmp(cb, "--")) continue;
            char up[16];
            size_t j = 0;
            while (cb[j] && j + 1 < sizeof(up)) {
                up[j] = (char)toupper((unsigned char)cb[j]);
                j++;
            }
            up[j] = 0;
            int n = snprintf(out + pos, cap - pos, "%s%s", added ? sep : "", up);
            if (n < 0 || (size_t)n >= cap - pos) break;
            pos += (size_t)n;
            added++;
        }
    }

    if (!added && s->band[0] && strcmp(s->band, "--") != 0) {
        const char *p = s->band;
        while (*p) {
            while (*p == '+' || *p == ' ') p++;
            if (!*p) break;
            char up[16];
            size_t j = 0;
            while (*p && *p != '+' && *p != ' ' && j + 1 < sizeof(up))
                up[j++] = (char)toupper((unsigned char)*p++);
            up[j] = 0;
            while (*p && *p != '+') p++;
            if (j == 0) continue;
            int n = snprintf(out + pos, cap - pos, "%s%s", added ? sep : "", up);
            if (n < 0 || (size_t)n >= cap - pos) break;
            pos += (size_t)n;
            added++;
        }
    }

    if (!added)
        snprintf(out, cap, "%s", norm_rat_label(s));
}

static void fmt_clock(char *hm, size_t hm_cap, char *date_s, size_t d_cap)
{
    static const char *const wdays[] = { "星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六" };
    time_t now = time(NULL);
    struct tm tmv;
    localtime_r(&now, &tmv);
    if (hm) snprintf(hm, hm_cap, "%02d:%02d", tmv.tm_hour, tmv.tm_min);
    if (date_s) snprintf(date_s, d_cap, "%d月%d日  %s",
                         tmv.tm_mon + 1, tmv.tm_mday, wdays[tmv.tm_wday % 7]);
}

static void fmt_speed_parts(long bps, int mb_s, char *val_out, size_t vcap, char *unit_out, size_t ucap)
{
    if (mb_s) {
        double Bps = (double)bps / 8.0;
        if (Bps >= 1048576.0) {
            snprintf(val_out, vcap, "%.1f", Bps / 1048576.0);
            snprintf(unit_out, ucap, "MB/s");
        } else if (Bps >= 1024.0) {
            snprintf(val_out, vcap, "%.1f", Bps / 1024.0);
            snprintf(unit_out, ucap, "KB/s");
        } else {
            snprintf(val_out, vcap, "%.0f", Bps);
            snprintf(unit_out, ucap, "B/s");
        }
    } else {
        double f = (double)bps;
        if (f >= 1e9) {
            snprintf(val_out, vcap, "%.2f", f / 1e9);
            snprintf(unit_out, ucap, "Gbps");
        } else if (f >= 1e6) {
            snprintf(val_out, vcap, "%.1f", f / 1e6);
            snprintf(unit_out, ucap, "Mbps");
        } else if (f >= 1e3) {
            snprintf(val_out, vcap, "%.1f", f / 1e3);
            snprintf(unit_out, ucap, "Kbps");
        } else {
            snprintf(val_out, vcap, "%.1f", f / 1000.0);
            snprintf(unit_out, ucap, "Kbps");
        }
    }
}

static void fmt_bytes_parts(uint64_t b, char *val_out, size_t vcap, char *unit_out, size_t ucap)
{
    double gb = (double)b / (1024.0 * 1024.0 * 1024.0);
    double mb = (double)b / (1024.0 * 1024.0);
    if (gb >= 100.0) {
        snprintf(val_out, vcap, "%.0f", gb);
        snprintf(unit_out, ucap, "GB");
    } else if (gb >= 1.0) {
        snprintf(val_out, vcap, "%.1f", gb);
        snprintf(unit_out, ucap, "GB");
    } else if (mb >= 10.0) {
        snprintf(val_out, vcap, "%.0f", mb);
        snprintf(unit_out, ucap, "MB");
    } else {
        snprintf(val_out, vcap, "%.1f", mb);
        snprintf(unit_out, ucap, "MB");
    }
}

static void fmt_bytes_str(uint64_t b, char *out, size_t cap)
{
    double gb = (double)b / (1024.0 * 1024.0 * 1024.0);
    double mb = (double)b / (1024.0 * 1024.0);
    if (gb >= 1.0) snprintf(out, cap, "%.2f GB", gb);
    else snprintf(out, cap, "%.0f MB", mb);
}

static int csv_has_num(const char *csv, int target)
{
    if (!csv || !*csv) return 0;
    const char *p = csv;
    while (*p) {
        while (*p == ',' || *p == ' ') p++;
        if (!*p) break;
        const char *tok_end = p;
        while (*tok_end && *tok_end != ',') tok_end++;
        const char *num_p = tok_end;
        while (num_p > p && isspace((unsigned char)num_p[-1])) num_p--;
        const char *num_e = num_p;
        while (num_p > p && isdigit((unsigned char)num_p[-1])) num_p--;
        if (num_p < num_e) {
            long v = strtol(num_p, NULL, 10);
            if ((int)v == target) return 1;
        }
        p = (*tok_end == ',') ? (tok_end + 1) : tok_end;
    }
    return 0;
}

static void seed_band_masks(ui_nav_t *nv, const u60_state_t *s)
{
    nv->nr_mask = 0;
    nv->lte_mask = 0;
    for (int i = 0; i < NR_BAND_CNT; i++)
        if (!s->nr_sa_bands[0] || csv_has_num(s->nr_sa_bands, NR_BAND_LIST[i])) nv->nr_mask |= (1u << i);
    for (int i = 0; i < LTE_BAND_CNT; i++)
        if (!s->lte_bands[0] || csv_has_num(s->lte_bands, LTE_BAND_LIST[i])) nv->lte_mask |= (1u << i);
    nv->bands_seeded = 1;
}

static int is_bands_custom_locked(const u60_state_t *s)
{
    if (s->nr_sa_bands[0]) {
        int on = 0;
        for (int i = 0; i < NR_BAND_CNT; i++)
            if (csv_has_num(s->nr_sa_bands, NR_BAND_LIST[i])) on++;
        if (on > 0 && on < NR_BAND_CNT) return 1;
    }
    if (s->lte_bands[0]) {
        int on = 0;
        for (int i = 0; i < LTE_BAND_CNT; i++)
            if (csv_has_num(s->lte_bands, LTE_BAND_LIST[i])) on++;
        if (on > 0 && on < LTE_BAND_CNT) return 1;
    }
    return 0;
}

/* ---- Top Status Bar & Bottom Page Dots ---- */
static int draw_main_statusbar(gfx_ctx_t *g, const u60_state_t *s, const gfx_theme_t *th)
{
    char hm[16];
    fmt_clock(hm, sizeof(hm), NULL, 0);
    int cy = 14;
    int pkind = power_mode_kind(s);

    /* Left: Crisp Oswald Clock */
    gfx_text_vcenter(g, FONT_NUM, 16, 12, cy, hm, th->txt_main, 255, ALIGN_LEFT);

    /* Right-to-left layout: Battery -> optional % -> Data Triangles + Signal Bars -> [R] -> RAT -> optional Repeater */
    int rx = 308;
    int bat_x = rx - 25;
    gfx_status_battery(g, bat_x, cy, s->bat_pct, pkind != 0, pkind == 1, th->is_light);
    rx = bat_x - 5;

    if (s->show_bat_pct) {
        char bp[20];
        if (pkind == 3) snprintf(bp, sizeof(bp), "反充 %d%%", s->bat_pct);
        else snprintf(bp, sizeof(bp), "%d%%", s->bat_pct);
        int pw = gfx_text_vcenter(g, (pkind == 3) ? FONT_UI : FONT_NUM,
                                  (pkind == 3) ? 11 : 14, rx, cy, bp, th->txt_main, 255, ALIGN_RIGHT);
        rx -= pw + 5;
    }

    if (s->airplane_mode) {
        gfx_status_airplane(g, (float)(rx - 7), (float)cy, RGB(245, 158, 11));
        rx -= 19;
        if (s->rep_state > 0) {
            int rep_x = rx - 15;
            gfx_status_repeater(g, rep_x, cy, s->rep_state == 1, th->txt_main, th->is_light);
            rx = rep_x - 4;
        }
        return rx;
    }

    if (s->data_enabled && s->registered) {
        int data_x = rx - 7;
        gfx_status_data_arrows(g, data_x, cy, s->wan_up,
                               s->tx_bps >= 512, s->rx_bps >= 512, th->txt_main);
        rx = data_x - 3;
    }

    int sig_x = rx - 15;
    gfx_status_signal(g, sig_x, cy, s->registered ? s->bars : 0, th->txt_main);
    rx = sig_x - 5;

    if (s->registered && s->roaming) {
        draw_roam_r(g, rx - 14, cy);
        rx -= 18;
    }

    const char *rat_s = norm_rat_label(s);
    int rat_font = (!strcmp(rat_s, "无网")) ? FONT_UI : FONT_NUM;
    int rat_sz   = (!strcmp(rat_s, "无网")) ? 12 : ((strlen(rat_s) >= 6) ? 13 : 14);
    int rat_w    = gfx_text_vcenter(g, rat_font, rat_sz, rx, cy, rat_s, th->txt_main, 255, ALIGN_RIGHT);
    rx -= rat_w + 5;

    if (s->registered && s->hst_mode && rx > 80) {
        int hst_x = rx - 15;
        gfx_status_hst(g, hst_x, cy, th->txt_main, th->is_light);
        rx = hst_x - 4;
    }

    if (s->rep_state > 0) {
        int rep_x = rx - 15;
        gfx_status_repeater(g, rep_x, cy, s->rep_state == 1, th->txt_main, th->is_light);
        rx = rep_x - 4;
    }
    return rx;
}

static void draw_page_dots(gfx_ctx_t *g, int active_page, const gfx_theme_t *th)
{
    int dot_w = 4, act_w = 14, gap = 6;
    int total_w = act_w + (NUM_PAGES - 1) * dot_w + (NUM_PAGES - 1) * gap;
    int x = (GFX_W - total_w) / 2;
    int y = 468;

    for (int i = 0; i < NUM_PAGES; i++) {
        int w = (i == active_page) ? act_w : dot_w;
        gfx_col_t c = (i == active_page) ? th->txt_main : th->txt_muted;
        int a = (i == active_page) ? 245 : 95;
        gfx_round_rect(g, x, y, w, 4, 2, c, a, 0, 0);
        gfx_hit_add(g, x - 4, y - 10, w + 8, 20, ACT_GOTO_PAGE, i);
        x += w + gap;
    }
}

typedef struct {
    int       icon_kind; /* -1 = glass phone icon, else ICON_BELL / ICON_CHIP / ICON_CLOCK / ICON_LEAF */
    gfx_col_t badge_col;
    long      sort_ts;   /* Chronological timestamp for newest-to-oldest ordering */
    char      key[NOTIF_KEY_CAP];
    char      title[64];
    char      rtag[24];
    char      line1[96];
    char      line2[96];
    int       target_sub;
    int       target_page;
    int       sms_idx;   /* >= 0 for SMS items, -1 for non-SMS notifications */
} cover_notif_t;
