use super::*;

#[test]
fn windows_lookups() {
    let pf = known_folder(&FOLDERID_ProgramFiles).unwrap();
    assert!(pf.to_lowercase().ends_with("program files"), "{pf}");
    assert!(user_name().is_some_and(|u| u.contains('\\')));
    assert!(protected_exe().is_none(), "exe test nằm trong target, không phải Program Files");
}

#[test]
fn only_program_files() {
    let dirs = [r"C:\Program Files".to_owned(), r"C:\Program Files (x86)".to_owned()];
    let yes = [r"C:\Program Files\gotiengviet\gotiengviet.exe", r"c:\program files (x86)\g\a.exe"];
    let no = [
        r"C:\Users\a\AppData\Local\Programs\gotiengviet\gotiengviet.exe",
        r"C:\Program Files Evil\a.exe",
        r"C:\Program Files\..\Users\a\a.exe",
        r"D:\Program Files\a.exe",
    ];
    for exe in yes {
        assert!(inside(exe, &dirs), "{exe}");
    }
    for exe in no {
        assert!(!inside(exe, &dirs), "{exe}");
    }
}
