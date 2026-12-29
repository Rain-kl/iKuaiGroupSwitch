use crate::config;
use crate::design::{
    CARD_RADIUS, PILL_RADIUS, Palette, PillOpts, render_orb, sheet_divider, soft_pill, status_dot,
    tactile_circle_btn, tactile_pill_btn, tactile_switch,
};
use crate::model::{
    AppConfig, ClusterSnapshot, Device, DeviceFilter, format_bytes, format_rate, is_valid_ipv4,
    normalize_mac,
};
use crate::service::{WorkerCmd, WorkerEvent, WorkerHandle};
use cpui::{App, Bitmap, IconName, Ui};

const LOGO_DARK_PNG: &[u8] = include_bytes!("../assets/logo-mark-dark-128.png");
const LOGO_LIGHT_PNG: &[u8] = include_bytes!("../assets/logo-mark-light-128.png");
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
    protected_ips: String,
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
            protected_ips: cfg.protected_ips.clone(),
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
        cfg.protected_ips = self.protected_ips.trim().to_string();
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
    expanded_mac: Option<String>,
    alias_draft: String,
    confirm_delete_static_id: Option<u64>,
    dark_mode: bool,
    logo_dark: Option<Bitmap>,
    logo_light: Option<Bitmap>,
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
            filter: DeviceFilter::Online,
            search: String::new(),
            snapshot: None,
            worker: None,
            loading: false,
            busy_ips: BTreeSet::new(),
            pending_count: 0,
            notice: None,
            expanded_mac: None,
            alias_draft: String::new(),
            confirm_delete_static_id: None,
            dark_mode: false,
            logo_dark: Bitmap::from_png(LOGO_DARK_PNG).ok(),
            logo_light: Bitmap::from_png(LOGO_LIGHT_PNG).ok(),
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

    fn trigger_delete_static_binding(&mut self, dev: &Device, id: u64) {
        self.confirm_delete_static_id = None;
        self.expanded_mac = None;
        if let Some(worker) = &self.worker {
            self.busy_ips.insert(dev.ip.clone());
            self.pending_count += 1;
            worker.send(WorkerCmd::DeleteStaticBinding {
                cfg: self.cfg.clone(),
                id,
                mac: dev.mac.clone(),
                ip: dev.ip.clone(),
            });
        }
    }

    fn trigger_rule_enabled(&mut self, enabled: bool) {
        if enabled && let Err(err) = self.cfg.validate_for_forwarding() {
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
        self.expanded_mac = None;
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

    fn summary_stats(&self) -> (usize, usize, usize, bool, String, String) {
        match &self.snapshot {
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
        }
    }

    fn render_top_bar(&mut self, ui: &mut Ui<'_>, p: Palette, compact: bool) {
        let title = if compact {
            match self.tab {
                Tab::Devices => "IGSwitch",
                Tab::Group => "代理组",
                Tab::Settings => "设置",
            }
        } else {
            "IGSwitch"
        };
        let connected = self.cfg.is_connection_configured() && self.snapshot.is_some();
        let rule_enabled = self.snapshot.as_ref().is_some_and(|s| s.group.rule_enabled);

        ui.row()
            .w_fill()
            .items_center()
            .justify_between()
            .gap(10.0)
            .children(|ui| {
                ui.row().items_center().gap(10.0).children(|ui| {
                    let show_logo = !compact || self.tab == Tab::Devices;
                    if show_logo
                        && let Some(logo) = if p.is_dark {
                            self.logo_light.as_ref()
                        } else {
                            self.logo_dark.as_ref()
                        }
                    {
                        ui.image(logo).size(22.0, 22.0);
                    }
                    ui.text(title)
                        .text_size(21.0)
                        .font_semibold()
                        .letter_spacing(-0.4)
                        .text_color(p.text_primary);

                    if compact && self.tab == Tab::Group && self.snapshot.is_some() {
                        let (label, fg, bg) = if rule_enabled {
                            ("● 分流中", p.accent, p.accent_soft)
                        } else {
                            ("● 已暂停", p.warning, p.warning_soft)
                        };
                        soft_pill(ui, label, fg, bg);
                    } else if self.tab == Tab::Devices || !compact {
                        let (label, fg, bg) = if connected {
                            ("● 已连接", p.accent, p.accent_soft)
                        } else if self.cfg.is_connection_configured() {
                            ("● 待同步", p.text_secondary, p.well)
                        } else {
                            ("● 未配置", p.warning, p.warning_soft)
                        };
                        soft_pill(ui, label, fg, bg);
                    }
                });

                ui.row().items_center().gap(10.0).children(|ui| {
                    let btn_size = if compact { 40.0 } else { 38.0 };
                    let refresh_icon = if self.loading {
                        IconName::RotateCcw
                    } else {
                        IconName::Refresh
                    };
                    if tactile_circle_btn(ui, p, refresh_icon, btn_size, 17.0, "刷新")
                        && !self.loading
                    {
                        self.trigger_refresh();
                    }
                    let theme_icon = if self.dark_mode {
                        IconName::Sun
                    } else {
                        IconName::Moon
                    };
                    if tactile_circle_btn(ui, p, theme_icon, btn_size, 17.0, "切换主题") {
                        self.dark_mode = !self.dark_mode;
                    }
                });
            });
    }

    fn render_orb_hero(&mut self, ui: &mut Ui<'_>, p: Palette, desktop: bool) {
        let (total, online, proxied, rule_enabled, nexthop, updated) = self.summary_stats();
        let orb_size = if desktop { 156.0 } else { 114.0 };
        let halo_pad = if desktop { 24.0 } else { 18.0 };
        let num_size = if desktop { 56.0 } else { 44.0 };

        let rule_present = self
            .snapshot
            .as_ref()
            .is_some_and(|s| s.group.rule_id.is_some());
        let active = rule_enabled && proxied > 0;
        let numeral = if self.snapshot.is_some() {
            proxied.to_string()
        } else {
            "—".to_string()
        };

        let status_label = if !self.cfg.is_connection_configured() {
            "尚未连接爱快"
        } else if self.snapshot.is_none() {
            if self.loading {
                "正在同步设备…"
            } else {
                "点击刷新开始"
            }
        } else if rule_present && !rule_enabled {
            "规则停用但仍存在，请清理"
        } else if rule_enabled {
            "分流中 · 代理设备"
        } else {
            "全网直连 · 规则已暂停"
        };

        let target_label = if nexthop.trim().is_empty() {
            "未配置 Honk IP".to_string()
        } else {
            format!("Honk {}", nexthop.trim())
        };

        let meta_line = if self.snapshot.is_some() {
            format!("{online} 在线 · {total} 总计 · {target_label}")
        } else {
            target_label
        };

        ui.column()
            .w_fill()
            .items_center()
            .gap(if desktop { 14.0 } else { 8.0 })
            .py(if desktop { 16.0 } else { 0.0 })
            .children(|ui| {
                render_orb(ui, p, orb_size, halo_pad, &numeral, num_size, active);

                ui.column().items_center().gap(4.0).children(|ui| {
                    ui.text(status_label)
                        .text_size(14.5)
                        .font_semibold()
                        .text_color(p.text_primary);
                    ui.text(meta_line)
                        .text_size(12.0)
                        .tabular_nums(true)
                        .text_color(p.text_secondary);
                    if desktop && !updated.is_empty() {
                        ui.text(format_args!("最近同步 {updated}"))
                            .text_size(11.0)
                            .tabular_nums(true)
                            .text_color(p.text_tertiary);
                    }
                });

                if self.cfg.is_connection_configured() {
                    let (btn_label, dot_color, is_primary) = if rule_present && !rule_enabled {
                        ("清理停用规则", None, false)
                    } else if rule_enabled {
                        ("暂停分流", Some(p.accent), false)
                    } else {
                        ("启用分流", None, true)
                    };
                    if tactile_pill_btn(
                        ui,
                        p,
                        btn_label,
                        PillOpts {
                            dot: dot_color,
                            primary: is_primary,
                            disabled: self.pending_count > 0,
                            fill_w: false,
                            height: 40.0,
                        },
                    ) {
                        self.trigger_rule_enabled(!rule_present);
                    }
                } else if tactile_pill_btn(
                    ui,
                    p,
                    "前往设置",
                    PillOpts {
                        primary: true,
                        height: 42.0,
                        ..PillOpts::default()
                    },
                ) {
                    self.tab = Tab::Settings;
                }
            });
    }

    fn render_notice(&mut self, ui: &mut Ui<'_>, p: Palette) {
        let Some(notice) = &self.notice else {
            return;
        };
        let (fg, bg) = match notice.kind {
            NoticeKind::Success => (p.accent, p.accent_soft),
            NoticeKind::Error => (p.danger, p.danger_soft),
        };
        let text = notice.text.clone();
        let mut close = false;
        ui.row()
            .w_fill()
            .px(14.0)
            .py(10.0)
            .gap(10.0)
            .rounded(20.0)
            .bg(bg)
            .border(1.0, fg.alpha(0.25))
            .items_center()
            .children(|ui| {
                status_dot(ui, fg, 7.0);
                ui.column().w_fill().min_w(0.0).children(|ui| {
                    ui.text(text).text_size(12.5).text_color(fg).w_fill();
                });
                let (_, resp) = ui
                    .row()
                    .w(46.0)
                    .min_w(46.0)
                    .h(26.0)
                    .rounded(PILL_RADIUS)
                    .items_center()
                    .justify_center()
                    .hover(|s| s.bg(fg.alpha(0.10)))
                    .children_with_response(|ui| {
                        ui.text("关闭").text_size(12.0).font_medium().text_color(fg);
                    });
                if resp.clicked() {
                    close = true;
                }
            });
        if close {
            self.notice = None;
        }
    }

    fn render_filter_and_search(&mut self, ui: &mut Ui<'_>, p: Palette, compact: bool) {
        let render_track = |app: &mut GroupSwitchApp, ui: &mut Ui<'_>, fill: bool| {
            let mut track = ui
                .row()
                .p(4.0)
                .gap(2.0)
                .rounded(PILL_RADIUS)
                .bg(p.well)
                .border(1.0, p.well_border)
                .items_center();
            if fill {
                track = track.w_fill();
            }
            track.children(|ui| {
                for (filter, label) in [
                    (DeviceFilter::All, "全部"),
                    (DeviceFilter::Online, "在线"),
                    (DeviceFilter::Proxy, "代理"),
                    (DeviceFilter::Direct, "直连"),
                ] {
                    let selected = app.filter == filter;
                    let mut seg = ui
                        .row()
                        .h(32.0)
                        .px(if fill { 8.0 } else { 14.0 })
                        .rounded(PILL_RADIUS)
                        .items_center()
                        .justify_center();
                    if fill {
                        seg = seg.w_fill();
                    }
                    if selected {
                        seg = seg
                            .bg(p.raised_top)
                            .border(1.0, p.card_rim)
                            .box_shadow(p.button_shadow());
                    } else {
                        seg = seg.hover(|s| s.bg(p.surface.alpha(0.45)));
                    }
                    let (_, resp) = seg.children_with_response(|ui| {
                        ui.text(label)
                            .text_size(13.0)
                            .font_medium()
                            .text_color(if selected {
                                p.text_primary
                            } else {
                                p.text_secondary
                            });
                    });
                    if resp.clicked() {
                        app.filter = filter;
                    }
                }
            });
        };

        let render_search = |app: &mut GroupSwitchApp, ui: &mut Ui<'_>, fill: bool| {
            let mut box_row = ui
                .row()
                .h(40.0)
                .px(14.0)
                .gap(8.0)
                .rounded(PILL_RADIUS)
                .bg(p.well)
                .border(1.0, p.well_border)
                .items_center();
            box_row = if fill {
                box_row.w_fill()
            } else {
                box_row.w(240.0)
            };
            box_row.children(|ui| {
                ui.icon(IconName::Search)
                    .size(15.0)
                    .text_color(p.text_tertiary);
                ui.text_input(&mut app.search)
                    .placeholder("搜索设备、IP 或备注…")
                    .unframed()
                    .clearable()
                    .w_fill();
            });
        };

        if compact {
            ui.column().w_fill().gap(10.0).children(|ui| {
                render_track(self, ui, true);
                render_search(self, ui, true);
            });
        } else {
            ui.row()
                .w_fill()
                .gap(12.0)
                .items_center()
                .justify_between()
                .children(|ui| {
                    render_track(self, ui, false);
                    render_search(self, ui, true);
                });
        }
    }

    fn render_devices_content(&mut self, ui: &mut Ui<'_>, p: Palette, compact: bool) {
        if !self.cfg.is_connection_configured() {
            self.render_unconfigured(ui, p);
            return;
        }

        if compact {
            self.render_orb_hero(ui, p, false);
        }

        self.render_filter_and_search(ui, p, compact);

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

        let offline_proxied: Vec<Device> = if self.filter == DeviceFilter::Online {
            self.snapshot
                .as_ref()
                .map(|s| {
                    s.devices
                        .iter()
                        .filter(|d| !d.online && d.in_proxy_group)
                        .filter(|d| d.matches_query(&self.search))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        if self.snapshot.is_none() {
            self.render_empty_card(
                ui,
                p,
                if self.loading {
                    "正在从爱快拉取设备…"
                } else {
                    "尚未获取设备列表，点击右上角刷新按钮"
                },
            );
            return;
        }

        if filtered.is_empty() && offline_proxied.is_empty() {
            let msg = if self.filter == DeviceFilter::Online && self.search.trim().is_empty() {
                "当前没有在线设备，可切换到「全部」查看离线记录"
            } else {
                "没有符合条件的设备"
            };
            self.render_empty_card(ui, p, msg);
            return;
        }

        if !filtered.is_empty() {
            ui.column()
                .w_fill()
                .py(6.0)
                .rounded(CARD_RADIUS)
                .bg(p.surface)
                .border(1.0, p.card_rim)
                .box_shadow(p.card_shadow())
                .children(|ui| {
                    let len = filtered.len();
                    for (idx, dev) in filtered.into_iter().enumerate() {
                        self.render_device_row(ui, p, &dev, compact);
                        if idx + 1 < len {
                            sheet_divider(ui, p, 20.0);
                        }
                    }
                });
        }

        if !offline_proxied.is_empty() {
            section_heading(ui, p, "离线（仍在代理组）");
            ui.column()
                .w_fill()
                .py(6.0)
                .rounded(CARD_RADIUS)
                .bg(p.surface)
                .border(1.0, p.card_rim)
                .box_shadow(p.card_shadow())
                .children(|ui| {
                    let len = offline_proxied.len();
                    for (idx, dev) in offline_proxied.into_iter().enumerate() {
                        self.render_device_row(ui, p, &dev, compact);
                        if idx + 1 < len {
                            sheet_divider(ui, p, 20.0);
                        }
                    }
                });
        }
    }

    fn render_device_row(&mut self, ui: &mut Ui<'_>, p: Palette, dev: &Device, compact: bool) {
        let is_busy = self.busy_ips.contains(&dev.ip);
        let is_expanded = self.expanded_mac.as_deref() == Some(dev.mac.as_str());
        let dot_color = if dev.online {
            p.accent
        } else {
            p.text_tertiary.alpha(0.6)
        };
        let subtitle = if !dev.online {
            format!("{} · 离线", dev.ip)
        } else if !dev.ssid.is_empty() {
            format!("{} · {}", dev.ip, dev.ssid)
        } else if !dev.frequency.is_empty() {
            format!("{} · {}", dev.ip, dev.frequency.to_uppercase())
        } else {
            format!("{} · 有线", dev.ip)
        };

        ui.column().w_fill().children(|ui| {
            ui.row()
                .w_fill()
                .min_h(68.0)
                .px(20.0)
                .py(12.0)
                .gap(12.0)
                .items_center()
                .justify_between()
                .children(|ui| {
                    // Tapping the info area expands details & inline alias editor.
                    let (_, info_resp) =
                        ui.column().w_fill().gap(4.0).children_with_response(|ui| {
                            ui.row().gap(8.0).items_center().flex_wrap().children(|ui| {
                                status_dot(ui, dot_color, 8.0);
                                ui.text(&dev.display_name)
                                    .text_size(if compact { 15.0 } else { 14.5 })
                                    .font_medium()
                                    .text_color(p.text_primary);
                                if dev.randomized_mac {
                                    soft_pill(ui, "随机 MAC", p.warning, p.warning_soft);
                                }
                            });
                            ui.text(subtitle)
                                .text_size(12.5)
                                .mono()
                                .tabular_nums(true)
                                .text_color(p.text_secondary);
                        });
                    if info_resp.clicked() {
                        self.confirm_delete_static_id = None;
                        if is_expanded {
                            self.expanded_mac = None;
                        } else {
                            self.expanded_mac = Some(dev.mac.clone());
                            self.alias_draft = dev.custom_alias.clone();
                        }
                    }

                    let disabled = is_busy || self.pending_count > 0;
                    let on = dev.in_proxy_group;
                    if tactile_switch(ui, p, on, disabled, &dev.display_name) {
                        self.trigger_set_device_proxy(dev, !on);
                    }
                });

            if is_expanded {
                ui.column()
                    .w_fill()
                    .px(20.0)
                    .pb(16.0)
                    .gap(10.0)
                    .children(|ui| {
                        ui.column()
                            .w_fill()
                            .px(14.0)
                            .py(10.0)
                            .gap(6.0)
                            .rounded(18.0)
                            .bg(p.well)
                            .children(|ui| {
                                ui.row().gap(8.0).items_center().flex_wrap().children(|ui| {
                                    ui.text(format_args!("MAC {}", dev.mac))
                                        .text_size(11.5)
                                        .mono()
                                        .text_color(p.text_secondary);
                                    if dev.static_bound {
                                        soft_pill(ui, "静态绑定", p.accent, p.accent_soft);
                                    }
                                    if is_busy {
                                        soft_pill(ui, "同步中…", p.text_secondary, p.surface);
                                    }
                                });
                                if dev.randomized_mac {
                                    ui.text("提示：随机 MAC 切换网络后会生成新设备，建议在家庭 Wi-Fi 中关闭「私有无线局域网地址 / 随机 MAC」。")
                                        .text_size(11.5)
                                        .text_color(p.warning);
                                }
                                if dev.online {
                                    ui.text(format_args!(
                                        "↑ {}  ↓ {}  ·  累计 ↑{} ↓{}  ·  连接 {}",
                                        format_rate(dev.upload_bps),
                                        format_rate(dev.download_bps),
                                        format_bytes(dev.total_up),
                                        format_bytes(dev.total_down),
                                        dev.connections
                                    ))
                                    .text_size(11.5)
                                    .tabular_nums(true)
                                    .text_color(p.text_secondary);
                                }
                            });

                        ui.row().w_fill().gap(8.0).items_center().children(|ui| {
                            ui.row()
                                .w_fill()
                                .h(38.0)
                                .px(14.0)
                                .rounded(PILL_RADIUS)
                                .bg(p.well)
                                .border(1.0, p.well_border)
                                .items_center()
                                .children(|ui| {
                                    ui.text_input(&mut self.alias_draft)
                                        .placeholder("输入本地备注名（留空清除）")
                                        .unframed()
                                        .w_fill();
                                });
                            if tactile_pill_btn(
                                ui,
                                p,
                                "保存",
                                PillOpts {
                                    primary: true,
                                    height: 36.0,
                                    ..PillOpts::default()
                                },
                            ) {
                                let mac = dev.mac.clone();
                                let draft = self.alias_draft.clone();
                                self.save_alias(&mac, &draft);
                            }
                            if tactile_pill_btn(
                                ui,
                                p,
                                "取消",
                                PillOpts {
                                    height: 36.0,
                                    ..PillOpts::default()
                                },
                            ) {
                                self.confirm_delete_static_id = None;
                                self.expanded_mac = None;
                            }
                        });

                        if dev.static_bound
                            && !dev.online
                            && !dev.in_proxy_group
                            && let Some(static_id) = dev.static_id
                        {
                            let disabled = is_busy || self.pending_count > 0;
                            let confirming = self.confirm_delete_static_id == Some(static_id);
                            ui.row()
                                .w_fill()
                                .gap(8.0)
                                .items_center()
                                .justify_between()
                                .flex_wrap()
                                .children(|ui| {
                                    ui.text(if confirming {
                                        "将从爱快 DHCP 静态分配中永久删除该离线绑定"
                                    } else {
                                        "离线静态绑定 · 可清理废弃的旧记录"
                                    })
                                    .text_size(11.5)
                                    .text_color(if confirming {
                                        p.danger
                                    } else {
                                        p.text_tertiary
                                    });

                                    ui.row().gap(8.0).items_center().children(|ui| {
                                        if confirming {
                                            let (_, confirm_resp) = ui
                                                .row()
                                                .h(32.0)
                                                .px(14.0)
                                                .rounded(PILL_RADIUS)
                                                .bg(p.danger_soft)
                                                .border(1.0, p.danger.alpha(0.35))
                                                .items_center()
                                                .justify_center()
                                                .children_with_response(|ui| {
                                                    ui.text("确认删除")
                                                        .text_size(12.5)
                                                        .font_medium()
                                                        .text_color(p.danger);
                                                });
                                            if !disabled && confirm_resp.clicked() {
                                                self.trigger_delete_static_binding(dev, static_id);
                                            }
                                            if tactile_pill_btn(
                                                ui,
                                                p,
                                                "算了",
                                                PillOpts {
                                                    height: 32.0,
                                                    ..PillOpts::default()
                                                },
                                            ) {
                                                self.confirm_delete_static_id = None;
                                            }
                                        } else {
                                            let (_, del_resp) = ui
                                                .row()
                                                .h(32.0)
                                                .px(14.0)
                                                .rounded(PILL_RADIUS)
                                                .bg(p.danger_soft)
                                                .border(1.0, p.danger.alpha(0.25))
                                                .items_center()
                                                .justify_center()
                                                .children_with_response(|ui| {
                                                    ui.text("删除静态绑定")
                                                        .text_size(12.5)
                                                        .font_medium()
                                                        .text_color(if disabled {
                                                            p.text_tertiary
                                                        } else {
                                                            p.danger
                                                        });
                                                });
                                            if !disabled && del_resp.clicked() {
                                                self.confirm_delete_static_id = Some(static_id);
                                            }
                                        }
                                    });
                                });
                        }
                    });
            }
        });
    }

    fn render_group_content(&mut self, ui: &mut Ui<'_>, p: Palette) {
        if !self.cfg.is_connection_configured() {
            self.render_unconfigured(ui, p);
            return;
        }
        let Some(snap) = self.snapshot.clone() else {
            self.render_empty_card(ui, p, "请先刷新获取爱快分组与分流规则状态");
            return;
        };
        let g = &snap.group;
        let member_count = g.member_ips.len();
        let active = g.rule_enabled && member_count > 0;
        let rule_id_text = g
            .rule_id
            .map_or_else(|| "未创建".to_string(), |id| format!("规则 #{id}"));
        let iface = if g.rule_interface.is_empty() {
            self.cfg.lan_interface.clone()
        } else {
            g.rule_interface.clone()
        };
        let nexthop = if g.rule_nexthop.is_empty() && !self.cfg.honk_ip.is_empty() {
            self.cfg.honk_ip.clone()
        } else if g.rule_nexthop.is_empty() {
            "未设置".to_string()
        } else {
            g.rule_nexthop.clone()
        };

        // Top 28px organic rule hero card.
        ui.column()
            .w_fill()
            .p(20.0)
            .gap(16.0)
            .rounded(CARD_RADIUS)
            .bg(p.surface)
            .border(1.0, p.card_rim)
            .box_shadow(p.card_shadow())
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .justify_between()
                    .gap(12.0)
                    .children(|ui| {
                        ui.row().items_center().gap(14.0).children(|ui| {
                            render_orb(ui, p, 64.0, 8.0, &member_count.to_string(), 24.0, active);
                            ui.column().gap(4.0).children(|ui| {
                                ui.text("透明代理组")
                                    .text_size(16.0)
                                    .font_semibold()
                                    .text_color(p.text_primary);
                                ui.text(format_args!("Honk {nexthop}"))
                                    .text_size(12.5)
                                    .mono()
                                    .tabular_nums(true)
                                    .text_color(p.text_secondary);
                            });
                        });
                        soft_pill(
                            ui,
                            &rule_id_text,
                            if g.rule_id.is_some() {
                                p.accent
                            } else {
                                p.text_secondary
                            },
                            if g.rule_id.is_some() {
                                p.accent_soft
                            } else {
                                p.well
                            },
                        );
                    });

                // Recessed 20px metadata well.
                ui.column()
                    .w_fill()
                    .px(16.0)
                    .py(12.0)
                    .gap(8.0)
                    .rounded(20.0)
                    .bg(p.well)
                    .children(|ui| {
                        ui.row()
                            .w_fill()
                            .items_center()
                            .justify_between()
                            .gap(8.0)
                            .children(|ui| {
                                ui.text(format_args!("优先级 {}", g.rule_priority))
                                    .text_size(12.5)
                                    .tabular_nums(true)
                                    .text_color(p.text_primary);
                                ui.text(format_args!("接口 {iface} · {}", g.rule_name))
                                    .text_size(12.0)
                                    .mono()
                                    .text_color(p.text_secondary);
                            });
                        if !g.rule_excluded_cidrs.is_empty() {
                            ui.text(format_args!(
                                "排除私网段：{}",
                                g.rule_excluded_cidrs.join(", ")
                            ))
                            .text_size(11.5)
                            .mono()
                            .text_color(p.text_secondary);
                        }
                    });

                if g.rule_id.is_some() && !g.rule_sources_match {
                    ui.text("规则源地址与代理组不一致，请先暂停分流，再检查分组。")
                        .text_size(12.0)
                        .text_color(p.warning);
                }

                ui.row().w_fill().gap(10.0).children(|ui| {
                    if tactile_pill_btn(
                        ui,
                        p,
                        "同步规则",
                        PillOpts {
                            primary: true,
                            disabled: self.pending_count > 0,
                            fill_w: true,
                            height: 42.0,
                            ..PillOpts::default()
                        },
                    ) {
                        self.trigger_sync_rule();
                    }
                    let toggle_label = if g.rule_id.is_some() && !g.rule_enabled {
                        "清理停用规则"
                    } else if g.rule_enabled {
                        "暂停分流"
                    } else {
                        "启用分流"
                    };
                    if tactile_pill_btn(
                        ui,
                        p,
                        toggle_label,
                        PillOpts {
                            dot: if g.rule_enabled { Some(p.accent) } else { None },
                            disabled: self.pending_count > 0,
                            fill_w: true,
                            height: 42.0,
                            ..PillOpts::default()
                        },
                    ) {
                        self.trigger_rule_enabled(g.rule_id.is_none());
                    }
                });
            });

        // Section header.
        ui.row()
            .w_fill()
            .px(8.0)
            .pt(6.0)
            .items_center()
            .justify_between()
            .children(|ui| {
                ui.text("当前成员")
                    .text_size(13.0)
                    .font_medium()
                    .text_color(p.text_secondary);
                ui.text(format_args!("共 {member_count} 项"))
                    .text_size(12.0)
                    .tabular_nums(true)
                    .text_color(p.text_tertiary);
            });

        // 28px organic member sheet.
        ui.column()
            .w_fill()
            .py(6.0)
            .rounded(CARD_RADIUS)
            .bg(p.surface)
            .border(1.0, p.card_rim)
            .box_shadow(p.card_shadow())
            .children(|ui| {
                if g.member_ips.is_empty() {
                    ui.column().w_fill().p(24.0).items_center().children(|ui| {
                        ui.text("当前代理组为空，所有设备直连宽带。")
                            .text_size(13.0)
                            .text_color(p.text_secondary);
                    });
                    return;
                }
                for (idx, ip) in g.member_ips.iter().enumerate() {
                    let matched = snap.devices.iter().find(|d| d.ip == *ip).cloned();
                    ui.row()
                        .w_fill()
                        .min_h(66.0)
                        .px(20.0)
                        .py(12.0)
                        .gap(12.0)
                        .items_center()
                        .justify_between()
                        .children(|ui| {
                            ui.column().w_fill().gap(4.0).children(|ui| {
                                if let Some(dev) = &matched {
                                    ui.row().gap(8.0).items_center().children(|ui| {
                                        status_dot(
                                            ui,
                                            if dev.online {
                                                p.accent
                                            } else {
                                                p.text_tertiary
                                            },
                                            8.0,
                                        );
                                        ui.text(&dev.display_name)
                                            .text_size(15.0)
                                            .font_medium()
                                            .text_color(p.text_primary);
                                    });
                                    ui.text(format_args!(
                                        "{} · {}",
                                        dev.ip,
                                        dev.connection_summary()
                                    ))
                                    .text_size(12.5)
                                    .mono()
                                    .tabular_nums(true)
                                    .text_color(p.text_secondary);
                                } else {
                                    ui.row().gap(8.0).items_center().children(|ui| {
                                        status_dot(ui, p.warning, 8.0);
                                        ui.text(ip)
                                            .text_size(15.0)
                                            .mono()
                                            .tabular_nums(true)
                                            .font_medium()
                                            .text_color(p.text_primary);
                                        soft_pill(ui, "孤立 IP", p.warning, p.warning_soft);
                                    });
                                    ui.text("未关联在线或绑定设备")
                                        .text_size(12.0)
                                        .text_color(p.text_secondary);
                                }
                            });

                            if tactile_pill_btn(
                                ui,
                                p,
                                "移出",
                                PillOpts {
                                    disabled: self.pending_count > 0,
                                    height: 34.0,
                                    ..PillOpts::default()
                                },
                            ) {
                                if let Some(dev) = matched {
                                    self.trigger_set_device_proxy(&dev, false);
                                } else {
                                    self.trigger_remove_orphan(ip);
                                }
                            }
                        });
                    if idx + 1 < g.member_ips.len() {
                        sheet_divider(ui, p, 20.0);
                    }
                }
            });
    }

    fn render_settings_content(&mut self, ui: &mut Ui<'_>, p: Palette) {
        let field_label = |ui: &mut Ui<'_>, label: &str| {
            ui.text(label)
                .text_size(12.0)
                .font_medium()
                .text_color(p.text_secondary);
        };

        // Section 1: 连接
        section_heading(ui, p, "连接");
        ui.column()
            .w_fill()
            .p(20.0)
            .gap(14.0)
            .rounded(CARD_RADIUS)
            .bg(p.surface)
            .border(1.0, p.card_rim)
            .box_shadow(p.card_shadow())
            .children(|ui| {
                ui.column().w_fill().gap(6.0).children(|ui| {
                    field_label(ui, "爱快路由器地址");
                    recessed_input(
                        ui,
                        p,
                        &mut self.form.router_url,
                        "例如 https://192.168.1.1",
                        true,
                        false,
                    );
                });
                ui.column().w_fill().gap(6.0).children(|ui| {
                    field_label(ui, "API Bearer Token");
                    recessed_input(
                        ui,
                        p,
                        &mut self.form.bearer_token,
                        "填写路由器 API Bearer Token",
                        false,
                        true,
                    );
                });
                sheet_divider(ui, p, 0.0);
                ui.row()
                    .w_fill()
                    .items_center()
                    .justify_between()
                    .gap(10.0)
                    .children(|ui| {
                        ui.text("信任自签名证书")
                            .text_size(14.0)
                            .font_medium()
                            .text_color(p.text_primary);
                        if tactile_switch(ui, p, self.form.insecure_tls, false, "信任自签名证书")
                        {
                            self.form.insecure_tls = !self.form.insecure_tls;
                        }
                    });
            });

        // Section 2: 分流
        section_heading(ui, p, "分流");
        ui.column()
            .w_fill()
            .p(20.0)
            .gap(14.0)
            .rounded(CARD_RADIUS)
            .bg(p.surface)
            .border(1.0, p.card_rim)
            .box_shadow(p.card_shadow())
            .children(|ui| {
                ui.column().w_fill().gap(6.0).children(|ui| {
                    field_label(ui, "Honk 转发目标 IP");
                    recessed_input(
                        ui,
                        p,
                        &mut self.form.honk_ip,
                        "填写旁路由 IP 或 VIP",
                        true,
                        false,
                    );
                });
                ui.row().w_fill().gap(12.0).children(|ui| {
                    ui.column().w_fill().gap(6.0).children(|ui| {
                        field_label(ui, "LAN 接口");
                        recessed_input(ui, p, &mut self.form.lan_interface, "lan1", true, false);
                    });
                    ui.column().w_fill().gap(6.0).children(|ui| {
                        field_label(ui, "规则优先级");
                        recessed_input(ui, p, &mut self.form.rule_priority, "10", true, false);
                    });
                });
                ui.row().w_fill().gap(12.0).children(|ui| {
                    ui.column().w_fill().gap(6.0).children(|ui| {
                        field_label(ui, "IP 对象名");
                        recessed_input(
                            ui,
                            p,
                            &mut self.form.group_name,
                            "proxy_devices",
                            true,
                            false,
                        );
                    });
                    ui.column().w_fill().gap(6.0).children(|ui| {
                        field_label(ui, "规则名");
                        recessed_input(
                            ui,
                            p,
                            &mut self.form.rule_name,
                            "proxy_to_honk",
                            true,
                            false,
                        );
                    });
                });
                ui.column().w_fill().gap(6.0).children(|ui| {
                    field_label(ui, "额外保护的 IP（逗号分隔）");
                    recessed_input(
                        ui,
                        p,
                        &mut self.form.protected_ips,
                        "如备用旁路由、VIP，网关和 DNS 自动保护",
                        true,
                        false,
                    );
                });
                ui.column().w_fill().gap(6.0).children(|ui| {
                    field_label(ui, "排除的目的网段（CIDR，逗号分隔）");
                    recessed_input(
                        ui,
                        p,
                        &mut self.form.excluded_cidrs,
                        "10.0.0.0/8,172.16.0.0/12,...",
                        true,
                        false,
                    );
                });
            });

        // Section 3: 偏好
        section_heading(ui, p, "偏好");
        ui.column()
            .w_fill()
            .p(20.0)
            .gap(14.0)
            .rounded(CARD_RADIUS)
            .bg(p.surface)
            .border(1.0, p.card_rim)
            .box_shadow(p.card_shadow())
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .justify_between()
                    .gap(12.0)
                    .children(|ui| {
                        ui.column().w_fill().gap(2.0).children(|ui| {
                            ui.text("加入代理组时自动创建静态绑定")
                                .text_size(14.0)
                                .font_medium()
                                .text_color(p.text_primary);
                            ui.text("不修改网关与 DNS")
                                .text_size(12.0)
                                .text_color(p.text_secondary);
                        });
                        if tactile_switch(
                            ui,
                            p,
                            self.form.auto_static_dhcp,
                            false,
                            "自动创建静态绑定",
                        ) {
                            self.form.auto_static_dhcp = !self.form.auto_static_dhcp;
                        }
                    });
                sheet_divider(ui, p, 0.0);
                ui.row()
                    .w_fill()
                    .items_center()
                    .justify_between()
                    .gap(12.0)
                    .children(|ui| {
                        ui.text("自动刷新间隔（秒，0 为手动）")
                            .text_size(14.0)
                            .font_medium()
                            .text_color(p.text_primary);
                        ui.row()
                            .w(78.0)
                            .h(38.0)
                            .px(12.0)
                            .rounded(PILL_RADIUS)
                            .bg(p.well)
                            .border(1.0, p.well_border)
                            .items_center()
                            .children(|ui| {
                                ui.text_input(&mut self.form.refresh_interval_secs)
                                    .placeholder("0")
                                    .mono()
                                    .unframed()
                                    .w_fill();
                            });
                    });
            });

        // Tactile action buttons.
        ui.column().w_fill().pt(4.0).gap(10.0).children(|ui| {
            if tactile_pill_btn(
                ui,
                p,
                if self.loading {
                    "正在测试连接…"
                } else {
                    "保存并测试连接"
                },
                PillOpts {
                    primary: true,
                    disabled: self.loading,
                    fill_w: true,
                    height: 48.0,
                    ..PillOpts::default()
                },
            ) && self.save_settings()
            {
                self.trigger_test_connection();
            }
            ui.row().w_fill().gap(10.0).children(|ui| {
                if tactile_pill_btn(
                    ui,
                    p,
                    "保存设置",
                    PillOpts {
                        fill_w: true,
                        height: 42.0,
                        ..PillOpts::default()
                    },
                ) {
                    self.save_settings();
                }
                if tactile_pill_btn(
                    ui,
                    p,
                    "保存并同步规则",
                    PillOpts {
                        disabled: self.pending_count > 0,
                        fill_w: true,
                        height: 42.0,
                        ..PillOpts::default()
                    },
                ) && self.save_settings()
                {
                    self.trigger_sync_rule();
                }
            });
        });

        ui.row().w_fill().pt(2.0).justify_center().children(|ui| {
            ui.text(format_args!("{}", self.config_path.display()))
                .text_size(11.0)
                .mono()
                .text_color(p.text_tertiary);
        });
    }

    fn render_unconfigured(&mut self, ui: &mut Ui<'_>, p: Palette) {
        ui.column()
            .w_fill()
            .p(28.0)
            .gap(14.0)
            .items_center()
            .rounded(CARD_RADIUS)
            .bg(p.surface)
            .border(1.0, p.card_rim)
            .box_shadow(p.card_shadow())
            .children(|ui| {
                render_orb(ui, p, 84.0, 12.0, "?", 32.0, false);
                ui.text("尚未配置爱快连接")
                    .text_size(16.0)
                    .font_semibold()
                    .text_color(p.text_primary);
                ui.text("填写路由器地址、Bearer Token 与 Honk IP 后即可切换分组。")
                    .text_size(13.0)
                    .text_color(p.text_secondary);
                if tactile_pill_btn(
                    ui,
                    p,
                    "前往设置",
                    PillOpts {
                        primary: true,
                        height: 42.0,
                        ..PillOpts::default()
                    },
                ) {
                    self.tab = Tab::Settings;
                }
            });
    }

    fn render_empty_card(&self, ui: &mut Ui<'_>, p: Palette, msg: &str) {
        ui.column()
            .w_fill()
            .p(28.0)
            .items_center()
            .rounded(CARD_RADIUS)
            .bg(p.surface)
            .border(1.0, p.card_rim)
            .box_shadow(p.card_shadow())
            .children(|ui| {
                ui.text(msg).text_size(13.5).text_color(p.text_secondary);
            });
    }

    fn render_dock(&mut self, ui: &mut Ui<'_>, p: Palette) {
        ui.row()
            .w_fill()
            .h(62.0)
            .p(6.0)
            .gap(4.0)
            .rounded(PILL_RADIUS)
            .bg(p.surface)
            .border(1.0, p.card_rim)
            .box_shadow(p.card_shadow())
            .items_center()
            .children(|ui| {
                for (tab, icon, label) in [
                    (Tab::Devices, IconName::Monitor, "设备"),
                    (Tab::Group, IconName::Shield, "代理组"),
                    (Tab::Settings, IconName::Gear, "设置"),
                ] {
                    let active = self.tab == tab;
                    let mut item = ui
                        .row()
                        .w_fill()
                        .h_fill()
                        .gap(6.0)
                        .rounded(PILL_RADIUS)
                        .items_center()
                        .justify_center();
                    if active {
                        item = item.bg(p.accent_soft);
                    } else {
                        item = item.hover(|s| s.bg(p.well.alpha(0.6)));
                    }
                    let fg = if active { p.accent } else { p.text_secondary };
                    let (_, resp) = item.children_with_response(|ui| {
                        ui.icon(icon).size(16.0).text_color(fg);
                        ui.text(label).text_size(13.0).font_medium().text_color(fg);
                    });
                    if resp.clicked() {
                        self.tab = tab;
                    }
                }
            });
    }
}

