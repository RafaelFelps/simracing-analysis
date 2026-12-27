fn main() {
    println!("cargo:rerun-if-changed=assets/app.css");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let res = concat!(env!("CARGO_MANIFEST_DIR"), "/../../instalador/icone.res");
        println!("cargo:rerun-if-changed={res}");
        println!("cargo:rustc-link-arg-bins={res}");
    }
}
