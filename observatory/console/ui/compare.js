'use strict';
// Shared verbatim by the desktop and the authenticated overview. No event
// times, sample counts or durations are inferred from a coarse path bin.
const U60Compare=(()=>{
  const spans=[1,6,24,48];
  const int=n=>Number.isSafeInteger(n)&&n>=0;
  const full=c=>c==='w'||c==='t';
  function glyph(b){
    switch(b?.type){
      case 'wg':return b.part?'W':'w';
      case 'ts':return b.part?'T':'t';
      case 'gap':return 'g';
      case 'empty':return '-';
      default:return '?';
    }
  }
  function read(w){
    const h=w?.hours,t=w?.last;
    if(!spans.includes(h)||!int(t)||t<h*3600-60||t>253402214399||!int(w.minutes)||!w.minutes||w.minutes>60*h||
      !Array.isArray(w.rows)||w.rows.length!==3)return null;
    const stop=t-t%60+60,from=stop-h*3600,half=h*1800,step=h*60,mid=from+half;
    const rows=[];
    for(let j=0;j<3;j++){
      const z=w.rows[j],b=z?.bins;
      if(z?.site!==j+3||z.as_of!==t||typeof b!=='string'||b.length!==60||!/^[wtWTg-]+$/.test(b))return null;
      // Reject physically impossible coverage before comparing. Uppercase
      // denotes partial evidence, not a definite primary / standby interval.
      const low=[...b].reduce((n,c)=>n+(full(c)?h:c==='-'?0:1),0);
      if(low>w.minutes||[...b].filter(c=>c!=='-').length*h<w.minutes)return null;
      let before=0,after=0,both=0,pairs=0,changed=null;
      // Always exclude the live final bin AND its earlier counterpart. The
      // other 29 pairs use exactly equal offsets within the two half-windows.
      for(let i=0;i<29;i++){
        const a=b[i],q=b[i+30];
        if(!full(a)||!full(q))continue;
        pairs++;
        if(a==='t')before++;
        if(q==='t')after++;
        if(a==='t'&&q==='t')both++;
        if(a!==q)changed={i,at:from+i*step,later:mid+i*step,backup:q==='t'?'after':'before'};
      }
      rows.push({site:z.site,pairs,before,after,both,changed,skipped:29-pairs});
    }
    return {h,from,mid,step,last:t,rows};
  }
  function desktop(m){
    if(!m||m.invalid||!m.archived||m.to-m.last>25||m.to<m.last||
        Math.floor(m.to/60)!==Math.floor(m.last/60)||!Array.isArray(m.sites))return null;
    const rows=m.sites.map(z=>({site:z.site,bins:z.bins.map(glyph).join(''),as_of:m.last}));
    return read({hours:m.hour,last:m.last,minutes:m.available,rows});
  }
  const pad=n=>String(n).padStart(2,'0');
  function time(t){
    const d=new Date((t+28800)*1000);
    return pad(d.getUTCMonth()+1)+'/'+pad(d.getUTCDate())+' '+pad(d.getUTCHours())+':'+pad(d.getUTCMinutes());
  }
  function describe(r){
    if(!r.pairs)return '缺少成对记录';
    const d=r.after-r.before;
    return d===0?(r.both===r.before?'格数相同':'格数相同，位置有变'):(d>0?'多 ':'少 ')+Math.abs(d)+' 格';
  }
  function paint(box,v,doc=document){
    const el=(tag,css,value)=>{
      const x=doc.createElement(tag);
      if(css)x.className=css;
      if(value!==undefined)x.textContent=value;
      return x;
    };
    box.replaceChildren();box.classList.add('u8-compare');
    box.setAttribute('aria-label','前后时段对照');
    if(!v){box.append(el('p','u8-muted','等待对齐的分钟记录，暂不比较。'));return;}
    const duration=v.h===1?'30 分钟':v.h/2+' 小时',top=el('div','u8-top');
    top.append(el('strong',null,'前后时段对照'),el('span',null,'每段 '+duration+' · 每格 '+v.h+' 分钟'));
    box.append(top);
    const cols=el('div','u8-columns');
    for(const r of v.rows){
      const row=el('div','u8-station');
      row.dataset.station=String(r.site);
      const label=el('div','u8-top');
      label.append(el('b',null,r.site+'.1'),el('span',null,'可比 '+r.pairs+' / 29 对'));
      const marks=el('div','u8-marks');
      if(r.pairs){
        marks.append(el('span',null,'含备用'),el('b',null,r.before+' → '+r.after+' 格'));
      }
      marks.append(el('span','u8-note',describe(r)));
      row.append(label,marks);cols.append(row);
    }
    box.append(cols);
    box.append(el('p','u8-muted','前段从 '+time(v.from)+' 开始，后段从 '+time(v.mid)+' 开始。按相同位置配对，跳过末格所在的一对及记录不全的格。含备用只表示格内观测到过备用路径，不能据此推算中断时长。'));
  }
  return {read,desktop,paint,glyph,describe,time};
})();
if(typeof module!=='undefined')module.exports=U60Compare;
