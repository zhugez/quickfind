fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed=assets/brand/fynix.rc");
    println!("cargo:rerun-if-changed=assets/brand/fynix.ico");
    let fields = [
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH"),
        "0",
    ];
    embed_resource::compile(
        "assets/brand/fynix.rc",
        [
            format!("FYNIX_VERSION={}", fields.join(",")),
            format!("FYNIX_VERSION_TEXT={}", fields.join(".")),
        ],
    )
    .manifest_required()
    .expect("Fynix Windows icon and version resources");
}
