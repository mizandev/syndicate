//! Embeds the Windows app icon. GPUI loads icon resource 1 from the exe for its windows,
//! and Explorer and the taskbar use the same resource.

fn main() {
    println!("cargo:rerun-if-changed=assets/brand/syndicate.ico");
    println!("cargo:rerun-if-changed=assets/brand/syndicate.rc");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/brand/syndicate.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("failed to embed the Windows icon resource");
    }
}
