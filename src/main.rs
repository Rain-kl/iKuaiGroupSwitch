use ikuai_group_switch::{app_options, build_app, config};

fn main() -> Result<(), cpui::Error> {
    let path = config::desktop_config_path();
    cpui::run(app_options(), build_app(path))
}
