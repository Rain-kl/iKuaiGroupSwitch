use crate::model::{
    AppConfig, ClusterSnapshot, DhcpLeaseRaw, DhcpStaticRaw, FiveTupleRuleRaw, IpObjectRaw,
    OnlineClientRaw, ProxyGroupState, is_valid_ipv4, merge_devices, normalize_mac,
};
use serde_json::{Value, json};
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
            let batch = results
                .get(data_key)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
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
            member_ips,
            orphan_ips,
            rule_id: rule.map(|r| r.id),
            rule_name: rule_name.to_string(),
            rule_enabled: rule.is_some_and(|r| r.enabled),
            rule_nexthop: rule.map(|r| r.nexthop.clone()).unwrap_or_default(),
            rule_priority: rule.map(|r| r.prio).unwrap_or(cfg.rule_priority),
            rule_interface: rule.map(|r| r.interface.clone()).unwrap_or_default(),
            rule_excluded_cidrs: rule.map(|r| r.dst_custom.clone()).unwrap_or_default(),
            rule_uses_object: rule.is_some_and(|r| r.src_objects.iter().any(|s| s == group_name)),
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

        if enable && cfg.auto_static_dhcp && !mac.is_empty() {
            let statics = Self::fetch_dhcp_statics(&agent, cfg)?;
            let exists = statics.iter().any(|s| normalize_mac(&s.mac) == mac);
            if !exists {
                let body = build_static_dhcp_payload(cfg.lan_interface.trim(), &mac, ip, tagname);
                Self::send_json(&agent, cfg, "POST", "/api/v4.0/network/dhcp/static", &body)?;
            }
        }

        let objects = Self::fetch_ip_objects(&agent, cfg)?;
        let rules = Self::fetch_five_tuple_rules(&agent, cfg)?;
        let group_name = cfg.group_name.trim();
        let existing_obj = objects.iter().find(|o| o.group_name == group_name);
        let existing_rule = rules.iter().find(|r| r.tagname == cfg.rule_name.trim());

        let mut next_ips = existing_obj.map(|o| o.ips.clone()).unwrap_or_default();
        if enable {
            if !next_ips.iter().any(|x| x == ip) {
                next_ips.push(ip.to_string());
            }
        } else {
            next_ips.retain(|x| x != ip);
        }

        if !enable && next_ips.is_empty() {
            // Disable the forwarding rule first before clearing the IP group.
            if let Some(rule) = existing_rule
                && rule.enabled
            {
                let payload = build_five_tuple_update_payload(rule, cfg, false);
                Self::send_json(
                    &agent,
                    cfg,
                    "PUT",
                    &format!("/api/v4.0/routing/five-tuple-rules/{}", rule.id),
                    &payload,
                )?;
            }
            if let Some(obj) = existing_obj {
                let payload = build_ip_object_payload(group_name, &next_ips);
                // Some iKuai builds reject empty group_value; ignore only if the rule is already off.
                if let Err(err) = Self::send_json(
                    &agent,
                    cfg,
                    "PUT",
                    &format!("/api/v4.0/ip-objects/{}", obj.id),
                    &payload,
                ) && existing_rule.is_none()
                {
                    return Err(err);
                }
            }
            return Self::fetch_snapshot_with_agent(&agent, cfg);
        }

        let obj_payload = build_ip_object_payload(group_name, &next_ips);
        match existing_obj {
            Some(obj) => {
                Self::send_json(
                    &agent,
                    cfg,
                    "PUT",
                    &format!("/api/v4.0/ip-objects/{}", obj.id),
                    &obj_payload,
                )?;
            }
            None => {
                Self::send_json(&agent, cfg, "POST", "/api/v4.0/ip-objects", &obj_payload)?;
            }
        }

        if enable {
            Self::ensure_rule(&agent, cfg, existing_rule, true)?;
        }

        Self::fetch_snapshot_with_agent(&agent, cfg)
    }

    pub fn remove_orphan_ip(&self, cfg: &AppConfig, ip: &str) -> Result<ClusterSnapshot, String> {
        self.set_device_proxy(cfg, "", ip, "", false)
    }

    pub fn set_rule_enabled(
        &self,
        cfg: &AppConfig,
        enabled: bool,
    ) -> Result<ClusterSnapshot, String> {
        cfg.validate_for_forwarding()?;
        let agent = Self::build_agent(cfg.insecure_tls);
        let objects = Self::fetch_ip_objects(&agent, cfg)?;
        let rules = Self::fetch_five_tuple_rules(&agent, cfg)?;
        let existing_obj = objects
            .iter()
            .find(|o| o.group_name == cfg.group_name.trim());
        let existing_rule = rules.iter().find(|r| r.tagname == cfg.rule_name.trim());

        if enabled && existing_obj.is_none_or(|o| o.ips.is_empty()) {
            return Err("代理组当前为空，请先将至少一台设备加入代理组后再启用规则".to_string());
        }
        Self::ensure_rule(&agent, cfg, existing_rule, enabled)?;
        Self::fetch_snapshot_with_agent(&agent, cfg)
    }

    pub fn sync_rule(&self, cfg: &AppConfig) -> Result<ClusterSnapshot, String> {
        cfg.validate_for_forwarding()?;
        let agent = Self::build_agent(cfg.insecure_tls);
        let objects = Self::fetch_ip_objects(&agent, cfg)?;
        let rules = Self::fetch_five_tuple_rules(&agent, cfg)?;
        let group_name = cfg.group_name.trim();
        let existing_obj = objects.iter().find(|o| o.group_name == group_name);
        let existing_rule = rules.iter().find(|r| r.tagname == cfg.rule_name.trim());
        let has_members = existing_obj.is_some_and(|o| !o.ips.is_empty());

        Self::ensure_rule(&agent, cfg, existing_rule, has_members)?;
        Self::fetch_snapshot_with_agent(&agent, cfg)
    }

    fn ensure_rule(
        agent: &Agent,
        cfg: &AppConfig,
        existing: Option<&FiveTupleRuleRaw>,
        enabled: bool,
    ) -> Result<(), String> {
        match existing {
            Some(rule) => {
                let payload = build_five_tuple_update_payload(rule, cfg, enabled);
                Self::send_json(
                    agent,
                    cfg,
                    "PUT",
                    &format!("/api/v4.0/routing/five-tuple-rules/{}", rule.id),
                    &payload,
                )?;
            }
            None => {
                let payload = build_five_tuple_create_payload(cfg, enabled);
                Self::send_json(
                    agent,
                    cfg,
                    "POST",
                    "/api/v4.0/routing/five-tuple-rules",
                    &payload,
                )?;
            }
        }
        Ok(())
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

pub fn build_static_dhcp_payload(interface: &str, mac: &str, ip: &str, tagname: &str) -> Value {
    json!({
        "enabled": "yes",
        "interface": interface,
        "ip_addr": ip,
        "mac": mac,
        "tagname": tagname,
    })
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

pub fn build_five_tuple_create_payload(cfg: &AppConfig, enabled: bool) -> Value {
    json!({
        "tagname": cfg.rule_name.trim(),
        "comment": "Managed by iKuaiGroupSwitch",
        "type": 1,
        "interface": cfg.lan_interface.trim(),
        "nexthop": cfg.honk_ip.trim(),
        "protocol": "any",
        "mode": 0,
        "iface_band": 0,
        "prio": cfg.rule_priority,
        "enabled": if enabled { "yes" } else { "no" },
        "src_addr": {
            "custom": [],
            "object": [cfg.group_name.trim()],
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
    })
}

pub fn build_five_tuple_update_payload(
    existing: &FiveTupleRuleRaw,
    cfg: &AppConfig,
    enabled: bool,
) -> Value {
    let mut obj = if existing.raw_json.is_object() {
        existing.raw_json.clone()
    } else {
        build_five_tuple_create_payload(cfg, enabled)
    };
    if let Some(map) = obj.as_object_mut() {
        map.remove("id");
        map.insert("tagname".to_string(), json!(cfg.rule_name.trim()));
        map.insert("type".to_string(), json!(1));
        map.insert("interface".to_string(), json!(cfg.lan_interface.trim()));
        map.insert("nexthop".to_string(), json!(cfg.honk_ip.trim()));
        map.insert("prio".to_string(), json!(cfg.rule_priority));
        map.insert(
            "enabled".to_string(),
            json!(if enabled { "yes" } else { "no" }),
        );
        map.insert(
            "src_addr".to_string(),
            json!({ "custom": [], "object": [cfg.group_name.trim()] }),
        );
        map.insert("src_addr_inv".to_string(), json!(0));
        map.insert(
            "dst_addr".to_string(),
            json!({ "custom": cfg.excluded_cidr_list(), "object": [] }),
        );
        map.insert("dst_addr_inv".to_string(), json!(1));
    }
    obj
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
            })
        })
        .collect()
}

pub fn parse_five_tuple_rules(items: &[Value]) -> Vec<FiveTupleRuleRaw> {
    items
        .iter()
        .filter_map(|v| {
            let id = v.get("id").and_then(as_u64)?;
            let src_objects = extract_string_array(v.pointer("/src_addr/object"));
            let src_custom = extract_string_array(v.pointer("/src_addr/custom"));
            let dst_objects = extract_string_array(v.pointer("/dst_addr/object"));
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
