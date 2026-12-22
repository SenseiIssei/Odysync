//! Gives `odysync-background.exe` the same version details as the app; see the
//! build script of `odysync-cli`.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        // Only into the program. The app and the command line link this
        // crate's library and carry version details of their own.
        tauri_winres::WindowsResource::new()
            .set("ProductName", "Odysync")
            .set("CompanyName", "SenseiIssei")
            .set("LegalCopyright", "MIT License")
            .set("FileDescription", "Odysync automatic care")
            .set("OriginalFilename", "odysync-background.exe")
            .compile_for(&["odysync-background"])
            .expect("embed the version details");
    }
}
