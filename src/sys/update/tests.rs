use super::*;

#[test]
fn versions() {
    let yes = [
        ("0.2.0", "0.1.0"),
        ("0.10.0", "0.9.9"),
        ("1.0", "0.9.9"),
        ("v0.2.0", "0.1.0"),
        ("0.0.1", "0.0.0-dev"),
        ("v0.1.0-beta.2", "0.1.0-beta.1"),
        ("0.1.0-beta.10", "0.1.0-beta.9"),
        ("0.1.0", "0.1.0-beta.2"),
        ("0.2.0-beta.1", "0.1.0"),
    ];
    let no = [("0.2.0", "v0.2.0"), ("0.1.0", "0.1.1"), ("0.1.0-beta.2", "0.1.0"), ("0.1.0-beta.2", "0.1.0-beta.2")];
    for (a, b) in yes {
        assert!(newer(a, b), "{a} mới hơn {b}");
    }
    for (a, b) in no {
        assert!(!newer(a, b), "{a} không mới hơn {b}");
    }
}

#[test]
fn tag() {
    assert_eq!(find_tag(r#"[{"url":"x","tag_name": "v0.1.0-beta.6","name":"y"}]"#).as_deref(), Some("0.1.0-beta.6"));
    assert_eq!(find_tag("[]"), None);
}
