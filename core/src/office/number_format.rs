// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Excel number formats: turns a stored number into the text a cell shows,
//! such as 45000 with `dd.mm.yyyy` into "15.03.2023".

use crate::draw::Rgb;
use crate::metadata::civil;

/// How a workbook's numbers are written out.
#[derive(Debug, Clone, Copy, Default)]
pub struct Locale {
    /// Turkish separators and month names; English otherwise.
    pub turkish: bool,
    /// Day 0 is 1 January 1904 (old Mac workbooks) instead of 1900.
    pub date1904: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Formatted {
    pub text: String,
    /// Colour set by the format, e.g. `[Red]`.
    pub color: Option<Rgb>,
}

/// The code of a built-in format id, or `None` if the id is not built in.
pub fn builtin(id: u32, turkish: bool) -> Option<&'static str> {
    Some(match id {
        0 => "General",
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        5 if turkish => "#,##0 \"₺\"",
        6 if turkish => "#,##0 \"₺\";[Red]-#,##0 \"₺\"",
        7 if turkish => "#,##0.00 \"₺\"",
        8 if turkish => "#,##0.00 \"₺\";[Red]-#,##0.00 \"₺\"",
        5 => "\"$\"#,##0;(\"$\"#,##0)",
        6 => "\"$\"#,##0;[Red](\"$\"#,##0)",
        7 => "\"$\"#,##0.00;(\"$\"#,##0.00)",
        8 => "\"$\"#,##0.00;[Red](\"$\"#,##0.00)",
        // Turkish puts the sign first: %50.
        9 if turkish => "%0",
        10 if turkish => "%0.00",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 if turkish => "dd.mm.yyyy",
        14 => "m/d/yyyy",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 if turkish => "dd.mm.yyyy h:mm",
        22 => "m/d/yyyy h:mm",
        37 => "#,##0;(#,##0)",
        38 => "#,##0;[Red](#,##0)",
        39 => "#,##0.00;(#,##0.00)",
        40 => "#,##0.00;[Red](#,##0.00)",
        41 => "#,##0;-#,##0;\"-\"",
        43 => "#,##0.00;-#,##0.00;\"-\"",
        42 if turkish => "#,##0 \"₺\";-#,##0 \"₺\";\"-\"",
        44 if turkish => "#,##0.00 \"₺\";-#,##0.00 \"₺\";\"-\"",
        42 => "\"$\"#,##0;-\"$\"#,##0;\"-\"",
        44 => "\"$\"#,##0.00;-\"$\"#,##0.00;\"-\"",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mm:ss.0",
        48 => "##0.0E+0",
        49 => "@",
        // East Asian dates; other languages show their short date.
        27..=36 | 50..=58 if turkish => "dd.mm.yyyy",
        27..=36 | 50..=58 => "m/d/yyyy",
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq)]
enum Part {
    /// Text shown as it is.
    Literal(String),
    /// A character with a meaning: a digit place, separator, or date letter.
    Code(char),
    /// `[h]`, `[mm]`, `[ss]`: time that runs past a day, hour or minute.
    Elapsed(char, usize),
    /// `General` inside a longer format.
    General,
}

#[derive(Debug, Default)]
struct Section {
    parts: Vec<Part>,
    color: Option<Rgb>,
    condition: Option<(String, f64)>,
}

fn bracket(body: &str, section: &mut Section) {
    let lower = body.to_ascii_lowercase();
    if let Some(currency) = body.strip_prefix('$') {
        let symbol = currency.split('-').next().unwrap_or("");
        if !symbol.is_empty() {
            section.parts.push(Part::Literal(symbol.into()));
        }
        return;
    }
    let first = lower.chars().next().unwrap_or(' ');
    if matches!(first, 'h' | 'm' | 's') && lower.chars().all(|c| c == first) {
        section.parts.push(Part::Elapsed(first, lower.len()));
        return;
    }
    let split = body.find(|c: char| !matches!(c, '<' | '>' | '='));
    if let Some(at) = split.filter(|at| *at > 0)
        && let Ok(limit) = body[at..].trim().parse()
    {
        section.condition = Some((body[..at].into(), limit));
        return;
    }
    section.color = match lower.as_str() {
        "black" => Some(Rgb(0.0, 0.0, 0.0)),
        "red" => Some(Rgb(1.0, 0.0, 0.0)),
        "green" => Some(Rgb(0.0, 0.6, 0.0)),
        "blue" => Some(Rgb(0.0, 0.0, 1.0)),
        "white" => Some(Rgb(1.0, 1.0, 1.0)),
        "yellow" => Some(Rgb(0.8, 0.7, 0.0)),
        "cyan" => Some(Rgb(0.0, 0.6, 0.7)),
        "magenta" => Some(Rgb(0.8, 0.0, 0.8)),
        _ => section.color,
    };
}

/// Longest format code; Excel allows no more.
const MAX_CODE: usize = 255;

fn parse(code: &str) -> Vec<Section> {
    let code = if code.is_empty() || code.chars().count() > MAX_CODE {
        "General"
    } else {
        code
    };
    let mut sections = vec![];
    let mut now = Section::default();
    let mut rest = code;
    while let Some(c) = rest.chars().next() {
        if rest
            .get(..7)
            .is_some_and(|s| s.eq_ignore_ascii_case("general"))
        {
            now.parts.push(Part::General);
            rest = &rest[7..];
            continue;
        }
        rest = &rest[c.len_utf8()..];
        let mut next = || {
            let taken = rest.chars().next();
            rest = &rest[taken.map_or(0, char::len_utf8)..];
            taken
        };
        match c {
            ';' => sections.push(std::mem::take(&mut now)),
            '"' => {
                let end = rest.find('"').unwrap_or(rest.len());
                now.parts.push(Part::Literal(rest[..end].into()));
                rest = rest.get(end + 1..).unwrap_or("");
            }
            '\\' => {
                if let Some(c) = next() {
                    now.parts.push(Part::Literal(c.into()));
                }
            }
            // A gap as wide as the next character.
            '_' => {
                next();
                now.parts.push(Part::Literal(" ".into()));
            }
            // Repeats the next character to fill the cell; left out here.
            '*' => {
                next();
            }
            '[' => {
                let end = rest.find(']').unwrap_or(rest.len());
                bracket(&rest[..end], &mut now);
                rest = rest.get(end + 1..).unwrap_or("");
            }
            c => now.parts.push(Part::Code(c)),
        }
    }
    sections.push(now);
    sections
}

fn holds(condition: &(String, f64), value: f64) -> bool {
    let limit = condition.1;
    match condition.0.as_str() {
        "<" => value < limit,
        "<=" => value <= limit,
        ">" => value > limit,
        ">=" => value >= limit,
        "<>" => value != limit,
        _ => value == limit,
    }
}

/// The section for `value`, and whether the format itself shows the sign.
fn choose(sections: &[Section], value: f64) -> (&Section, bool) {
    let numeric = &sections[..sections.len().min(3)];
    if numeric.iter().any(|s| s.condition.is_some()) {
        let found = numeric
            .iter()
            .find(|s| s.condition.as_ref().is_none_or(|c| holds(c, value)));
        return (found.unwrap_or(&sections[0]), false);
    }
    match numeric.len() {
        3 if value == 0.0 => (&numeric[2], false),
        2 | 3 if value < 0.0 => (&numeric[1], true),
        _ => (&numeric[0], false),
    }
}

/// `value` (not negative) rounded half up to `decimals` places, as its whole
/// and decimal digits. Excel keeps 15 digits, so 2.675 becomes 2.68.
fn digits(value: f64, decimals: usize) -> (String, String) {
    let text = format!("{value:.14e}");
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i64 = exponent.parse().unwrap_or(0);
    let mut all: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).collect();
    // Position of the decimal point within `all`.
    let mut point = exponent + 1;
    while point < 1 {
        all.insert(0, b'0');
        point += 1;
    }
    let mut point = point as usize;
    let keep = point + decimals;
    if all.len() <= keep {
        all.resize(keep, b'0');
    } else {
        let up = all[keep] >= b'5';
        all.truncate(keep);
        if up {
            let mut i = keep;
            loop {
                if i == 0 {
                    all.insert(0, b'1');
                    point += 1;
                    break;
                }
                i -= 1;
                if all[i] == b'9' {
                    all[i] = b'0';
                } else {
                    all[i] += 1;
                    break;
                }
            }
        }
    }
    let text = |part: &[u8]| String::from_utf8_lossy(part).into_owned();
    let whole = text(&all[..point]);
    (
        whole.trim_start_matches('0').to_string(),
        text(&all[point..]),
    )
}

