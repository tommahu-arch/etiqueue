//! The values of a series: one label for each.

/// The most labels one series can make.
pub const MAX_SERIES: usize = 100;

/// Reads one value per line. A line like `1-24` counts from 1 to 24, and
/// `01-24` keeps the leading zero.
pub fn series_values(input: &str) -> Result<Vec<String>, String> {
    let mut values = Vec::new();
    for line in input.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let number = |s: &str| {
            let digits = !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
            digits.then(|| s.parse::<u32>().ok()).flatten()
        };
        let range = line.split_once('-').and_then(|(from, to)| {
            let (from, to) = (from.trim(), to.trim());
            let width = if from.starts_with('0') { from.len() } else { 0 };
            Some((number(from)?, number(to)?, width))
        });
        match range {
            Some((from, to, width)) => {
                if from > to {
                    return Err(format!("{line}: count upwards"));
                }
                if (to - from) as usize >= MAX_SERIES {
                    return Err(format!("a series has at most {MAX_SERIES} labels"));
                }
                values.extend((from..=to).map(|n| format!("{n:0width$}")));
            }
            None => values.push(line.to_string()),
        }
        if values.len() > MAX_SERIES {
            return Err(format!("a series has at most {MAX_SERIES} labels"));
        }
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ranges_and_lists() {
        assert_eq!(
            series_values("8-10\n\n kitchen \nwi-fi").unwrap(),
            ["8", "9", "10", "kitchen", "wi-fi"]
        );
        assert_eq!(series_values("08 - 10").unwrap(), ["08", "09", "10"]);
        assert!(series_values("10-8").is_err());
        assert!(series_values("1-101").is_err());
        assert!(series_values("0-4294967295").is_err());
        assert!(series_values(&"x\n".repeat(101)).is_err());
    }
}
