use super::*;

const TEXT: &str = "Tiếng Việt đủ dấu: Quyển sách ở trường, 100% \"ổn\". Đường xưa? Ừ! c:\\data\\x ăn đi ạ.";

fn job(from: usize, to: usize) -> Job {
    Job { from, to, ..Job::default() }
}

/// Bảng này không phân biệt chữ hoa có dấu với chữ thường.
fn shares_capitals(cs: usize) -> bool {
    Table::get(cs).is_some_and(|t| t.decode.len() < LETTERS.chars().count())
}

#[test]
fn known_text() {
    for (cs, want) in [
        (0, "Tiếng Việt"),
        (1, "Tieáng Vieät"),
        (2, "TiÕng ViÖt"),
        (3, "Tiê\u{301}ng Viê\u{323}t"),
        (4, "Tiáº¿ng Viá»‡t"),
        (5, "Tie^'ng Vie^.t"),
        (6, "Tiêìng Viêòt"),
        (7, "Ti&#7871;ng Vi&#7879;t"),
        (8, "Ti&#x1EBF;ng Vi&#x1EC7;t"),
        (15, "Ti\\x1EBFng Vi\\x1EC7t"),
    ] {
        assert_eq!(encode(cs, "Tiếng Việt"), want, "{}", NAMES[cs]);
    }
    assert_eq!(encode(2, "đường ưu"), "®\u{AD}êng \u{AD}u");
    assert_eq!(encode(1, "Đường ưu"), "Ñöôøng öu");
}

#[test]
fn round_trip_letters() {
    for (cs, name) in NAMES.iter().enumerate() {
        for c in LETTERS.chars() {
            let got = decode(cs, &encode(cs, &c.to_string()));
            let shared = shares_capitals(cs) && got == lower(c).to_string() || (*name, c) == ("BK HCM 1", 'Ỵ');
            assert!(got == c.to_string() || shared, "{name}: {c} -> {got}");
        }
    }
}

#[test]
fn round_trip_text_and_files() {
    for (cs, name) in NAMES.iter().enumerate() {
        let text = if shares_capitals(cs) { TEXT.replace('Đ', "đ").replace('Ừ', "ừ") } else { TEXT.into() };
        let out = convert(&text, job(UNICODE, cs));
        assert_eq!(convert(&out, job(cs, UNICODE)), text, "{name}: {out}");
        let (bytes, lost) = write_file(cs, &out);
        assert_eq!(lost, 0, "{name}");
        assert_eq!(decode(cs, &read_file(cs, &bytes).unwrap()), text, "{name}");
    }
}

#[test]
fn width_counts_backspaces() {
    for (cs, want) in [(0, 1), (1, 2), (2, 1), (3, 2), (5, 3), (7, 7)] {
        assert_eq!(width(cs, "ế"), want, "{}", NAMES[cs]);
    }
    assert_eq!(width(1, "abc"), 3);
}

#[test]
fn viqr() {
    for (code, want) in [
        ("Vie^.t Nam", "Việt Nam"),
        ("ddu*o*`ng", "đường"),
        ("Dda", "Đa"),
        ("co\\?", "co?"),
        ("d\\d", "dd"),
        ("c:\\data", "c:\\data"),
    ] {
        assert_eq!(decode(VIQR, code), want, "{code}");
    }
    assert_eq!(convert("co? Ơi. Cổ.", job(UNICODE, VIQR)), "co\\? O+i\\. Co^?.");
}

#[test]
fn combining_marks_in_any_order() {
    for code in ["e\u{302}\u{323}", "e\u{323}\u{302}", "ê\u{323}", "ẹ\u{302}"] {
        assert_eq!(decode(UNICODE, code), "ệ");
    }
    assert_eq!(decode(COMBINED, "U\u{31B}\u{301} x\u{301}"), "Ứ x\u{301}");
}

#[test]
fn leaves_other_text_alone() {
    assert_eq!(decode(NCR_DEC, "a &amp; &# &#; &#65; &#x1EC7; &#99999999;"), "a &amp; &# &#; &#65; ệ &#99999999;");
    assert_eq!(decode(C_STRING, "\\x41 \\xyz \\x"), "\\x41 \\xyz \\x");
    assert_eq!(decode(UTF8, "Ã Ã¡ é 中"), "Ã á é 中");
    assert_eq!(convert("中文 việt", job(UNICODE, TCVN3)), "中文 viÖt");
    assert_eq!(write_file(TCVN3, "中文 viÖt"), (b"?? vi\xD6t".to_vec(), 2));
}

#[test]
fn case_and_marks() {
    let run = |case, no_marks| convert("đi HỌC. về nhà!\nỪ nhỉ", Job { case, no_marks, ..Job::default() });
    assert_eq!(run(Case::Lower, false), "đi học. về nhà!\nừ nhỉ");
    assert_eq!(run(Case::Upper, false), "ĐI HỌC. VỀ NHÀ!\nỪ NHỈ");
    assert_eq!(run(Case::Sentence, false), "Đi học. Về nhà!\nỪ nhỉ");
    assert_eq!(run(Case::Words, false), "Đi Học. Về Nhà!\nỪ Nhỉ");
    assert_eq!(run(Case::Keep, true), "di HOC. ve nha!\nU nhi");
}

#[test]
fn files() {
    assert_eq!(read_file(TCVN3, b"Ti\xD5ng").as_deref(), Some("TiÕng"));
    assert_eq!(read_file(UNICODE, b"Ti\xD5ng"), None);
    assert_eq!(read_file(UNICODE, b"\xFF\xFEa\0\xC7\x1E").as_deref(), Some("aệ"));
    assert_eq!(read_file(UNICODE, b"\xEF\xBB\xBFa").as_deref(), Some("a"));
    assert_eq!(read_file(TCVN3, b"MZ\0\0"), None);
}
