const DIGITS: [&str; 10] = ["không", "một", "hai", "ba", "bốn", "năm", "sáu", "bảy", "tám", "chín"];
const MAX_DIGITS: usize = 18;

fn read_triple(n: u64, full: bool, out: &mut Vec<&'static str>) {
    let (hundreds, tens, ones) = (n / 100, n / 10 % 10, n % 10);
    let full = full || hundreds > 0;
    if full {
        out.extend([DIGITS[hundreds as usize], "trăm"]);
    }
    match tens {
        0 if ones > 0 && full => out.push("linh"),
        0 => {}
        1 => out.push("mười"),
        _ => out.extend([DIGITS[tens as usize], "mươi"]),
    }
    match ones {
        0 => {}
        1 if tens > 1 => out.push("mốt"),
        4 if tens > 1 => out.push("tư"),
        5 if tens > 0 => out.push("lăm"),
        _ => out.push(DIGITS[ones as usize]),
    }
}

fn read_int(n: u64, full: bool, out: &mut Vec<&'static str>) {
    if n >= 1_000_000_000 {
        read_int(n / 1_000_000_000, full, out);
        out.push("tỷ");
        if !n.is_multiple_of(1_000_000_000) {
            read_int(n % 1_000_000_000, true, out);
        }
        return;
    }
    let mut full = full;
    for (size, unit) in [(1_000_000, Some("triệu")), (1000, Some("nghìn")), (1, None)] {
        let triple = n / size % 1000;
        if triple > 0 {
            read_triple(triple, full, out);
            out.extend(unit);
            full = true;
        }
    }
}

fn words(digits: &str) -> Option<Vec<&'static str>> {
    let digits = digits.trim_start_matches('0');
    if digits.len() > MAX_DIGITS {
        return None;
    }
    let mut out = Vec::new();
    match digits.parse().unwrap_or(0) {
        0 => out.push(DIGITS[0]),
        n => read_int(n, false, &mut out),
    }
    Some(out)
}

/// Tách phần nguyên và phần lẻ. Dấu chấm hay phẩy đứng trước đúng ba số là dấu ngăn hàng nghìn.
fn split(number: &str) -> Option<(String, &str)> {
    let last = number.rfind(['.', ',']);
    let is_group = |sep: char| {
        let mut parts = number.split(sep);
        let first = parts.next().unwrap_or_default();
        (1..=3).contains(&first.len()) && first != "0" && parts.all(|p| p.len() == 3)
    };
    let (int, frac) = match last {
        None => (number, ""),
        Some(i) if is_group(number[i..].chars().next()?) => (number, ""),
        Some(i) => (&number[..i], &number[i + 1..]),
    };
    let mut parts = int.split(['.', ',']);
    let first = parts.next()?;
    let rest: Vec<_> = parts.collect();
    if first.is_empty() || !rest.is_empty() && (first.len() > 3 || rest.iter().any(|p| p.len() != 3)) {
        return None;
    }
    Some((first.to_owned() + &rest.concat(), frac))
}

/// Đọc số đầu tiên trong `text` thành chữ.
pub fn read(text: &str) -> Option<String> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let rest = &text[start..];
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').unwrap_or(rest.len());
    let (int, frac) = split(rest[..end].trim_end_matches(['.', ',']))?;
    let mut out = Vec::new();
    let before = &text[..start];
    if before.ends_with('-') && !before.trim_end_matches('-').ends_with(char::is_alphanumeric) {
        out.push("âm");
    }
    out.extend(words(&int)?);
    if !frac.is_empty() {
        out.push("phẩy");
        if frac.len() <= 2 && !frac.starts_with('0') {
            out.extend(words(frac)?);
        } else {
            out.extend(frac.bytes().map(|b| DIGITS[(b - b'0') as usize]));
        }
    }
    Some(out.join(" "))
}

#[cfg(test)]
mod tests;
