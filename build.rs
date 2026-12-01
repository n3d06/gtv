fn main() {
    println!("cargo:rerun-if-env-changed=GTV_VERSION");
    println!("cargo:rerun-if-changed=assets/gotiengviet.rc");
    println!("cargo:rerun-if-changed=assets/gotiengviet.ico");
    embed_resource::compile("assets/gotiengviet.rc", embed_resource::NONE).manifest_optional().unwrap();
    // Common Controls 6: nút và ô chọn theo giao diện Windows 10/11.
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bins=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' \
         version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
    );
}
