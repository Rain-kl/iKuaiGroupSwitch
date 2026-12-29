use crate::model::{
    AppConfig, ClusterSnapshot, DhcpLeaseRaw, DhcpStaticRaw, FiveTupleRuleRaw, IpObjectRaw,
    MAX_STATIC_TAGNAME_CHARS, OnlineClientRaw, ProxyGroupState, is_valid_ipv4, merge_devices,
    normalize_mac,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::net::Ipv4Addr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ureq::Agent;
use ureq::tls::TlsConfig;

const PAGE_LIMIT: usize = 200;

pub struct IkuaiClient;

impl IkuaiClient {
    fn build_agent(insecure_tls: bool) -> Agent {
        let tls = TlsConfig::builder()
            .disable_verification(insecure_tls)
            .build();
        let config = Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(5)))
            .timeout_recv_response(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(15)))
            .http_status_as_error(false)
            .tls_config(tls)
            .build();
        config.new_agent()
    }

    fn get_json(agent: &Agent, cfg: &AppConfig, path: &str) -> Result<Value, String> {
        let url = format!("{}{}", cfg.normalized_router_url(), path);
        let auth = format!("Bearer {}", cfg.bearer_token.trim());
        let mut resp = agent
            .get(&url)
            .header("Authorization", &auth)
            .header("Accept", "application/json")
            .call()
            .map_err(|e| format!("请求爱快失败 ({path}): {e}"))?;

        let status = resp.status().as_u16();
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("读取爱快响应失败 ({path}): {e}"))?;
        parse_envelope(status, &text, path)
    }

    fn send_json(
        agent: &Agent,
        cfg: &AppConfig,
        method: &str,
        path: &str,
        body: &Value,
    ) -> Result<Value, String> {
        let url = format!("{}{}", cfg.normalized_router_url(), path);
        let auth = format!("Bearer {}", cfg.bearer_token.trim());
        let payload = serde_json::to_string(body).map_err(|e| format!("序列化请求失败: {e}"))?;
        let mut resp = match method {
            "POST" => agent
                .post(&url)
                .header("Authorization", &auth)
                .header("Content-Type", "application/json")
                .header("Accept", "application/json")
                .send(payload.as_str()),
            "PUT" => agent
                .put(&url)
                .header("Authorization", &auth)
                .header("Content-Type", "application/json")
                .header("Accept", "application/json")
                .send(payload.as_str()),
            "DELETE" => agent
                .delete(&url)
                .header("Authorization", &auth)
                .header("Accept", "application/json")
                .call(),
            other => return Err(format!("不支持的 HTTP 方法: {other}")),
        }
        .map_err(|e| format!("请求爱快失败 ({method} {path}): {e}"))?;

        let status = resp.status().as_u16();
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("读取爱快响应失败 ({method} {path}): {e}"))?;
        parse_envelope(status, &text, path)
    }

    fn fetch_paginated(
        agent: &Agent,
        cfg: &AppConfig,
        base_path: &str,
        data_key: &str,
        total_key: &str,
    ) -> Result<Vec<Value>, String> {
        let mut all = Vec::new();
        for page in 1..=20 {
            let path = format!("{base_path}?limit={PAGE_LIMIT}&page={page}");
            let results = Self::get_json(agent, cfg, &path)?;
            let batch = match results.get(data_key) {
                Some(Value::Array(rows)) => rows.clone(),
                _ if results.get(total_key).and_then(as_u64) == Some(0) => Vec::new(),
                _ => return Err(format!("爱快未返回有效的 {data_key} 列表 ({base_path})")),
            };
            let batch_len = batch.len();
            all.extend(batch);
            let total = results
                .get(total_key)
                .and_then(as_u64)
                .unwrap_or(all.len() as u64) as usize;
            if batch_len < PAGE_LIMIT || all.len() >= total {
                break;
            }
        }
        Ok(all)
    }

    fn fetch_online_clients(
        agent: &Agent,
        cfg: &AppConfig,
    ) -> Result<Vec<OnlineClientRaw>, String> {
        let items = Self::fetch_paginated(
            agent,
            cfg,
            "/api/v4.0/monitoring/clients-online",
            "data",
            "total",
        )?;
        Ok(parse_online_clients(&items))
    }

    fn fetch_dhcp_leases(agent: &Agent, cfg: &AppConfig) -> Result<Vec<DhcpLeaseRaw>, String> {
        let items = Self::fetch_paginated(
            agent,
            cfg,
            "/api/v4.0/network/dhcp/clients",
            "data",
            "total",
        )?;
        Ok(parse_dhcp_leases(&items))
    }

    fn fetch_dhcp_statics(agent: &Agent, cfg: &AppConfig) -> Result<Vec<DhcpStaticRaw>, String> {
        let items = Self::fetch_paginated(
            agent,
            cfg,
            "/api/v4.0/network/dhcp/static",
            "static_data",
            "static_total",
        )?;
        Ok(parse_dhcp_statics(&items))
    }

    fn fetch_ip_objects(agent: &Agent, cfg: &AppConfig) -> Result<Vec<IpObjectRaw>, String> {
        let items =
            Self::fetch_paginated(agent, cfg, "/api/v4.0/ip-objects", "ip_data", "ip_total")?;
        Ok(parse_ip_objects(&items))
    }

    fn fetch_five_tuple_rules(
        agent: &Agent,
        cfg: &AppConfig,
    ) -> Result<Vec<FiveTupleRuleRaw>, String> {
        let items = Self::fetch_paginated(
            agent,
            cfg,
            "/api/v4.0/routing/five-tuple-rules",
            "data",
            "total",
        )?;
        Ok(parse_five_tuple_rules(&items))
    }

    pub fn test_connection(&self, cfg: &AppConfig) -> Result<String, String> {
        cfg.validate_for_connect()?;
        let agent = Self::build_agent(cfg.insecure_tls);
        let online = Self::fetch_online_clients(&agent, cfg)?;
        let objects = Self::fetch_ip_objects(&agent, cfg)?;
        let rules = Self::fetch_five_tuple_rules(&agent, cfg)?;
        let group_found = objects
            .iter()
            .any(|o| o.group_name == cfg.group_name.trim());
        let rule_found = rules.iter().any(|r| r.tagname == cfg.rule_name.trim());
        Ok(format!(
            "连接成功：在线 {} 台设备，IP 分组「{}」{}，分流规则「{}」{}",
            online.len(),
            cfg.group_name.trim(),
            if group_found {
                "已存在"
            } else {
                "未创建"
            },
            cfg.rule_name.trim(),
            if rule_found { "已存在" } else { "未创建" }
        ))
    }

    pub fn fetch_snapshot(&self, cfg: &AppConfig) -> Result<ClusterSnapshot, String> {
        cfg.validate_for_connect()?;
        let agent = Self::build_agent(cfg.insecure_tls);
        Self::fetch_snapshot_with_agent(&agent, cfg)
    }

    fn fetch_snapshot_with_agent(
        agent: &Agent,
        cfg: &AppConfig,
    ) -> Result<ClusterSnapshot, String> {
        let online = Self::fetch_online_clients(agent, cfg)?;
        let leases = Self::fetch_dhcp_leases(agent, cfg).unwrap_or_default();
        let statics = Self::fetch_dhcp_statics(agent, cfg).unwrap_or_default();
        let objects = Self::fetch_ip_objects(agent, cfg)?;
        let rules = Self::fetch_five_tuple_rules(agent, cfg)?;

        let group_name = cfg.group_name.trim();
        let rule_name = cfg.rule_name.trim();
        let ip_obj = objects.iter().find(|o| o.group_name == group_name);
        let rule = rules.iter().find(|r| r.tagname == rule_name);

        let member_ips = ip_obj.map(|o| o.ips.clone()).unwrap_or_default();
        let (devices, orphan_ips) =
            merge_devices(&online, &leases, &statics, &member_ips, &cfg.aliases);

        let group = ProxyGroupState {
            ip_object_id: ip_obj.map(|o| o.id),
            group_name: group_name.to_string(),
            rule_sources_match: rule.is_some_and(|r| sources_match(r, &member_ips)),
            member_ips,
            orphan_ips,
            rule_id: rule.map(|r| r.id),
            rule_name: rule_name.to_string(),
            rule_enabled: rule.is_some_and(|r| r.enabled),
            rule_nexthop: rule.map(|r| r.nexthop.clone()).unwrap_or_default(),
            rule_priority: rule.map(|r| r.prio).unwrap_or(cfg.rule_priority),
            rule_interface: rule.map(|r| r.interface.clone()).unwrap_or_default(),
            rule_excluded_cidrs: rule.map(|r| r.dst_custom.clone()).unwrap_or_default(),
        };

        Ok(ClusterSnapshot {
            devices,
            group,
            router_url: cfg.normalized_router_url(),
            fetched_at_label: current_time_label(),
        })
    }

    pub fn set_device_proxy(
        &self,
        cfg: &AppConfig,
        mac: &str,
        ip: &str,
        tagname: &str,
        enable: bool,
    ) -> Result<ClusterSnapshot, String> {
        cfg.validate_for_forwarding()?;
        let ip = ip.trim();
        if !is_valid_ipv4(ip) {
            return Err(format!("设备 IP 无效，无法加入/移出代理组: {ip}"));
        }
        let mac = normalize_mac(mac);
        let agent = Self::build_agent(cfg.insecure_tls);

        let objects = Self::fetch_ip_objects(&agent, cfg)?;
        let group_name = cfg.group_name.trim();
        let existing_obj = objects.iter().find(|o| o.group_name == group_name);
        let mut next_ips = existing_obj.map(|o| o.ips.clone()).unwrap_or_default();
        if enable {
            if !next_ips.iter().any(|x| x == ip) {
                next_ips.push(ip.to_string());
            }
        } else {
            next_ips.retain(|x| x != ip);
        }

        let existing_rule = Self::managed_rule(&agent, cfg)?;
        let resume = enable || existing_rule.as_ref().is_some_and(|r| r.enabled);
        if resume && !next_ips.is_empty() {
            Self::validate_sources(&agent, cfg, &next_ips)?;
        }
        if enable && cfg.auto_static_dhcp && !mac.is_empty() {
            let statics = Self::fetch_dhcp_statics(&agent, cfg)?;
            let exists = statics.iter().any(|s| normalize_mac(&s.mac) == mac);
            if !exists {
                let unique_tag = unique_static_tagname(tagname, &mac, &statics);
                let body =
                    build_static_dhcp_payload(cfg.lan_interface.trim(), &mac, ip, &unique_tag);
                Self::send_json(&agent, cfg, "POST", "/api/v4.0/network/dhcp/static", &body)?;
            }
        }

        // Remove the live rule before clearing the last member, even on firmware
        // that reports a stale rule as disabled.
        let paused = existing_rule.is_some() && (!resume || next_ips.is_empty());
        if paused {
            Self::pause(&agent, cfg)?;
        }
        // Re-read ref_count after deleting our managed rule so a legacy object-referenced
        // rule does not block deleting an empty IP group (iKuai rejects empty group_value).
        let current_obj = if paused && next_ips.is_empty() && existing_obj.is_some() {
            Self::fetch_ip_objects(&agent, cfg)?
                .into_iter()
                .find(|o| o.group_name == group_name)
        } else {
            existing_obj.cloned()
        };
        let obj_payload = build_ip_object_payload(group_name, &next_ips);
        match plan_ip_object_mutation(current_obj.as_ref(), &next_ips, enable)? {
            IpObjectMutation::Create => {
                Self::send_json(&agent, cfg, "POST", "/api/v4.0/ip-objects", &obj_payload)?;
            }
            IpObjectMutation::Update(id) => {
                let path = format!("/api/v4.0/ip-objects/{id}");
                Self::send_json(&agent, cfg, "PUT", &path, &obj_payload)?;
            }
            IpObjectMutation::Delete(id) => {
                let path = format!("/api/v4.0/ip-objects/{id}");
                Self::send_json(&agent, cfg, "DELETE", &path, &Value::Null)?;
            }
            IpObjectMutation::Noop => {}
        }
        let actual = Self::members(&agent, cfg)?;
        if !same_ips(&actual, &next_ips) {
            return Err("爱快分组与预期不一致，请刷新后检查分组和规则".into());
        }
        if resume && !actual.is_empty() {
            Self::apply_rule(&agent, cfg, &actual)?;
        }
        Self::fetch_snapshot_with_agent(&agent, cfg)
    }

    pub fn remove_orphan_ip(&self, cfg: &AppConfig, ip: &str) -> Result<ClusterSnapshot, String> {
        self.set_device_proxy(cfg, "", ip, "", false)
    }

    pub fn delete_static_binding(
        &self,
        cfg: &AppConfig,
        id: u64,
        mac: &str,
    ) -> Result<ClusterSnapshot, String> {
        cfg.validate_for_connect()?;
        let agent = Self::build_agent(cfg.insecure_tls);
        let statics = Self::fetch_dhcp_statics(&agent, cfg)?;
        let proxy_ips = Self::members(&agent, cfg)?;
        let online = Self::fetch_online_clients(&agent, cfg)?;
        let target = validate_static_binding_delete(&statics, &proxy_ips, &online, id, mac)?;
        let path = format!("/api/v4.0/network/dhcp/static/{}", target.id);
        Self::send_json(&agent, cfg, "DELETE", &path, &Value::Null)?;
        Self::fetch_snapshot_with_agent(&agent, cfg)
    }

    fn members(agent: &Agent, cfg: &AppConfig) -> Result<Vec<String>, String> {
        Ok(Self::fetch_ip_objects(agent, cfg)?
            .into_iter()
            .find(|o| o.group_name == cfg.group_name.trim())
            .map(|o| o.ips)
            .unwrap_or_default())
    }

    fn validate_sources(agent: &Agent, cfg: &AppConfig, ips: &[String]) -> Result<(), String> {
        let lan = Self::get_json(agent, cfg, "/api/v4.0/interfaces/lan-config")?;
        let dns = Self::get_json(agent, cfg, "/api/v4.0/network/dns/config")?;
        let dhcp = Self::fetch_paginated(
            agent,
            cfg,
            "/api/v4.0/network/dhcp/services",
            "data",
            "total",
        )?;
        let lans = lan["data"].as_array().ok_or("无法读取 LAN 地址")?;
        let dns = dns["data"].as_array().ok_or("无法读取 DNS 地址")?;
        if !lans.iter().any(|r| {
            r["name"] == cfg.lan_interface.trim()
                && r["ip_mask"]
                    .as_str()
                    .and_then(|s| s.split('/').next())
                    .is_some_and(is_valid_ipv4)
        }) {
            return Err("无法确认所选 LAN 接口的网关地址".into());
        }
        let mut protected = BTreeSet::from([cfg.honk_ip.trim()]);
        for row in lans {
            let ip = row["ip_mask"]
                .as_str()
                .unwrap_or_default()
                .split('/')
                .next()
                .unwrap_or_default();
            if is_valid_ipv4(ip) {
                protected.insert(ip);
            }
        }
        for row in dhcp.iter().chain(dns) {
            for key in ["gateway", "dns1", "dns2"] {
                if let Some(ip) = row[key].as_str() {
                    protected.insert(ip.trim());
                }
            }
        }
        for ip in cfg
            .protected_ips
            .split([',', ' ', ';', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !is_valid_ipv4(ip) {
                return Err(format!("受保护 IP 格式无效：{ip}"));
            }
            protected.insert(ip);
        }
        if cfg.excluded_cidr_list().is_empty() {
            return Err("排除的目的网段不能为空".into());
        }
        validate_members(ips, &protected)
    }

    fn managed_rule(agent: &Agent, cfg: &AppConfig) -> Result<Option<FiveTupleRuleRaw>, String> {
        let mut rules = Self::fetch_five_tuple_rules(agent, cfg)?
            .into_iter()
            .filter(|r| r.tagname == cfg.rule_name.trim());
        let rule = rules.next();
        if rules.next().is_some()
            || rule.as_ref().is_some_and(|r| {
                !matches!(
                    r.raw_json["comment"].as_str(),
                    Some("iKuaiGroupSwitch" | "Managed by iKuaiGroupSwitch")
                )
            })
        {
            return Err("同名规则重复或不属于本程序，已停止操作".into());
        }
        Ok(rule)
    }

    fn pause(agent: &Agent, cfg: &AppConfig) -> Result<(), String> {
        if let Some(rule) = Self::managed_rule(agent, cfg)? {
            let path = format!("/api/v4.0/routing/five-tuple-rules/{}", rule.id);
            Self::send_json(agent, cfg, "DELETE", &path, &Value::Null)?;
            if Self::managed_rule(agent, cfg)?.is_some() {
                return Err("分流规则仍存在，请在爱快中检查".into());
            }
        }
        Ok(())
    }

    fn apply_rule(agent: &Agent, cfg: &AppConfig, ips: &[String]) -> Result<(), String> {
        let existing = Self::managed_rule(agent, cfg)?;
        let (method, path, payload) = match existing {
            Some(ref rule) => (
                "PUT",
                format!("/api/v4.0/routing/five-tuple-rules/{}", rule.id),
                build_five_tuple_update_payload(rule, cfg, ips)?,
            ),
            None => (
                "POST",
                "/api/v4.0/routing/five-tuple-rules".to_owned(),
                build_five_tuple_create_payload(cfg, ips)?,
            ),
        };
        let result = Self::send_json(agent, cfg, method, &path, &payload)
            .and_then(|_| Self::managed_rule(agent, cfg))
            .and_then(|rule| match rule {
                Some(r)
                    if r.enabled
                        && r.rule_type == 1
                        && r.interface == cfg.lan_interface.trim()
                        && r.nexthop == cfg.honk_ip.trim()
                        && r.dst_addr_inv == 1
                        && same_ips(&r.dst_custom, &cfg.excluded_cidr_list())
                        && sources_match(&r, ips) =>
                {
                    Ok(())
                }
                _ => Err("爱快回读的分流范围或下一跳与预期不一致".to_owned()),
            });
        if let Err(err) = result {
            return match Self::pause(agent, cfg) {
                Ok(()) => Err(format!("{err}，已暂停分流，请刷新检查分组")),
                Err(cleanup) => Err(format!("{err}，无法确认暂停，请立即检查爱快：{cleanup}")),
            };
        }
        Ok(())
    }

    pub fn set_rule_enabled(
        &self,
        cfg: &AppConfig,
        enabled: bool,
    ) -> Result<ClusterSnapshot, String> {
        cfg.validate_for_connect()?;
        if cfg.rule_name.trim().is_empty() {
            return Err("分流规则名不能为空".into());
        }
        let agent = Self::build_agent(cfg.insecure_tls);
        if enabled {
            cfg.validate_for_forwarding()?;
            let ips = Self::members(&agent, cfg)?;
            Self::validate_sources(&agent, cfg, &ips)?;
            Self::apply_rule(&agent, cfg, &ips)?;
        } else {
            Self::pause(&agent, cfg)?;
        }
        Self::fetch_snapshot_with_agent(&agent, cfg)
    }

    pub fn sync_rule(&self, cfg: &AppConfig) -> Result<ClusterSnapshot, String> {
        cfg.validate_for_forwarding()?;
        let agent = Self::build_agent(cfg.insecure_tls);
        let ips = Self::members(&agent, cfg)?;
        if ips.is_empty() {
            Self::pause(&agent, cfg)?;
        } else {
            Self::validate_sources(&agent, cfg, &ips)?;
            Self::apply_rule(&agent, cfg, &ips)?;
        }
        Self::fetch_snapshot_with_agent(&agent, cfg)
    }
}

