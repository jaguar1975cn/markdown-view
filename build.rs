fn main() {
    println!("cargo:rerun-if-changed=assets/icons/mdview.ico");
    // Embed the icon and version info into the .exe when targeting Windows.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icons/mdview.ico");
        res.set("FileDescription", "Markdown Viewer");
        res.set("ProductName", "mdview");
        if let Err(e) = res.compile() {
            println!("cargo:warning=failed to embed Windows icon: {e}");
        }
    }
}
