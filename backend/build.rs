fn main() {
    println!("cargo:rerun-if-changed=../frontend/build");
    println!("cargo:rerun-if-changed=migrations");
}