pub fn parse_envelope(status: u16, body: &str, path: &str) -> Result<Value, String> {
    if status == 401 || status == 403 {
        return Err(format!(
            "爱快认证失败 (HTTP {status})，请检查 Bearer Token 是否有效"
        ));
    }
    if !(200..300).contains(&status) {
        let snippet: String = body.chars().take(180).collect();
        return Err(format!("爱快接口错误 (HTTP {status}, {path}): {snippet}"));
    }
    let val: Value =
        serde_json::from_str(body).map_err(|e| format!("解析爱快 JSON 失败 ({path}): {e}"))?;
    let code = val.get("code").and_then(Value::as_i64).unwrap_or(-1);
    if code != 0 {
        let msg = val
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("未知错误");
        return Err(format!("爱快返回错误 (code={code}): {msg}"));
    }
    Ok(val.get("results").cloned().unwrap_or(Value::Null))
}

pub fn unique_static_tagname(desired: &str, mac: &str, existing: &[DhcpStaticRaw]) -> String {
    let raw = desired.trim();
    let base: String = if raw.is_empty() {
        "device".to_string()
    } else {
        raw.chars().take(MAX_STATIC_TAGNAME_CHARS).collect()
    };
    let used: BTreeSet<String> = existing
        .iter()
        .map(|s| s.tagname.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if !used.contains(&base.to_lowercase()) {
        return base;
    }

    let hex: String = mac.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let suffix = if hex.len() >= 4 {
        hex[hex.len() - 4..].to_lowercase()
    } else if !hex.is_empty() {
        hex.to_lowercase()
    } else {
        "dup".to_string()
    };
    let max_prefix = MAX_STATIC_TAGNAME_CHARS.saturating_sub(1 + suffix.chars().count());
    let prefix: String = base.chars().take(max_prefix).collect();
    let candidate = format!("{prefix}_{suffix}");
    if !used.contains(&candidate.to_lowercase()) {
        return candidate;
    }

    for n in 2..=999 {
        let suffix_n = format!("_{suffix}_{n}");
        let max_p = MAX_STATIC_TAGNAME_CHARS.saturating_sub(suffix_n.chars().count());
        let p: String = base.chars().take(max_p).collect();
        let next = format!("{p}{suffix_n}");
        if !used.contains(&next.to_lowercase()) {
            return next;
        }
    }
    for n in 1..=9999 {
        let fallback = format!("d{n}");
        if !used.contains(&fallback) {
            return fallback;
        }
    }
    candidate
}

pub fn validate_static_binding_delete(
    statics: &[DhcpStaticRaw],
    proxy_ips: &[String],
    online: &[OnlineClientRaw],
    id: u64,
    mac: &str,
) -> Result<DhcpStaticRaw, String> {
    let target = statics
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| "静态绑定已不存在，请刷新列表".to_string())?;
    let expected_mac = normalize_mac(mac);
    let actual_mac = normalize_mac(&target.mac);
    if !expected_mac.is_empty() && actual_mac != expected_mac {
        return Err("静态绑定 MAC 已变化，请刷新后重试".to_string());
    }
    if proxy_ips.iter().any(|ip| ip.trim() == target.ip.trim()) {
        return Err(format!(
            "{} 仍在代理组中，请先移出代理组再删除静态绑定",
            target.ip
        ));
    }
    if online.iter().any(|c| normalize_mac(&c.mac) == actual_mac) {
        return Err(format!(
            "{} 当前在线，仅允许删除离线设备的静态绑定",
            target.ip
        ));
    }
    Ok(target.clone())
}

