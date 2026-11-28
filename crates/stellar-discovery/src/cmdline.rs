//! Tolerant command-line flag parsing.
//!
//! Chromium-based helpers on Linux rewrite their process title, which often
//! collapses `argv` into a single space-separated string inside
//! `/proc/<pid>/cmdline`. Windows reports quoted arguments. These helpers
//! therefore work on the *joined* command line instead of trusting argv
//! boundaries.

/// Returns the value of a `--name=value` (or `--name value`) style flag.
///
/// `name` is given without the leading dashes, e.g. `"remote-debugging-port"`.
/// Both `-` and `--` prefixes are accepted, and matching of the flag name is
/// ASCII case-insensitive. Values end at the next ` -` (start of another flag)
/// or the end of the command line, so values containing spaces — such as a
/// `--user-data-dir` under `Program Files` — survive collapsed argv.
pub fn flag_value(args: &[String], name: &str) -> Option<String> {
    let joined = args.join(" ");
    let lower = joined.to_ascii_lowercase();
    let needle = name.to_ascii_lowercase();
    let bytes = lower.as_bytes();

    let mut from = 0;
    while let Some(rel) = lower[from..].find(&needle) {
        let start = from + rel;
        let end = start + needle.len();
        from = end;

        // Must be preceded by one or two dashes, and those dashes must start a token.
        let dashes = lower[..start]
            .bytes()
            .rev()
            .take_while(|b| *b == b'-')
            .count();
        if dashes == 0 || dashes > 2 {
            continue;
        }
        let token_start = start - dashes;
        if token_start > 0 && !matches!(bytes[token_start - 1], b' ' | b'"' | b'\'') {
            continue;
        }

        let rest = &joined[end..];
        let value = if let Some(v) = rest.strip_prefix('=') {
            v
        } else if let Some(v) = rest.strip_prefix(' ') {
            if v.starts_with('-') {
                continue;
            }
            v
        } else {
            // e.g. `--remote-debugging-portal`: a longer, different flag.
            continue;
        };

        let value = cut_at_next_flag(value);
        let value = value.trim().trim_matches(|c| c == '"' || c == '\'').trim();
        if value.is_empty() {
            continue;
        }
        return Some(value.to_owned());
    }
    None
}

/// Whether a bare flag (e.g. `-cef-enable-debugging`) is present.
/// Case-insensitive, accepts one or two leading dashes.
pub fn has_flag(args: &[String], name: &str) -> bool {
    let needle = name.trim_start_matches('-').to_ascii_lowercase();
    args.iter()
        .flat_map(|a| a.split_whitespace())
        .map(|tok| tok.trim_matches(|c| c == '"' || c == '\''))
        .any(|tok| {
            let dashes = tok.bytes().take_while(|b| *b == b'-').count();
            (1..=2).contains(&dashes) && tok[dashes..].eq_ignore_ascii_case(&needle)
        })
}

fn cut_at_next_flag(value: &str) -> &str {
    // Value ends where the next ` -x` / ` --x` token begins.
    let bytes = value.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b' ' && bytes.get(i + 1) == Some(&b'-') {
            return &value[..i];
        }
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| (*x).to_owned()).collect()
    }

    #[test]
    fn parses_equals_form() {
        let args = v(&[
            "steamwebhelper",
            "--remote-debugging-port=8080",
            "--lang=en",
        ]);
        assert_eq!(
            flag_value(&args, "remote-debugging-port").as_deref(),
            Some("8080")
        );
    }

    #[test]
    fn parses_collapsed_argv() {
        let args = v(&[
            "/home/u/.steam/ubuntu12_64/steamwebhelper -lang=en_US --remote-debugging-port=9222 --type=browser",
        ]);
        assert_eq!(
            flag_value(&args, "remote-debugging-port").as_deref(),
            Some("9222")
        );
    }

    #[test]
    fn parses_space_form_and_case() {
        let args = v(&["app", "--Remote-Debugging-Port", "1234"]);
        assert_eq!(
            flag_value(&args, "remote-debugging-port").as_deref(),
            Some("1234")
        );
    }

    #[test]
    fn keeps_spaces_in_values() {
        let args = v(&[
            r#"C:\Program Files (x86)\Steam\bin\cef\steamwebhelper.exe --user-data-dir=C:\Users\A B\AppData\Local\Steam\htmlcache --no-sandbox"#,
        ]);
        assert_eq!(
            flag_value(&args, "user-data-dir").as_deref(),
            Some(r"C:\Users\A B\AppData\Local\Steam\htmlcache")
        );
    }

    #[test]
    fn strips_quotes() {
        let args = v(&[r#"--user-data-dir="/tmp/x y""#]);
        assert_eq!(
            flag_value(&args, "user-data-dir").as_deref(),
            Some("/tmp/x y")
        );
    }

    #[test]
    fn ignores_longer_flags_and_mid_token_matches() {
        let args = v(&["--remote-debugging-portal=1", "--x-remote-debugging-port=2"]);
        assert_eq!(flag_value(&args, "remote-debugging-port"), None);
    }

    #[test]
    fn missing_or_empty_value() {
        assert_eq!(
            flag_value(&v(&["--remote-debugging-port="]), "remote-debugging-port"),
            None
        );
        assert_eq!(
            flag_value(
                &v(&["--remote-debugging-port", "--x"]),
                "remote-debugging-port"
            ),
            None
        );
        assert_eq!(flag_value(&v(&[]), "remote-debugging-port"), None);
    }

    #[test]
    fn bare_flags() {
        assert!(has_flag(
            &v(&["steam", "-cef-enable-debugging"]),
            "-cef-enable-debugging"
        ));
        assert!(has_flag(
            &v(&["steam -silent -CEF-Enable-Debugging"]),
            "cef-enable-debugging"
        ));
        assert!(!has_flag(
            &v(&["steam", "-cef-enable-debugging-x"]),
            "cef-enable-debugging"
        ));
        assert!(!has_flag(&v(&["steam"]), "cef-enable-debugging"));
    }
}
