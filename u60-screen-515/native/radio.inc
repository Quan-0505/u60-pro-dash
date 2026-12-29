static void draw_five_bars(gfx_ctx_t *g, int x_right, int y_bot, int level, gfx_col_t col)
{
    int x0 = x_right - (5 * 4 + 4 * 3);
    for (int i = 0; i < 5; i++) {
        int bh = 5 + i * 4; /* 5, 9, 13, 17, 21 */
        int on = (i < level);
        gfx_round_rect(g, x0 + i * 7, y_bot - bh, 4, bh, 2, col, on ? 245 : 34, 0, 0);
    }
}

static void draw_page_network(const Frame *p, gfx_ctx_t *g, const u60_state_t *s, const ui_nav_t *nv,
                              uint32_t now_ms, const gfx_theme_t *th)
{
    char buf[96], v1[24];

    /* Header: 网络 + Dark Status Pill */
    const char *rat_s = norm_rat_label(s);
    gfx_text_vcenter(g, FONT_UI, 20, 14, 47, "网络", th->txt_main, 255, ALIGN_LEFT);

    if (s->airplane_mode)
        snprintf(buf, sizeof(buf), "飞行模式 · 射频已关");
    else if (!s->data_enabled)
        snprintf(buf, sizeof(buf), "%s · 数据关闭", rat_s);
    else
        snprintf(buf, sizeof(buf), s->registered
            ? (s->hst_mode ? (s->roaming ? "%s · 漫游 · 高铁" : "%s · 高铁 · 已连接")
                           : (s->roaming ? "%s · 漫游 · 已连接" : "%s · 已连接"))
            : "%s · 搜索中", rat_s);
    int pw = gfx_text_width(FONT_UI, 11, buf) + 26;
    int px = 310 - pw;
    gfx_glass_card(g, px, 35, pw, 24, 12, 0);
    gfx_col_t st_c = s->airplane_mode ? RGB(245, 158, 11) :
                     (!s->data_enabled ? th->txt_muted : (s->registered ? ((s->rsrp >= -95) ? th->ok : th->warn) : th->bad));
    gfx_disc(g, (float)(px + 11), 47.0f, 3.0f, st_c, 245);
    gfx_text_vcenter(g, FONT_UI, 11, px + 19, 47, buf, th->txt_main, 245, ALIGN_LEFT);

    /* Row 1: RSRP & SINR Signal Cards (y=66, h=76) */
    int has_rf = (!s->airplane_mode && s->registered);
    gfx_glass_card(g, 10, 66, 146, 76, 16, 0);
    gfx_text_vcenter(g, FONT_UI, 12, 22, 83, "信号强度", th->txt_muted, 240, ALIGN_LEFT);
    if (!has_rf) {
        const char *off_lbl = s->airplane_mode ? "已关闭" : "无信号";
        gfx_col_t   off_col = s->airplane_mode ? RGB(245, 158, 11) : th->txt_muted;
        gfx_round_rect(g, 102, 74, 42, 18, 9, off_col, 38, off_col, 62);
        gfx_text_vcenter(g, FONT_UI, 10, 123, 83, off_lbl, off_col, 255, ALIGN_CENTER);
        gfx_val_unit(g, 22, 127, "--", 28, th->txt_muted, 4, "dBm", 11, th->txt_muted, ALIGN_LEFT);
        draw_five_bars(g, 144, 127, 0, th->txt_muted);
    } else {
        const char *rq_txt = (s->rsrp >= -85) ? "极佳" : ((s->rsrp >= -95) ? "良好" : ((s->rsrp >= -105) ? "一般" : "较弱"));
        gfx_col_t   rq_col = (s->rsrp >= -95) ? th->ok : ((s->rsrp >= -105) ? th->warn : th->bad);
        int         rq_bars = (s->rsrp >= -82) ? 5 : ((s->rsrp >= -90) ? 4 : ((s->rsrp >= -98) ? 3 : ((s->rsrp >= -108) ? 2 : 1)));
        gfx_round_rect(g, 108, 74, 36, 18, 9, rq_col, 42, rq_col, 65);
        gfx_text_vcenter(g, FONT_UI, 10, 126, 83, rq_txt, rq_col, 255, ALIGN_CENTER);
        snprintf(v1, sizeof(v1), "%d", s->rsrp);
        gfx_val_unit(g, 22, 127, v1, (s->rsrp <= -100) ? 25 : 28, rq_col, 3, "dBm", 11, th->txt_muted, ALIGN_LEFT);
        draw_five_bars(g, 144, 127, rq_bars, rq_col);
    }

    gfx_glass_card(g, 164, 66, 146, 76, 16, 0);
    gfx_text_vcenter(g, FONT_UI, 12, 176, 83, "信噪比", th->txt_muted, 240, ALIGN_LEFT);
    if (!has_rf || p->sinr10 == -9999) {
        const char *off_lbl = s->airplane_mode ? "已关闭" : "暂无";
        gfx_col_t   off_col = s->airplane_mode ? RGB(245, 158, 11) : th->txt_muted;
        gfx_round_rect(g, 256, 74, 42, 18, 9, off_col, 38, off_col, 62);
        gfx_text_vcenter(g, FONT_UI, 10, 277, 83, off_lbl, off_col, 255, ALIGN_CENTER);
        gfx_val_unit(g, 176, 127, "--", 28, th->txt_muted, 4, "dB", 11, th->txt_muted, ALIGN_LEFT);
        draw_five_bars(g, 298, 127, 0, th->txt_muted);
    } else {
        const char *sq_txt = (s->sinr >= 15.0) ? "极佳" : ((s->sinr >= 8.0) ? "良好" : ((s->sinr >= 3.0) ? "一般" : "较弱"));
        gfx_col_t   sq_col = (s->sinr >= 8.0) ? th->ok : ((s->sinr >= 3.0) ? th->warn : th->bad);
        int         sq_bars = (s->sinr >= 18.0) ? 5 : ((s->sinr >= 12.0) ? 4 : ((s->sinr >= 6.0) ? 3 : ((s->sinr >= 1.0) ? 2 : 1)));
        gfx_round_rect(g, 262, 74, 36, 18, 9, sq_col, 42, sq_col, 65);
        gfx_text_vcenter(g, FONT_UI, 10, 280, 83, sq_txt, sq_col, 255, ALIGN_CENTER);
        snprintf(v1, sizeof(v1), "%.1f", s->sinr);
        gfx_val_unit(g, 176, 127, v1, 28, sq_col, 3, "dB", 11, th->txt_muted, ALIGN_LEFT);
        draw_five_bars(g, 298, 127, sq_bars, sq_col);
    }

    /* Row 2: 3 Quick Action Cards (邻区监测 | 频段锁定 | 网络控制, y=150, h=58) */
    int locked_any = (s->nr_locked || s->lte_locked || is_bands_custom_locked(s));
    int band_busy  = ms_before(now_ms, s->band_pend_until);
    int sim_busy   = ms_before(now_ms, s->sim_pend_until);
    int rec_busy   = ms_before(now_ms, s->reconn_pend_until);
    int ctl_busy   = sim_busy || rec_busy || ms_before(now_ms, s->data_pend_until) || ms_before(now_ms, s->air_pend_until);
    const char *ctl_sub;
    if (sim_busy) {
        ctl_sub = "切卡中...";
    } else if (rec_busy) {
        ctl_sub = "重拨中...";
    } else if (s->airplane_mode) {
        ctl_sub = "飞行模式";
    } else if (!s->data_enabled) {
        ctl_sub = "数据已关";
    } else if (s->has_internal_sim) {
        int is_int = !strcmp(s->current_sim, "internal");
        ctl_sub = is_int ? (s->registered ? "内置卡在线" : "内置卡待机")
                         : (s->registered ? "外插卡在线" : "外插卡待机");
    } else {
        ctl_sub = s->registered ? "数据在线" : "搜索网络";
    }
    const char *a_t[3] = { "邻区监测", "频段锁定", "网络控制" };
    const char *a_s[3] = {
        "周边小区",
        band_busy ? "配置中..." : (locked_any ? "已锁频段" : "查看配置"),
        ctl_sub
    };
    int a_act[3] = { ACT_OPEN_SUB, ACT_OPEN_SUB, ACT_OPEN_SUB };
    int a_prm[3] = { SUB_NBR, SUB_BANDLOCK, SUB_NETCTL };

    for (int i = 0; i < 3; i++) {
        int cx = 10 + i * 102 + (i == 2 ? 1 : 0);
        int cw = (i == 1) ? 96 : 95;
        int busy = (i == 1 && band_busy) || (i == 2 && ctl_busy);
        gfx_glass_card(g, cx, 150, cw, 58, 14, (i == 1 && locked_any) || busy);
        gfx_text_vcenter(g, FONT_UI, 14, cx + 11, 169, a_t[i], th->txt_main, 255, ALIGN_LEFT);
        if (busy) {
            gfx_spinner(g, (float)(cx + cw - 12), 169.0f, 4.8f, 1.55f, now_ms, RGB(96, 165, 250));
        } else {
            gfx_chevron_right(g, (float)(cx + cw - 11), 169.0f, 3.4f, th->txt_muted, 235);
        }
        gfx_text_vcenter(g, FONT_UI, 12, cx + 11, 191, a_s[i],
                         busy ? RGB(118, 182, 255) : th->txt_muted, 255, ALIGN_LEFT);
        gfx_hit_add(g, cx, 150, cw, 58, a_act[i], a_prm[i]);
    }
}
