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

pub fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(|l| l.trim_matches([' ', '\t', '\r', '\u{feff}'])).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

#[cfg(test)]
mod tests;
