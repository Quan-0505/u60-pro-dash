/* Synthetic rendering and ABI checks for qemu-aarch64. Never reads a device. */
#include "frame.h"
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
int main(void){
    Frame p={.battery=79,.brightness=82,.charging=1,.external=1,.data_on=1,
      .online=1,.bars=4,.registered=1,.rsrp=-88,.sinr10=162,.bandwidth=100,
      .clients=3,.temp=35,.rate_known=1,.wifi_ready=1,.cpu=19,.wifi5=1,
      .carrier="中国移动",.ssid="U60 Pro",.today="1.84 GB",.month="32.6 GB",
      .power="正在充电",.radio="n41  ·  100 MHz",.detail="5G SA  ·  已连接",
      .rat="5G SA",.band="n41",.wifiband="5 GHz"};
    static uint8_t rgb[320*480*3];
    static uint16_t packed[320*480];
    if(!u60_render(&p,sizeof(p)-1,rgb,sizeof(rgb)))return 1;
    if(!u60_render(&p,sizeof(p),rgb,sizeof(rgb)-1))return 2;
    if(!u60_render_rgb565(&p,sizeof(p),packed,320*480-1))return 4;
    if(!u60_render_rgb565(&p,sizeof(p)-1,packed,320*480))return 5;
    if(!u60_render_rgb565(&p,sizeof(p),NULL,320*480))return 6;
    p.page=7;
    if(!u60_render(&p,sizeof(p),rgb,sizeof(rgb)))return 3;
    p.page=0;
    for (int i=0;i<48;i++) {
        p.rx[i]=28000+(i*991%19000)+(i%12)*4800;
        p.tx[i]=500+(i*117%1700)+(i%8)*970;
    }
    p.rx[47]=86400;p.tx[47]=7800;
    for(int t=0;t<4;t++)for(int page=0;page<7;page++){
        p.theme=t;p.page=page;
        int e=u60_render(&p,sizeof(p),rgb,sizeof(rgb));
        if(e){fprintf(stderr,"render error %d\n",e);return 10;}
        if(u60_render_rgb565(&p,sizeof(p),packed,320*480))return 12;
        for(size_t i=0;i<320*480;i++){
            uint16_t v=(uint16_t)((rgb[3*i]>>3)<<11 | (rgb[3*i+1]>>2)<<5 | rgb[3*i+2]>>3);
            if(v!=packed[i]){
                fprintf(stderr,"RGB565 mismatch at %d/%d pixel %zu\n",t,page,i);
                return 13;
            }
        }
        char path[42]; snprintf(path,sizeof(path),"scene-%d-%d.rgb",t,page);
        FILE *f=fopen(path,"wb");if(!f||fwrite(rgb,sizeof(rgb),1,f)!=1||fclose(f))return 11;
    }
    puts("28 RGB/RGB565 scenes + 6 rejected malformed requests");
    return 0;
}