impl App for GroupSwitchApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.ensure_worker(ui);
        self.drain_events();
        self.handle_timers(ui);

        let p = Palette::for_mode(self.dark_mode);
        if ui.theme().background != p.canvas || ui.theme().is_dark() != self.dark_mode {
            ui.set_theme(p.to_theme());
        }

        let compact = ui.available_width() < 740.0;

        if compact {
            ui.column().fill().bg(p.canvas).children(|ui| {
                ui.column()
                    .w_fill()
                    .px(20.0)
                    .pt(14.0)
                    .pb(8.0)
                    .gap(10.0)
                    .children(|ui| {
                        self.render_top_bar(ui, p, true);
                        self.render_notice(ui, p);
                    });

                ui.scroll().fill().children(|ui| {
                    ui.column()
                        .w_fill()
                        .px(20.0)
                        .pt(6.0)
                        .pb(20.0)
                        .gap(14.0)
                        .children(|ui| match self.tab {
                            Tab::Devices => self.render_devices_content(ui, p, true),
                            Tab::Group => self.render_group_content(ui, p),
                            Tab::Settings => self.render_settings_content(ui, p),
                        });
                });

                ui.row().w_fill().px(16.0).pt(10.0).pb(16.0).children(|ui| {
                    self.render_dock(ui, p);
                });
            });
        } else {
            // Serene macOS companion layout: open orb panel on left, organic 28px sheet on right.
            ui.row()
                .fill()
                .bg(p.canvas)
                .p(28.0)
                .gap(28.0)
                .children(|ui| {
                    ui.column()
                        .w(320.0)
                        .h_fill()
                        .justify_between()
                        .gap(20.0)
                        .children(|ui| {
                            self.render_top_bar(ui, p, false);
                            self.render_orb_hero(ui, p, true);
                            self.render_dock(ui, p);
                        });

                    ui.column().fill().gap(14.0).children(|ui| {
                        self.render_notice(ui, p);
                        ui.scroll().fill().children(|ui| {
                            ui.column()
                                .w_fill()
                                .pb(16.0)
                                .pr(14.0)
                                .gap(14.0)
                                .children(|ui| match self.tab {
                                    Tab::Devices => self.render_devices_content(ui, p, false),
                                    Tab::Group => self.render_group_content(ui, p),
                                    Tab::Settings => self.render_settings_content(ui, p),
                                });
                        });
                    });
                });
        }
    }
}

fn section_heading(ui: &mut Ui<'_>, p: Palette, label: &str) {
    ui.row().w_fill().px(8.0).pt(4.0).children(|ui| {
        ui.text(label)
            .text_size(13.0)
            .font_medium()
            .text_color(p.text_secondary);
    });
}

fn recessed_input(
    ui: &mut Ui<'_>,
    p: Palette,
    value: &mut String,
    placeholder: &str,
    mono: bool,
    secret: bool,
) {
    ui.row()
        .w_fill()
        .h(42.0)
        .px(14.0)
        .rounded(PILL_RADIUS)
        .bg(p.well)
        .border(1.0, p.well_border)
        .items_center()
        .children(|ui| {
            let mut input = ui
                .text_input(value)
                .placeholder(placeholder)
                .unframed()
                .w_fill();
            if mono {
                input = input.mono();
            }
            if secret {
                input = input.password().revealable();
            }
            let _ = input;
        });
}
