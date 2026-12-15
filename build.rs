fn main() {
    println!("cargo:rerun-if-changed=assets/chope.rc");
    println!("cargo:rerun-if-changed=assets/chope.manifest");
    println!("cargo:rerun-if-changed=assets/chope.ico");
    // Icône et manifeste : seulement pour l'exe Windows.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/chope.rc", embed_resource::NONE).manifest_required().unwrap();
    }
}
