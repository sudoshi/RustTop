fn main() {
    println!("cargo:rerun-if-changed=assets/icons/rust_top.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/icons/rust_top.ico")
            .set("ProductName", "RustTop")
            .set("FileDescription", "RustTop System Monitor")
            .compile()
            .expect("embed the RustTop icon in the Windows executable");
    }
}
