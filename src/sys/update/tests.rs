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

#[test]
fn digest() {
    let sum = "4DC2".to_owned() + &"0a".repeat(30);
    let asset = |name: &str, digest: &str| {
        format!(r#"{{"name": "{name}","digest": {digest},"browser_download_url": "https://x/{name}"}}"#)
    };
    let setup = "gotiengviet-0.2.0-setup.exe";
    let good = format!(r#""sha256:{sum}""#);
    let other = asset("gotiengviet.exe", &good);
    let find = |digest: &str| find_digest(&format!("[{},{other}]", asset(setup, digest)), "0.2.0");
    assert_eq!(find(&good), Some(sum.to_lowercase()));
    for bad in ["null", r#""sha256:12""#, r#""md5:00""#] {
        assert_eq!(find(bad), None, "{bad}: không lấy nhầm mã của file khác");
    }
    assert_eq!(find_digest(&other, "0.2.0"), None);
    assert_eq!(find_digest(&asset("gotiengviet-../a-setup.exe", &good), "../a"), None);
}

#[test]
fn sha256_of_abc() {
    let want = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert_eq!(sha256(b"abc").as_deref(), Some(want));
}
