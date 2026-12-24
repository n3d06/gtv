use super::*;
use crate::data::charset::{Case, VIQR};

fn job(from: usize, to: usize) -> Job {
    Job { from, to, ..Job::default() }
}

/// Đóng gói như chương trình khác đưa vào clipboard.
fn wrap(body: &str) -> String {
    let header = |a, b, c, d| {
        format!(
            "Version:1.0\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n\
             SourceURL:file:///C:/a.doc\r\n"
        )
    };
    let n = header(0, 0, 0, 0).len();
    let start = n + body.find("<!--StartFragment-->").unwrap() + 20;
    header(n, n + body.len(), start, n + body.find("<!--EndFragment-->").unwrap()) + body
}

fn page(style: &str, fragment: &str) -> String {
    wrap(&format!(
        "<html><head><style>{style}</style></head><body><!--StartFragment-->{fragment}<!--EndFragment--></body></html>"
    ))
}

#[track_caller]
fn check_html(job: Job, (style, fragment): (&str, &str), want: (&str, &str)) {
    let got = String::from_utf8(html(page(style, fragment).as_bytes(), job).unwrap()).unwrap();
    assert_eq!(got, page(want.0, want.1));
}

#[track_caller]
fn check_rtf(job: Job, src: &str, want: &str) {
    let got = String::from_utf8(rtf(src.as_bytes(), job).unwrap()).unwrap();
    assert_eq!(got, want);
}

#[test]
fn word_html_keeps_format() {
    check_html(
        job(TCVN3, UNICODE),
        (
            "<!--\r\n /* Font */\r\n @font-face\r\n\t{font-family:\".VnTime\";\r\n\tpanose-1:2;}\r\n p.MsoNormal, li.MsoNormal\r\n\t\
             {font-size:12.0pt;\r\n\tfont-family:\".VnTime\",\"serif\";\r\n\tmso-fareast-font-family:\"Times New Roman\";}\r\n-->",
            "<p class=MsoNormal align=center style='color:red'><b>Céng &lt;hßa&gt; x·\r\nhéi<o:p></o:p></b></p>\
             <table><tr><td><span style='font-family:\".VnArialH\";color:blue'>viÖt</span>&nbsp;nam</td></tr></table>",
        ),
        (
            "<!--\r\n /* Font */\r\n @font-face\r\n\t{font-family:\"Times New Roman\";\r\n\tpanose-1:2;}\r\n p.MsoNormal, li.MsoNormal\r\n\t\
             {font-size:12.0pt;\r\n\tfont-family:\"Times New Roman\",\"serif\";\r\n\tmso-fareast-font-family:\"Times New Roman\";}\r\n-->",
            "<p class=MsoNormal align=center style='color:red'><b>Cộng &lt;hòa&gt; xã\r\nhội<o:p></o:p></b></p>\
             <table><tr><td><span style='font-family:\"Arial\";color:blue'>VIỆT</span>&nbsp;nam</td></tr></table>",
        ),
    );
}

#[test]
fn fonts_from_other_apps() {
    let unicode = job(TCVN3, UNICODE);
    check_html(
        unicode,
        (
            ".xl65 {font-family:.VnArial, sans-serif;}",
            "<td class=xl65>viÖt</td><font face=\".VnTime\" size=3>viÖt</font><font face=.VnTimeH>v</font>",
        ),
        (
            ".xl65 {font-family:Arial, sans-serif;}",
            "<td class=xl65>việt</td><font face=\"Times New Roman\" size=3>việt</font><font face=Times New Roman>V</font>",
        ),
    );
    check_html(
        unicode,
        ("", "<span style=\"font-family: &quot;.VnTime&quot;; color: red\">&Otilde; &#214; &hellip;&lt;</span>"),
        ("", "<span style=\"font-family: &quot;Times New Roman&quot;; color: red\">ế ệ &hellip;&lt;</span>"),
    );
}

#[test]
fn symbols_and_other_fonts_stay() {
    check_html(
        job(TCVN3, UNICODE),
        (
            "",
            "<p><span style='font-family:Symbol'>·<span>·</span></span><span style='font-family:\".VnTime\"'>·</span>\
             <span style='font-family:Arial'>é ệ</span></p><script>'·'</script>",
        ),
        (
            "",
            "<p><span style='font-family:Symbol'>·<span>·</span></span><span style='font-family:\"Times New Roman\"'>ã</span>\
             <span style='font-family:Arial'>é ệ</span></p><script>'·'</script>",
        ),
    );
}

#[test]
fn letters_cut_between_runs() {
    check_html(job(VNI, UNICODE), ("", "<i>vie</i><b>ät</b> a<br>ù"), ("", "<i>việ</i><b>t</b> a<br>ù"));
}

#[test]
fn case_goes_across_tags() {
    let sentence = Job { case: Case::Sentence, ..Job::default() };
    check_html(
        sentence,
        ("", "<p>mỘt <b>hai\r\nBA</b>. bốn</p><p>năm</p>"),
        ("", "<p>Một <b>hai\r\nba</b>. Bốn</p><p>Năm</p>"),
    );
}

