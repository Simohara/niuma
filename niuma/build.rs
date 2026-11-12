//! Gives the executable its icon and name in Explorer, the task manager and the start-up list.
//!
//! `assets/app.ico` is `assets/app-icon.png` at the sizes Windows asks for. After changing the PNG:
//! `python tools/make-icon.py` (needs Pillow).

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=assets/app.ico");
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/app.ico")
        .set("FileDescription", "牛马鼓励器")
        .set("ProductName", "牛马鼓励器");
    // Not for niuma-holidays.exe: it shows no window, and the icon would be most of its size.
    resource.compile_for("niuma")
}
