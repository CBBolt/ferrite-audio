//! Parsing of command arguments, with error messages meant for the user.

/// Channel slot number, e.g. `1`.
pub fn slot(arg: Option<&str>) -> Result<usize, String> {
    let arg = arg.ok_or("Missing slot number. Run 'list' to see the slots.")?;
    arg.parse()
        .map_err(|_| format!("'{arg}' is not a slot number. Run 'list' to see the slots."))
}

/// Number within `min..=max`. Rejects NaN, infinity and anything out of range.
pub fn number(label: &str, arg: &str, min: f32, max: f32) -> Result<f32, String> {
    match arg.parse::<f32>() {
        Ok(value) if value.is_finite() && (min..=max).contains(&value) => Ok(value),
        Ok(value) if value.is_finite() => {
            Err(format!("{label} must be between {min} and {max} (got {arg})."))
        }
        _ => Err(format!("{label} must be a number between {min} and {max} (got '{arg}').")),
    }
}

/// `on` / `off` and friends. Without an argument, flips `current`.
pub fn switch(arg: Option<&str>, current: bool) -> Result<bool, String> {
    let Some(arg) = arg else { return Ok(!current) };
    match arg.to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" | "1" => Ok(true),
        "off" | "false" | "no" | "0" => Ok(false),
        _ => Err(format!("Expected 'on' or 'off' (got '{arg}').")),
    }
}

/// Finds the device meant by `typed` (full name or part of it, ignoring case).
pub fn device(names: &[String], typed: &str) -> Result<String, String> {
    let wanted = typed.trim().to_lowercase();
    if let Some(exact) = names.iter().find(|n| n.to_lowercase() == wanted) {
        return Ok(exact.clone());
    }
    let matches: Vec<&String> = names
        .iter()
        .filter(|n| n.to_lowercase().contains(&wanted))
        .collect();
    match matches[..] {
        [only] => Ok(only.clone()),
        [] => Err(format!("No device matches '{typed}'. Leave the name out to pick from a menu.")),
        _ => Err(format!(
            "'{typed}' matches several devices:\n{}",
            matches.iter().map(|n| format!("  {n}")).collect::<Vec<_>>().join("\n")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_must_be_finite_and_in_range() {
        assert_eq!(number("Volume", "1.5", 0.0, 2.0), Ok(1.5));
        for bad in ["nan", "inf", "-0.1", "2.1", "loud", ""] {
            assert!(number("Volume", bad, 0.0, 2.0).is_err(), "{bad}");
        }
    }

    #[test]
    fn switch_accepts_words_and_toggles_by_default() {
        assert_eq!(switch(Some("ON"), false), Ok(true));
        assert_eq!(switch(Some("false"), true), Ok(false));
        assert_eq!(switch(None, true), Ok(false));
        assert!(switch(Some("maybe"), true).is_err());
    }

    #[test]
    fn devices_match_by_unique_part() {
        let names: Vec<String> = ["CABLE Input (VB)", "Voicemeeter In 1 (VB)", "Voicemeeter Input (VB)"]
            .map(String::from)
            .to_vec();
        assert_eq!(device(&names, "voicemeeter in 1").unwrap(), names[1]);
        assert_eq!(device(&names, "cable input (vb)").unwrap(), names[0]);
        assert!(device(&names, "input").unwrap_err().contains("several"));
        assert!(device(&names, "headset").is_err());
    }
}
