//! Puts the icon in the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/logo/aaru.ico");
    embed_resource::compile("aaru.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("aaru.rc");
}
