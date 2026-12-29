use crate::config;
use crate::model::{
    AppConfig, ClusterSnapshot, Device, DeviceFilter, format_bytes, format_rate, is_valid_ipv4,
    normalize_mac,
};
use crate::service::{WorkerCmd, WorkerEvent, WorkerHandle};
use cpui::{App, IconName, Theme, Ui};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Devices,
    Group,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NoticeKind {
    Success,
    Error,
}

struct Notice {
    kind: NoticeKind,
    text: String,
    expires_at: Option<Instant>,
}

struct SettingsForm {
    router_url: String,
    bearer_token: String,
    insecure_tls: bool,
    honk_ip: String,
    lan_interface: String,
    group_name: String,
    rule_name: String,
    rule_priority: String,
    excluded_cidrs: String,
    auto_static_dhcp: bool,
    refresh_interval_secs: String,
}

impl SettingsForm {
    fn from_config(cfg: &AppConfig) -> Self {
        Self {
            router_url: cfg.router_url.clone(),
            bearer_token: cfg.bearer_token.clone(),
            insecure_tls: cfg.insecure_tls,
            honk_ip: cfg.honk_ip.clone(),
            lan_interface: cfg.lan_interface.clone(),
            group_name: cfg.group_name.clone(),
            rule_name: cfg.rule_name.clone(),
            rule_priority: cfg.rule_priority.to_string(),
            excluded_cidrs: cfg.excluded_cidrs.clone(),
            auto_static_dhcp: cfg.auto_static_dhcp,
            refresh_interval_secs: cfg.refresh_interval_secs.to_string(),
        }
    }

    fn apply_to(&self, cfg: &mut AppConfig) -> Result<(), String> {
        let prio = self
            .rule_priority
            .trim()
            .parse::<u32>()
            .map_err(|_| "规则优先级必须为非负整数".to_string())?;
        let refresh = self
            .refresh_interval_secs
            .trim()
            .parse::<u64>()
            .map_err(|_| "自动刷新间隔必须为非负整数（0 表示关闭）".to_string())?;
        cfg.router_url = self.router_url.trim().trim_end_matches('/').to_string();
        cfg.bearer_token = self.bearer_token.trim().to_string();
        cfg.insecure_tls = self.insecure_tls;
        cfg.honk_ip = self.honk_ip.trim().to_string();
        cfg.lan_interface = self.lan_interface.trim().to_string();
        cfg.group_name = self.group_name.trim().to_string();
        cfg.rule_name = self.rule_name.trim().to_string();
        cfg.rule_priority = prio;
        cfg.excluded_cidrs = self.excluded_cidrs.trim().to_string();
        cfg.auto_static_dhcp = self.auto_static_dhcp;
        cfg.refresh_interval_secs = refresh;
        Ok(())
    }
}

pub struct GroupSwitchApp {
    config_path: PathBuf,
    cfg: AppConfig,
    form: SettingsForm,
    tab: Tab,
    filter: DeviceFilter,
    search: String,
    snapshot: Option<ClusterSnapshot>,
    worker: Option<WorkerHandle>,
    loading: bool,
    busy_ips: BTreeSet<String>,
    pending_count: usize,
    notice: Option<Notice>,
    editing_mac: Option<String>,
    alias_draft: String,
    dark_mode: bool,
    bootstrapped: bool,
    last_refresh_at: Option<Instant>,
}

impl GroupSwitchApp {
    pub fn new(config_path: PathBuf) -> Self {
        let cfg = config::load_config(&config_path);
        let form = SettingsForm::from_config(&cfg);
        let initial_tab = if cfg.is_connection_configured() {
            Tab::Devices
        } else {
            Tab::Settings
        };
        Self {
            config_path,
            cfg,
            form,
            tab: initial_tab,
            filter: DeviceFilter::All,
            search: String::new(),
            snapshot: None,
            worker: None,
            loading: false,
            busy_ips: BTreeSet::new(),
            pending_count: 0,
            notice: None,
            editing_mac: None,
            alias_draft: String::new(),
            dark_mode: false,
            bootstrapped: false,
            last_refresh_at: None,
        }
    }

