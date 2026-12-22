//! Gives `odysync.exe` the same version details as the app.
//!
//! Windows shows them in the file's properties, and code signing requires a
//! product name and version on every file that gets signed. The version comes
//! from Cargo, so a release has nothing extra to raise here.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        // FileVersion and ProductVersion are the package version by default.
        // The rest is what `tauri.conf.json` says about the app.
        tauri_winres::WindowsResource::new()
            .set("ProductName", "Odysync")
            .set("CompanyName", "SenseiIssei")
            .set("LegalCopyright", "MIT License")
            .set("FileDescription", "Odysync command line")
            .set("OriginalFilename", "odysync.exe")
            .compile()
            .expect("embed the version details");
    }
}