fn scientific(value: f64, decimals: usize) -> (String, i32) {
    let mut exponent = if value == 0.0 {
        0
    } else {
        value.log10().floor() as i32
    };
    let (mut whole, mut frac) = digits(value / 10f64.powi(exponent), decimals);
    if whole.len() > 1 {
        exponent += 1;
        (whole, frac) = digits(value / 10f64.powi(exponent), decimals);
    }
    let whole = if whole.is_empty() { "0" } else { &whole };
    (format!("{whole}.{frac}"), exponent)
}

/// The `General` format: as many digits as fit in an ordinary cell.
pub fn general(value: f64, locale: Locale) -> String {
    let size = value.abs();
    let mut text = if size != 0.0 && !(1e-4..1e11 - 0.5).contains(&size) {
        let (mantissa, exponent) = scientific(size, 5);
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{mantissa}E{sign}{:02}", exponent.abs())
    } else {
        let whole = digits(size.trunc(), 0).0.len().max(1);
        let (whole, frac) = digits(size, 10usize.saturating_sub(whole).min(9));
        let whole = if whole.is_empty() { "0" } else { &whole };
        let frac = frac.trim_end_matches('0');
        if frac.is_empty() {
            whole.to_string()
        } else {
            format!("{whole}.{frac}")
        }
    };
    if locale.turkish {
        text = text.replace('.', ",");
    }
    if value < 0.0 {
        text.insert(0, '-');
    }
    text
}

