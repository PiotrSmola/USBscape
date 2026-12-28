//! Icon and version details of the Windows executable.
fn main() {
    println!("cargo:rerun-if-changed=assets/usbscape.ico");
    // The target counts, not this computer: the program is cross-built as well.
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/usbscape.ico")
            .set("ProductName", "USBscape")
            .set("FileDescription", "USBscape")
            .set("LegalCopyright", "Piotr Smoła, GPL-3.0");
        r.compile().expect("Windows resources");
    }
}
