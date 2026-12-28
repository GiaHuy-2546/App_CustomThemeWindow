fn main() {
    // Tell Cargo to re-run if build.rs changes
    println!("cargo:rerun-if-changed=build.rs");
}
