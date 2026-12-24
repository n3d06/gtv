use super::*;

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

#[test]
fn rule_lines_round_trip() {
    let line = |s: &str| Rule::parse(s).map(|r| r.to_string());
    assert_eq!(line("code").as_deref(), Some("code.exe"));
    assert_eq!(line("a.exe|").as_deref(), Some("a.exe"));
    assert_eq!(line(r"C:\x\a.exe | ✳* ;; ◐*;").as_deref(), Some("a.exe | ✳*;◐*"));
    assert_eq!(line("a | OC |*").as_deref(), Some("a.exe | OC |*"));
    assert_eq!(line(" | Tiêu đề"), None);
}

#[test]
fn title_patterns() {
    for (pattern, title, want) in [
        ("✳*", "✳ Sửa lỗi", true),
        ("✳*", "Sửa ✳", false),
        ("*.rs - *", "main.rs - Code", true),
        ("*.rs - *", "main.rs.bak", false),
        ("a?c", "abc", true),
        ("a?c", "ac", false),
        ("*ab*ab", "ab xab yab", true),
        ("*", "", true),
        ("?", "", false),
        ("ĐIỀU khiển", "Bảng điều khiển", true),
        ("Terminal", "Code", false),
    ] {
        assert_eq!(title_matches(pattern, title), want, "{pattern} / {title}");
    }
}

#[test]
fn rule_without_titles_covers_the_whole_app() {
    let r = |s: &str| Rule::parse(s).unwrap();
    assert!(r("a").matches_title("gì cũng được"));
    assert!(r("a|x*;y*").matches_title("y1"));
    assert!(!r("a|x*;y*").matches_title("z"));
    assert!(r("A.exe").is_for("a.EXE"));
}
