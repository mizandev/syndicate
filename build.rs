//! Embeds the Windows app icon and file details. GPUI loads icon resource 1 from the exe for
//! its windows; Explorer and the taskbar use the same resource. The details come from
//! Cargo.toml and show under Properties > Details.

use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=assets/brand/syndicate.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let var = |name: &str| env::var(name).unwrap_or_default();
    let version = var("CARGO_PKG_VERSION");
    let numbers = format!(
        "{},{},{},0",
        var("CARGO_PKG_VERSION_MAJOR"),
        var("CARGO_PKG_VERSION_MINOR"),
        var("CARGO_PKG_VERSION_PATCH")
    );
    let author = var("CARGO_PKG_AUTHORS").replace(':', ", ");
    let icon = Path::new(&var("CARGO_MANIFEST_DIR"))
        .join("assets/brand/syndicate.ico")
        .display()
        .to_string()
        .replace('\\', "/");
    let script = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "{author}"
      VALUE "FileDescription", "Syndicate"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "syndicate"
      VALUE "LegalCopyright", "Copyright (C) 2026 {author}. GPL-3.0-only."
      VALUE "OriginalFilename", "syndicate.exe"
      VALUE "ProductName", "Syndicate"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let path = Path::new(&var("OUT_DIR")).join("syndicate.rc");
    fs::write(&path, script).expect("failed to write the Windows resource script");
    embed_resource::compile(&path, embed_resource::NONE)
        .manifest_optional()
        .expect("failed to embed the Windows icon and file details");
}
