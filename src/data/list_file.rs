//! File danh sách trong %APPDATA%\gotiengviet (app loại trừ, gõ tắt): UTF-8, mỗi dòng một
//! mục, # là chú thích. Sửa tay bằng trình soạn thảo khác thì lưu xong bộ gõ tự nạp lại.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::SystemTime;

pub struct ListFile {
    path: Option<PathBuf>,
    mtime: Option<SystemTime>,
}

impl ListFile {
    pub fn new(name: &str) -> Self {
        Self::at(std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("gotiengviet").join(name)))
    }

    pub fn at(path: Option<PathBuf>) -> Self {
        let mut f = Self { path, mtime: None };
        f.changed();
        f
    }

    /// `true` nếu thời gian sửa file đổi từ lần trước.
    pub fn changed(&mut self) -> bool {
        let t = self.path.as_ref().and_then(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
        if t == self.mtime {
            return false;
        }
        self.mtime = t;
        true
    }

    pub fn read(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| fs::read(p).ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    }

    /// Ghi ra file .tmp rồi mới thay file cũ: mất điện giữa chừng thì file cũ vẫn nguyên.
    pub fn write(&mut self, header: &str, body: &str) -> bool {
        let Some(path) = &self.path else { return false };
        let tmp = path.with_extension("txt.tmp");
        let ok = (|| {
            fs::create_dir_all(path.parent()?).ok()?;
            let mut f = fs::File::create(&tmp).ok()?;
            f.write_all(header.as_bytes()).ok()?;
            f.write_all(body.as_bytes()).ok()?;
            f.sync_all().ok()?;
            drop(f);
            fs::rename(&tmp, path).ok()
        })()
        .is_some();
        if !ok {
            let _ = fs::remove_file(&tmp);
        }
        self.changed(); // ghi nhận thời gian sửa mới, khỏi nạp lại lần nữa
        ok
    }
}

/// Các dòng có nội dung, đã bỏ khoảng trắng hai đầu, bỏ dòng trống và chú thích.
pub fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(|l| l.trim_matches([' ', '\t', '\r', '\u{feff}'])).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

#[cfg(test)]
mod tests {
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

        // Người dùng sửa file bằng trình soạn thảo khác.
        let later = SystemTime::now() + std::time::Duration::from_secs(3600);
        fs::write(&path, "z\r\n").unwrap();
        fs::File::options().write(true).open(&path).unwrap().set_modified(later).unwrap();
        assert!(f.changed());
        assert!(!f.changed());
        assert_eq!(f.read(), "z\r\n");

        fs::remove_dir_all(dir).unwrap();
    }
}
