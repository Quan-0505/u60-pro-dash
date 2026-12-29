/* ============================================================================
 * LOCK / COVER SCREEN (Swipe Left=Delete, Right=Switch, Silky Slide-Up Unlock)
 * ============================================================================ */
static void draw_cover_screen(const Frame *p,gfx_ctx_t *g, ui_nav_t *nv, const u60_state_t *s, int card_dx, const gfx_theme_t *th)
{
    char hm[16], date_s[40], buf[96];
    fmt_clock(hm, sizeof(hm), date_s, sizeof(date_s));
    int base_oy = g->oy;
    int pkind = power_mode_kind(s);

    /* Top Status Bar: Signal + Data Arrows + Operator + optional [R] + RAT on left, optional Repeater + % + Battery on right */
    const char *rat_s = norm_rat_label(s);
    if (160 + base_oy > 0) {
        int cy = 14;
        gfx_status_battery(g, 283, cy, s->bat_pct, pkind != 0, pkind == 1, th->is_light);
        snprintf(buf, sizeof(buf), "%d%%", s->bat_pct);
        int pct_w = gfx_text_vcenter(g, FONT_NUM, 14, 278, cy, buf, th->txt_main, 245, ALIGN_RIGHT);
        int cov_rx = 278 - pct_w - 5;

        if (s->airplane_mode) {
            int alx = 12;
            if (s->rep_state > 0) {
                gfx_status_repeater(g, alx, cy, s->rep_state == 1, th->txt_main, th->is_light);
                alx += 19;
            }
            gfx_status_airplane(g, (float)(alx + 6), (float)cy, RGB(245, 158, 11));
            gfx_text_vcenter(g, FONT_UI, 13, alx + 17, cy, "飞行模式", th->txt_sub, 245, ALIGN_LEFT);
        } else {
            gfx_status_signal(g, 12, cy, s->registered ? s->bars : 0, th->txt_main);
            int lx = 32;
            if (s->data_enabled && s->registered) {
                gfx_status_data_arrows(g, 29, cy, s->wan_up,
                                       s->tx_bps >= 512, s->rx_bps >= 512, th->txt_main);
                lx = 39;
            }
            int rat_f  = (!strcmp(rat_s, "无网")) ? FONT_UI : FONT_NUM;
            int rat_w  = gfx_text_width(rat_f, 13, rat_s);
            int roam_w = (s->registered && s->roaming) ? 19 : 0;
            int rep_w  = (s->rep_state > 0) ? 19 : 0;
            int cov_op_max = cov_rx - lx - rat_w - roam_w - rep_w - 10;
            if (cov_op_max < 48) cov_op_max = 48;
            if (cov_op_max > 168) cov_op_max = 168;
            int cov_op_sz = (gfx_text_width(FONT_UI, 13, clean_carrier(s)) > cov_op_max - 6) ? 12 : 13;
            utf8_fit_px(buf, sizeof(buf), clean_carrier(s), FONT_UI, cov_op_sz, cov_op_max);
            lx += gfx_text_vcenter(g, FONT_UI, cov_op_sz, lx, cy, buf, th->txt_main, 245, ALIGN_LEFT) + 5;
            if (s->registered && s->roaming) {
                lx += draw_roam_r(g, lx, cy) + 5;
            }
            if (s->rep_state > 0) {
                gfx_status_repeater(g, lx, cy, s->rep_state == 1, th->txt_main, th->is_light);
                lx += 19;
            }
            gfx_text_vcenter(g, rat_f, 13, lx, cy, rat_s, th->txt_sub, 240, ALIGN_LEFT);
        }

        /* Centered Date + Giant Oswald Clock */
        gfx_text_vcenter(g, FONT_UI, 13, 160, 52, date_s, th->txt_sub, 235, ALIGN_CENTER);
        gfx_text_base(g, FONT_NUM, 82, 160, 146, hm, th->txt_main, 255, ALIGN_CENTER);
    }

    /* Three Glowing Progress Rings (skip heavy trig math once scrolled above top edge during slide-up!) */
    if (278 + base_oy > 0) {
        int cpu_pct = s->cpu_pct;
        if (cpu_pct < 0) cpu_pct = 0;
        if (cpu_pct > 100) cpu_pct = 100;
        int bw_pct = calc_carrier_bw_pct(s);

        double m_gb = (double)s->month_bytes / (1024.0 * 1024.0 * 1024.0);
        int traf_pct = 0; /* The stock feed has no monthly quota. */
        if (traf_pct < 14) traf_pct = 14;
        if (traf_pct > 100) traf_pct = 100;
        int traf_warn = is_traffic_warn(s);

        float rcy = 220.0f;
        /* Ring 1: CPU Usage Fill */
        gfx_col_t cpu_rcol = (cpu_pct >= 85) ? th->bad : ((cpu_pct >= 60) ? th->warn : RGB(155, 123, 255));
        gfx_glow_ring(g, 64.0f, rcy, 30.0f, 4.5f, cpu_pct, cpu_rcol);
        if(p->cpu<0) strcpy(buf,"--"); else snprintf(buf,sizeof(buf),"%d%%",cpu_pct);
        gfx_text_vcenter(g, FONT_NUM, (cpu_pct >= 100) ? 15 : 17, 64, (int)rcy, buf, th->txt_main, 255, ALIGN_CENTER);
        gfx_text_vcenter(g, FONT_UI, 12, 64, 266, "CPU", th->txt_muted, 255, ALIGN_CENTER);

        /* Ring 2: Cellular RAT, Carrier-Bandwidth Progress Ring & Uppercase Band Combination */
        if (s->airplane_mode) {
            gfx_glow_ring(g, 160.0f, rcy, 30.0f, 4.5f, 100, RGB(245, 158, 11));
            gfx_text_vcenter(g, FONT_UI, 15, 160, (int)rcy, "飞行", RGB(245, 158, 11), 250, ALIGN_CENTER);
            gfx_text_vcenter(g, FONT_UI, 12, 160, 266, "射频已关", th->txt_muted, 255, ALIGN_CENTER);
        } else {
            if (bw_pct > 0 && strcmp(rat_s, "无网") != 0)
                gfx_glow_ring(g, 160.0f, rcy, 30.0f, 4.5f, bw_pct, RGB(45, 212, 191));
            else
                gfx_ring_arc(g, 160.0f, rcy, 30.0f, 4.5f, 0.0f, 360.0f,
                             th->is_light ? RGB(15, 23, 42) : RGB(255, 255, 255),
                             th->is_light ? 30 : 32);

            if (!strcmp(rat_s, "5G NSA")) {
                gfx_text_vcenter(g, FONT_NUM, 16, 160, (int)rcy - 6, "5G", th->txt_main, 255, ALIGN_CENTER);
                gfx_text_vcenter(g, FONT_NUM, 11, 160, (int)rcy + 10, "NSA", th->txt_sub, 245, ALIGN_CENTER);
            } else if (!strcmp(rat_s, "无网")) {
                gfx_text_vcenter(g, FONT_UI, 13, 160, (int)rcy, "无网", th->txt_muted, 240, ALIGN_CENTER);
            } else {
                gfx_text_vcenter(g, FONT_NUM, (strlen(rat_s) >= 3) ? 17 : 18, 160, (int)rcy,
                                 rat_s, th->txt_main, 255, ALIGN_CENTER);
            }

            char ring_band[96];
            fmt_cover_band_label(s, 1, ring_band, sizeof(ring_band));
            int b_sz = 12;
            if (gfx_text_width(FONT_UI, 12, ring_band) > 146) {
                b_sz = 11;
                if (gfx_text_width(FONT_UI, 11, ring_band) > 148)
                    fmt_cover_band_label(s, 0, ring_band, sizeof(ring_band));
            }
            utf8_fit_px(buf, sizeof(buf), ring_band, FONT_UI, b_sz, 148);
            gfx_text_vcenter(g, FONT_UI, b_sz, 160, 266, buf, th->txt_muted, 255, ALIGN_CENTER);
        }

        /* Ring 3: Monthly Traffic (Turns RED at warn_pct!) */
        char tv[16], tu[8];
        usage_parts(p->month,tv,sizeof(tv),tu,sizeof(tu));
        gfx_glow_ring(g, 256.0f, rcy, 30.0f, 4.5f, traf_pct, traf_warn ? th->bad : RGB(96, 165, 250));
        gfx_text_vcenter(g, FONT_NUM, 16, 256, (int)rcy - 5, tv,
                         traf_warn ? th->bad : th->txt_main, 255, ALIGN_CENTER);
        gfx_text_vcenter(g, FONT_UI, 11, 256, (int)rcy + 10, tu,
                         traf_warn ? th->bad : th->txt_sub, 255, ALIGN_CENTER);
        gfx_text_vcenter(g, FONT_UI, 12, 256, 266, "流量",
                         traf_warn ? th->bad : th->txt_muted, 255, ALIGN_CENTER);
    }

    /* 2x2 Bento Quick-Status Grid (Plan C: y=286..400, 4x 146x53 glass cards) */
    if (405 + base_oy > 0) {
        int card_w = 146, card_h = 53, card_r = 14;
        int x_l = 10, x_r = 164;
        int y_t = 286, y_b = 347;
        gfx_col_t accent_blue = th->is_light ? RGB(37, 99, 235) : RGB(96, 165, 250);

        /* Card 1 (Top-Left): Live Download Throughput */
        gfx_glass_card(g, x_l, y_t, card_w, card_h, card_r, 0);
        gfx_text_vcenter(g, FONT_UI, 11, x_l + 10, y_t + 15, "实时速率", th->txt_muted, 240, ALIGN_LEFT);
        if (s->airplane_mode) {
            gfx_text_vcenter(g, FONT_UI, 14, x_l + 10, y_t + 37, "飞行模式", th->txt_muted, 225, ALIGN_LEFT);
        } else if (!p->rate_known) {
            gfx_text_vcenter(g, FONT_NUM, 16, x_l + 10, y_t + 37, "--", th->txt_muted, 225, ALIGN_LEFT);
        } else {
            char rv[24], ru[16], spd[48];
            fmt_speed_parts(s->rx_bps, s->unit_mb_s, rv, sizeof(rv), ru, sizeof(ru));
            snprintf(spd, sizeof(spd), "%s %s", rv, ru);
            float ax = (float)(x_l + 14), ay = (float)(y_t + 37);
            gfx_line_aa(g, ax, ay - 5.2f, ax, ay + 4.8f, 1.55f, accent_blue, 250);
            gfx_line_aa(g, ax - 3.3f, ay + 1.5f, ax, ay + 5.0f, 1.55f, accent_blue, 250);
            gfx_line_aa(g, ax + 3.3f, ay + 1.5f, ax, ay + 5.0f, 1.55f, accent_blue, 250);
            int spd_sz = (gfx_text_width(FONT_NUM, 16, spd) > 114) ? 14 : 16;
            utf8_fit_px(buf, sizeof(buf), spd, FONT_NUM, spd_sz, 116);
            gfx_text_vcenter(g, FONT_NUM, spd_sz, x_l + 22, y_t + 37, buf, accent_blue, 255, ALIGN_LEFT);
        }

        /* Card 2 (Top-Right): Cellular RF & Bandwidth */
        gfx_glass_card(g, x_r, y_t, card_w, card_h, card_r, 0);
        const char *rf_title = s->airplane_mode ? "射频状态" :
                               (strstr(rat_s, "5G") ? "5G 射频" :
                               (strstr(rat_s, "4G") ? "4G 射频" : "蜂窝射频"));
        gfx_text_vcenter(g, FONT_UI, 11, x_r + 10, y_t + 15, rf_title, th->txt_muted, 240, ALIGN_LEFT);
        if (s->airplane_mode) {
            gfx_text_vcenter(g, FONT_UI, 14, x_r + 10, y_t + 37, "射频已关", th->txt_muted, 225, ALIGN_LEFT);
        } else if (!s->registered || s->rsrp >= 0) {
            gfx_text_vcenter(g, FONT_UI, 14, x_r + 10, y_t + 37, "无信号", th->txt_muted, 225, ALIGN_LEFT);
        } else {
            const char *rq_txt = (s->rsrp >= -85) ? "极佳" :
                                 ((s->rsrp >= -95) ? "良好" :
                                 ((s->rsrp >= -105) ? "一般" : "较弱"));
            gfx_col_t rq_col = (s->rsrp >= -95) ? th->ok : ((s->rsrp >= -105) ? th->warn : th->bad);
            int qw = gfx_text_width(FONT_UI, 11, rq_txt);
            gfx_text_vcenter(g, FONT_UI, 11, x_r + card_w - 10, y_t + 15, rq_txt, rq_col, 250, ALIGN_RIGHT);
            gfx_disc(g, (float)(x_r + card_w - 10 - qw - 7), (float)(y_t + 15), 2.8f, rq_col, 250);
            snprintf(buf, sizeof(buf), "%d dBm", s->rsrp);
            gfx_text_vcenter(g, FONT_NUM, 16, x_r + 10, y_t + 37, buf, th->txt_main, 255, ALIGN_LEFT);
            if (s->bw_mhz > 0) {
                snprintf(buf, sizeof(buf), "%dM", s->bw_mhz);
                gfx_text_vcenter(g, FONT_NUM, 12, x_r + card_w - 10, y_t + 38, buf, th->txt_muted, 235, ALIGN_RIGHT);
            }
        }

        /* Card 3 (Bottom-Left): Core Services (Live Mihomo + 3-Site Mesh) */
        gfx_glass_card(g, x_l, y_b, card_w, card_h, card_r, 0);
        gfx_text_vcenter(g, FONT_UI, 11, x_l + 10, y_b + 15, "核心服务", th->txt_muted, 240, ALIGN_LEFT);
        gfx_col_t m_dot = th->txt_muted;
        int m_alpha = 140;
        gfx_col_t m_txt = th->txt_sub;
        if (strstr(p->mihomo, "运行中")) {
            m_dot = th->ok; m_alpha = 250; m_txt = th->txt_main;
        } else if (strstr(p->mihomo, "异常") || strstr(p->mihomo, "需")) {
            m_dot = th->bad; m_alpha = 250; m_txt = th->txt_main;
        } else if (strstr(p->mihomo, "已停止")) {
            m_dot = th->txt_muted; m_alpha = 165; m_txt = th->txt_muted;
        }
        gfx_disc(g, (float)(x_l + 14), (float)(y_b + 37), 3.0f, m_dot, m_alpha);
        gfx_text_vcenter(g, FONT_UI, 13, x_l + 22, y_b + 37, "代理", m_txt, 250, ALIGN_LEFT);

        gfx_col_t k_dot = th->txt_muted;
        int k_alpha = 140;
        gfx_col_t k_txt = th->txt_sub;
        const char *k_lbl = "三地待查";
        if (strstr(p->mesh, "主备正常") || strstr(p->mesh, "WG 运行中")) {
            k_dot = th->ok; k_alpha = 250; k_txt = th->txt_main; k_lbl = "三地WG";
        } else if (strstr(p->mesh, "备用接管") || strstr(p->mesh, "TS 备路")) {
            k_dot = th->warn; k_alpha = 250; k_txt = th->txt_main; k_lbl = "三地TS";
        } else if (strstr(p->mesh, "需检查") || strstr(p->mesh, "异常")) {
            k_dot = th->bad; k_alpha = 250; k_txt = th->txt_main; k_lbl = "三地异常";
        } else if (strstr(p->mesh, "已停止")) {
            k_dot = th->txt_muted; k_alpha = 165; k_txt = th->txt_muted; k_lbl = "三地关";
        }
        gfx_disc(g, (float)(x_l + 70), (float)(y_b + 37), 3.0f, k_dot, k_alpha);
        utf8_fit_px(buf, sizeof(buf), k_lbl, FONT_UI, 13, 64);
        gfx_text_vcenter(g, FONT_UI, 13, x_l + 78, y_b + 37, buf, k_txt, 250, ALIGN_LEFT);

        /* Card 4 (Bottom-Right): Clients, Temperature & Power Mode */
        gfx_glass_card(g, x_r, y_b, card_w, card_h, card_r, 0);
        gfx_text_vcenter(g, FONT_UI, 11, x_r + 10, y_b + 15, "终端与机身", th->txt_muted, 240, ALIGN_LEFT);
        const char *pm_lbl = "电池供电";
        gfx_col_t pm_col = th->txt_muted;
        if (pkind == 3 || s->rev_chg_mode > 0) {
            pm_lbl = "反向供电";
            pm_col = th->is_light ? RGB(217, 119, 6) : RGB(245, 158, 11);
        } else if (pkind == 2) {
            pm_lbl = "旁路直供";
            pm_col = accent_blue;
        } else if (pkind == 1) {
            pm_lbl = "充电中";
            pm_col = th->ok;
        }
        gfx_text_vcenter(g, FONT_UI, 11, x_r + card_w - 10, y_b + 15, pm_lbl, pm_col, 245, ALIGN_RIGHT);

        char dev_line[48];
        if (p->clients >= 0 && p->temp > -50) {
            snprintf(dev_line, sizeof(dev_line), "%d 台在线 · %d°C", p->clients, p->temp);
        } else if (p->clients >= 0) {
            snprintf(dev_line, sizeof(dev_line), "%d 台在线 · --", p->clients);
        } else if (p->temp > -50) {
            snprintf(dev_line, sizeof(dev_line), "-- 在线 · %d°C", p->temp);
        } else {
            strcpy(dev_line, "读取中...");
        }
        int dev_sz = (gfx_text_width(FONT_UI, 13, dev_line) > 126) ? 12 : 13;
        utf8_fit_px(buf, sizeof(buf), dev_line, FONT_UI, dev_sz, 128);
        gfx_text_vcenter(g, FONT_UI, dev_sz, x_r + 10, y_b + 37, buf, th->txt_main, 255, ALIGN_LEFT);
    }

    /* Bottom Unlock Indicator: E5-style centered blue up-chevron + label + subtle home bar */
    gfx_col_t up_col = th->is_light ? RGB(37, 99, 235) : RGB(135, 174, 255);
    gfx_line_aa(g, 152.0f, 428.0f, 160.0f, 419.0f, 2.2f, up_col, 250);
    gfx_line_aa(g, 160.0f, 419.0f, 168.0f, 428.0f, 2.2f, up_col, 250);
    gfx_disc(g, 160.0f, 419.0f, 1.1f, up_col, 250);
    gfx_text_vcenter(g, FONT_UI, 11, 160, 446, "从下方向上滑动解锁", th->txt_muted, 235, ALIGN_CENTER);
    gfx_round_rect(g, 124, 462, 72, 3, 1, th->txt_muted, th->is_light ? 145 : 130, 0, 0);
    gfx_hit_add(g, 60, 412, 200, 66, ACT_EXIT_COVER, 0);
}