    fn ensure_worker(&mut self, ui: &mut Ui<'_>) {
        if self.worker.is_none() {
            self.worker = Some(WorkerHandle::spawn(ui.waker()));
        }
        if !self.bootstrapped {
            self.bootstrapped = true;
            if self.cfg.is_connection_configured() {
                self.trigger_refresh();
            }
        }
    }

    fn drain_events(&mut self) {
        let mut events = Vec::new();
        if let Some(worker) = &self.worker {
            while let Some(evt) = worker.try_recv() {
                events.push(evt);
            }
        }
        for evt in events {
            self.pending_count = self.pending_count.saturating_sub(1);
            match evt {
                WorkerEvent::SnapshotLoaded(res) => {
                    self.loading = false;
                    match res {
                        Ok(snap) => {
                            self.snapshot = Some(snap);
                            self.last_refresh_at = Some(Instant::now());
                        }
                        Err(err) => self.set_notice(NoticeKind::Error, err, false),
                    }
                }
                WorkerEvent::ConnectionTested(res) => {
                    self.loading = false;
                    match res {
                        Ok(msg) => self.set_notice(NoticeKind::Success, msg, true),
                        Err(err) => self.set_notice(NoticeKind::Error, err, false),
                    }
                }
                WorkerEvent::MutationDone { label, result } => {
                    self.loading = false;
                    self.busy_ips.clear();
                    match result {
                        Ok(snap) => {
                            self.snapshot = Some(snap);
                            self.last_refresh_at = Some(Instant::now());
                            self.set_notice(NoticeKind::Success, label, true);
                        }
                        Err(err) => self.set_notice(NoticeKind::Error, err, false),
                    }
                }
            }
        }
    }

    fn set_notice(&mut self, kind: NoticeKind, text: String, auto_dismiss: bool) {
        let expires_at = auto_dismiss.then(|| Instant::now() + Duration::from_secs(4));
        self.notice = Some(Notice {
            kind,
            text,
            expires_at,
        });
    }

    fn trigger_refresh(&mut self) {
        if let Err(err) = self.cfg.validate_for_connect() {
            self.set_notice(NoticeKind::Error, err, false);
            self.tab = Tab::Settings;
            return;
        }
        if let Some(worker) = &self.worker {
            self.loading = true;
            self.pending_count += 1;
            self.last_refresh_at = Some(Instant::now());
            worker.send(WorkerCmd::Refresh(self.cfg.clone()));
        }
    }

    fn trigger_set_device_proxy(&mut self, dev: &Device, enable: bool) {
        if let Err(err) = self.cfg.validate_for_forwarding() {
            self.set_notice(NoticeKind::Error, err, false);
            self.tab = Tab::Settings;
            return;
        }
        if !is_valid_ipv4(&dev.ip) {
            self.set_notice(
                NoticeKind::Error,
                format!("设备 {} 没有有效 IPv4 地址，无法切换分组", dev.display_name),
                false,
            );
            return;
        }
        if let Some(worker) = &self.worker {
            self.busy_ips.insert(dev.ip.clone());
            self.pending_count += 1;
            worker.send(WorkerCmd::SetDeviceProxy {
                cfg: self.cfg.clone(),
                mac: dev.mac.clone(),
                ip: dev.ip.clone(),
                tagname: dev.safe_static_tagname(),
                enable,
            });
        }
    }

    fn trigger_remove_orphan(&mut self, ip: &str) {
        if let Some(worker) = &self.worker {
            self.busy_ips.insert(ip.to_string());
            self.pending_count += 1;
            worker.send(WorkerCmd::RemoveOrphanIp {
                cfg: self.cfg.clone(),
                ip: ip.to_string(),
            });
        }
    }

    fn trigger_rule_enabled(&mut self, enabled: bool) {
        if let Err(err) = self.cfg.validate_for_forwarding() {
            self.set_notice(NoticeKind::Error, err, false);
            self.tab = Tab::Settings;
            return;
        }
        if let Some(worker) = &self.worker {
            self.loading = true;
            self.pending_count += 1;
            worker.send(WorkerCmd::SetRuleEnabled {
                cfg: self.cfg.clone(),
                enabled,
            });
        }
    }

