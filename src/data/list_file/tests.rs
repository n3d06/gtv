use super::*;

#[test]
fn lines_skip_comments_and_blanks() {
    let text = "\u{feff}# chu thich\r\n  A.exe  \r\n\r\nb.exe\n#c.exe\n";
    assert_eq!(lines(text).collect::<Vec<_>>(), ["A.exe", "b.exe"]);
}

#[test]
fn write_replace_and_detect_changes() {
    let dir = std::env::temp_dir().join(format!("gtv-list-file-test-{}", std::process::id()));
    let path = dir.join("a.txt");
    let mut f = ListFile::at(Some(path.clone()));
    assert!(!f.changed(), "chưa có file thì không đổi");

    assert!(f.write("# h\r\n", "x\r\n"));
    assert!(!f.changed(), "tự ghi không bị coi là file đổi");
    assert_eq!(f.read(), "# h\r\nx\r\n");
    assert!(f.write("", "y\r\n"), "ghi đè file đã có");
    assert!(!path.with_extension("txt.tmp").exists(), "không sót file .tmp");

    let later = SystemTime::now() + std::time::Duration::from_secs(3600);
    fs::write(&path, "z\r\n").unwrap();
    fs::File::options().write(true).open(&path).unwrap().set_modified(later).unwrap();
    assert!(f.changed());
    assert!(!f.changed());
    assert_eq!(f.read(), "z\r\n");

    fs::remove_dir_all(dir).unwrap();
}
