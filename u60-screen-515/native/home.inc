/* ============================================================================
 * PAGE 0: HOME DASHBOARD
 * ============================================================================ */
static void draw_page_home(const Frame *p, gfx_ctx_t *g, const u60_state_t *s, const gfx_theme_t *th)
{
    char buf[96], v1[24], u1[12], v2[24], u2[12];
    int pkind = power_mode_kind(s);
    int traf_warn = (p->traf_warn != 0) || is_traffic_warn(s);

    /* 1. Cellular Hero Card (y=34, h=90): opens Page 0 (网络) */
    gfx_glass_card(g, 10, 34, 300, 90, 16, 0);
    gfx_hit_add(g, 10, 34, 300, 90, ACT_GOTO_PAGE, 0);

    const char *rat_s = norm_rat_label(s);

    int rat_end_x = 26;
    if (s->airplane_mode) {
        gfx_text_base(g, FONT_UI, 28, 26, 82, "飞行模式", RGB(245, 158, 11), 245, ALIGN_LEFT);
    } else if (!strcmp(rat_s, "无网")) {
        gfx_text_base(g, FONT_UI, 28, 26, 82, "无信号", th->txt_muted, 240, ALIGN_LEFT);
    } else if (!strcmp(rat_s, "5G NSA")) {
        int rw = gfx_text_base(g, FONT_NUM, 42, 26, 84, "5G", th->txt_main, 255, ALIGN_LEFT);
        int nw = gfx_text_base(g, FONT_NUM, 20, 26 + rw + 6, 84, "NSA", th->txt_sub, 245, ALIGN_LEFT);
        rat_end_x = 26 + rw + 6 + nw;
    } else {
        int rw = gfx_text_base(g, FONT_NUM, 42, 26, 84, rat_s, th->txt_main, 255, ALIGN_LEFT);
        rat_end_x = 26 + rw;
    }
    if (!s->airplane_mode && s->registered && s->hst_mode && (rat_end_x + 8 + 52) < 218) {
        int bx = rat_end_x + 8;
        gfx_col_t hst_fg = th->is_light ? RGB(2, 132, 199) : RGB(56, 189, 248);
        gfx_round_rect(g, bx, 60, 52, 18, 9, RGB(14, 165, 233), th->is_light ? 40 : 55, hst_fg, 165);
        gfx_text_vcenter(g, FONT_UI, 10, bx + 26, 69, "高铁模式", hst_fg, 255, ALIGN_CENTER);
    }

    if (s->airplane_mode) {
        int slw = gfx_text_vcenter(g, FONT_UI, 12, 294, 68, "射频已关闭", RGB(245, 158, 11), 245, ALIGN_RIGHT);
        gfx_disc(g, (float)(294 - slw - 7), 68.0f, 2.8f, RGB(245, 158, 11), 245);
        gfx_text_base(g, FONT_UI, 12, 24, 111, "蜂窝射频已关闭", th->txt_sub, 240, ALIGN_LEFT);
        gfx_text_base(g, FONT_UI, 12, 294, 111, "Wi-Fi 保持可用", th->txt_muted, 235, ALIGN_RIGHT);
    } else if (!s->registered) {
        int slw = gfx_text_vcenter(g, FONT_UI, 12, 294, 68, "无信号", th->txt_muted, 235, ALIGN_RIGHT);
        gfx_disc(g, (float)(294 - slw - 7), 68.0f, 2.8f, th->txt_muted, 220);
        gfx_text_base(g, FONT_UI, 12, 24, 111,
                      (!strcmp(s->sim_state, "absent") || !s->iccid[0]) ? "正在等待信号" : "正在搜索网络...",
                      th->txt_sub, 240, ALIGN_LEFT);
        gfx_text_base(g, FONT_UI, 12, 294, 111, "-- dBm · SINR --", th->txt_muted, 225, ALIGN_RIGHT);
    } else {
        const char *sig_lbl = (s->rsrp >= -85) ? "信号极佳" :
                              ((s->rsrp >= -95) ? "信号良好" :
                              ((s->rsrp >= -105) ? "信号一般" : "信号较弱"));
        gfx_col_t sig_col   = (s->rsrp >= -95) ? th->ok : ((s->rsrp >= -105) ? th->warn : th->bad);
        const char *home_op = clean_carrier(s);
        int long_uelogo = (gfx_text_width(FONT_UI, 12, home_op) > 84);
        int sig_cy = long_uelogo ? 58 : 68;
        int slw = gfx_text_vcenter(g, FONT_UI, 12, 294, sig_cy, sig_lbl, sig_col, 245, ALIGN_RIGHT);
        gfx_disc(g, (float)(294 - slw - 7), (float)sig_cy, 2.8f, sig_col, 245);
        if (long_uelogo) {
            if (s->bw_mhz > 0) snprintf(buf, sizeof(buf), "%s · %d MHz", s->band[0] ? s->band : "--", s->bw_mhz);
            else snprintf(buf, sizeof(buf), "%s", s->band[0] ? s->band : "--");
            gfx_text_vcenter(g, FONT_UI, 11, 294, 77, buf, th->txt_muted, 235, ALIGN_RIGHT);
        }

        int hx = 24;
        if (long_uelogo) {
            int hop_max = (s->registered && s->roaming) ? 126 : 146;
            utf8_fit_px(buf, sizeof(buf), home_op, FONT_UI, 12, hop_max);
            hx += gfx_text_base(g, FONT_UI, 12, hx, 111, buf, th->txt_sub, 245, ALIGN_LEFT);
            if (s->registered && s->roaming)
                draw_roam_r(g, hx + 4, 106);
        } else {
            utf8_fit_px(buf, sizeof(buf), home_op, FONT_UI, 12, 86);
            hx += gfx_text_base(g, FONT_UI, 12, hx, 111, buf, th->txt_sub, 240, ALIGN_LEFT);
            if (s->registered && s->roaming) {
                hx += 4 + draw_roam_r(g, hx + 4, 106);
            }
            snprintf(buf, sizeof(buf), " · %s", s->band[0] ? s->band : "--");
            gfx_text_base(g, FONT_UI, 12, hx, 111, buf, th->txt_sub, 240, ALIGN_LEFT);
        }

        /* Baseline-aligned right RF summary: -86 dBm · SINR 16.5 */
        char sinr_s[16], rsrp_s[16];
        if (p->sinr10 == -9999) strcpy(sinr_s,"--"); else snprintf(sinr_s, sizeof(sinr_s), "%.1f", s->sinr);
        snprintf(rsrp_s, sizeof(rsrp_s), "%d", s->rsrp);
        int rx = 294;
        rx -= gfx_text_base(g, FONT_NUM, 15, rx, 111, sinr_s, th->txt_main, 255, ALIGN_RIGHT);
        rx -= gfx_text_base(g, FONT_UI, 11, rx - 3, 111, " · SINR", th->txt_muted, 235, ALIGN_RIGHT) + 3;
        rx -= gfx_text_base(g, FONT_UI, 11, rx - 3, 111, "dBm", th->txt_muted, 235, ALIGN_RIGHT) + 3;
        gfx_text_base(g, FONT_NUM, 15, rx - 3, 111, rsrp_s, th->txt_main, 255, ALIGN_RIGHT);
    }

    /* 2. Dual Speed & Live Waveform Card (y=132, h=118) */
    gfx_glass_card(g, 10, 132, 300, 118, 16, 0);
    gfx_hit_add(g, 10, 132, 300, 118, ACT_OPEN_SUB, SUB_SPEEDTEST);

    /* Left: ↓ 下行, Right: ↑ 上行 */
    gfx_line_aa(g, 28.0f, 145.0f, 28.0f, 154.0f, 1.4f, RGB(96, 165, 250), 245);
    gfx_line_aa(g, 25.0f, 151.0f, 28.0f, 154.5f, 1.4f, RGB(96, 165, 250), 245);
    gfx_line_aa(g, 31.0f, 151.0f, 28.0f, 154.5f, 1.4f, RGB(96, 165, 250), 245);
    gfx_text_vcenter(g, FONT_UI, 12, 36, 150, "下行", th->txt_muted, 240, ALIGN_LEFT);

    int uw = gfx_text_vcenter(g, FONT_UI, 12, 294, 150, "上行", th->txt_muted, 240, ALIGN_RIGHT);
    float uax = (float)(294 - uw - 8);
    gfx_line_aa(g, uax, 154.0f, uax, 145.0f, 1.4f, RGB(235, 154, 90), 245);
    gfx_line_aa(g, uax - 3.0f, 148.5f, uax, 145.0f, 1.4f, RGB(235, 154, 90), 245);
    gfx_line_aa(g, uax + 3.0f, 148.5f, uax, 145.0f, 1.4f, RGB(235, 154, 90), 245);

    fmt_speed_parts(s->rx_bps, s->unit_mb_s, v1, sizeof(v1), u1, sizeof(u1));
    fmt_speed_parts(s->tx_bps, s->unit_mb_s, v2, sizeof(v2), u2, sizeof(u2));
    if (!p->rate_known) { strcpy(v1, "--"); strcpy(v2, "--"); u1[0]=u2[0]=0; }
    gfx_val_unit(g, 24, 190, v1, 32, th->txt_main, 5, u1, 12, th->txt_muted, ALIGN_LEFT);
    gfx_val_unit(g, 294, 190, v2, 32, th->txt_main, 5, u2, 12, th->txt_muted, ALIGN_RIGHT);

    int vmax = 100;
    for (int i = 0; i < HIST_LEN; i++) {
        if (s->rx_hist[i] > vmax) vmax = s->rx_hist[i];
        if (s->tx_hist[i] > vmax) vmax = s->tx_hist[i];
    }
    gfx_sparkline(g, 24, 200, 270, 40, s->tx_hist, HIST_LEN, vmax, RGB(232, 152, 90), 0, 0);
    gfx_sparkline(g, 24, 200, 270, 40, s->rx_hist, HIST_LEN, vmax, RGB(82, 156, 255), 68, 1);

    /* 3. Two Bento Cards: 今日流量 & 已连接 (y=258, h=80) */
    gfx_glass_card(g, 10, 258, 146, 80, 16, 0);
    gfx_hit_add(g, 10, 258, 146, 80, ACT_OPEN_SUB, SUB_TRAFFIC);
    gfx_text_vcenter(g, FONT_UI, 12, 22, 274, "今日流量 ›", th->txt_muted, 255, ALIGN_LEFT);
    usage_parts(p->today, v1, sizeof(v1), u1, sizeof(u1));
    gfx_val_unit(g, 22, 309, v1, 26, th->txt_main, 4, u1, 12, th->txt_muted, ALIGN_LEFT);
    snprintf(buf,sizeof(buf),"本月 %.32s",p->month);
    char tfit[48];
    utf8_fit_px(tfit, sizeof(tfit), buf, FONT_UI, 11, 124);
    gfx_text_vcenter(g, FONT_UI, 11, 22, 326, tfit,
                     traf_warn ? th->bad : th->txt_muted, 255, ALIGN_LEFT);

    gfx_glass_card(g, 164, 258, 146, 80, 16, 0);
    gfx_hit_add(g, 164, 258, 146, 80, ACT_OPEN_SUB, SUB_CLIENTS);
    gfx_text_vcenter(g, FONT_UI, 12, 176, 274, "接入终端 ›", th->txt_muted, 255, ALIGN_LEFT);
    if (p->clients<0) strcpy(v1,"--"); else snprintf(v1,sizeof(v1),"%d",p->clients);
    gfx_val_unit(g, 176, 309, v1, 26, th->txt_main, 4, "台", 12, th->txt_muted, ALIGN_LEFT);
    snprintf(buf,sizeof(buf),"%s",p->clients < 0 ? "正在读取终端" : "查看在线设备");
    gfx_text_vcenter(g, FONT_UI, 12, 176, 326, buf, th->txt_muted, 255, ALIGN_LEFT);

    /* 4. Battery & Multi-Mode Power Segmented Card (y=346, h=108) */
    gfx_glass_card(g, 10, 346, 300, 108, 16, 0);
    gfx_hit_add(g, 10, 346, 300, 108, ACT_OPEN_SUB, SUB_BATTERY);

    const char *r_hint = "电池管理 ›";
    if (pkind == 3) {
        snprintf(buf, sizeof(buf), "反向供电 · 电量 %d%%", s->bat_pct);
        r_hint = (s->rev_chg_mode == 2) ? "18W 快充" : "供电与供网";
    } else if (pkind == 2) {
        snprintf(buf, sizeof(buf), "旁路直供 · 电量 %d%%", s->bat_pct);
        r_hint = (s->rev_chg_mode > 0) ? "反向供电待命" : "供电管理 ›";
    } else if (pkind == 1) {
        snprintf(buf, sizeof(buf), "正在充电 · 电量 %d%%", s->bat_pct);
        r_hint = "充电管理 ›";
    } else {
        snprintf(buf,sizeof(buf),"电池供电 · 电量 %d%%",s->bat_pct);
        r_hint = (s->rev_chg_mode == 2) ? "18W 快充待命" :
                 ((s->rev_chg_mode == 1) ? "反向供电待命" : "电池管理 ›");
    }
    gfx_text_vcenter(g, FONT_UI, 12, 22, 366, buf, th->txt_sub, 245, ALIGN_LEFT);
    gfx_text_vcenter(g, FONT_UI, 12, 296, 366, r_hint, th->is_light ? th->accent : RGB(92, 168, 255), 245, ALIGN_RIGHT);

    snprintf(v1, sizeof(v1), "%d", s->bat_pct);
    gfx_val_unit(g, 22, 412, v1, 30, th->txt_main, 3, "%", 13, th->txt_muted, ALIGN_LEFT);

    /* 24 crisp rounded battery segments */
    int seg_n = 24;
    int act_seg = (s->bat_pct * seg_n + 50) / 100;
    gfx_col_t seg_on = s->bat_pct <= 20 ? th->bad :
                       (pkind == 3 ? (th->is_light ? th->accent : RGB(96, 165, 250)) : th->ok);
    gfx_col_t seg_off = th->is_light ? RGB(15, 23, 42) : RGB(255, 255, 255);
    int seg_off_a = th->is_light ? 28 : 32;
    for (int i = 0; i < seg_n; i++) {
        int sx = 86 + i * 8 + (i / 2); /* 24 * 8.5 = 204px -> ends at 290 */
        gfx_col_t sc = (i < act_seg) ? seg_on : seg_off;
        int sa = (i < act_seg) ? 245 : seg_off_a;
        gfx_round_rect(g, sx, 395, 5, 13, 2, sc, sa, 0, 0);
    }

    gfx_text_vcenter(g,FONT_UI,12,22,435,p->power,th->txt_muted,240,ALIGN_LEFT);
    if(p->temp>-80) snprintf(buf,sizeof(buf),"温度 %d °C",p->temp);
    else snprintf(buf,sizeof(buf),"电池详情 ›");
    gfx_text_vcenter(g, FONT_UI, 12, 296, 435, buf, th->txt_muted, 235, ALIGN_RIGHT);
}