fn is_place(part: &Part) -> bool {
    matches!(part, Part::Code('0' | '#' | '?'))
}

fn literal(part: &Part, out: &mut String) {
    match part {
        Part::Literal(s) => out.push_str(s),
        Part::Code(c) => out.push(*c),
        _ => {}
    }
}

/// Fills the places before the decimal point, from the right.
fn whole_part(parts: &[Part], digits: &str, grouped: bool, separator: char) -> String {
    let first = parts.iter().position(is_place);
    let mut left: Vec<char> = digits.chars().collect();
    // Built back to front.
    let mut out: Vec<char> = Vec::new();
    let mut count = 0;
    let mut put = |c: char, out: &mut Vec<char>| {
        if grouped && count > 0 && count % 3 == 0 {
            out.push(separator);
        }
        out.push(c);
        count += 1;
    };
    for (i, part) in parts.iter().enumerate().rev() {
        match part {
            Part::Code(place @ ('0' | '#' | '?')) => {
                match (left.pop(), place) {
                    (Some(d), _) => put(d, &mut out),
                    (None, '0') => put('0', &mut out),
                    (None, '?') => out.push(' '),
                    (None, _) => {}
                }
                if Some(i) == first {
                    while let Some(d) = left.pop() {
                        put(d, &mut out);
                    }
                }
            }
            Part::Code(',') => {}
            other => {
                let mut text = String::new();
                literal(other, &mut text);
                out.extend(text.chars().rev());
            }
        }
    }
    out.iter().rev().collect()
}

