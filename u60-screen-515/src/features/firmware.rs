use super::{Data, Error, Guard, Page, Plan, Result, data, ensure, reads};
use crate::agent::CAPABILITIES;
use adapter_firmware::{Access, Capability, CapabilitySet, Decision, Reading, Reason};
use serde_json::json;

pub(super) fn decision(source: CapabilitySet, id: &str, readings: &Data) -> Decision {
    source.resolve(id, |key| match readings.get(key) {
        Some(Ok(value)) => Reading::Value(value),
        Some(Err(Error::Unsupported)) => Reading::Unsupported,
        _ => Reading::Missing,
    })
}

pub(super) fn fallback(source: CapabilitySet, id: &str, reason: Reason, readings: &Data) -> Page {
    let mut page = Page::default();
    if !source.uses_agent() {
        page.content = Error::Unsupported.message().into();
        return page;
    }
    match (id, reason) {
        ("upnp" | "qos", Reason::Unsupported) => {
            page.row("功能状态", &json!("当前 5.15 固件未开放此开关"));
            page.note = if id == "upnp" {
                "当前固件未开放 UPnP 管理开关，如需端口转发请前往「端口转发」页面配置。"
            } else {
                "当前固件未开放 QoS 开关；可在「移动网络模式」中查看可用策略。"
            }
            .into();
        }
        ("domain", Reason::Unsupported) => {
            page.content = "当前 5.15 原厂固件未开放域名过滤接口。".into();
        }
        ("stc", Reason::Unsupported) => {
            page.content =
                "当前 5.15 原厂固件未提供 STC 智能选网接口（该功能仅 7.3.9 固件支持）。".into();
        }
        (_, Reason::Unsupported) => page.content = Error::Unsupported.message().into(),
        (_, Reason::Missing) => {
            let error = readings.values().find_map(|v| v.as_ref().err());
            page.content = error.unwrap_or(&Error::Unavailable).message().into();
        }
        (_, Reason::Invalid) => page.content = Error::InvalidResponse.message().into(),
    }
    page
}

pub(super) fn apply(id: &str, decision: Decision, page: &mut Page) {
    if id == "vpn" && decision.allows_agent() {
        page.fields.retain(|field| decision.vpn_field(&field.key));
        if decision.sip_only() {
            page.note = "当前固件仅开放 SIP ALG 开关，隧道穿透由内核默认转发处理。".into();
        }
    }
    if decision.access == Access::Simulated {
        for action in &mut page.actions {
            action.enabled = false;
        }
    } else if matches!(decision.access, Access::ReadOnly | Access::Catalog) {
        page.fields.clear();
        page.actions.clear();
    }
}

pub(super) fn plan(id: &str, action: &str, page: &Page, readings: &Data) -> Result<Plan> {
    let current = decision(CAPABILITIES, id, readings);
    ensure!(
        current.allows_agent(),
        "{}",
        crate::i18n::tr("此操作当前不可用。")
    );
    if id == "vpn" {
        ensure!(
            page.fields.iter().all(|f| current.vpn_field(&f.key)),
            "{}",
            crate::i18n::tr("操作已变化，请刷新。")
        );
    }
    if id == "charge" {
        ensure!(
            page.field("power_mode").is_ok() == crate::power_ext::has_ext(readings),
            "{}",
            crate::i18n::tr("操作已变化，请刷新。")
        );
    }
    let mut plan = super::feature_plan(id, action, page, readings)?;
    if Capability::for_page(id).is_some_and(|cap| CAPABILITIES.access(cap) == Access::Probe) {
        // The response may have changed while the confirmation dialog was open.
        for read in reads(id).unwrap_or_default() {
            let value = data(readings, &read.key);
            // A full response check includes any existing list guard on this GET.
            plan.guards
                .retain(|g| g.read.key != read.key || g.read.request.path != read.request.path);
            plan.guards.push(Guard::new(read, value, &[""]));
        }
    }
    Ok(plan)
}
