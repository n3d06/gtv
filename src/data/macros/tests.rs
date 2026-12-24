use super::*;

fn m(key: &str, value: &str) -> Option<Macro> {
    Some(Macro { key: key.into(), value: value.into() })
}

#[test]
fn separators() {
    assert_eq!(parse_line("ab  một hai  "), m("ab", "một hai"));
    assert_eq!(parse_line("cd\tba bốn"), m("cd", "ba bốn"));
    assert_eq!(parse_line("ko - không "), m("ko", "không"));
    assert_eq!(parse_line("gh: gi hai"), m("gh", "gi hai"));
    assert_eq!(parse_line("ij=i j"), m("ij", "i j"));
    assert_eq!(parse_line("mn -5 do"), m("mn", "-5 do"), "dấu - dính chữ là nội dung");
    assert_eq!(parse_line("  ab - cd ef  "), m("ab", "cd ef"));
    assert_eq!(parse_line("đc - được"), m("đc", "được"));
    assert_eq!(parse_line("k2 - khóa 2"), m("k2", "khóa 2"));
    for bad in ["ef", "op -", "ab -", "   ", "12 - không", "a.b - x"] {
        assert_eq!(parse_line(bad), None, "{bad}");
    }
}

#[test]
fn line_breaks() {
    let two = Macro { key: "ab".into(), value: "một\nhai".into() };
    assert_eq!(two.line(), "ab - một⏎hai");
    assert_eq!(parse_line(&two.line()), Some(two));
}

#[test]
fn evkey_file() {
    let text = "\u{feff}<<dòng làm dấu>>\r\nko||không\r\nab||một\u{fffe}hai || ba\r\n";
    assert_eq!(parse(text), [m("ko", "không").unwrap(), m("ab", "một\nhai || ba").unwrap()]);
    assert_eq!(parse_line("cd - x||y"), m("cd", "x||y"));
}

#[test]
fn lookup_matches_case() {
    let text = "# chu thich\r\nab một hai\nđg được\nef\n";
    let list = parse(text);
    assert_eq!(list.len(), 2);
    let find = |list: &[Macro], w: &str| super::find(list, w).map(|m| expand(m, w).text);
    assert_eq!(find(&list, "ab").as_deref(), Some("một hai"));
    assert_eq!(find(&list, "Ab").as_deref(), Some("Một hai"));
    assert_eq!(find(&list, "AB").as_deref(), Some("MỘT HAI"));
    assert_eq!(find(&list, "Đg").as_deref(), Some("Được"));
    assert_eq!(find(&parse("k2 khóa hai"), "K2").as_deref(), Some("Khóa hai"));
    assert_eq!(find(&list, "a"), None, "không khớp một phần");
    assert_eq!(find(&list, "xy"), None);
}

#[test]
fn variables_wait_for_the_sender() {
    let list = parse("nay ngày %dd/MM%\ngiam giảm 5%");
    let go = |w: &str| expand(super::find(&list, w).unwrap(), w);
    assert_eq!(go("NAY"), Expansion { text: "ngày %dd/MM%".into(), vars: Some(("nay".into(), Case::Upper)) });
    assert_eq!(go("GIAM"), Expansion { text: "GIẢM 5%".into(), vars: None });
}
