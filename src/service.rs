use crate::ikuai::IkuaiClient;
use crate::model::{AppConfig, ClusterSnapshot};
use cpui::Waker;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

pub enum WorkerCmd {
    Refresh(AppConfig),
    TestConnection(AppConfig),
    SetDeviceProxy {
        cfg: AppConfig,
        mac: String,
        ip: String,
        tagname: String,
        enable: bool,
    },
    RemoveOrphanIp {
        cfg: AppConfig,
        ip: String,
    },
    DeleteStaticBinding {
        cfg: AppConfig,
        id: u64,
        mac: String,
        ip: String,
    },
    SetRuleEnabled {
        cfg: AppConfig,
        enabled: bool,
    },
    SyncRule(AppConfig),
}

pub enum WorkerEvent {
    SnapshotLoaded(Result<ClusterSnapshot, String>),
    ConnectionTested(Result<String, String>),
    MutationDone {
        label: String,
        result: Result<ClusterSnapshot, String>,
    },
}

pub struct WorkerHandle {
    tx: Sender<WorkerCmd>,
    rx: Receiver<WorkerEvent>,
}

impl WorkerHandle {
    pub fn spawn(waker: Waker) -> Self {
        let (cmd_tx, cmd_rx) = channel::<WorkerCmd>();
        let (evt_tx, evt_rx) = channel::<WorkerEvent>();

        thread::spawn(move || {
            let client = IkuaiClient;
            for cmd in cmd_rx {
                let evt = match cmd {
                    WorkerCmd::Refresh(cfg) => {
                        WorkerEvent::SnapshotLoaded(client.fetch_snapshot(&cfg))
                    }
                    WorkerCmd::TestConnection(cfg) => {
                        WorkerEvent::ConnectionTested(client.test_connection(&cfg))
                    }
                    WorkerCmd::SetDeviceProxy {
                        cfg,
                        mac,
                        ip,
                        tagname,
                        enable,
                    } => {
                        let label = if enable {
                            format!("已将 {ip} 加入代理组")
                        } else {
                            format!("已将 {ip} 移出代理组")
                        };
                        WorkerEvent::MutationDone {
                            label,
                            result: client.set_device_proxy(&cfg, &mac, &ip, &tagname, enable),
                        }
                    }
                    WorkerCmd::RemoveOrphanIp { cfg, ip } => WorkerEvent::MutationDone {
                        label: format!("已移除孤立 IP {ip}"),
                        result: client.remove_orphan_ip(&cfg, &ip),
                    },
                    WorkerCmd::DeleteStaticBinding { cfg, id, mac, ip } => {
                        WorkerEvent::MutationDone {
                            label: format!("已删除 {ip} 的静态绑定"),
                            result: client.delete_static_binding(&cfg, id, &mac),
                        }
                    }
                    WorkerCmd::SetRuleEnabled { cfg, enabled } => WorkerEvent::MutationDone {
                        label: if enabled {
                            "已启用代理分流规则".to_string()
                        } else {
                            "已暂停分流规则（全网直连）".to_string()
                        },
                        result: client.set_rule_enabled(&cfg, enabled),
                    },
                    WorkerCmd::SyncRule(cfg) => WorkerEvent::MutationDone {
                        label: "已同步爱快分流规则".to_string(),
                        result: client.sync_rule(&cfg),
                    },
                };
                if evt_tx.send(evt).is_err() {
                    break;
                }
                waker.wake();
            }
        });

        Self {
            tx: cmd_tx,
            rx: evt_rx,
        }
    }

    pub fn send(&self, cmd: WorkerCmd) {
        let _ = self.tx.send(cmd);
    }

    pub fn try_recv(&self) -> Option<WorkerEvent> {
        self.rx.try_recv().ok()
    }
}
