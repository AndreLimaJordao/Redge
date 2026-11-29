fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/redge.res");
        println!("cargo:rerun-if-changed={}", path.display());
        println!("cargo:rustc-link-arg-bin=redge-app={}", path.display());
    }
}
