//! Gives stellar-app.exe its icon and version details (Explorer, the taskbar
//! and Settings → Apps show them). Does nothing for other targets.

fn main() {
    println!("cargo:rerun-if-changed=../../installer/stellar.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    // Resource id 1: the window loads its title-bar icon from here.
    res.set_icon_with_id("../../installer/stellar.ico", "1")
        .set("ProductName", "Stellar")
        .set("FileDescription", "Stellar")
        .set("CompanyName", "ajay124679")
        .set("LegalCopyright", "Dual-licensed under MIT or Apache-2.0")
        .set("OriginalFilename", "stellar-app.exe");
    if let Err(e) = res.compile() {
        // A missing resource compiler only costs the icon; don't fail the build.
        println!("cargo:warning=no icon embedded in stellar-app.exe: {e}");
    }
}
