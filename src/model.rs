use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::net::Ipv4Addr;

pub const DEFAULT_EXCLUDED_CIDRS: &str =
    "10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,100.64.0.0/10,224.0.0.0/4";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppConfig {
    pub router_url: String,
    pub bearer_token: String,
    pub insecure_tls: bool,
    pub honk_ip: String,
    pub lan_interface: String,
    pub group_name: String,
    pub rule_name: String,
    pub rule_priority: u32,
    pub protected_ips: String,
    pub excluded_cidrs: String,
    pub auto_static_dhcp: bool,
    pub refresh_interval_secs: u64,
    /// User-defined nicknames keyed by lowercase MAC address (`aa:bb:cc:dd:ee:ff`).
    pub aliases: BTreeMap<String, String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            router_url: String::new(),
            bearer_token: String::new(),
            insecure_tls: true,
            honk_ip: String::new(),
            lan_interface: "lan1".to_string(),
            group_name: "proxy_devices".to_string(),
            rule_name: "proxy_to_honk".to_string(),
            rule_priority: 10,
            protected_ips: String::new(),
            excluded_cidrs: DEFAULT_EXCLUDED_CIDRS.to_string(),
            auto_static_dhcp: true,
            refresh_interval_secs: 0,
            aliases: BTreeMap::new(),
        }
    }
}

impl AppConfig {
    pub fn normalized_router_url(&self) -> String {
        self.router_url.trim().trim_end_matches('/').to_string()
    }

    pub fn is_connection_configured(&self) -> bool {
        !self.normalized_router_url().is_empty() && !self.bearer_token.trim().is_empty()
    }