fn decimal_part(parts: &[Part], digits: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for part in parts {
        match part {
            Part::Code(place @ ('0' | '#' | '?')) => {
                let rest = digits.get(at..).unwrap_or("");
                let used = rest.bytes().any(|d| d != b'0');
                match (place, used) {
                    ('#', false) => {}
                    ('?', false) => out.push(' '),
                    _ => out.push(rest.chars().next().unwrap_or('0')),
                }
                at += 1;
            }
            Part::Code(',') => {}
            other => literal(other, &mut out),
        }
    }
    out
}

/// The fraction closest to `value` (0 to 1) with a denominator up to `max`.
fn fraction(value: f64, max: u32) -> (u32, u32) {
    let mut best = (0, 1, value);
    for d in 1..=max {
        let n = (value * f64::from(d)).round();
        let error = (value - n / f64::from(d)).abs();
        if error + 1e-12 < best.2 {
            best = (n as u32, d, error);
        }
    }
    (best.0, best.1)
}

fn fraction_text(parts: &[Part], slash: usize, value: f64) -> String {
    // "# ?/?" has a whole number before the gap; "?/?" does not.
    let is_digit = |p: &Part| matches!(p, Part::Code('0'..='9' | '#' | '?'));
    let after: String = parts[slash + 1..]
        .iter()
        .take_while(|p| is_digit(p))
        .map(|p| match p {
            Part::Code(c) => *c,
            _ => ' ',
        })
        .collect();
    let numerator = parts[..slash]
        .iter()
        .rposition(|p| !is_digit(p))
        .map_or(0, |i| i + 1);
    let whole = parts[..numerator].iter().any(is_place);
    let fixed = after.parse::<u32>().ok().filter(|d| *d > 0);
    let (mut units, rest) = if whole {
        (value.trunc(), value.fract())
    } else {
        (0.0, value)
    };
    let (mut n, d) = match fixed {
        Some(d) => ((rest * f64::from(d)).round() as u32, d),
        None => fraction(rest, 10u32.pow(after.len().clamp(1, 3) as u32) - 1),
    };
    if whole && n == d {
        units += 1.0;
        n = 0;
    }
    match (whole, n) {
        (true, 0) => format!("{units:.0}"),
        (true, _) if units > 0.0 => format!("{units:.0} {n}/{d}"),
        _ => format!("{n}/{d}"),
    }
}

/// Formats `value`, which is not negative, with a section that has no dates.
fn number(parts: &[Part], mut value: f64, locale: Locale) -> String {
    let (point, comma) = if locale.turkish {
        (',', '.')
    } else {
        ('.', ',')
    };
    let code = |c: char| parts.iter().position(|p| *p == Part::Code(c));
    if !parts.iter().any(is_place) {
        let mut out = String::new();
        for part in parts {
            match part {
                Part::General | Part::Code('@') => out.push_str(&general(value, locale)),
                other => literal(other, &mut out),
            }
        }
        return out;
    }
    for part in parts {
        if *part == Part::Code('%') {
            value *= 100.0;
        }
    }
    if let Some(slash) = code('/') {
        return fraction_text(parts, slash, value);
    }
    let dot = code('.');
    if let Some(e) = code('E').or(code('e')) {
        let decimals = dot.map_or(0, |d| {
            parts[d..e.max(d)].iter().filter(|p| is_place(p)).count()
        });
        // "##0.0E+0" keeps the exponent a multiple of three.
        let group = parts[..dot.unwrap_or(e).min(e)]
            .iter()
            .filter(|p| is_place(p))
            .count()
            .max(1) as i32;
        let (mut mantissa, mut exponent) = scientific(value, decimals);
        let shift = exponent.rem_euclid(group);
        if shift > 0 {
            exponent -= shift;
            let (whole, frac) = digits(value / 10f64.powi(exponent), decimals);
            mantissa = format!("{whole}.{frac}");
        }
        let mantissa = mantissa
            .trim_end_matches('.')
            .replace('.', &point.to_string());
        let sign = match (exponent < 0, parts.get(e + 1)) {
            (true, _) => "-",
            (false, Some(Part::Code('+'))) => "+",
            _ => "",
        };
        let width = parts[e..].iter().filter(|p| is_place(p)).count();
        return format!("{mantissa}E{sign}{:0width$}", exponent.abs());
    }
    let last = parts.iter().rposition(is_place).unwrap_or(0);
    // Commas right after the last digit place divide by a thousand each.
    let end = dot.unwrap_or(parts.len());
    let tail = parts[..end].iter().rposition(is_place).map_or(0, |i| i + 1);
    let scaled = |from: usize| {
        parts[from..]
            .iter()
            .take_while(|p| **p == Part::Code(','))
            .count()
    };
    let thousands = scaled(tail) + if last + 1 > tail { scaled(last + 1) } else { 0 };
    value /= 1000f64.powi(thousands as i32);
    let first = parts.iter().position(is_place).unwrap_or(0);
    let grouped = parts[first.min(tail)..tail].contains(&Part::Code(','));
    let decimals = parts[end..].iter().filter(|p| is_place(p)).count();
    let (whole, frac) = digits(value, decimals);
    let mut out = whole_part(&parts[..end], &whole, grouped, comma);
    if dot.is_some() {
        out.push(point);
        out.push_str(&decimal_part(&parts[end + 1..], &frac));
    }
    out
}

