//! Parser for Yazi `keymap.toml` `on` key chord specifications.

/// Parses a sequence of Yazi `on` key tokens into a space-separated normalized key chord string.
pub fn parse_yazi_on(tokens: &[String]) -> Option<String> {
    if tokens.is_empty() {
        return None;
    }
    let mut parts = Vec::with_capacity(tokens.len());
    for raw in tokens {
        parts.push(parse_yazi_key_token(raw)?);
    }
    Some(parts.join(" "))
}

/// Parses a single Yazi key token (such as `"<C-u>"`, `"<Enter>"`, or `"e"`) into normalized form.
pub fn parse_yazi_key_token(token: &str) -> Option<String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(inner) = trimmed.strip_prefix('<').and_then(|s| s.strip_suffix('>')) {
        let mut pieces: Vec<&str> = inner.split('-').filter(|s| !s.is_empty()).collect();
        if pieces.is_empty() {
            return None;
        }
        let key_part = pieces.pop()?;
        let mut cmd = false;
        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        for m in pieces {
            match m {
                "D" | "Super" => cmd = true,
                "C" | "Ctrl" => ctrl = true,
                "A" | "Alt" | "M" => alt = true,
                "S" | "Shift" => shift = true,
                _ => {}
            }
        }
        let (norm_key, extra_shift) = match key_part {
            "Enter" | "Return" => ("Enter".to_owned(), false),
            "Esc" | "Escape" => ("Escape".to_owned(), false),
            "Space" => ("Space".to_owned(), false),
            "Backspace" => ("Backspace".to_owned(), false),
            "Delete" => ("Delete".to_owned(), false),
            "Tab" => ("Tab".to_owned(), false),
            "BackTab" => ("Tab".to_owned(), true),
            "Up" => ("ArrowUp".to_owned(), false),
            "Down" => ("ArrowDown".to_owned(), false),
            "Left" => ("ArrowLeft".to_owned(), false),
            "Right" => ("ArrowRight".to_owned(), false),
            "Home" => ("Home".to_owned(), false),
            "End" => ("End".to_owned(), false),
            "PageUp" => ("PageUp".to_owned(), false),
            "PageDown" => ("PageDown".to_owned(), false),
            "Backslash" => ("\\".to_owned(), false),
            other if other.starts_with('F') && other[1..].chars().all(|c| c.is_ascii_digit()) => {
                (other.to_owned(), false)
            }
            other if other.chars().count() == 1 => {
                let ch = other.chars().next()?;
                if (cmd || ctrl || alt) && ch.is_ascii_uppercase() {
                    (ch.to_ascii_lowercase().to_string(), true)
                } else {
                    (ch.to_string(), false)
                }
            }
            other => (other.to_owned(), false),
        };
        if extra_shift {
            shift = true;
        }
        let mut out = Vec::new();
        if cmd {
            out.push("Cmd".to_owned());
        }
        if ctrl {
            out.push("Ctrl".to_owned());
        }
        if alt {
            out.push("Alt".to_owned());
        }
        if shift {
            out.push("Shift".to_owned());
        }
        out.push(norm_key);
        return Some(out.join("+"));
    }

    Some(trimmed.to_owned())
}
