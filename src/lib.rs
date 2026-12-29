pub mod app;
pub mod config;
pub mod design;
pub mod ikuai;
pub mod model;
pub mod service;

use app::GroupSwitchApp;
use cpui::Options;
use std::path::PathBuf;

pub fn build_app(config_path: PathBuf) -> GroupSwitchApp {
    GroupSwitchApp::new(config_path)
}

pub fn app_options() -> Options {
    Options::new("iKuai 分组开关")
        .size(1020.0, 720.0)
        .min_size(360.0, 560.0)
}

#[cfg(target_os = "android")]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(android: cpui::AndroidApp) {
    let config_path = config::android_config_path(android.internal_data_path());
    if let Err(err) = cpui::run(android, app_options(), build_app(config_path)) {
        eprintln!("iKuaiGroupSwitch: {err}");
    }
}