/* ============================================================================
 * PULL-DOWN STATUS BAR & NOTIFICATION CENTER (Disabled on Lockscreen)
 * ============================================================================ */
static void draw_pull_shade(gfx_ctx_t *g, ui_nav_t *nv, const u60_state_t *s,
                            uint32_t now_ms, const gfx_theme_t *th)
{
    char hm[16], date_s[40], buf[96];
    fmt_clock(hm, sizeof(hm), date_s, sizeof(date_s));
    int base_oy = g->oy;
    int vis_h = GFX_H + base_oy;
    if (vis_h <= 2) return;

    /* 0. Top Status Header inside Shade */
    int sb_lx = draw_main_statusbar(g, s, th);
    int clock_w = gfx_text_width(FONT_NUM, 16, hm);
    int date_x = 18 + clock_w;
    int date_max_w = sb_lx - date_x - 6;
    if (date_max_w >= 28) {
        utf8_fit_px(buf, sizeof(buf), date_s, FONT_UI, 11, date_max_w);
        gfx_text_vcenter(g, FONT_UI, 11, date_x, 14, buf, th->txt_muted, 225, ALIGN_LEFT);
    }

    /* 1. Top 5 Quick Action Buttons with Concise Titles: [数据] [飞行] [反充] [浅色/深色] [设置] (y=32, h=58) */
    gfx_col_t off_badge = th->is_light ? RGB(148, 163, 184) : RGB(71, 85, 105);
    int data_on   = (s->data_enabled && !s->airplane_mode);
    int data_busy = ms_before(now_ms, s->data_pend_until);
    gfx_glass_card(g, 10, 32, 56, 58, 14, data_on);
    if (data_busy) {
        gfx_round_rect(g, 24, 38, 28, 28, 8, RGB(37, 99, 235), 220, RGB(255, 255, 255), 35);
        gfx_spinner(g, 38.0f, 52.0f, 7.0f, 1.8f, now_ms, RGB(255, 255, 255));
    } else {
        gfx_icon_badge(g, 24, 38, 28, data_on ? RGB(37, 99, 235) : off_badge, ICON_DATA);
    }
    gfx_text_vcenter(g, FONT_UI, 11, 38, 78, "数据", data_on ? th->txt_main : th->txt_sub, 250, ALIGN_CENTER);
    gfx_hit_add(g, 10, 32, 56, 58, ACT_DATA_TOGGLE, 0);

    int air_busy = ms_before(now_ms, s->air_pend_until);
    gfx_glass_card(g, 71, 32, 56, 58, 14, s->airplane_mode);
    if (air_busy) {
        gfx_round_rect(g, 85, 38, 28, 28, 8, RGB(245, 158, 11), 225, RGB(255, 255, 255), 35);
        gfx_spinner(g, 99.0f, 52.0f, 7.0f, 1.8f, now_ms, RGB(255, 255, 255));
    } else {
        gfx_icon_badge(g, 85, 38, 28, s->airplane_mode ? RGB(245, 158, 11) : off_badge, ICON_AIRPLANE);
    }
    gfx_text_vcenter(g, FONT_UI, 11, 99, 78, "飞行", s->airplane_mode ? th->txt_main : th->txt_sub, 250, ALIGN_CENTER);
    gfx_hit_add(g, 71, 32, 56, 58, ACT_AIRPLANE_TOGGLE, 0);

    int rc_mode = (s->rev_chg_mode >= 0 && s->rev_chg_mode <= 2) ? s->rev_chg_mode : 0;
    int rc_busy = ms_before(now_ms, s->rev_chg_pend_until);
    gfx_col_t rc_col = (rc_mode == 2) ? RGB(245, 158, 11) :
                       ((rc_mode == 1) ? RGB(16, 185, 129) : off_badge);
    gfx_glass_card(g, 132, 32, 56, 58, 14, rc_mode > 0);
    if (rc_busy) {
        gfx_round_rect(g, 146, 38, 28, 28, 8, rc_col, 225, RGB(255, 255, 255), 35);
        gfx_spinner(g, 160.0f, 52.0f, 7.0f, 1.8f, now_ms, RGB(255, 255, 255));
    } else {
        gfx_icon_badge(g, 146, 38, 28, rc_col, ICON_REV_CHG);
        if (rc_mode > 0)
            gfx_disc(g, 181.0f, 39.0f, 2.5f, (rc_mode == 2) ? RGB(251, 191, 36) : RGB(52, 211, 153), 250);
    }
    gfx_text_vcenter(g, FONT_UI, 11, 160, 78, "反充", (rc_mode > 0) ? th->txt_main : th->txt_sub, 250, ALIGN_CENTER);
    gfx_hit_add(g, 132, 32, 56, 58, ACT_REV_CHG_CYCLE, 0);

    gfx_glass_card(g, 193, 32, 56, 58, 14, th->is_light);
    if (th->is_light) {
        gfx_col_t sun_bg = RGB(245, 158, 11);
        gfx_round_rect(g, 207, 38, 28, 28, 8, sun_bg, 235, RGB(255, 255, 255), 35);
        gfx_disc(g, 221.0f, 52.0f, 4.0f, RGB(255, 255, 255), 255);
        for (int ri = 0; ri < 8; ri++) {
            float a = (float)ri * ((float)M_PI / 4.0f);
            gfx_line_aa(g, 221.0f + cosf(a) * 5.8f, 52.0f + sinf(a) * 5.8f,
                        221.0f + cosf(a) * 8.0f, 52.0f + sinf(a) * 8.0f, 1.4f, RGB(255, 255, 255), 245);
        }
        gfx_text_vcenter(g, FONT_UI, 11, 221, 78, "浅色", th->txt_main, 250, ALIGN_CENTER);
    } else {
        gfx_col_t moon_bg = RGB(79, 70, 229);
        gfx_round_rect(g, 207, 38, 28, 28, 8, moon_bg, 235, RGB(255, 255, 255), 35);
        gfx_disc(g, 220.2f, 52.0f, 6.8f, RGB(255, 255, 255), 250);
        gfx_disc(g, 223.6f, 49.4f, 5.6f, moon_bg, 255);
        gfx_text_vcenter(g, FONT_UI, 11, 221, 78, "深色", th->txt_main, 250, ALIGN_CENTER);
    }
    gfx_hit_add(g, 193, 32, 56, 58, ACT_SHADE_THEME_TOGGLE, 0);

    gfx_glass_card(g, 254, 32, 56, 58, 14, nv->subpage == SUB_SETTINGS);
    gfx_icon_badge(g, 268, 38, 28, RGB(99, 102, 241), ICON_GEAR);
    gfx_text_vcenter(g, FONT_UI, 11, 282, 78, "设置", th->txt_main, 250, ALIGN_CENTER);
    gfx_hit_add(g, 254, 32, 56, 58, ACT_SHADE_OPEN_SETTINGS, 0);

    /* 2. Draggable Brightness Slider Card (y=98, h=46) */
    gfx_glass_card(g, 10, 98, 300, 46, 15, 0);
    /* Crisp Sun Icon on Left */
    gfx_ring_arc(g, 28.0f, 121.0f, 4.2f, 1.5f, 0.0f, 360.0f, RGB(251, 191, 36), 250);
    for (int i = 0; i < 8; i++) {
        float a = (float)i * ((float)M_PI / 4.0f);
        gfx_line_aa(g, 28.0f + cosf(a) * 5.8f, 121.0f + sinf(a) * 5.8f,
                    28.0f + cosf(a) * 7.8f, 121.0f + sinf(a) * 7.8f, 1.35f, RGB(251, 191, 36), 245);
    }
    int br = s->brightness;
    if (br < 5) br = 5;
    if (br > 100) br = 100;
    int sl_x = 46, sl_w = 210, sl_y = 115, sl_h = 12;
    gfx_round_rect(g, sl_x, sl_y, sl_w, sl_h, 6,
                   th->is_light ? RGB(15, 23, 42) : RGB(255, 255, 255),
                   th->is_light ? 30 : 38, 0, 0);
    int fw = ((br - 5) * sl_w) / 95;
    if (fw < 12) fw = 12;
    if (fw > sl_w) fw = sl_w;
    gfx_round_rect(g, sl_x, sl_y, fw, sl_h, 6,
                   th->is_light ? RGB(37, 99, 235) : RGB(96, 165, 250), 245, 0, 0);
    float kx = (float)sl_x + ((float)(br - 5) * (float)sl_w) / 95.0f;
    gfx_disc(g, kx, 121.8f, 9.0f, RGB(0, 0, 0), th->is_light ? 72 : 55);
    gfx_disc(g, kx, 121.0f, 8.2f, RGB(255, 255, 255), 255);
    if (th->is_light) {
        gfx_ring_arc(g, kx, 121.0f, 8.3f, 1.1f, 0.0f, 360.0f, RGB(148, 163, 184), 165);
    }
    snprintf(buf, sizeof(buf), "%d%%", br);
    gfx_text_vcenter(g, FONT_NUM, 13, 298, 121, buf, th->txt_main, 250, ALIGN_RIGHT);
    gfx_hit_add(g, 10, 96, 300, 50, ACT_SHADE_BRIGHT, 0);

    /* 5.15 actions are rendered and routed by the adapter, without access to SMS. */

    /* 5. Bottom Close Grabber Handle (y=456..478) */
    gfx_set_clip(g, 0, 0, GFX_W, vis_h);
    gfx_round_rect(g, 132, 466, 56, 5, 2, th->txt_sub, 175, 0, 0);
    gfx_hit_add(g, 80, 452, 160, 28, ACT_CLOSE_SHADE, 0);
}

