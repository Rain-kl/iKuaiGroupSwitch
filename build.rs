fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/windows/app.ico");
        #[cfg(windows)]
        {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/windows/app.ico");
            res.set("ProductName", "IGSwitch");
            res.set("FileDescription", "IGSwitch");
            if let Err(err) = res.compile() {
                panic!("failed to embed Windows icon: {err}");
            }
        }
    }
}
