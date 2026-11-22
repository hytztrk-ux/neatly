//! Parsers for human friendly durations (`30d`, `1w2d`, `12h`) and sizes (`10MB`, `1.5GiB`).

use std::time::Duration;

use crate::error::{Error, Result};

const MINUTE: f64 = 60.0;
const HOUR: f64 = 60.0 * MINUTE;
const DAY: f64 = 24.0 * HOUR;

/// Splits `input` into `(number, unit)` pairs. Whitespace between parts is allowed.
fn tokens(input: &str) -> std::result::Result<Vec<(f64, String)>, String> {
    let mut out = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let skip_ws = |i: &mut usize| {
        while *i < chars.len() && chars[*i].is_whitespace() {
            *i += 1;
        }
    };
    skip_ws(&mut i);
    if i == chars.len() {
        return Err("value is empty".into());
    }
    while i < chars.len() {
        let start = i;
        while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
            i += 1;
        }
        if start == i {
            return Err(format!("expected a number at position {}", start + 1));
        }
        let num_str: String = chars[start..i].iter().collect();
        let num: f64 = num_str
            .parse()
            .map_err(|_| format!("{num_str:?} is not a valid number"))?;
        skip_ws(&mut i);
        let ustart = i;
        while i < chars.len() && chars[i].is_alphabetic() {
            i += 1;
        }
        let unit: String = chars[ustart..i].iter().collect::<String>().to_lowercase();
        out.push((num, unit));
        skip_ws(&mut i);
    }
    Ok(out)
}

/// Parses a duration such as `30d`, `2w`, `12h`, `90min`, `1y` or `1d12h`.
///
/// Units: `s`, `m`/`min`, `h`, `d`, `w`, `mo` (30 days), `y` (365 days).
/// A unit is required; bare numbers are rejected to avoid ambiguity.
pub fn parse_duration(input: &str) -> Result<Duration> {
    let err = |reason: String| Error::InvalidDuration {
        input: input.to_owned(),
        reason,
    };
    let mut total = 0.0f64;
    for (num, unit) in tokens(input).map_err(err)? {
        let factor = match unit.as_str() {
            "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
            "m" | "min" | "mins" | "minute" | "minutes" => MINUTE,
            "h" | "hr" | "hrs" | "hour" | "hours" => HOUR,
            "d" | "day" | "days" => DAY,
            "w" | "week" | "weeks" => 7.0 * DAY,
            "mo" | "month" | "months" => 30.0 * DAY,
            "y" | "year" | "years" => 365.0 * DAY,
            "" => {
                return Err(err(
                    "missing unit (use s, m, h, d, w, mo or y, e.g. \"30d\")".into(),
                ));
            }
            other => {
                return Err(err(format!(
                    "unknown unit {other:?} (use s, m, h, d, w, mo or y)"
                )));
            }
        };
        total += num * factor;
    }
    if !total.is_finite() || total > u64::MAX as f64 / 2.0 {
        return Err(err("value is too large".into()));
    }
    Ok(Duration::from_secs_f64(total))
}

/// Parses a size such as `500`, `10KB`, `1.5 GiB` or `700mb` into bytes.
///
/// `KB`, `MB`, `GB`, `TB` (and `K`, `M`, `G`, `T`) are decimal (powers of 1000);
/// `KiB`, `MiB`, `GiB`, `TiB` are binary (powers of 1024). Units are case-insensitive.
pub fn parse_size(input: &str) -> Result<u64> {
    let err = |reason: String| Error::InvalidSize {
        input: input.to_owned(),
        reason,
    };
    let toks = tokens(input).map_err(err)?;
    if toks.len() != 1 {
        return Err(err("expected a single number with an optional unit".into()));
    }
    let (num, unit) = &toks[0];
    let factor: f64 = match unit.as_str() {
        "" | "b" | "byte" | "bytes" => 1.0,
        "k" | "kb" => 1e3,
        "m" | "mb" => 1e6,
        "g" | "gb" => 1e9,
        "t" | "tb" => 1e12,
        "kib" => 1024.0,
        "mib" => 1024.0 * 1024.0,
        "gib" => 1024.0 * 1024.0 * 1024.0,
        "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        other => {
            return Err(err(format!(
                "unknown unit {other:?} (use B, KB, MB, GB, TB, KiB, MiB, GiB or TiB)"
            )));
        }
    };
    let bytes = num * factor;
    if !bytes.is_finite() || bytes > u64::MAX as f64 {
        return Err(err("value is too large".into()));
    }
    Ok(bytes.round() as u64)
}

/// Formats a byte count for humans, e.g. `1.4 MB`.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn durations_single_units() {
        assert_eq!(parse_duration("45s").unwrap(), secs(45));
        assert_eq!(parse_duration("90m").unwrap(), secs(90 * 60));
        assert_eq!(parse_duration("90min").unwrap(), secs(90 * 60));
        assert_eq!(parse_duration("12h").unwrap(), secs(12 * 3600));
        assert_eq!(parse_duration("30d").unwrap(), secs(30 * 86400));
        assert_eq!(parse_duration("2w").unwrap(), secs(14 * 86400));
        assert_eq!(parse_duration("6mo").unwrap(), secs(180 * 86400));
        assert_eq!(parse_duration("1y").unwrap(), secs(365 * 86400));
    }

    #[test]
    fn durations_combined_spaced_and_case() {
        assert_eq!(parse_duration("1d12h").unwrap(), secs(36 * 3600));
        assert_eq!(parse_duration(" 1d 12h ").unwrap(), secs(36 * 3600));
        assert_eq!(parse_duration("30 days").unwrap(), secs(30 * 86400));
        assert_eq!(parse_duration("2W").unwrap(), secs(14 * 86400));
        assert_eq!(parse_duration("1.5d").unwrap(), secs(36 * 3600));
    }

    #[test]
    fn durations_rejected() {
        for bad in ["", "   ", "30", "d", "30x", "-5d", "1..5d", "abc"] {
            let e = parse_duration(bad).unwrap_err();
            assert!(
                matches!(e, Error::InvalidDuration { .. }),
                "{bad:?} gave {e:?}"
            );
        }
        assert!(
            parse_duration("30")
                .unwrap_err()
                .to_string()
                .contains("missing unit")
        );
    }

    #[test]
    fn sizes() {
        assert_eq!(parse_size("0").unwrap(), 0);
        assert_eq!(parse_size("500").unwrap(), 500);
        assert_eq!(parse_size("500B").unwrap(), 500);
        assert_eq!(parse_size("10KB").unwrap(), 10_000);
        assert_eq!(parse_size("10k").unwrap(), 10_000);
        assert_eq!(parse_size("700mb").unwrap(), 700_000_000);
        assert_eq!(parse_size("2 GB").unwrap(), 2_000_000_000);
        assert_eq!(parse_size("1TB").unwrap(), 1_000_000_000_000);
        assert_eq!(parse_size("1KiB").unwrap(), 1024);
        assert_eq!(parse_size("1.5MiB").unwrap(), 1_572_864);
        assert_eq!(parse_size("1gib").unwrap(), 1 << 30);
    }

    #[test]
    fn sizes_rejected() {
        for bad in ["", "MB", "10XB", "-1MB", "1MB 2MB", "1e5"] {
            let e = parse_size(bad).unwrap_err();
            assert!(matches!(e, Error::InvalidSize { .. }), "{bad:?} gave {e:?}");
        }
    }

    #[test]
    fn size_formatting() {
        assert_eq!(format_size(12), "12 B");
        assert_eq!(format_size(1500), "1.5 KB");
        assert_eq!(format_size(2_000_000), "2.0 MB");
    }
}
