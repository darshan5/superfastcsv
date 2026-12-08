//! On Windows, embeds the icon (`assets/windows/app.ico`, drawn by
//! scripts/make-icon.py) and the version details shown in Explorer.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed=assets/windows/app.ico");
    let mut res = winresource::WindowsResource::new();
    if std::path::Path::new("assets/windows/app.ico").exists() {
        res.set_icon("assets/windows/app.ico");
    }
    res.set("ProductName", "superfastcsv")
        .set("FileDescription", "superfastcsv")
        .set("LegalCopyright", "MIT License");
    if let Err(e) = res.compile() {
        if cfg!(windows) {
            panic!("couldn't embed the Windows resources: {e}");
        }
        println!("cargo:warning=building without Windows resources: {e}");
    }
}
