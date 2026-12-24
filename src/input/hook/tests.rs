use super::*;

#[test]
fn sheet_titles() {
    for t in ["Lương - Google Sheets - Google Chrome", "Lương - Google Trang tính", "a.xlsx - Microsoft Excel Online"]
    {
        assert!(is_sheet_title(t), "{t}");
    }
    for t in ["", "Google Sheets là gì - Google Tìm kiếm", "Excel - YouTube"] {
        assert!(!is_sheet_title(t), "{t}");
    }
}
