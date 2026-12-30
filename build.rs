fn main() {
    println!("cargo:rerun-if-changed=resources/app.rc");
    println!("cargo:rerun-if-changed=resources/app.ico");
    // Only add the application icon. DPI/manifest bits are supplied by GPUI's
    // `windows-manifest` feature to avoid embedding two manifests.
    let _ = embed_resource::compile("resources/app.rc", embed_resource::NONE);
}
