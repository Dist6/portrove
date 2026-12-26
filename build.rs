fn main() {
    #[cfg(feature = "slint-ui")]
    slint_build::compile_with_config(
        "src/slint_desktop/ui/window.slint",
        slint_build::CompilerConfiguration::new()
            .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles),
    )
    .expect("compile Portrove desktop");
    #[cfg(feature = "slint-ui")]
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let icon = "icons/portrove/portrove-white.ico";
        println!("cargo:rerun-if-changed={icon}");
        winresource::WindowsResource::new()
            .set_icon(icon)
            .set("ProductName", "Portrove")
            .set("ProductVersion", env!("CARGO_PKG_VERSION"))
            .set("FileDescription", "Portrove")
            .set("InternalName", "Portrove")
            .set("OriginalFilename", "portrove.exe")
            .set("CompanyName", "Portrove contributors")
            .set("LegalCopyright", "Copyright (c) 2026 Portrove contributors")
            .compile()
            .expect("embed Portrove Windows resources");
        let manifest = "src/slint_desktop/windows.manifest";
        println!("cargo:rerun-if-changed={manifest}");
        println!("cargo:rustc-link-arg-bin=portrove=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bin=portrove=/MANIFESTINPUT:{manifest}");
    }
    #[cfg(feature = "desktop")]
    tauri_build::build();
}
