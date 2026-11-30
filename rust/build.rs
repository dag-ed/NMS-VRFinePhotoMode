use std::path::Path;

fn main() {
    let target = std::env::var("TARGET").expect("Cargo provides the build target");
    if target != "x86_64-pc-windows-msvc" || std::env::var_os("CARGO_FEATURE_ASI").is_some() {
        return;
    }

    let manifest =
        std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo provides the manifest path");
    let exports = Path::new(&manifest).join("xinput9_1_0.def");
    println!("cargo:rerun-if-changed={}", exports.display());
    println!("cargo:rustc-cdylib-link-arg=/DEF:{}", exports.display());
}
