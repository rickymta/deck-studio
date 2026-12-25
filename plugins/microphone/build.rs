//! The program must not depend on a runtime that a new computer does not have.

fn main() {
    static_vcruntime::metabuild();
    println!("cargo:rerun-if-changed=build.rs");
}