pub fn build_static_dhcp_payload(interface: &str, mac: &str, ip: &str, tagname: &str) -> Value {
    json!({
        "enabled": "yes",
        "interface": interface,
        "ip_addr": ip,
        "mac": mac,
        "tagname": tagname,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpObjectMutation {
    Noop,
    Create,
    Update(u64),
    Delete(u64),
}

pub fn plan_ip_object_mutation(
    existing: Option<&IpObjectRaw>,
    next_ips: &[String],
    enable: bool,
) -> Result<IpObjectMutation, String> {
    match existing {
        Some(obj) if obj.ips == next_ips => Ok(IpObjectMutation::Noop),
        Some(obj) if next_ips.is_empty() => {
            if obj.ref_count > 0 {
                return Err(format!(
                    "IP 分组「{}」仍被爱快中其他 {} 条规则引用，无法自动清空或删除",
                    obj.group_name, obj.ref_count
                ));
            }
            Ok(IpObjectMutation::Delete(obj.id))
        }
        Some(obj) => Ok(IpObjectMutation::Update(obj.id)),
        None if enable && !next_ips.is_empty() => Ok(IpObjectMutation::Create),
        None => Ok(IpObjectMutation::Noop),
    }
}

pub fn build_ip_object_payload(group_name: &str, ips: &[String]) -> Value {
    let values: Vec<Value> = ips
        .iter()
        .map(|ip| ip.trim())
        .filter(|ip| !ip.is_empty())
        .map(|ip| json!({ "ip": ip }))
        .collect();
    json!({
        "group_name": group_name,
        "group_value": values,
    })
}

fn same_ips(a: &[String], b: &[String]) -> bool {
    a.iter().collect::<BTreeSet<_>>() == b.iter().collect::<BTreeSet<_>>()
}

fn sources_match(rule: &FiveTupleRuleRaw, ips: &[String]) -> bool {
    let raw = &rule.raw_json;
    !ips.is_empty()
        && raw["src_addr_inv"] == 0
        && raw["src_addr"]["custom"]
            .as_array()
            .is_some_and(|v| v.len() == rule.src_custom.len())
        && same_ips(&rule.src_custom, ips)
        && (raw["src_addr"]["object"] == json!([]) || raw["src_addr"]["object"] == json!({}))
}

fn validate_members(ips: &[String], protected: &BTreeSet<&str>) -> Result<(), String> {
    if ips.is_empty() {
        return Err("代理组为空，禁止创建空源地址规则".into());
    }
    for ip in ips {
        let Ok(addr) = ip.parse::<Ipv4Addr>() else {
            return Err(format!("分流仅支持单个 IPv4 地址：{ip}"));
        };
        if addr.is_unspecified()
            || addr.is_broadcast()
            || addr.is_loopback()
            || addr.is_multicast()
            || protected.contains(ip.as_str())
        {
            return Err(format!("{ip} 是受保护的网络地址，禁止加入分流"));
        }
    }
    Ok(())
}

pub fn build_five_tuple_create_payload(cfg: &AppConfig, ips: &[String]) -> Result<Value, String> {
    validate_members(ips, &BTreeSet::from([cfg.honk_ip.trim()]))?;
    if cfg.excluded_cidr_list().is_empty() {
        return Err("排除的目的网段不能为空".into());
    }
    Ok(json!({
        "tagname": cfg.rule_name.trim(),
        "comment": "iKuaiGroupSwitch",
        "type": 1,
        "interface": cfg.lan_interface.trim(),
        "nexthop": cfg.honk_ip.trim(),
        "protocol": "any",
        "mode": 0,
        "iface_band": 0,
        "prio": cfg.rule_priority,
        "enabled": "yes",
        "src_addr": {
            "custom": ips,
            "object": [],
        },
        "src_addr_inv": 0,
        "dst_addr": {
            "custom": cfg.excluded_cidr_list(),
            "object": [],
        },
        "dst_addr_inv": 1,
        "src_port": { "custom": [], "object": [] },
        "dst_port": { "custom": [], "object": [] },
        "time": {
            "custom": [{
                "comment": "",
                "start_time": "00:00",
                "end_time": "23:59",
                "type": "weekly",
                "weekdays": "1234567"
            }],
            "object": []
        }
    }))
}

pub fn build_five_tuple_update_payload(
    existing: &FiveTupleRuleRaw,
    cfg: &AppConfig,
    ips: &[String],
) -> Result<Value, String> {
    let mut obj = existing.raw_json.as_object().cloned().unwrap_or_default();
    obj.remove("id");
    let payload = build_five_tuple_create_payload(cfg, ips)?;
    for key in [
        "tagname",
        "type",
        "interface",
        "nexthop",
        "prio",
        "enabled",
        "src_addr",
        "src_addr_inv",
        "dst_addr",
        "dst_addr_inv",
    ] {
        obj.insert(key.to_owned(), payload[key].clone());
    }
    obj.insert("dst_type".into(), json!(0));
    Ok(Value::Object(obj))
}

pub fn parse_online_clients(items: &[Value]) -> Vec<OnlineClientRaw> {
    items
        .iter()
        .map(|v| OnlineClientRaw {
            ip: as_string(v.get("ip_addr")),
            mac: normalize_mac(&as_string(v.get("mac"))),
            hostname: as_string(v.get("hostname")),
            comment: as_string(v.get("comment")),
            vendor: as_string(v.get("client_vendor")),
            model: as_string(v.get("client_model")),
            client_type: as_string(v.get("client_type")),
            interface: as_string(v.get("interface")),
            ssid: as_string(v.get("ssid")),
            frequency: as_string(v.get("frequencies")),
            upload_bps: v.get("upload").and_then(as_u64).unwrap_or(0),
            download_bps: v.get("download").and_then(as_u64).unwrap_or(0),
            total_up: v.get("total_up").and_then(as_u64).unwrap_or(0),
            total_down: v.get("total_down").and_then(as_u64).unwrap_or(0),
            connections: v.get("connect_num").and_then(as_u64).unwrap_or(0),
            static_status: as_bool(v.get("static_status")),
        })
        .collect()
}

pub fn parse_dhcp_leases(items: &[Value]) -> Vec<DhcpLeaseRaw> {
    items
        .iter()
        .map(|v| DhcpLeaseRaw {
            ip: as_string(v.get("ip_addr")),
            mac: normalize_mac(&as_string(v.get("mac"))),
            hostname: as_string(v.get("hostname")),
            interface: as_string(v.get("interface")),
            static_status: as_bool(v.get("static_status")),
        })
        .collect()
}

pub fn parse_dhcp_statics(items: &[Value]) -> Vec<DhcpStaticRaw> {
    items
        .iter()
        .filter_map(|v| {
            let id = v.get("id").and_then(as_u64)?;
            Some(DhcpStaticRaw {
                id,
                ip: as_string(v.get("ip_addr")),
                mac: normalize_mac(&as_string(v.get("mac"))),
                tagname: as_string(v.get("tagname")),
                hostname: as_string(v.get("hostname")),
                interface: as_string(v.get("interface")),
                enabled: as_bool(v.get("enabled")),
            })
        })
        .collect()
}

pub fn parse_ip_objects(items: &[Value]) -> Vec<IpObjectRaw> {
    items
        .iter()
        .filter_map(|v| {
            let id = v.get("id").and_then(as_u64)?;
            let ips = v
                .get("group_value")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|entry| {
                            if let Some(s) = entry.as_str() {
                                Some(s.trim().to_string())
                            } else {
                                entry
                                    .get("ip")
                                    .and_then(Value::as_str)
                                    .map(|s| s.trim().to_string())
                            }
                        })
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            Some(IpObjectRaw {
                id,
                group_name: as_string(v.get("group_name")),
                ips,
                ref_count: v.get("ref_count").and_then(as_u64).unwrap_or(0),
            })
        })
        .collect()
}

pub fn parse_five_tuple_rules(items: &[Value]) -> Vec<FiveTupleRuleRaw> {
    items
        .iter()
        .filter_map(|v| {
            let id = v.get("id").and_then(as_u64)?;
            let src_objects = extract_object_names(v.pointer("/src_addr/object"));
            let src_custom = extract_string_array(v.pointer("/src_addr/custom"));
            let dst_objects = extract_object_names(v.pointer("/dst_addr/object"));
            let dst_custom = extract_string_array(v.pointer("/dst_addr/custom"));
            Some(FiveTupleRuleRaw {
                id,
                tagname: as_string(v.get("tagname")),
                rule_type: v.get("type").and_then(Value::as_i64).unwrap_or(0),
                interface: as_string(v.get("interface")),
                nexthop: as_string(v.get("nexthop")),
                protocol: as_string(v.get("protocol")),
                prio: v.get("prio").and_then(as_u64).unwrap_or(0) as u32,
                enabled: as_bool(v.get("enabled")),
                src_objects,
                src_custom,
                dst_custom,
                dst_objects,
                dst_addr_inv: v.get("dst_addr_inv").and_then(Value::as_i64).unwrap_or(0),
                raw_json: v.clone(),
            })
        })
        .collect()
}

fn extract_object_names(val: Option<&Value>) -> Vec<String> {
    match val {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_str().or_else(|| v["gp_name"].as_str()))
            .map(str::to_string)
            .collect(),
        Some(Value::Object(map)) => {
            if let Some(ipgroup) = map.get("ipgroup") {
                extract_string_array(Some(ipgroup))
            } else {
                map.values()
                    .flat_map(|v| extract_string_array(Some(v)))
                    .collect()
            }
        }
        _ => Vec::new(),
    }
}

fn extract_string_array(val: Option<&Value>) -> Vec<String> {
    val.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn as_string(val: Option<&Value>) -> String {
    match val {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn as_u64(val: &Value) -> Option<u64> {
    val.as_u64()
        .or_else(|| val.as_i64().and_then(|n| u64::try_from(n).ok()))
        .or_else(|| val.as_str().and_then(|s| s.parse::<u64>().ok()))
}

fn as_bool(val: Option<&Value>) -> bool {
    match val {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(Value::String(s)) => {
            matches!(s.trim().to_ascii_lowercase().as_str(), "yes" | "true" | "1")
        }
        _ => false,
    }
}

fn current_time_label() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let tod = secs % 86_400;
    let h = tod / 3600;
    let m = (tod % 3600) / 60;
    let s = tod % 60;
    format!("{h:02}:{m:02}:{s:02} UTC")
}