    fn trigger_sync_rule(&mut self) {
        if let Err(err) = self.cfg.validate_for_forwarding() {
            self.set_notice(NoticeKind::Error, err, false);
            return;
        }
        if let Some(worker) = &self.worker {
            self.loading = true;
            self.pending_count += 1;
            worker.send(WorkerCmd::SyncRule(self.cfg.clone()));
        }
    }

    fn trigger_test_connection(&mut self) {
        if let Err(err) = self.cfg.validate_for_connect() {
            self.set_notice(NoticeKind::Error, err, false);
            return;
        }
        if let Some(worker) = &self.worker {
            self.loading = true;
            self.pending_count += 1;
            worker.send(WorkerCmd::TestConnection(self.cfg.clone()));
        }
    }

    fn save_settings(&mut self) -> bool {
        if let Err(err) = self.form.apply_to(&mut self.cfg) {
            self.set_notice(NoticeKind::Error, err, false);
            return false;
        }
        if let Err(err) = config::save_config(&self.config_path, &self.cfg) {
            self.set_notice(NoticeKind::Error, err, false);
            return false;
        }
        self.set_notice(
            NoticeKind::Success,
            format!("配置已保存至 {}", self.config_path.display()),
            true,
        );
        true
    }

    fn save_alias(&mut self, mac: &str, alias: &str) {
        let key = normalize_mac(mac);
        let trimmed = alias.trim();
        if trimmed.is_empty() {
            self.cfg.aliases.remove(&key);
        } else {
            self.cfg.aliases.insert(key.clone(), trimmed.to_string());
        }
        if let Err(err) = config::save_config(&self.config_path, &self.cfg) {
            self.set_notice(NoticeKind::Error, err, false);
            return;
        }
        if let Some(snap) = &mut self.snapshot {
            for d in &mut snap.devices {
                if d.mac == key {
                    d.custom_alias = trimmed.to_string();
                    d.display_name = crate::model::pick_display_name(
                        &d.custom_alias,
                        &d.router_comment,
                        &d.hostname,
                        &d.vendor,
                        &d.model,
                    );
                }
            }
        }
        self.editing_mac = None;
        self.alias_draft.clear();
        self.set_notice(NoticeKind::Success, "已更新设备备注".to_string(), true);
    }

    fn handle_timers(&mut self, ui: &mut Ui<'_>) {
        if let Some(notice) = &self.notice
            && let Some(exp) = notice.expires_at
        {
            if Instant::now() >= exp {
                self.notice = None;
            } else {
                ui.request_repaint_after(exp.saturating_duration_since(Instant::now()));
            }
        }

        if self.cfg.refresh_interval_secs > 0
            && self.cfg.is_connection_configured()
            && self.pending_count == 0
        {
            let interval = Duration::from_secs(self.cfg.refresh_interval_secs);
            match self.last_refresh_at {
                Some(last) if last.elapsed() >= interval => self.trigger_refresh(),
                Some(last) => ui.request_repaint_after(interval.saturating_sub(last.elapsed())),
                None => {}
            }
        }
    }