    pub fn excluded_cidr_list(&self) -> Vec<String> {
        self.excluded_cidrs
            .split([',', '\n', ';', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect()
    }

    pub fn validate_for_connect(&self) -> Result<(), String> {
        let url = self.normalized_router_url();
        if url.is_empty() {
            return Err(
                "请先在「设置」中填写爱快路由器地址（例如 https://192.168.1.1）".to_string(),
            );
        }
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return Err("爱快路由器地址必须以 http:// 或 https:// 开头".to_string());
        }
        if self.bearer_token.trim().is_empty() {
            return Err("请先在「设置」中填写爱快 API Bearer Token".to_string());
        }
        Ok(())
    }

    pub fn validate_for_forwarding(&self) -> Result<(), String> {
        self.validate_for_connect()?;
        if !is_valid_ipv4(self.honk_ip.trim()) {
            return Err("请先在「设置」中填写合法的 Honk 旁路由 IPv4 地址".to_string());
        }
        if self.lan_interface.trim().is_empty() {
            return Err("LAN 接口名不能为空（通常为 lan1）".to_string());
        }
        if self.group_name.trim().is_empty() {
            return Err("代理组 IP 对象名不能为空".to_string());
        }
        if self.rule_name.trim().is_empty() {
            return Err("分流规则名不能为空".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct OnlineClientRaw {
    pub ip: String,
    pub mac: String,
    pub hostname: String,
    pub comment: String,
    pub vendor: String,
    pub model: String,
    pub client_type: String,
    pub interface: String,
    pub ssid: String,
    pub frequency: String,
    pub upload_bps: u64,
    pub download_bps: u64,
    pub total_up: u64,
    pub total_down: u64,
    pub connections: u64,
    pub static_status: bool,
}

#[derive(Debug, Clone, Default)]
pub struct DhcpLeaseRaw {
    pub ip: String,
    pub mac: String,
    pub hostname: String,
    pub interface: String,
    pub static_status: bool,
}

#[derive(Debug, Clone, Default)]
pub struct DhcpStaticRaw {
    pub id: u64,
    pub ip: String,
    pub mac: String,
    pub tagname: String,
    pub hostname: String,
    pub interface: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default)]
pub struct IpObjectRaw {
    pub id: u64,
    pub group_name: String,
    pub ips: Vec<String>,
    pub ref_count: u64,
}

#[derive(Debug, Clone, Default)]
pub struct FiveTupleRuleRaw {
    pub id: u64,
    pub tagname: String,
    pub rule_type: i64,
    pub interface: String,
    pub nexthop: String,
    pub protocol: String,
    pub prio: u32,
    pub enabled: bool,
    pub src_objects: Vec<String>,
    pub src_custom: Vec<String>,
    pub dst_custom: Vec<String>,
    pub dst_objects: Vec<String>,
    pub dst_addr_inv: i64,
    pub raw_json: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub mac: String,
    pub ip: String,
    pub display_name: String,
    pub custom_alias: String,
    pub hostname: String,
    pub router_comment: String,
    pub vendor: String,
    pub model: String,
    pub client_type: String,
    pub interface: String,
    pub ssid: String,
    pub frequency: String,
    pub online: bool,
    pub static_bound: bool,
    pub static_id: Option<u64>,
    pub in_proxy_group: bool,
    pub randomized_mac: bool,
    pub upload_bps: u64,
    pub download_bps: u64,
    pub total_up: u64,
    pub total_down: u64,
    pub connections: u64,
}

pub const MAX_STATIC_TAGNAME_CHARS: usize = 15;

impl Device {
    pub fn connection_summary(&self) -> String {
        if !self.ssid.is_empty() {
            self.ssid.clone()
        } else if !self.frequency.is_empty() {
            format!("Wi-Fi {}", self.frequency.to_uppercase())
        } else if self.online {
            "有线 / 局域网".to_string()
        } else {
            "离线".to_string()
        }
    }

    pub fn matches_query(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        self.display_name.to_lowercase().contains(&q)
            || self.hostname.to_lowercase().contains(&q)
            || self.router_comment.to_lowercase().contains(&q)
            || self.vendor.to_lowercase().contains(&q)
            || self.model.to_lowercase().contains(&q)
            || self.ip.to_lowercase().contains(&q)
            || self.mac.to_lowercase().contains(&q)
            || self.ssid.to_lowercase().contains(&q)
    }

    pub fn safe_static_tagname(&self) -> String {
        let candidate = if !self.custom_alias.trim().is_empty() {
            self.custom_alias.trim()
        } else if !self.hostname.trim().is_empty() {
            self.hostname.trim()
        } else {
            "device"
        };
        let sanitized: String = candidate
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
            .take(MAX_STATIC_TAGNAME_CHARS)
            .collect();
        if sanitized.is_empty() {
            let suffix: String = self.mac.chars().filter(|c| c.is_ascii_hexdigit()).collect();
            let tail = &suffix[suffix.len().saturating_sub(6)..];
            format!("dev_{tail}")
        } else {
            sanitized
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProxyGroupState {
    pub ip_object_id: Option<u64>,
    pub group_name: String,
    pub member_ips: Vec<String>,
    pub orphan_ips: Vec<String>,
    pub rule_id: Option<u64>,
    pub rule_name: String,
    pub rule_enabled: bool,
    pub rule_nexthop: String,
    pub rule_priority: u32,
    pub rule_interface: String,
    pub rule_excluded_cidrs: Vec<String>,
    pub rule_sources_match: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ClusterSnapshot {
    pub devices: Vec<Device>,
    pub group: ProxyGroupState,
    pub router_url: String,
    pub fetched_at_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeviceFilter {
    All,
    #[default]
    Online,
    Proxy,
    Direct,
}

pub fn normalize_mac(raw: &str) -> String {
    let cleaned = raw.trim().to_lowercase().replace('-', ":");
    let parts: Vec<&str> = cleaned.split(':').collect();
    if parts.len() == 6
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 2 && p.chars().all(|c| c.is_ascii_hexdigit()))
    {
        parts
            .iter()
            .map(|p| format!("{:0>2}", p))
            .collect::<Vec<_>>()
            .join(":")
    } else {
        cleaned
    }
}

pub fn is_randomized_mac(mac: &str) -> bool {
    let norm = normalize_mac(mac);
    let Some(first) = norm.split(':').next() else {
        return false;
    };
    let Ok(byte) = u8::from_str_radix(first, 16) else {
        return false;
    };
    // IEEE 802 locally administered unicast address: bit 1 set, bit 0 clear.
    (byte & 0x03) == 0x02
}

pub fn is_valid_ipv4(s: &str) -> bool {
    s.trim().parse::<Ipv4Addr>().is_ok()
}

pub fn format_rate(bytes_per_sec: u64) -> String {
    if bytes_per_sec < 1024 {
        format!("{bytes_per_sec} B/s")
    } else if bytes_per_sec < 1024 * 1024 {
        format!("{:.1} KB/s", bytes_per_sec as f64 / 1024.0)
    } else {
        format!("{:.2} MB/s", bytes_per_sec as f64 / (1024.0 * 1024.0))
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

pub fn pick_display_name(
    custom_alias: &str,
    router_comment: &str,
    hostname: &str,
    vendor: &str,
    model: &str,
) -> String {
    for candidate in [custom_alias, router_comment, hostname, model] {
        let trimmed = candidate.trim();
        if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("unknown") {
            return trimmed.to_string();
        }
    }
    let v = vendor.trim();
    if !v.is_empty() && !v.eq_ignore_ascii_case("unknown") {
        return format!("{v} 设备");
    }
    "未知设备".to_string()
}

pub fn merge_devices(
    online: &[OnlineClientRaw],
    leases: &[DhcpLeaseRaw],
    statics: &[DhcpStaticRaw],
    proxy_ips: &[String],
    aliases: &BTreeMap<String, String>,
) -> (Vec<Device>, Vec<String>) {
    let proxy_set: BTreeSet<String> = proxy_ips
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let mut map: BTreeMap<String, Device> = BTreeMap::new();

    for c in online {
        let mac = normalize_mac(&c.mac);
        if mac.is_empty() {
            continue;
        }
        let alias = aliases.get(&mac).cloned().unwrap_or_default();
        let display_name = pick_display_name(&alias, &c.comment, &c.hostname, &c.vendor, &c.model);
        let in_proxy = !c.ip.is_empty() && proxy_set.contains(&c.ip);
        map.insert(
            mac.clone(),
            Device {
                randomized_mac: is_randomized_mac(&mac),
                mac,
                ip: c.ip.clone(),
                display_name,
                custom_alias: alias,
                hostname: c.hostname.clone(),
                router_comment: c.comment.clone(),
                vendor: c.vendor.clone(),
                model: c.model.clone(),
                client_type: c.client_type.clone(),
                interface: c.interface.clone(),
                ssid: c.ssid.clone(),
                frequency: c.frequency.clone(),
                online: true,
                static_bound: c.static_status,
                static_id: None,
                in_proxy_group: in_proxy,
                upload_bps: c.upload_bps,
                download_bps: c.download_bps,
                total_up: c.total_up,
                total_down: c.total_down,
                connections: c.connections,
            },
        );
    }

    for l in leases {
        let mac = normalize_mac(&l.mac);
        if mac.is_empty() {
            continue;
        }
        let entry = map.entry(mac.clone()).or_insert_with(|| {
            let alias = aliases.get(&mac).cloned().unwrap_or_default();
            let display_name = pick_display_name(&alias, "", &l.hostname, "", "");
            Device {
                randomized_mac: is_randomized_mac(&mac),
                mac: mac.clone(),
                ip: l.ip.clone(),
                display_name,
                custom_alias: alias,
                hostname: l.hostname.clone(),
                router_comment: String::new(),
                vendor: String::new(),
                model: String::new(),
                client_type: String::new(),
                interface: l.interface.clone(),
                ssid: String::new(),
                frequency: String::new(),
                online: false,
                static_bound: l.static_status,
                static_id: None,
                in_proxy_group: !l.ip.is_empty() && proxy_set.contains(&l.ip),
                upload_bps: 0,
                download_bps: 0,
                total_up: 0,
                total_down: 0,
                connections: 0,
            }
        });
        if entry.ip.is_empty() && !l.ip.is_empty() {
            entry.ip = l.ip.clone();
            entry.in_proxy_group = proxy_set.contains(&entry.ip);
        }
        if entry.hostname.is_empty() && !l.hostname.is_empty() {
            entry.hostname = l.hostname.clone();
            entry.display_name = pick_display_name(
                &entry.custom_alias,
                &entry.router_comment,
                &entry.hostname,
                &entry.vendor,
                &entry.model,
            );
        }
        if entry.interface.is_empty() {
            entry.interface = l.interface.clone();
        }
        entry.static_bound |= l.static_status;
    }

    for s in statics {
        let mac = normalize_mac(&s.mac);
        if mac.is_empty() {
            continue;
        }
        let entry = map.entry(mac.clone()).or_insert_with(|| {
            let alias = aliases.get(&mac).cloned().unwrap_or_default();
            let display_name = pick_display_name(&alias, &s.tagname, &s.hostname, "", "");
            Device {
                randomized_mac: is_randomized_mac(&mac),
                mac: mac.clone(),
                ip: s.ip.clone(),
                display_name,
                custom_alias: alias,
                hostname: s.hostname.clone(),
                router_comment: s.tagname.clone(),
                vendor: String::new(),
                model: String::new(),
                client_type: String::new(),
                interface: s.interface.clone(),
                ssid: String::new(),
                frequency: String::new(),
                online: false,
                static_bound: s.enabled,
                static_id: Some(s.id),
                in_proxy_group: !s.ip.is_empty() && proxy_set.contains(&s.ip),
                upload_bps: 0,
                download_bps: 0,
                total_up: 0,
                total_down: 0,
                connections: 0,
            }
        });
        entry.static_id = Some(s.id);
        entry.static_bound |= s.enabled;
        if entry.ip.is_empty() && !s.ip.is_empty() {
            entry.ip = s.ip.clone();
        }
        if entry.router_comment.is_empty() && !s.tagname.is_empty() {
            entry.router_comment = s.tagname.clone();
        }
        entry.display_name = pick_display_name(
            &entry.custom_alias,
            &entry.router_comment,
            &entry.hostname,
            &entry.vendor,
            &entry.model,
        );
        if !entry.ip.is_empty() && proxy_set.contains(&entry.ip) {
            entry.in_proxy_group = true;
        }
    }

    let matched_ips: BTreeSet<String> = map
        .values()
        .filter(|d| !d.ip.is_empty())
        .map(|d| d.ip.clone())
        .collect();
    let orphan_ips: Vec<String> = proxy_set
        .into_iter()
        .filter(|ip| !matched_ips.contains(ip))
        .collect();

    let mut devices: Vec<Device> = map.into_values().collect();
    devices.sort_by(|a, b| {
        b.in_proxy_group
            .cmp(&a.in_proxy_group)
            .then_with(|| b.online.cmp(&a.online))
            .then_with(|| {
                a.display_name
                    .to_lowercase()
                    .cmp(&b.display_name.to_lowercase())
            })
            .then_with(|| a.ip.cmp(&b.ip))
    });
    (devices, orphan_ips)
}
