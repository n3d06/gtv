use super::*;

#[test]
fn names_ignore_case_and_folder() {
    assert_eq!(parse("# ghi chú\r\nA.exe\r\n\r\nC:\\x\\B.EXE\r\n"), ["a.exe", "b.exe"]);
}

#[test]
fn toggling_a_game() {
    let one = with(&[], "A.exe", true);
    assert_eq!(one, ["a.exe"]);
    assert_eq!(with(&one, "a.EXE", true), ["a.exe"]);
    assert_eq!(with(&one, "b.exe", true), ["a.exe", "b.exe"]);
    assert!(with(&one, "a.EXE", false).is_empty());
}