#[test]
fn html_offsets() {
    let src = wrap("<html><!--StartFragment--><b>viÖt</b><!--EndFragment--></html>");
    let new = html(src.as_bytes(), job(TCVN3, VIQR)).unwrap();
    let text = String::from_utf8(new).unwrap();
    let at = |key: &str| text.split(key).nth(1).unwrap()[..10].parse::<usize>().unwrap();
    assert_eq!(&text[at("StartFragment:")..at("EndFragment:")], "<b>vie^.t</b>");
    assert_eq!(&text[at("StartHTML:")..at("StartHTML:") + 6], "<html>");
    assert_eq!(at("EndHTML:"), text.len());
}

#[test]
fn word_rtf_keeps_format() {
    check_rtf(
        job(TCVN3, UNICODE),
        "{\\rtf1\\ansi\\ansicpg1252\\uc1\\deff0{\\fonttbl{\\f0\\froman\\fcharset0 Times New Roman;}{\\f3\\fcharset2 Symbol;}\
         {\\f36\\froman\\fcharset0\\fprq2{\\*\\panose 020b}.VnTime{\\*\\falt Courier New};}{\\f37\\fswiss .VnArialH;}}\
         {\\colortbl;\\red255\\green0\\blue0;}{\\stylesheet{\\f36 B\\'d5;}}\r\n\
         \\pard\\plain \\f36\\fs24 {\\b\\cf1 Ti\\'d5ng}{\\i  \\u174?\\u173 ?\\'ean\r\ng \\{\\'d6\\}}\\par\r\n\
         {\\listtext\\f3 \\'b7\\tab}{\\f37\\'d6n}{\\f0 \\'e9\\bin3 }}{x}{\\pict ffd8}}",
        "{\\rtf1\\ansi\\ansicpg1252\\uc1\\deff0{\\fonttbl{\\f0\\froman\\fcharset0 Times New Roman;}{\\f3\\fcharset2 Symbol;}\
         {\\f36\\froman\\fcharset0 \\fprq2{\\*\\panose 020b}Times New Roman{\\*\\falt Courier New};}{\\f37\\fswiss Arial;}}\
         {\\colortbl;\\red255\\green0\\blue0;}{\\stylesheet{\\f36 B\\'d5;}}\r\n\
         \\pard\\plain \\f36\\fs24 {\\b\\cf1 Ti\\u7871?ng}{\\i  \\u273?\\u432?\\u7901?ng \\{\\u7879?\\}}\\par\r\n\
         {\\listtext\\f3 \\'b7\\tab}{\\f37 \\u7878?N}{\\f0 \\'e9\\bin3 }}{x}{\\pict ffd8}}",
    );
}

#[test]
fn rtf_to_old_charsets() {
    let head = |charset: &str, name: &str| format!("{{\\rtf1{{\\fonttbl{{\\f0{charset}{name};}}}}\\f0 ");
    let src = head("\\fcharset163 ", "Calibri") + "Vi\\u7879?t \\'f0\\u-257?}";
    check_rtf(job(UNICODE, TCVN3), &src, &(head("\\fcharset0 ", ".VnArial") + "Vi\\'d6t \\'ae\\u-257?}"));
    check_rtf(job(UNICODE, VNI), &src, &(head("\\fcharset0 ", "VNI-Helve") + "Vie\\'e4t \\'f1\\u-257?}"));
}

#[test]
fn rtf_other_code_pages_stay() {
    let src = "{\\rtf1{\\fonttbl{\\f0\\fcharset128 MS Mincho;}}\\f0 \\'82\\'a0\\'5c\\uc0\\u7879 1}";
    check_rtf(job(UNICODE, TCVN3), src, &src.replace("\\uc0\\u7879 1", "\\uc0 \\'d61"));
}

#[test]
fn soft_hyphen_or_letter() {
    let unicode = job(TCVN3, UNICODE);
    check_rtf(unicode, "{\\rtf1 \\'ae\\-\\'eang}", "{\\rtf1 \\u273?\\u432?\\u7901?ng}");
    check_rtf(unicode, "{\\rtf1 t\\'ad\\-a\\'b8}", "{\\rtf1 t\\u432?\\-a\\u225?}");
    check_rtf(job(UNICODE, VIQR), "{\\rtf1 a\\-\\'e1}", "{\\rtf1 a\\-a'}");
}

#[test]
fn broken_data() {
    let unicode = job(TCVN3, UNICODE);
    for src in ["", "x", "{\\rtf1 a", "{\\rtf1 a}}", "{\\rtf1\\'z1}", "{\\rtf1\\bin99 a}", "{\\rtf1\\"] {
        assert_eq!(rtf(src.as_bytes(), unicode), None, "{src}");
    }
    for src in ["", "x", "<a", "<!-- a", "Version:1.0\r\nStartFragment:0000000003\r\n<b>a</b>", "<style>a"] {
        assert_eq!(html(src.as_bytes(), unicode), None, "{src}");
    }
}

#[test]
fn never_panics_on_cut_data() {
    let page = page("p.a{font-family:'.VnTime'}", "<p class=a style=\"x:'>\">a&lt;ế&#7879;</p>");
    let doc = "{\\rtf1{\\fonttbl{\\f0 .VnTime;}}\\u7879?\\'d6 \\bin2 ab{\\b x}}";
    for (src, run) in [(page.as_str(), html as fn(&[u8], Job) -> Option<Vec<u8>>), (doc, rtf)] {
        for i in 0..src.len() {
            run(&src.as_bytes()[..i], job(TCVN3, UNICODE));
            run(&[&src.as_bytes()[..i], &src.as_bytes()[i + 1..]].concat(), job(UNICODE, VNI));
        }
    }
}
