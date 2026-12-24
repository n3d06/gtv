use super::normalize;

#[test]
fn normalize_like_the_editor() {
    assert_eq!(normalize("a.exe").as_deref(), Some("a.exe"));
    assert_eq!(normalize("A.EXE").as_deref(), Some("A.EXE"));
    assert_eq!(normalize("code").as_deref(), Some("code.exe"));
    assert_eq!(normalize(r#""C:\Games\x y\a.exe""#).as_deref(), Some("a.exe"));
    assert_eq!(normalize("C:/x/b").as_deref(), Some("b.exe"));
    assert_eq!(normalize(r"C:\x\"), None);
    assert_eq!(normalize("  \"\" "), None);
}