const MONTHS: [[&str; 12]; 2] = [
    [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    [
        "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim",
        "Kasım", "Aralık",
    ],
];
/// Starts on Thursday, 1 January 1970.
const DAYS: [[&str; 7]; 2] = [
    [
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
    ],
    [
        "Perşembe",
        "Cuma",
        "Cumartesi",
        "Pazar",
        "Pazartesi",
        "Salı",
        "Çarşamba",
    ],
];
const SHORT_DAYS_TR: [&str; 7] = ["Per", "Cum", "Cmt", "Paz", "Pzt", "Sal", "Çar"];

fn is_date(parts: &[Part]) -> bool {
    parts.iter().any(|p| match p {
        Part::Elapsed(..) => true,
        Part::Code(c) => matches!(c.to_ascii_lowercase(), 'y' | 'm' | 'd' | 'h' | 's'),
        _ => false,
    })
}

/// A piece of a date format: a run of one letter, or text.
enum Piece {
    Run(char, usize),
    Elapsed(char, usize),
    /// `.0` after the seconds.
    Fraction(usize),
    Half(bool),
    Text(String),
}

fn pieces(parts: &[Part]) -> Vec<Piece> {
    let letter = |i: usize| match parts.get(i) {
        Some(Part::Code(c)) => c.to_ascii_lowercase(),
        _ => '\0',
    };
    let follows =
        |at: usize, word: &str| word.chars().enumerate().all(|(i, c)| letter(at + i) == c);
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(part) = parts.get(i) {
        let c = letter(i);
        if follows(i, "am/pm") {
            out.push(Piece::Half(true));
            i += 5;
        } else if follows(i, "a/p") {
            out.push(Piece::Half(false));
            i += 3;
        } else if matches!(c, 'y' | 'm' | 'd' | 'h' | 's') {
            let run = (i..).take_while(|k| letter(*k) == c).count();
            out.push(Piece::Run(c, run));
            i += run;
        } else if c == '.' && letter(i + 1) == '0' {
            let run = (i + 1..).take_while(|k| letter(*k) == '0').count();
            out.push(Piece::Fraction(run));
            i += run + 1;
        } else {
            match part {
                Part::Elapsed(c, n) => out.push(Piece::Elapsed(*c, *n)),
                other => {
                    let mut text = String::new();
                    literal(other, &mut text);
                    out.push(Piece::Text(text));
                }
            }
            i += 1;
        }
    }
    out
}

/// Formats a date serial. `None` if Excel has no date for it.
fn date(parts: &[Part], mut serial: f64, locale: Locale) -> Option<String> {
    if locale.date1904 {
        serial += 1462.0;
    }
    if !(0.0..2_958_466.0).contains(&serial) {
        return None;
    }
    let pieces = pieces(parts);
    let decimals = pieces
        .iter()
        .find_map(|p| match p {
            Piece::Fraction(n) => Some((*n).min(3) as i32),
            _ => None,
        })
        .unwrap_or(0);
    // Whole ticks, so 9:59:59.9996 does not become 9:59:60.
    let ticks_per_second = 10i64.pow(decimals as u32);
    let ticks = (serial * 86400.0 * ticks_per_second as f64).round() as i64;
    let seconds = ticks / ticks_per_second;
    // Excel counts a 29 February 1900 that never was.
    let shift = if serial < 60.0 { 25568 } else { 25569 };
    let days = seconds / 86400 - shift;
    let (year, month, day, hour, minute, second) = civil(seconds - shift * 86400);
    let language = usize::from(locale.turkish);
    let month_name = MONTHS[language][(month as usize).clamp(1, 12) - 1];
    let week = days.rem_euclid(7) as usize;
    let short = |name: &str| name.chars().take(3).collect::<String>();
    let half_day = pieces.iter().any(|p| matches!(p, Piece::Half(_)));
    let mut out = String::new();
    for (i, piece) in pieces.iter().enumerate() {
        // `m` next to hours or seconds means minutes.
        let unit = |p: &Piece| match p {
            Piece::Run(c, _) | Piece::Elapsed(c, _) => Some(*c),
            _ => None,
        };
        let text = match piece {
            Piece::Run('y', 1 | 2) => format!("{:02}", year % 100),
            Piece::Run('y', _) => format!("{year:04}"),
            Piece::Run('m', n @ (1 | 2))
                if pieces[..i].iter().rev().find_map(unit) == Some('h')
                    || pieces[i + 1..].iter().find_map(unit) == Some('s') =>
            {
                format!("{minute:0n$}")
            }
            Piece::Run('m', n @ (1 | 2)) => format!("{month:0n$}"),
            Piece::Run('m', 3) => short(month_name),
            Piece::Run('m', 5) => month_name.chars().take(1).collect(),
            Piece::Run('m', _) => month_name.to_string(),
            Piece::Run('d', n @ (1 | 2)) => format!("{day:0n$}"),
            Piece::Run('d', 3) if locale.turkish => SHORT_DAYS_TR[week].to_string(),
            Piece::Run('d', 3) => short(DAYS[language][week]),
            Piece::Run('d', _) => DAYS[language][week].to_string(),
            Piece::Run('h', n) => {
                let shown = if half_day { (hour + 11) % 12 + 1 } else { hour };
                let n = (*n).min(2);
                format!("{shown:0n$}")
            }
            Piece::Run(_, n) => {
                let n = (*n).min(2);
                format!("{second:0n$}")
            }
            Piece::Elapsed(c, n) => {
                let n = (*n).min(9);
                let total = match c {
                    'h' => seconds / 3600,
                    'm' => seconds / 60,
                    _ => seconds,
                };
                format!("{total:0n$}")
            }
            Piece::Fraction(_) => {
                let point = if locale.turkish { ',' } else { '.' };
                let n = decimals as usize;
                format!("{point}{:0n$}", ticks % ticks_per_second)
            }
            Piece::Half(long) => match (hour < 12, long) {
                (true, true) => "AM".into(),
                (false, true) => "PM".into(),
                (true, false) => "A".into(),
                (false, false) => "P".into(),
            },
            Piece::Text(s) => s.clone(),
        };
        out.push_str(&text);
    }
    Some(out)
}

/// The text a cell shows for `value` with the format `code`.
pub fn format_number(value: f64, code: &str, locale: Locale) -> Formatted {
    if !value.is_finite() {
        return Formatted {
            text: String::new(),
            color: None,
        };
    }
    let sections = parse(code);
    let (section, sign_shown) = choose(&sections, value);
    if is_date(&section.parts) {
        return Formatted {
            text: date(&section.parts, value, locale).unwrap_or_else(|| general(value, locale)),
            color: section.color,
        };
    }
    let mut text = number(&section.parts, value.abs(), locale);
    if value < 0.0 && !sign_shown && !text.is_empty() {
        text.insert(0, '-');
    }
    Formatted {
        text: text.trim().to_string(),
        color: section.color,
    }
}

/// Text cells show their text, unless the format adds something around it.
pub fn format_text(value: &str, code: &str) -> String {
    let sections = parse(code);
    let section = match sections.len() {
        4.. => &sections[3],
        _ => &sections[0],
    };
    if sections.len() < 4 && !section.parts.contains(&Part::Code('@')) {
        return value.to_string();
    }
    let mut out = String::new();
    for part in &section.parts {
        match part {
            Part::Code('@') => out.push_str(value),
            other => literal(other, &mut out),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn en(value: f64, code: &str) -> String {
        format_number(value, code, Locale::default()).text
    }
    fn tr(value: f64, code: &str) -> String {
        let locale = Locale {
            turkish: true,
            date1904: false,
        };
        format_number(value, code, locale).text
    }

    #[test]
    fn plain_numbers() {
        assert_eq!(en(0.0, "General"), "0");
        assert_eq!(en(-12.5, "General"), "-12.5");
        assert_eq!(tr(1234.5, "General"), "1234,5");
        assert_eq!(en(0.1 + 0.2, "General"), "0.3");
        assert_eq!(en(1.0 / 3.0, "General"), "0.333333333");
        assert_eq!(en(123_456_789_012.0, "General"), "1.23457E+11");
        assert_eq!(en(2.675, "0.00"), "2.68");
        assert_eq!(en(999.995, "0.00"), "1000.00");
        assert_eq!(en(0.5, "0"), "1");
        assert_eq!(en(5.0, "000"), "005");
        assert_eq!(en(0.0, "#"), "");
        assert_eq!(en(1.5, "0.0##"), "1.5");
        assert_eq!(en(1e20, "0"), "100000000000000000000");
        assert_eq!(en(0.0012, "General"), "0.0012");
        assert_eq!(en(1.5e-9, "General"), "1.5E-09");
        assert_eq!(en(99_999_999_999.5, "General"), "1E+11");
        assert_eq!(en(7.0, ""), "7");
        assert_eq!(en(7.0, &format!("0.{}", "0".repeat(5000))), "7");
    }

    #[test]
    fn grouping_currency_and_percent() {
        assert_eq!(en(1_234_567.891, "#,##0.00"), "1,234,567.89");
        assert_eq!(tr(1_234_567.891, "#,##0.00"), "1.234.567,89");
        assert_eq!(tr(1250.0, "#,##0.00\\ \"₺\""), "1.250,00 ₺");
        assert_eq!(en(1250.0, "[$€-2] #,##0"), "€ 1,250");
        assert_eq!(en(0.075, "0.0%"), "7.5%");
        let built_in = |id, turkish| builtin(id, turkish).unwrap();
        assert_eq!(tr(0.6, built_in(9, true)), "%60");
        assert_eq!(tr(-0.125, built_in(10, true)), "-%12,50");
        assert_eq!(en(0.6, built_in(9, false)), "60%");
        assert_eq!(en(-1250.0, built_in(5, false)), "($1,250)");
        let red = format_number(
            -9.5,
            built_in(8, true),
            Locale {
                turkish: true,
                date1904: false,
            },
        );
        assert_eq!(
            (red.text.as_str(), red.color),
            ("-9,50 ₺", Some(Rgb(1.0, 0.0, 0.0)))
        );
        assert_eq!(en(1_500_000.0, "0.0,,\"M\""), "1.5M");
        assert_eq!(en(12_345.0, "#,##0,"), "12");
        assert_eq!(en(5_551_234.0, "000-0000"), "555-1234");
    }

    #[test]
    fn sections_and_colours() {
        assert_eq!(en(-5.0, "0.00"), "-5.00");
        assert_eq!(en(-5.0, "0;(0)"), "(5)");
        assert_eq!(en(0.0, "0;-0;\"none\""), "none");
        assert_eq!(en(3.0, ";;;"), "");
        assert_eq!(en(150.0, "[>=100]\"high\";\"low\""), "high");
        assert_eq!(en(50.0, "[>=100]\"high\";\"low\""), "low");
        let red = format_number(-1.0, "0;[Red]-0", Locale::default());
        assert_eq!(red.text, "-1");
        assert_eq!(red.color, Some(Rgb(1.0, 0.0, 0.0)));
        assert_eq!(format_text("Ada", "\"Dr. \"@"), "Dr. Ada");
        assert_eq!(format_text("Ada", "0.00"), "Ada");
    }

    #[test]
    fn scientific_and_fractions() {
        assert_eq!(en(12345.0, "0.00E+00"), "1.23E+04");
        assert_eq!(en(0.00012, "0.0E+00"), "1.2E-04");
        assert_eq!(en(12345.0, "##0.0E+0"), "12.3E+3");
        assert_eq!(en(2.5, "# ?/?"), "2 1/2");
        assert_eq!(en(0.25, "# ?/?"), "1/4");
        assert_eq!(en(3.0, "# ?/?"), "3");
        assert_eq!(en(1.75, "?/?"), "7/4");
        assert_eq!(en(0.5, "# ?/8"), "4/8");
    }

    #[test]
    fn dates_and_times() {
        assert_eq!(tr(45000.0, "dd.mm.yyyy"), "15.03.2023");
        assert_eq!(en(45000.0, "m/d/yyyy"), "3/15/2023");
        assert_eq!(tr(45000.0, "d mmmm yyyy dddd"), "15 Mart 2023 Çarşamba");
        assert_eq!(en(45000.0, "ddd, d-mmm-yy"), "Wed, 15-Mar-23");
        assert_eq!(tr(45000.0, "[$-41F]d mmm yyyy"), "15 Mar 2023");
        assert_eq!(en(1.0, "yyyy-mm-dd"), "1900-01-01");
        assert_eq!(en(61.0, "yyyy-mm-dd"), "1900-03-01");
        assert_eq!(en(45000.75, "yyyy-mm-dd hh:mm"), "2023-03-15 18:00");
        assert_eq!(en(0.75, "h:mm AM/PM"), "6:00 PM");
        assert_eq!(en(0.0, "h:mm AM/PM"), "12:00 AM");
        assert_eq!(en(1.5, "[h]:mm"), "36:00");
        assert_eq!(en(0.5 - 1e-9, "h:mm:ss"), "12:00:00");
        assert_eq!(en(90.5 / 86400.0, "mm:ss.0"), "01:30.5");
        let old_mac = Locale {
            turkish: false,
            date1904: true,
        };
        assert_eq!(format_number(0.0, "yyyy-mm-dd", old_mac).text, "1904-01-01");
        assert_eq!(en(-1.0, "yyyy"), "-1");
    }

    #[test]
    fn odd_formats_do_not_fail() {
        for code in [
            "", "\"", "[", "\\", "_", "*", ";", "/", "?/", "E", "E+", ".", ",", "%", "0E", "[h",
            "ş", "[$", "0.", ".0", "@@", "[<]0", "0/0",
        ] {
            for value in [0.0, -1.5, 1e300, 1e-300, f64::NAN, f64::INFINITY] {
                let _ = en(value, code);
                let _ = format_text("x", code);
            }
        }
    }
}
