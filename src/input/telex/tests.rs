use super::*;
use crate::input::methods;

fn type_key(t: &mut Telex, field: &mut Vec<char>, k: char) -> bool {
    let edit = if k == '<' { t.backspace() } else { t.key(k) };
    match edit {
        Some(e) => {
            if !field.ends_with(&e.removed.chars().collect::<Vec<_>>()) {
                return false;
            }
            field.truncate(field.len() - e.removed.chars().count());
            field.extend(e.text.chars());
        }
        None if k == '<' => {
            field.pop();
        }
        None => field.push(k),
    }
    true
}

fn run(input: &str, telex: Telex) -> String {
    let mut t = telex;
    let mut field = Vec::new();
    for k in input.chars() {
        assert!(type_key(&mut t, &mut field, k), "{input}: lệnh xóa vượt quá ô");
    }
    field.into_iter().collect()
}

fn check(cases: &[(&str, &str)], make: fn() -> Telex) {
    let bad: Vec<_> = cases
        .iter()
        .filter_map(|&(i, want)| {
            let got = run(i, make());
            (got != want).then(|| format!("{i} -> \"{got}\", mong đợi \"{want}\""))
        })
        .collect();
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

#[test]
fn telex() {
    check(
        &[
            ("aa", "â"),
            ("aw", "ă"),
            ("ow", "ơ"),
            ("uw", "ư"),
            ("ee", "ê"),
            ("oo", "ô"),
            ("dd", "đ"),
            ("w", "w"),
            ("as", "á"),
            ("af", "à"),
            ("ar", "ả"),
            ("ax", "ã"),
            ("aj", "ạ"),
            ("asz", "a"),
            ("asf", "à"),
            ("z", "z"),
            ("az", "az"),
            ("ass", "as"),
            ("aff", "af"),
            ("aaa", "aa"),
            ("aww", "aw"),
            ("ooo", "oo"),
            ("ddd", "dd"),
            ("ww", "ww"),
            ("uww", "uw"),
            ("asss", "ass"),
            ("awa", "â"),
            ("quoocs", "quốc"),
            ("tieengs", "tiếng"),
            ("tuooir", "tuổi"),
            ("hoaf", "hoà"),
            ("khoer", "khoẻ"),
            ("thuys", "thuý"),
            ("hoanf", "hoàn"),
            ("toans", "toán"),
            ("huynhf", "huỳnh"),
            ("nguowif", "người"),
            ("dduowngf", "đường"),
            ("dduwowcj", "được"),
            ("vieetj", "việt"),
            ("gias", "giá"),
            ("gif", "gì"),
            ("ginf", "gìn"),
            ("quas", "quá"),
            ("quys", "quý"),
            ("muaw", "mưa"),
            ("muas", "múa"),
            ("mias", "mía"),
            ("cuar", "của"),
            ("quar", "quả"),
            ("giuwax", "giữa"),
            ("hoawcj", "hoặc"),
            ("khuyeen", "khuyên"),
            ("chuyeenj", "chuyện"),
            ("khuyur", "khuỷu"),
            ("ngoaif", "ngoài"),
            ("xoays", "xoáy"),
            ("tw", "tw"),
            ("tuw", "tư"),
            ("www", "www"),
            ("windows", "windows"),
            ("tooi", "tôi"),
            ("toois", "tối"),
            ("muoons", "muốn"),
            ("nghieeng", "nghiêng"),
            ("ddi", "đi"),
            ("yeeu", "yêu"),
            ("yeeus", "yếu"),
            ("huwu", "hưu"),
            ("huwuu", "hưuu"),
            ("thuee", "thuê"),
            ("hueej", "huệ"),
            ("dduwowng", "đương"),
            ("duowng", "dương"),
            ("thuowr", "thuở"),
            ("huow", "huơ"),
            ("huoww", "huow"),
            ("thuowng", "thương"),
            ("thuowr<", "thu"),
            ("nguowif<", "ngườ"),
            ("muowno", "muôn"),
            ("buwowms", "bướm"),
            ("ruwowuj", "rượu"),
            ("khuyas", "khuýa"),
            ("ngoeof", "ngoèo"),
            ("xooong", "xoong"),
            ("xoong", "xông"),
            ("tuoon", "tuôn"),
            ("khuaay", "khuây"),
            ("quaay", "quây"),
            ("tuaan", "tuân"),
            ("tiengse", "tiếng"),
            ("tieesng", "tiếng"),
            ("tana", "tân"),
            ("nguoiwf", "người"),
            ("dduongwf", "đường"),
            ("did", "đi"),
            ("dongd", "đong"),
            ("duongwfd", "đường"),
            ("dieend", "điên"),
            ("Did", "Đi"),
            ("DID", "ĐI"),
            ("didd", "did"),
            ("dids", "đí"),
            ("VIEETJ", "VIỆT"),
            ("Vieetj", "Việt"),
            ("DDaay", "Đây"),
            ("Ddi", "Đi"),
            ("AA", "Â"),
            ("Aa", "Â"),
            ("NGUOWIF", "NGƯỜI"),
            ("W", "W"),
            ("as as", "á á"),
            ("Vieetj Nam", "Việt Nam"),
            ("tieengs Vieetj.", "tiếng Việt."),
            ("a1s", "a1s"),
            ("fix", "fix"),
            ("jazz", "jazz"),
            ("class", "class"),
            ("print", "print"),
            ("tieengs<", "tiến"),
            ("as<", ""),
            ("tas<a", "ta"),
            ("tas<", "t"),
            ("vieetj<<t", "vit"),
            ("vieetj<t", "việt"),
            ("dd<dd", "đ"),
            ("quoocs<", "quố"),
            ("quoocs<<", "qu"),
            ("quoocs<<oocs", "quốc"),
            ("aa<", ""),
            ("ass<", "a"),
            ("hoaf<", "ho"),
            ("tieengs<<<<", "t"),
            ("ab<<<<", ""),
            ("bawts <j", "bặt"),
            ("bawts <f", "bắtf"),
            ("catf", "catf"),
            ("sachr", "sachr"),
            ("cats", "cát"),
            ("catj", "cạt"),
            ("cafcf", "cacf"),
            ("metro", "metro"),
            ("matrix", "matrix"),
            ("patrol", "patrol"),
            ("retro", "retro"),
            ("vieet <j", "việt"),
            ("as  <<s", "as"),
            ("as b<<s", "as"),
            ("tieengs Vieetj<<<<<< <j", "tiện"),
            ("hoa. <<f", "hoà"),
            ("as <a", "ấ"),
            ("as < f", "á f"),
            ("ddi <<<d", "d"),
            ("bawts <<", "bắ"),
        ],
        Telex::new,
    );
}

#[test]
fn old_style() {
    check(&[("hoaf", "hòa"), ("khoer", "khỏe"), ("thuys", "thúy"), ("hoafn", "hoàn"), ("tuys", "túy")], || {
        Telex { old_style: true, ..Telex::new() }
    });
}

#[test]
fn w_alone() {
    check(&[("w", "ư"), ("ww", "w"), ("tw", "tư"), ("W", "Ư"), ("tws", "tứ")], || Telex {
        keys: methods::TELEX,
        ..Telex::new()
    });
}

#[test]
fn vni() {
    check(
        &[
            ("a1", "á"),
            ("a2", "à"),
            ("a3", "ả"),
            ("a4", "ã"),
            ("a5", "ạ"),
            ("a6", "â"),
            ("a8", "ă"),
            ("o6", "ô"),
            ("o7", "ơ"),
            ("u7", "ư"),
            ("e6", "ê"),
            ("d9", "đ"),
            ("a10", "a"),
            ("a11", "a1"),
            ("a66", "a6"),
            ("d99", "d9"),
            ("uo77", "uo7"),
            ("vie65t", "việt"),
            ("viet65", "việt"),
            ("tie61ng", "tiếng"),
            ("nguoi72", "người"),
            ("d9uong72", "đường"),
            ("duong927", "đường"),
            ("qua6n", "quân"),
            ("hoa85c", "hoặc"),
            ("hoa2", "hoà"),
            ("di9", "đi"),
            ("Vie65t Nam", "Việt Nam"),
            ("VIE65T", "VIỆT"),
            ("D9i", "Đi"),
            ("2010", "2010"),
            ("cat2", "cat2"),
            ("cat1", "cát"),
            ("a b1", "a b1"),
            ("as aa dd w", "as aa dd w"),
            ("vie65t<", "việ"),
            ("a1 <2", "à"),
            ("muo76", "muô"),
            ("muo76n1", "muốn"),
            ("u7o6", "uô"),
            ("muo7n6", "muôn"),
            ("thuo73", "thuở"),
            ("thuo7ng", "thương"),
        ],
        || Telex { keys: methods::VNI, ..Telex::new() },
    );
}

#[test]
fn fjwz() {
    check(
        &[("fongf", "fòng"), ("jif", "jì"), ("zoo", "zô"), ("was", "wá"), ("ww", "ww"), ("as", "á"), ("fr", "fr")],
        || Telex { fjwz: true, ..Telex::new() },
    );
    check(&[("fongf", "fongf"), ("zoo", "zoo")], Telex::new);
}

#[test]
fn strict_marks() {
    check(
        &[
            ("vieetj", "việt"),
            ("vietej", "vietej"),
            ("ddi", "đi"),
            ("did", "did"),
            ("nguowif", "người"),
            ("nguoiwf", "người"),
            ("tangw", "tangw"),
            ("aaa", "aa"),
        ],
        || Telex { strict_marks: true, ..Telex::new() },
    );
    check(&[("vie6t5", "việt"), ("viet65", "viet65"), ("d9i", "đi"), ("di9", "di9")], || Telex {
        strict_marks: true,
        keys: methods::VNI,
        ..Telex::new()
    });
}

#[test]
fn no_spell() {
    check(&[("blas", "blá"), ("vieetj", "việt"), ("catf", "càt")], || Telex { no_spell: true, ..Telex::new() });
    check(&[("blas", "blas")], Telex::new);
}

#[test]
fn literal() {
    check(&[("vieetj as dd", "vieetj as dd")], || Telex { literal: true, ..Telex::new() });
}

fn typed(keys: &str) -> Telex {
    let mut t = Telex::new();
    for k in keys.chars() {
        if k == '<' {
            t.backspace()
        } else {
            t.key(k)
        };
    }
    t
}

#[test]
fn wrong_words() {
    let right = "tieengs vieetj dduwowcj nguowif hoaf hoawcj quoocs quys quyeets gif gias gieengs giuwax khuyur \
                 khuyeen huynhf ngoaif ngoeof thuowr thuowng ruwowuj khuya yeeus chuyeenj xoawn tuaans kieems \
                 ddc ddt dd dduwa oongs EECHS beenhj thichs huych sachs muwu nghieeng quaan ginf \
                 pass ass class windows uw aa huow eem khuaay quaay";
    for w in right.split_whitespace() {
        assert!(!typed(w).is_wrong(), "{w} -> {:?} là từ đúng", typed(w).word());
    }
    for w in ["data", "heet", "tiens", "user", "ings", "off", "aw "] {
        let t = typed(w);
        let wrong = !matches!(w, "off" | "aw ");
        assert_eq!(t.is_wrong(), wrong, "{w} -> {:?}", t.word());
    }
}

#[test]
fn restore() {
    let undo = |keys: &str| {
        let mut t = typed(keys);
        let mut field = t.render();
        if let Some(e) = t.restore() {
            field.truncate(field.len() - e.removed.chars().count());
            field.extend(e.text.chars());
        }
        field.into_iter().collect::<String>()
    };
    assert_eq!(undo("Vieetj"), "Vieetj");
    assert_eq!(undo("user"), "user");
    assert_eq!(undo("ass"), "ass");
    assert_eq!(undo("vieetj<"), "việ", "xóa giữa từ có dấu: không còn biết phím gốc");
    assert_eq!(undo("as<as"), "as", "xóa hết dấu thì ghi lại từ đầu");
    assert_eq!(undo("as <"), "as", "quay lại từ trước");
    let mut t = typed("as");
    t.restore();
    assert_eq!(t.key('f'), None, "gõ tiếp không đặt dấu nữa");
}

#[test]
fn fuzz_no_spell() {
    fuzz(Telex { no_spell: true, ..Telex::new() });
    fuzz(Telex { no_spell: true, keys: methods::VNI, strict_marks: true, ..Telex::new() });
}

fn fuzz(telex: Telex) {
    let vni = telex.keys == methods::VNI;
    let keys: Vec<char> =
        if vni { "aeiouydqgnhtcmpAEOUD0123456789<<< ." } else { "aeiouydwsfrxjzqgnhtcmpAEOUWDS<<< .1" }
            .chars()
            .collect();
    fuzz_keys(telex, &keys);
}

fn fuzz_keys(telex: Telex, keys: &[char]) {
    let mut t = telex;
    let mut field = Vec::new();
    let mut rng = 12345u32;
    for step in 0..300_000 {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        if field.len() > 4000 {
            field.clear();
            t.reset();
        }
        assert!(type_key(&mut t, &mut field, keys[rng as usize % keys.len()]), "bước {step}");
        assert!(t.ch.len() <= MAX_CHARS, "bước {step}");
        if !t.dead {
            assert!(field.ends_with(&t.render()), "bước {step}");
        }
    }
}

#[test]
fn fuzz_telex() {
    fuzz(Telex::new());
}

#[test]
fn fuzz_vni() {
    fuzz(Telex { keys: methods::VNI, ..Telex::new() });
}

#[test]
fn telex_vni() {
    check(&[("vie6tj", "việt"), ("vieet5", "việt"), ("dduong72", "đường"), ("w", "ư"), ("a11", "a1")], || {
        Telex { keys: methods::TELEX_VNI, ..Telex::new() }
    });
}

#[test]
fn telex_simple_2() {
    check(&[("w", "w"), ("tw", "tư"), ("thw", "thư"), ("a w", "a w"), ("tuw", "tư")], || Telex {
        keys: methods::keys(5),
        ..Telex::new()
    });
}

#[test]
fn viqr() {
    check(
        &[
            ("vie^.t", "việt"),
            ("ddu+o+.c", "được"),
            ("ddu*o*.c", "được"),
            ("tie^'ng", "tiếng"),
            ("a(n", "ăn"),
            ("a\\'", "a'"),
            ("chao\\. ", "chao. "),
            ("chao..", "chao."),
            ("chao..<.", "chạo"),
            ("d\\d", "dd"),
            ("c:\\data", "c:\\data"),
            ("a\\b", "a\\b"),
            ("a\\ .", "a\\ ."),
            ("th.", "th."),
            ("a^ (b) 1.5", "â (b) 1.5"),
        ],
        || Telex { keys: methods::VIQR, ..Telex::new() },
    );
}

#[test]
fn microsoft() {
    check(&[("vi3t9", "việt"), ("0[]c9", "được"), ("ti38ng", "tiếng"), (")i", "Đi"), ("{", "Ư")], || Telex {
        keys: methods::keys(3),
        ..Telex::new()
    });
}

#[test]
fn custom() {
    let make = || {
        let mut keys = methods::EMPTY;
        for (key, act) in
            [(';', Act::Tone(1)), ('q', Act::Circ), ('[', Act::HornOf(b'u')), (']', Act::HornOf(b'o')), ('=', Act::W)]
        {
            keys.set(key, act);
        }
        Telex { keys, ..Telex::new() }
    };
    check(
        &[("tieqng;", "tiếng"), ("u[", "ư"), ("o]", "ơ"), ("u]", "u]"), ("=", "ư"), ("==", "="), ("a;;", "a;")],
        make,
    );
}

#[test]
fn fuzz_other_methods() {
    for method in 2..methods::CUSTOM {
        let t = Telex { keys: methods::keys(method), ..Telex::new() };
        let keys = "aeiouydwsngtcAEOUD0123456789'`?~.^+*(\\[]{<<<< .";
        fuzz_keys(t, &keys.chars().collect::<Vec<_>>());
    }
}
