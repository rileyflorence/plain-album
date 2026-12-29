fn main() {
    println!("cargo:rerun-if-changed=ui/app.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("ui/app.ico")
            .set("ProductName", "Plain Album")
            .set("FileDescription", "Plain Album")
            .compile()
            .unwrap();
    }
}
