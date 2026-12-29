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

const RUNTIME_ICON_PNG: &[u8] = include_bytes!("../assets/icon-runtime-256.png");

pub fn app_options() -> Options {
    let options = Options::new("iKuai 分组开关")
        .size(1020.0, 720.0)
        .min_size(360.0, 560.0);
    match cpui::Bitmap::from_png(RUNTIME_ICON_PNG) {
        Ok(icon) => options.icon(icon),
        Err(_) => options,
    }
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
