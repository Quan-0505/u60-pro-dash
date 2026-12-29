/* SPDX-License-Identifier: GPL-3.0-or-later
 * Display-only bridge from the existing 5.15 screen to the 7.3.9 drawing routines.
 * One caller, on the UI thread. No device IO, login, modem commands or settings.
 */
#include "frame.h"
#include "drawing.inc"

static void usage_parts(const char *value,char *n,size_t nl,char *u,size_t ul) {
    const char *sp=strchr(value,' ');
    if (!sp || sp==value || (size_t)(sp-value)>=nl) { snprintf(n,nl,"--"); *u=0; return; }
    snprintf(n,nl,"%.*s",(int)(sp-value),value);
    snprintf(u,ul,"%.5s",sp+1);
}
#include "home.inc"
#include "radio.inc"
#include "cover.inc"

static void line(gfx_ctx_t *g,const gfx_theme_t *t,int y,int icon,gfx_col_t color,
                 const char *title,const char *caption) {
    char text[128];
    gfx_glass_card(g,10,y,300,64,16,0);
    gfx_icon_badge(g,22,y+15,34,color,icon);
    utf8_fit_px(text,sizeof(text),title,FONT_UI,15,208);
    gfx_text_vcenter(g,FONT_UI,15,68,y+21,text,t->txt_main,255,ALIGN_LEFT);
    utf8_fit_px(text,sizeof(text),caption,FONT_UI,12,212);
    gfx_text_vcenter(g,FONT_UI,12,68,y+43,text,t->txt_muted,245,ALIGN_LEFT);
    gfx_text_vcenter(g,FONT_UI,19,294,y+31,"›",t->txt_muted,245,ALIGN_RIGHT);
}
#define BLUE RGB(59,130,246)
#define TEAL RGB(16,174,160)
#define GOLD RGB(223,151,65)
#define VIOLET RGB(130,98,231)

static void wifi(gfx_ctx_t *g,const gfx_theme_t *t,const Frame *p) {
    char b[112];
    gfx_text_vcenter(g,FONT_UI,19,14,47,"Wi-Fi",t->txt_main,255,ALIGN_LEFT);
    gfx_glass_card(g,174,35,136,24,12,0);
    gfx_text_vcenter(g,FONT_UI,11,242,47,p->wifi_ready?p->wifiband:"热点信息",t->txt_main,245,ALIGN_CENTER);
    gfx_glass_card(g,10,66,300,148,16,0);
    gfx_text_vcenter(g,FONT_UI,12,22,86,"扫码连接",t->txt_sub,240,ALIGN_LEFT);
    /* The QR image itself belongs to the 5.15 Slint model. Never copy a key here. */
    if (!p->wifi_ready) gfx_text_vcenter(g,FONT_UI,12,71,151,"暂不可用",t->txt_muted,255,ALIGN_CENTER);
    utf8_fit_px(b,sizeof(b),p->wifi_ready?p->ssid:"Wi-Fi 设置",FONT_UI,16,162);
    gfx_text_vcenter(g,FONT_UI,16,136,117,b,t->txt_main,255,ALIGN_LEFT);
    gfx_text_vcenter(g,FONT_UI,13,136,146,p->wifi_ready?"••••••••":"查看配置",t->txt_sub,245,ALIGN_LEFT);
    gfx_text_vcenter(g,FONT_UI,12,136,175,p->split?"切换频段 ›":"热点管理 ›",t->txt_sub,245,ALIGN_LEFT);
    snprintf(b,sizeof(b),"%s",p->clients<0?"正在读取终端":"查看在线设备");
    if (p->clients>=0) snprintf(b,sizeof(b),"当前连接 %d 台",p->clients);
    line(g,t,222,ICON_CHIP,BLUE,"接入终端",b);
    line(g,t,294,ICON_GEAR,TEAL,"无线设置","2.4 GHz  /  5 GHz");
    line(g,t,366,ICON_REPEATER,VIOLET,"访客网络","访客热点与访问设置");
}

