//! Media Foundation is missing on some editions of Windows, and the camera functions on Windows 10:
//! loading them late lets the program start there and say so.

fn main() {
    // Neither may depend on a runtime that a new computer does not have.
    static_vcruntime::metabuild();
    println!("cargo:rerun-if-changed=build.rs");
    let target = |name: &str| std::env::var(name).unwrap_or_default();
    if target("CARGO_CFG_TARGET_ENV") == "msvc" {
        for dll in ["mf", "mfplat", "mfreadwrite", "mfsensorgroup"] {
            println!("cargo:rustc-link-arg=/DELAYLOAD:{dll}.dll");
        }
        println!("cargo:rustc-link-arg=delayimp.lib");
        // Not every binary uses every one of them, and COM finds the exports by name.
        println!("cargo:rustc-link-arg=/IGNORE:4104,4199");
    }
}
