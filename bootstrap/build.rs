//! The stub shows niuma.exe's icon and name until its first run.

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=../niuma/assets/app.ico");
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("../niuma/assets/app.ico")
        .set("FileDescription", "牛马鼓励器")
        .set("ProductName", "牛马鼓励器");
    resource.compile()
}
