use super::read;

#[test]
fn reads_numbers() {
    for (text, want) in [
        ("0", "không"),
        ("5", "năm"),
        ("10", "mười"),
        ("15", "mười lăm"),
        ("21", "hai mươi mốt"),
        ("24", "hai mươi tư"),
        ("105", "một trăm linh năm"),
        ("110", "một trăm mười"),
        ("1000", "một nghìn"),
        ("1005", "một nghìn không trăm linh năm"),
        ("1000005", "một triệu không trăm linh năm"),
        ("1.250.000đ", "một triệu hai trăm năm mươi nghìn"),
        ("1,250,000 VND", "một triệu hai trăm năm mươi nghìn"),
        ("2000000000", "hai tỷ"),
        ("2000000001", "hai tỷ không trăm linh một"),
        ("Tổng: 350.", "ba trăm năm mươi"),
        ("-7", "âm bảy"),
        ("a-7", "bảy"),
    ] {
        assert_eq!(read(text).as_deref(), Some(want), "{text}");
    }
}

#[test]
fn reads_decimals() {
    assert_eq!(read("1,5").as_deref(), Some("một phẩy năm"));
    assert_eq!(read("3.25").as_deref(), Some("ba phẩy hai mươi lăm"));
    assert_eq!(read("0.125").as_deref(), Some("không phẩy một hai năm"));
    assert_eq!(read("1.234,05").as_deref(), Some("một nghìn hai trăm ba mươi tư phẩy không năm"));
}

#[test]
fn refuses_what_is_not_a_number() {
    for text in ["", "không có số", "1.2.3", "24.12.2026", "1234567890123456789"] {
        assert_eq!(read(text), None, "{text}");
    }
}
