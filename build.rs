fn main() {
    println!("cargo:rerun-if-env-changed=GTV_VERSION");
    println!("cargo:rerun-if-changed=assets/gotiengviet.rc");
    println!("cargo:rerun-if-changed=assets/gotiengviet.ico");
    let version = std::env::var("GTV_VERSION").unwrap_or_else(|_| "0.0.0-dev".into());
    let mut nums = version.split('-').next().unwrap_or("").split('.').map(|n| n.parse::<u16>().unwrap_or(0));
    let mut num = || nums.next().unwrap_or(0);
    let macros = [
        format!("VER_MAJOR={}", num()),
        format!("VER_MINOR={}", num()),
        format!("VER_PATCH={}", num()),
        format!("VER_TEXT=\"{version}\""),
    ];
    embed_resource::compile("assets/gotiengviet.rc", &macros).manifest_optional().unwrap();
    // Common Controls 6: nút và ô chọn theo giao diện Windows 10/11.
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bins=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' \
         version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
    );
}
