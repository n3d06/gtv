use super::*;

/// Thứ Năm 24/12/2026, 09:05:07, máy ở múi giờ +7.
const NOW: i64 = 1798103107;

#[derive(Default)]
struct Fake {
    clip: &'static str,
    counts: Vec<String>,
}

impl Source for Fake {
    fn now(&self) -> (i64, i64) {
        (NOW, NOW - 7 * 3600)
    }
    fn date(&self, d: Date) -> String {
        format!("<{}/{}/{}>", d.day, d.month, d.year)
    }
    fn time(&self, _: i64) -> String {
        "9 giờ".into()
    }
    fn clipboard(&self) -> String {
        self.clip.into()
    }
    fn count(&mut self, key: &str) -> u32 {
        self.counts.push(key.into());
        self.counts.iter().filter(|k| *k == key).count() as u32
    }
    fn find_macro(&self, key: &str) -> Option<(String, String)> {
        let value = match key {
            "ten" => "nguyễn văn a",
            "lap" => "x%MACRO:lap%",
            "so" => "số %COUNTER%",
            _ => return None,
        };
        Some((key.into(), value.into()))
    }
    fn guid(&self) -> [u8; 16] {
        std::array::from_fn(|i| i as u8 * 17)
    }
    fn env(&self, name: &str) -> String {
        name.to_lowercase()
    }
}

fn run(value: &str) -> String {
    expand(value, "ab", Case::Keep, &mut Fake { clip: "Tổng 1.250.000đ", ..Fake::default() })
}

#[test]
fn date_and_time() {
    assert_eq!(run("Hà Nội, %dd/MM/yyyy%."), "Hà Nội, 24/12/2026.");
    assert_eq!(run("%d-M-yy% %HH:mm:ss% %h:m tt%"), "24-12-26 09:05:07 9:5 SA");
    assert_eq!(run("%dddd, ddd, MMMM, MMM%"), "Thứ Năm, T5, Tháng 12, Thg 12");
    assert_eq!(run("%+3d%%dddd%, %+12h%%tt t%"), "Chủ Nhật, CH C");
    assert_eq!(run("%DATE% | %TIME%"), "<24/12/2026> | 9 giờ");
    assert_eq!(run("%ISODATE% %WEEK% %Q% %DOY%"), "2026-12-24 52 4 358");
    assert_eq!(run("%UNIX%"), (NOW - 7 * 3600).to_string());
}

#[test]
fn moving_the_date() {
    assert_eq!(run("%+7d%%dd/MM/yyyy%"), "31/12/2026");
    assert_eq!(run("%+8d%%dd/MM/yyyy%"), "01/01/2027");
    assert_eq!(run("%-1M%%dd/MM%, %+2M%%dd/MM%"), "24/11, 24/01");
    assert_eq!(run("%+7d%%+2M%%dd/MM/yyyy%"), "28/02/2027", "tháng ngắn hơn thì lấy ngày cuối tháng");
    assert_eq!(run("%-10h%%dd HH%"), "23 23");
    assert_eq!(run("%-999y%%yyyy%"), "%-999y%2026", "quá năm 1601 thì để nguyên");
}

#[test]
fn calendar_round_trip() {
    for day in (-134774..2932896).step_by(97) {
        assert_eq!(days(date_of(day)), day);
    }
    let on = |year, month, day| week(days(Date { year, month, day }));
    assert_eq!((on(2027, 1, 1), on(2027, 1, 4), on(2024, 12, 30), on(2026, 1, 1)), (53, 1, 1, 1));
}

#[test]
fn unknown_text_is_kept() {
    for text in [
        "giảm 5% s 10%",
        "50% 100%",
        "%PATH%",
        "%AL:NAM%",
        "a%20b%20c",
        "100%",
        "%%",
        "%ddddd%",
        "%MACRO:xx%",
        "%RANDOM:9-1%",
        "%COUNTER:x%",
    ] {
        assert_eq!(run(text), text);
    }
    assert_eq!(run(r"\%DATE\%"), "%DATE%");
    assert_eq!(run("tăng 5%, ngày %dd%"), "tăng 5%, ngày 24");
}

#[test]
fn clipboard_counter_and_others() {
    assert_eq!(run("[%CLIPBOARD%]"), "[Tổng 1.250.000đ]");
    assert_eq!(run("%DOCSO% đồng"), "một triệu hai trăm năm mươi nghìn đồng");
    assert_eq!(run("%COUNTER% %COUNTER:000%"), "1 002");
    assert_eq!(run("%GUID%"), "00112233-4455-6677-8899-aabbccddeeff");
    assert_eq!(run("%RANDOM:5-5%"), "5");
    assert_eq!(run("%USERNAME%"), "username");
}

#[test]
fn nested_macros() {
    assert_eq!(run("Chào %MACRO:ten%!"), "Chào nguyễn văn a!");
    assert_eq!(run("%MACRO:lap%"), "xxxx%MACRO:lap%", "gọi vòng thì dừng");
    let mut src = Fake::default();
    expand("%MACRO:so% %COUNTER%", "ab", Case::Keep, &mut src);
    assert_eq!(src.counts, ["so", "ab"]);
}

#[test]
fn letter_case() {
    let go = |v, case| expand(v, "ab", case, &mut Fake { clip: "http://a.vn/x 5", ..Fake::default() });
    assert_eq!(go("ngày %dd/MM% %CLIPBOARD%", Case::Upper), "NGÀY 24/12 http://a.vn/x 5");
    assert_eq!(go("%DOCSO% đồng", Case::First), "Năm đồng");
    assert_eq!(go("%MACRO:ten% và", Case::First), "Nguyễn văn a và");
}