static void bento_action(gfx_ctx_t *g,const gfx_theme_t *t,int x,int y,int w,int icon,
                         gfx_col_t color,const char *title,const char *caption) {
    char text[64];
    gfx_glass_card(g,x,y,w,64,16,0);
    gfx_icon_badge(g,x+10,y+16,32,color,icon);
    utf8_fit_px(text,sizeof(text),title,FONT_UI,14,w-54);
    gfx_text_vcenter(g,FONT_UI,14,x+48,y+22,text,t->txt_main,255,ALIGN_LEFT);
    utf8_fit_px(text,sizeof(text),caption,FONT_UI,11,w-52);
    gfx_text_vcenter(g,FONT_UI,11,x+48,y+43,text,t->txt_muted,242,ALIGN_LEFT);
}

static void shade(const Frame *p,gfx_ctx_t *g,const gfx_theme_t *t,ui_nav_t *nav,u60_state_t *s) {
    draw_pull_shade(g,nav,s,0,t);
    gfx_text_vcenter(g,FONT_UI,14,14,165,"服务与外观",t->txt_main,255,ALIGN_LEFT);
    line(g,t,185,ICON_TOOLS,VIOLET,"Mihomo 代理",
         p->mihomo[0]?p->mihomo:"代理组 · 节点与策略切换");
    line(g,t,253,ICON_DATA,TEAL,"三地互联",
         p->mesh[0]?p->mesh:"WG 主路 · TS 备用巡检");
    line(g,t,321,ICON_SUN,BLUE,"壁纸与外观",t->name);
    bento_action(g,t,10,389,146,ICON_GEAR,BLUE,"全部设置","网络与系统 ›");
    bento_action(g,t,164,389,146,ICON_CHIP,GOLD,"经典界面","5.15 旧版 ›");
}

