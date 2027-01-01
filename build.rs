//! Puts the icon, the version and the manifest into peeko.exe.
//! assets/peeko.obj was made from assets/peeko.rc with:
//!   zig rc /:output-format coff /:target x64 /:auto-includes none /fo peeko.obj peeko.rc
fn main() {
    println!("cargo:rerun-if-changed=assets/peeko.obj");
    let var = |n: &str| std::env::var(n).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") == "windows" && var("CARGO_CFG_TARGET_ARCH") == "x86_64" {
        println!("cargo:rustc-link-arg-bins={}/assets/peeko.obj", var("CARGO_MANIFEST_DIR"));
        if var("CARGO_CFG_TARGET_ENV") == "msvc" {
            println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
        }
    }
}
