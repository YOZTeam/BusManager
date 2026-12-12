//! Small formatting helpers shared by the game and the server logs.

pub fn group_digits(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

pub fn fmt_money(v: f64) -> String {
    let n = v.round() as i64;
    if n < 0 {
        format!("-${}", group_digits(-n))
    } else {
        format!("${}", group_digits(n))
    }
}

pub fn fmt_signed(v: f64) -> String {
    let n = v.round() as i64;
    if n < 0 {
        format!("-${}", group_digits(-n))
    } else {
        format!("+${}", group_digits(n))
    }
}
