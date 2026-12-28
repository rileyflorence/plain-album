fn main() {
    println!("cargo:rerun-if-changed=ui/app.ico");
    winresource::WindowsResource::new()
        .set_icon("ui/app.ico")
        .set("ProductName", "Family Photos")
        .set("FileDescription", "Family Photos")
        .compile()
        .unwrap();
}
