//! Presentation-only. A home badge combines verified site records, never daemon status.
//! Screen and console read the same immutable frame independently.
use serde_json::Value;
use std::time::{Duration, Instant};
#[derive(Default)]
pub struct Cache {
    pub enabled: bool,
    read: Option<Instant>,
    value: Option<Value>,
    logged: bool,
}
impl Cache {
    pub fn update(&mut self, visible: bool) {
        if !self.enabled || !visible {
            self.value = None;
            self.read = None;
            return;
        }
        if self
            .read
            .is_some_and(|v| v.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        self.read = Some(Instant::now());
        self.value = crate::view::live(false);
        if self.value.is_some() && !self.logged {
            eprintln!("M5: accepted screen projection v1 after local authentication");
            self.logged = true;
        }
    }
    pub fn refresh(&mut self) {
        self.read = None;
    }
    pub fn value(&self) -> Option<&Value> {
        self.value.as_ref().filter(|_| {
            self.read
                .is_some_and(|v| v.elapsed() < Duration::from_millis(1500))
        })
    }
}
pub struct Panel {
    pub title: &'static str,
    pub sub: String,
    pub stamp: String,
    pub ok: bool,
    pub rows: Vec<(String, String)>,
    pub note: String,
}
fn time(t: &Value) -> String {
    if let Some(v) = t.as_u64() {
        let s = (v % 86400 + 8 * 3600) % 86400;
        format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        "—".to_owned()
    }
}
pub fn badge(d: Option<&Value>) -> (&'static str, &'static str) {
    let Some(s) = d
        .and_then(|v| v["sites"].as_array())
        .filter(|s| s.len() == 3)
    else {
        return ("待更新", "unknown");
    };
    if s.iter().all(|a| a["status"] == "primary") {
        ("主备正常", "on")
    } else if s.iter().all(|a| a["current"] == true) && s.iter().any(|a| a["status"] == "backup") {
        ("备用接管", "attention")
    } else if s.iter().any(|a| {
        matches!(
            a["status"].as_str(),
            Some("stale" | "unverified" | "standby_unknown")
        )
    }) {
        ("待核验", "unknown")
    } else {
        ("需检查", "attention")
    }
}
fn recent(v:&Value)->Option<String>{
    let review=&v["review"];
    let end=review["as_of"].as_u64()?;
    let start=review["since"].as_u64()?;
    if v["protected"]!=true||v["sampled"]["core"]!=end||start>end||end-start>=48*3600{return None}
    let secs=end-start;
    let span=match secs{
        0..=59=>"不足 1 分".to_owned(),
        60..=3599=>format!("{} 分",secs/60),
        _=>format!("{} 时 {:02} 分",secs/3600,(secs/60)%60)
    };
    let change=if review["last"].is_null(){
        "48 小时内暂无已核实切换".to_owned()
    }else{
        let t=review["last"].as_u64()?;
        let site=review["site"].as_u64()?;
        if t>start||!(3..=5).contains(&site)||end-t>=48*3600{return None}
        let day=match (end.checked_add(28800)?/86400)-(t.checked_add(28800)?/86400){
            0=>"今天",1=>"昨天",2=>"前天",_=>return None
        };
        let to=match review["to"].as_u64()?{1=>"回主",2=>"转备",_=>return None};
        format!("最近 {site}.1 {to}  {day} {}",time(&review["last"]))
    };
    Some(format!("{change}\n三地路径连续观测 {span} 未变"))
}
pub fn panel(d: Option<&Value>) -> Panel {
    let Some(v) = d else {
        return Panel {
            title: "等待新读数",
            sub: "本机状态暂不可读".into(),
            stamp: "M7   ·   只读".into(),
            ok: false,
            rows: vec![
                ("接入与三地".into(), "尚未核验".into()),
                ("代理采集".into(), "尚未核验".into()),
            ],
            note: "当前没有有效快照，请稍后刷新。".into(),
        };
    };
    let sample = &v["sampled"];
    let mut rows = Vec::with_capacity(6);
    let mut backup = 0;
    let mut online = 0;
    for i in 0..3 {
        let a = &v["sites"][i];
        let path = match a["path"].as_str() {
            Some("wg") => "WG",
            Some("ts") => "TS",
            _ => "—",
        };
        let level = match a["status"].as_str() {
            Some("primary") => "主备正常",
            Some("backup") => {
                backup += 1;
                "备用接管"
            }
            Some("both_failed") => "主备探测失败",
            Some("probe_failed") => "当前探测失败",
            Some("standby_failed") => "备用探测失败",
            Some("standby_unknown") => "备用待查",
            Some("stale") => "等待新样本",
            Some("guard") => "保护未核实",
            _ => "路径待查",
        };
        if a["current"] == true {
            online += 1
        }
        rows.push((format!("{}.1  ·  {path}", i + 3), level.into()));
    }
    let wan = match v["access"].as_str() {
        Some("ok") => "正常",
        Some("bad") => "异常",
        _ => "未知",
    };
    let dns = match v["dns"].as_str() {
        Some("ok") => "已监听",
        Some("bad") => "未监听",
        _ => "未知",
    };
    let capture = match v["capture"].as_str() {
        Some("complete") => "五项读全",
        Some("recovered") => "补读后完整",
        Some("partial") => "未读全",
        Some("expired") => "已过期",
        Some("invalid") => "待核验",
        _ => "暂无读数",
    };
    rows.push(("接入 / DNS".into(), format!("{wan} · {dns}")));
    rows.push(("代理采集".into(), capture.into()));
    let checked = v["protected"] == true;
    let title = if sample["routes"].is_null() {
        "路径读数过期"
    } else if !checked {
        "保护待核验"
    } else if online < 3 {
        "三地路径待核验"
    } else if backup > 0 {
        "正在使用备用"
    } else if badge(d).1 == "on" {
        "三地主备正常"
    } else {
        "主路正常 · 备用待查"
    };
    let protected = if checked {
        "9 条保护已核验"
    } else {
        "保护未确认"
    };
    let sub = format!("当前探测 {online}/3  ·  {protected}");
    let stamp = format!(
        "M7   ·   路径 {}   /   采集 {}",
        time(&sample["routes"]),
        time(&sample["proxy"])
    );
    Panel {
        title,
        stamp,
        sub,
        ok: online == 3 && checked,
        rows,
        note: recent(v).unwrap_or_else(||"线路回顾待核验\nWG 主线 · TS 备用".to_owned()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn review_never_guesses(){
        let mut v=json!({"protected":true,"sampled":{"core":172800},"review":{"as_of":172800,"since":169119,"last":143996,"site":4,"to":2}});
        assert_eq!(recent(&v).unwrap(),"最近 4.1 转备  昨天 23:59:56\n三地路径连续观测 1 时 01 分 未变");
        v["review"]["since"]=json!(143950);assert!(recent(&v).is_none());
        v["review"]["last"]=Value::Null;assert!(recent(&v).unwrap().starts_with("48 小时内暂无"));
        v["protected"]=json!(false);assert!(recent(&v).is_none());
    }
    #[test]
    fn fail_closed() {
        let x = panel(None);
        assert!(!x.ok);
        assert_eq!(x.title, "等待新读数");
        let mut c = Cache {
            enabled: true,
            read: Some(Instant::now()),
            value: Some(json!({"schema":5})),
            logged: true,
        };
        c.update(false);
        assert!(c.value().is_none());
    }
    #[test]
    fn failover_and_stale_are_different() {
        let primary = json!({"current":true,"status":"primary","path":"wg"});
        let mut d = json!({"protected":true,"sites":[primary,primary,primary],"capture":"complete","sampled":{"routes":100}});
        assert_eq!(panel(Some(&d)).title, "三地主备正常");
        d["sites"][1] = json!({"current":true,"status":"backup","path":"ts"});
        assert_eq!(panel(Some(&d)).rows[1].1, "备用接管");
        assert_eq!(badge(Some(&d)).1, "attention");
        d["sites"][0] = json!({"current":false,"status":"stale"});
        assert!(!panel(Some(&d)).ok);
        assert_eq!(badge(Some(&d)).1, "unknown");
    }
}