/* Caller supplies complete, size-checked UTF-8 records, never an arbitrary JSON object. */
static int u60_render_core(const Frame *p,size_t n,gfx_ctx_t **out_g) {
    static gfx_ctx_t g;
    static u60_state_t s;
    static ui_nav_t nv;
    static int ready;
    if(!p||!out_g||n!=sizeof(Frame)||p->page<0||p->page>6||
       p->theme<0||p->theme>3||p->battery<0||p->battery>100)return -1;
#define TERM(x) if(p->x[sizeof(p->x)-1]) return -2
    TERM(carrier);TERM(ssid);TERM(today);TERM(month);TERM(power);TERM(radio);
    TERM(detail);TERM(mihomo);TERM(mesh);TERM(rat);TERM(band);TERM(wifiband);
#undef TERM
    if(!ready){if(gfx_fonts_init()!=0)return -3;ready=1;}
    memset(&s,0,sizeof(s));memset(&nv,0,sizeof(nv));
    s.theme_idx=p->theme;s.bat_pct=p->battery;s.show_bat_pct=1;s.brightness=p->brightness;
    s.charging=p->charging;s.plugged=p->external;s.chg_suspend=p->bypass;
    s.data_enabled=p->data_on;s.wan_up=p->online;s.airplane_mode=p->airplane;
    s.registered=p->registered;s.bars=p->bars;s.rsrp=p->rsrp;s.sinr=p->sinr10/10.0;
    s.bw_mhz=p->bandwidth;s.temp_bat=p->temp;s.cpu_pct=p->cpu;
    s.hst_mode=p->hst;s.roaming=p->roaming;s.rev_chg_mode=p->rev_chg;
    s.otg_out=(p->rev_chg>0)?1:0;
    if(p->sim_slot==1){s.has_internal_sim=1;strcpy(s.current_sim,"external");}
    else if(p->sim_slot==2){s.has_internal_sim=1;strcpy(s.current_sim,"internal");}
    s.unit_mb_s=0;s.wf_en[p->wifi5?1:0]=p->wifi_ready;
    strcpy(s.sim_state,"unknown");
    snprintf(s.rat,sizeof(s.rat),"%.15s",p->rat);
    snprintf(s.operator_zh,sizeof(s.operator_zh),"%.63s",p->carrier);
    snprintf(s.operator_short,sizeof(s.operator_short),"%.63s",p->carrier);
    snprintf(s.band,sizeof(s.band),"%.31s",p->band);
    if(p->ca_cnt>=2 && p->band[0]){
        const char *bp=p->band;
        while(*bp && s.carrier_n<MAX_CARRIERS){
            while(*bp=='+'||*bp==' ')bp++;
            if(!*bp)break;
            size_t ti=0;
            u60_carrier_t *c=&s.carriers[s.carrier_n];
            while(*bp && *bp!='+' && *bp!=' ' && ti+1<sizeof(c->band)) c->band[ti++]=*bp++;
            c->band[ti]=0;
            while(*bp && *bp!='+')bp++;
            if(ti>0){
                strcpy(c->rat,(c->band[0]=='n'||c->band[0]=='N')?"NR":"LTE");
                s.carrier_n++;
            }
        }
    }
    snprintf(s.power_mode,sizeof(s.power_mode),"%s",
             p->rev_chg?"otg":(p->bypass?"direct":(p->charging?"charging":"battery")));
    for(int i=0;i<HIST_LEN;i++) { s.rx_hist[i]=p->rx[i];s.tx_hist[i]=p->tx[i]; }
    s.rx_bps=1000L*p->rx[HIST_LEN-1];s.tx_bps=1000L*p->tx[HIST_LEN-1];
    const gfx_theme_t *t=gfx_get_theme(s.theme_idx);
    gfx_begin(&g);gfx_draw_wallpaper(&g,s.theme_idx);
    if(p->page==5){
        /* Pure 7.3.9 ambient wallpaper for subpages and modal sheets */
    } else if(p->page==6){
        draw_main_statusbar(&g,&s,t);
    } else if(p->page==3)draw_cover_screen(p,&g,&nv,&s,0,t);
    else if(p->page==4)shade(p,&g,t,&nv,&s);
    else {
        draw_main_statusbar(&g,&s,t);
        gfx_set_clip(&g,0,28,GFX_W,434);
        if(p->page==1)draw_page_home(p,&g,&s,t);
        else if(p->page==2)wifi(&g,t,p);
        else {
            draw_page_network(p,&g,&s,&nv,0,t);
            line(&g,t,216,ICON_CHIP,BLUE,"服务小区",p->radio);
            line(&g,t,288,ICON_DATA,TEAL,"移动网络",p->detail);
            line(&g,t,360,ICON_TOOLS,VIOLET,"三地互联",
                 p->mesh[0]?p->mesh:"路径、探测与切换状态");
        }
        gfx_reset_clip(&g);draw_page_dots(&g,p->page,t);
    }
    *out_g=&g;
    return 0;
}

int u60_render_rgb565(const Frame *p,size_t n,uint16_t *dst,size_t pixels) {
    gfx_ctx_t *g=NULL;
    if(!dst||pixels!=(size_t)(GFX_W*GFX_H))return -1;
    int rc=u60_render_core(p,n,&g);
    if(rc!=0)return rc;
    memcpy(dst,g->buf,(size_t)(GFX_W*GFX_H)*sizeof(uint16_t));
    return 0;
}

int u60_render(const Frame *p,size_t n,uint8_t *dst,size_t cap) {
    gfx_ctx_t *g=NULL;
    if(!dst||cap!=(size_t)(GFX_W*GFX_H*3))return -1;
    int rc=u60_render_core(p,n,&g);
    if(rc!=0)return rc;
    for(int i=0;i<GFX_W*GFX_H;i++){
        unsigned v=g->buf[i];
        dst[3*i]=((v>>11)*255+15)/31;
        dst[3*i+1]=(((v>>5)&63)*255+31)/63;
        dst[3*i+2]=((v&31)*255+15)/31;
    }
    return 0;
}
