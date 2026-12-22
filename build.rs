//! Puts the logo and version details into the exe.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("ProductName", "Virtual Joystick")
        .set("FileDescription", "Virtual Joystick")
        .compile()
        .expect("could not embed the icon");
}