    fn render_header(&mut self, ui: &mut Ui<'_>, compact: bool) {
        let pad_x = if compact { 12.0 } else { 24.0 };
        ui.column()
            .w_fill()
            .px(pad_x)
            .pt(if compact { 12.0 } else { 18.0 })
            .pb(10.0)
            .gap(10.0)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .justify_between()
                    .gap(8.0)
                    .children(|ui| {
                        ui.row().items_center().gap(10.0).children(|ui| {
                            ui.heading("iKuai 分组开关");
                            if !compact && self.cfg.is_connection_configured() {
                                ui.text(self.cfg.normalized_router_url()).text_sm().muted();
                            }
                        });
                        ui.row().items_center().gap(6.0).children(|ui| {
                            let refresh = ui
                                .button(if compact { "" } else { "刷新" })
                                .icon(IconName::Refresh)
                                .outline()
                                .small()
                                .loading(self.loading);
                            if refresh.clicked() {
                                self.trigger_refresh();
                            }
                            let theme_icon = if self.dark_mode {
                                IconName::Sun
                            } else {
                                IconName::Moon
                            };
                            if ui
                                .button("")
                                .icon(theme_icon)
                                .icon_only()
                                .ghost()
                                .small()
                                .clicked()
                            {
                                self.dark_mode = !self.dark_mode;
                            }
                        });
                    });

                ui.row().w_fill().gap(6.0).children(|ui| {
                    for (tab, label) in [
                        (Tab::Devices, "设备"),
                        (Tab::Group, "代理组"),
                        (Tab::Settings, "设置"),
                    ] {
                        let btn = ui.button(label).small();
                        let btn = if self.tab == tab {
                            btn.primary()
                        } else {
                            btn.ghost()
                        };
                        if btn.clicked() {
                            self.tab = tab;
                        }
                    }
                });
            });
        ui.separator();
    }

    fn render_notice(&mut self, ui: &mut Ui<'_>, pad_x: f32) {
        let Some(notice) = &self.notice else {
            return;
        };
        let t = ui.theme();
        let color = match notice.kind {
            NoticeKind::Success => t.success,
            NoticeKind::Error => t.danger,
        };
        let text = notice.text.clone();
        let mut close = false;
        ui.row().w_fill().px(pad_x).pt(10.0).children(|ui| {
            ui.row()
                .w_fill()
                .p(10.0)
                .gap(8.0)
                .items_center()
                .justify_between()
                .rounded(8.0)
                .bg(t.muted)
                .border(1.0, color)
                .children(|ui| {
                    ui.text(text).text_sm().text_color(color).w_fill();
                    if ui.button("关闭").ghost().small().clicked() {
                        close = true;
                    }
                });
        });
        if close {
            self.notice = None;
        }
    }

    fn render_overview(&mut self, ui: &mut Ui<'_>, compact: bool) {
        let t = ui.theme();
        let (total, online, proxied, rule_enabled, rule_nexthop, updated) = match &self.snapshot {
            Some(s) => (
                s.devices.len(),
                s.devices.iter().filter(|d| d.online).count(),
                s.devices.iter().filter(|d| d.in_proxy_group).count() + s.group.orphan_ips.len(),
                s.group.rule_enabled,
                if s.group.rule_nexthop.is_empty() {
                    self.cfg.honk_ip.clone()
                } else {
                    s.group.rule_nexthop.clone()
                },
                s.fetched_at_label.clone(),
            ),
            None => (0, 0, 0, false, self.cfg.honk_ip.clone(), String::new()),
        };

        let target_label = if rule_nexthop.trim().is_empty() {
            "未配置".to_string()
        } else {
            rule_nexthop
        };

        ui.column()
            .w_fill()
            .p(14.0)
            .gap(10.0)
            .rounded(10.0)
            .bg(t.surface)
            .border(1.0, t.border)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .justify_between()
                    .gap(8.0)
                    .flex_wrap()
                    .children(|ui| {
                        ui.row()
                            .gap(14.0)
                            .items_center()
                            .flex_wrap()
                            .children(|ui| {
                                stat_chip(ui, "总设备", total);
                                stat_chip(ui, "在线", online);
                                stat_chip(ui, "代理组", proxied);
                                ui.column().gap(2.0).children(|ui| {
                                    ui.text("Honk 转发 IP").text_sm().muted();
                                    ui.text(target_label).text_sm().font_medium().mono();
                                });
                            });

                        ui.row().gap(8.0).items_center().children(|ui| {
                            let status_text = if rule_enabled {
                                "分流已启用"
                            } else {
                                "全网直连"
                            };
                            let status_color = if rule_enabled {
                                t.success
                            } else {
                                t.muted_foreground
                            };
                            ui.text(status_text)
                                .text_sm()
                                .font_medium()
                                .text_color(status_color);
                            let btn_label = if rule_enabled {
                                "暂停分流"
                            } else {
                                "启用分流"
                            };
                            let btn = ui
                                .button(btn_label)
                                .small()
                                .disabled(self.pending_count > 0);
                            let btn = if rule_enabled {
                                btn.outline()
                            } else {
                                btn.primary()
                            };
                            if btn.clicked() {
                                self.trigger_rule_enabled(!rule_enabled);
                            }
                        });
                    });

                if !compact && !updated.is_empty() {
                    ui.text(format_args!("最近同步：{updated}"))
                        .text_sm()
                        .muted();
                }
            });
    }

    fn render_devices_tab(&mut self, ui: &mut Ui<'_>, compact: bool) {
        if !self.cfg.is_connection_configured() {
            self.render_unconfigured(ui);
            return;
        }

        self.render_overview(ui, compact);

        // Filter & Search bar
        ui.column().w_fill().gap(8.0).children(|ui| {
            ui.row()
                .w_fill()
                .gap(6.0)
                .flex_wrap()
                .items_center()
                .children(|ui| {
                    for (filter, label) in [
                        (DeviceFilter::All, "全部"),
                        (DeviceFilter::Online, "在线"),
                        (DeviceFilter::Proxy, "代理组"),
                        (DeviceFilter::Direct, "直连"),
                    ] {
                        let btn = ui.button(label).small();
                        let btn = if self.filter == filter {
                            btn.primary()
                        } else {
                            btn.outline()
                        };
                        if btn.clicked() {
                            self.filter = filter;
                        }
                    }
                });
            ui.text_input(&mut self.search)
                .placeholder("搜索备注、主机名、IP、MAC 或厂商…")
                .icon(IconName::Search)
                .clearable()
                .w_fill();
        });

        let filtered: Vec<Device> = self
            .snapshot
            .as_ref()
            .map(|s| {
                s.devices
                    .iter()
                    .filter(|d| match self.filter {
                        DeviceFilter::All => true,
                        DeviceFilter::Online => d.online,
                        DeviceFilter::Proxy => d.in_proxy_group,
                        DeviceFilter::Direct => !d.in_proxy_group,
                    })
                    .filter(|d| d.matches_query(&self.search))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();

        if self.snapshot.is_none() {
            ui.column()
                .w_fill()
                .p(28.0)
                .items_center()
                .gap(8.0)
                .children(|ui| {
                    let msg = if self.loading {
                        "正在从爱快拉取设备列表…"
                    } else {
                        "尚未获取设备数据，请点击「刷新」"
                    };
                    ui.text(msg).muted();
                });
            return;
        }

        if filtered.is_empty() {
            ui.column()
                .w_fill()
                .p(24.0)
                .items_center()
                .gap(6.0)
                .children(|ui| {
                    ui.text("没有匹配的设备").muted();
                });
            return;
        }

        ui.column().w_fill().gap(8.0).children(|ui| {
            for dev in filtered {
                self.render_device_card(ui, &dev, compact);
            }
        });
    }

    fn render_device_card(&mut self, ui: &mut Ui<'_>, dev: &Device, compact: bool) {
        let t = ui.theme();
        let is_busy = self.busy_ips.contains(&dev.ip);
        let is_editing = self.editing_mac.as_deref() == Some(dev.mac.as_str());
        let border_color = if dev.in_proxy_group {
            t.accent
        } else {
            t.border
        };

        ui.column()
            .w_fill()
            .p(12.0)
            .gap(8.0)
            .rounded(10.0)
            .bg(t.surface)
            .border(1.0, border_color)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .justify_between()
                    .gap(10.0)
                    .children(|ui| {
                        ui.column().w_fill().gap(4.0).children(|ui| {
                            ui.row().gap(6.0).items_center().flex_wrap().children(|ui| {
                                ui.text(&dev.display_name).font_medium();
                                if dev.online {
                                    ui.text("在线").text_sm().text_color(t.success);
                                } else {
                                    ui.text("离线").text_sm().muted();
                                }
                                if dev.static_bound {
                                    ui.text("静态绑定").text_sm().text_color(t.accent);
                                }
                                if dev.randomized_mac {
                                    ui.text("随机 MAC").text_sm().text_color(t.warning);
                                }
                            });

                            let meta = if compact {
                                format!("{} · {}", dev.ip, dev.connection_summary())
                            } else {
                                format!("{} · {} · {}", dev.ip, dev.mac, dev.connection_summary())
                            };
                            ui.text(meta).text_sm().mono().muted();

                            if dev.online {
                                let traffic = format!(
                                    "↑ {}  ↓ {}  ·  累计 ↑{} ↓{}  ·  连接 {}",
                                    format_rate(dev.upload_bps),
                                    format_rate(dev.download_bps),
                                    format_bytes(dev.total_up),
                                    format_bytes(dev.total_down),
                                    dev.connections
                                );
                                ui.text(traffic).text_sm().muted();
                            }
                        });

                        ui.row().items_center().gap(8.0).children(|ui| {
                            if ui.button("备注").ghost().small().clicked() {
                                if is_editing {
                                    self.editing_mac = None;
                                } else {
                                    self.editing_mac = Some(dev.mac.clone());
                                    self.alias_draft = dev.custom_alias.clone();
                                }
                            }
                            let mut enabled = dev.in_proxy_group;
                            let sw_label = if is_busy {
                                "同步中"
                            } else if enabled {
                                "代理"
                            } else {
                                "直连"
                            };
                            let resp = ui.switch(&mut enabled, sw_label);
                            if resp.changed() && !is_busy && self.pending_count == 0 {
                                self.trigger_set_device_proxy(dev, enabled);
                            }
                        });
                    });

                if is_editing {
                    ui.row().w_fill().gap(8.0).items_center().children(|ui| {
                        ui.text_input(&mut self.alias_draft)
                            .placeholder("输入本地备注名（留空清除）")
                            .w_fill();
                        if ui.button("保存").primary().small().clicked() {
                            let mac = dev.mac.clone();
                            let draft = self.alias_draft.clone();
                            self.save_alias(&mac, &draft);
                        }
                        if ui.button("取消").outline().small().clicked() {
                            self.editing_mac = None;
                        }
                    });
                }
            });
    }

    fn render_group_tab(&mut self, ui: &mut Ui<'_>) {
        if !self.cfg.is_connection_configured() {
            self.render_unconfigured(ui);
            return;
        }
        let t = ui.theme();
        let Some(snap) = self.snapshot.clone() else {
            ui.text("请先点击刷新获取爱快分组与分流规则状态。").muted();
            return;
        };
        let g = &snap.group;

        // Rule info card
        ui.column()
            .w_fill()
            .p(16.0)
            .gap(10.0)
            .rounded(10.0)
            .bg(t.surface)
            .border(1.0, t.border)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(8.0)
                    .children(|ui| {
                        ui.heading(format_args!("分流规则：{}", g.rule_name));
                        let rule_state = match (g.rule_id, g.rule_enabled) {
                            (None, _) => ("未创建", t.muted_foreground),
                            (Some(_), true) => ("运行中", t.success),
                            (Some(_), false) => ("已暂停", t.warning),
                        };
                        ui.text(rule_state.0)
                            .text_sm()
                            .font_medium()
                            .text_color(rule_state.1);
                    });
                ui.text(format_args!(
                    "规则 ID：{:?}  ·  优先级：{}  ·  LAN 接口：{}",
                    g.rule_id,
                    g.rule_priority,
                    if g.rule_interface.is_empty() {
                        &self.cfg.lan_interface
                    } else {
                        &g.rule_interface
                    }
                ))
                .text_sm()
                .muted();
                ui.text(format_args!(
                    "转发下一跳（Honk IP）：{}",
                    if g.rule_nexthop.is_empty() {
                        "未设置"
                    } else {
                        &g.rule_nexthop
                    }
                ))
                .text_sm()
                .mono();
                if !g.rule_excluded_cidrs.is_empty() {
                    ui.text(format_args!(
                        "排除目的网段：{}",
                        g.rule_excluded_cidrs.join(", ")
                    ))
                    .text_sm()
                    .muted();
                }
                if g.rule_id.is_some() && !g.rule_uses_object {
                    ui.text("提示：当前规则未引用配置的 IP 对象名，建议点击下方「同步规则」。")
                        .text_sm()
                        .text_color(t.warning);
                }
                ui.row().gap(8.0).flex_wrap().children(|ui| {
                    let sync_btn = ui
                        .button("同步规则配置")
                        .primary()
                        .small()
                        .disabled(self.pending_count > 0);
                    if sync_btn.clicked() {
                        self.trigger_sync_rule();
                    }
                    let toggle_btn = ui
                        .button(if g.rule_enabled {
                            "暂停规则（全直连）"
                        } else {
                            "启用规则"
                        })
                        .outline()
                        .small()
                        .disabled(self.pending_count > 0);
                    if toggle_btn.clicked() {
                        self.trigger_rule_enabled(!g.rule_enabled);
                    }
                });
            });

        // IP group members card
        ui.column()
            .w_fill()
            .p(16.0)
            .gap(10.0)
            .rounded(10.0)
            .bg(t.surface)
            .border(1.0, t.border)
            .children(|ui| {
                ui.heading(format_args!(
                    "代理组「{}」（{} 个 IP）",
                    g.group_name,
                    g.member_ips.len()
                ));
                if g.member_ips.is_empty() {
                    ui.text("当前代理组为空，所有设备直连宽带。")
                        .text_sm()
                        .muted();
                } else {
                    for ip in &g.member_ips {
                        let matched = snap.devices.iter().find(|d| d.ip == *ip).cloned();
                        let label = matched
                            .as_ref()
                            .map(|d| d.display_name.clone())
                            .unwrap_or_else(|| "未匹配到设备（孤立 IP）".to_string());
                        ui.row()
                            .w_fill()
                            .p(8.0)
                            .items_center()
                            .justify_between()
                            .rounded(6.0)
                            .bg(t.muted)
                            .children(|ui| {
                                ui.column().gap(2.0).children(|ui| {
                                    ui.text(label).text_sm().font_medium();
                                    ui.text(ip).text_sm().mono().muted();
                                });
                                let rm = ui
                                    .button("移出")
                                    .outline()
                                    .small()
                                    .disabled(self.pending_count > 0);
                                if rm.clicked() {
                                    if let Some(dev) = matched {
                                        self.trigger_set_device_proxy(&dev, false);
                                    } else {
                                        self.trigger_remove_orphan(ip);
                                    }
                                }
                            });
                    }
                }
            });
    }

    fn render_settings_tab(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        ui.column()
            .w_fill()
            .p(16.0)
            .gap(14.0)
            .rounded(10.0)
            .bg(t.surface)
            .border(1.0, t.border)
            .children(|ui| {
                ui.heading("连接与分流配置");
                ui.text("所有地址、凭据与分组名均可自由配置，仅保存在当前设备本地。")
                    .text_sm()
                    .muted();

                ui.field("爱快路由器地址").children(|ui| {
                    ui.text_input(&mut self.form.router_url)
                        .placeholder("例如 https://192.168.1.1")
                        .w_fill();
                });
                ui.field("API Bearer Token").children(|ui| {
                    ui.text_input(&mut self.form.bearer_token)
                        .placeholder("在爱快或 ikuai-cli 获取的 Bearer Token")
                        .password()
                        .revealable()
                        .w_fill();
                });
                ui.switch(&mut self.form.insecure_tls, "信任自签名 HTTPS 证书");

                ui.separator();

                ui.field("Honk 旁路由转发目标 IP").children(|ui| {
                    ui.text_input(&mut self.form.honk_ip)
                        .placeholder("填写 Honk 所在 IP 或 Keepalived VIP")
                        .w_fill();
                });
                ui.grid(180.0).w_fill().gap(10.0).children(|ui| {
                    ui.field("LAN 接口名").children(|ui| {
                        ui.text_input(&mut self.form.lan_interface)
                            .placeholder("lan1")
                            .w_fill();
                    });
                    ui.field("代理组 IP 对象名").children(|ui| {
                        ui.text_input(&mut self.form.group_name)
                            .placeholder("proxy_devices")
                            .w_fill();
                    });
                    ui.field("分流规则名").children(|ui| {
                        ui.text_input(&mut self.form.rule_name)
                            .placeholder("proxy_to_honk")
                            .w_fill();
                    });
                    ui.field("规则优先级").children(|ui| {
                        ui.text_input(&mut self.form.rule_priority)
                            .placeholder("10")
                            .w_fill();
                    });
                });

                ui.field("排除的目的网段（CIDR，逗号分隔）").children(|ui| {
                    ui.text_input(&mut self.form.excluded_cidrs)
                        .placeholder("10.0.0.0/8,172.16.0.0/12,192.168.0.0/16")
                        .w_fill();
                });

                ui.row()
                    .w_fill()
                    .gap(16.0)
                    .flex_wrap()
                    .items_center()
                    .children(|ui| {
                        ui.switch(
                            &mut self.form.auto_static_dhcp,
                            "加入代理组时自动创建 DHCP 静态绑定（不改网关/DNS）",
                        );
                        ui.column().w(200.0).children(|ui| {
                            ui.field("自动刷新间隔（秒，0 为手动）").children(|ui| {
                                ui.text_input(&mut self.form.refresh_interval_secs)
                                    .placeholder("0")
                                    .w_fill();
                            });
                        });
                    });

                ui.row().gap(8.0).flex_wrap().children(|ui| {
                    if ui.button("保存设置").outline().clicked() {
                        self.save_settings();
                    }
                    if ui
                        .button("保存并测试连接")
                        .primary()
                        .loading(self.loading)
                        .clicked()
                        && self.save_settings()
                    {
                        self.trigger_test_connection();
                    }
                    if ui
                        .button("保存并同步分流规则")
                        .outline()
                        .disabled(self.pending_count > 0)
                        .clicked()
                        && self.save_settings()
                    {
                        self.trigger_sync_rule();
                    }
                });

                ui.text(format_args!("本地配置文件：{}", self.config_path.display()))
                    .text_sm()
                    .mono()
                    .muted();
            });
    }

    fn render_unconfigured(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        ui.column()
            .w_fill()
            .p(28.0)
            .gap(12.0)
            .items_center()
            .rounded(10.0)
            .bg(t.surface)
            .border(1.0, t.border)
            .children(|ui| {
                ui.heading("尚未配置爱快连接");
                ui.text("请先前往「设置」填写爱快地址、API Bearer Token 与 Honk 旁路由 IP。")
                    .text_sm()
                    .muted();
                if ui.button("前往设置").primary().clicked() {
                    self.tab = Tab::Settings;
                }
            });
    }
}

impl App for GroupSwitchApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.ensure_worker(ui);
        self.drain_events();
        self.handle_timers(ui);

        let desired_theme = if self.dark_mode {
            Theme::dark()
        } else {
            Theme::light()
        };
        if ui.theme().is_dark() != desired_theme.is_dark() {
            ui.set_theme(desired_theme);
        }

        let compact = ui.available_width() < 680.0;
        let pad = if compact { 12.0 } else { 24.0 };

        ui.column().fill().children(|ui| {
            self.render_header(ui, compact);
            self.render_notice(ui, pad);
            ui.scroll().fill().children(|ui| {
                ui.column()
                    .w_fill()
                    .p(pad)
                    .gap(12.0)
                    .children(|ui| match self.tab {
                        Tab::Devices => self.render_devices_tab(ui, compact),
                        Tab::Group => self.render_group_tab(ui),
                        Tab::Settings => self.render_settings_tab(ui),
                    });
            });
        });
    }
}

fn stat_chip(ui: &mut Ui<'_>, label: &str, value: usize) {
    ui.column().gap(2.0).children(|ui| {
        ui.text(label).text_sm().muted();
        ui.text(format_args!("{value}")).text_sm().font_medium();
    });
}
