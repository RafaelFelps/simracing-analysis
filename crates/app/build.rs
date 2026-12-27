//! Põe o ícone no executável. O `.res` sai de `instalador/icone.py`.
fn main() {
    let res = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../instalador/icone.res");
    println!("cargo:rerun-if-changed={}", res.display());
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins={}", res.display());
    }
}
