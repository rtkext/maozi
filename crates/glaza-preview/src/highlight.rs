//! Pure-Rust syntax tokenizer and language detector with zero GUI dependencies.

use std::path::Path;

const MAX_HIGHLIGHT_LEN: usize = 1200;
const MAX_DISPLAY_LEN: usize = 4000;

/// Semantic token category produced by line highlighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Normal,
    Keyword,
    String,
    Number,
    Comment,
    Key,
    Type,
}

/// Byte-range token span within `LineHighlight::display_text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightedSpan {
    pub start: usize,
    pub end: usize,
    pub kind: TokenKind,
}

/// Highlighted representation of a single line, possibly truncated for very long lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineHighlight {
    pub display_text: String,
    pub spans: Vec<HighlightedSpan>,
}

fn push_span(spans: &mut Vec<HighlightedSpan>, start: usize, end: usize, kind: TokenKind) {
    spans.push(HighlightedSpan { start, end, kind });
}

/// Tokenizes a single source line into contiguous `HighlightedSpan` ranges for `language`.
pub fn highlight_line(line: &str, language: &str) -> LineHighlight {
    if line.len() > MAX_HIGHLIGHT_LEN {
        let display_text = if line.len() > MAX_DISPLAY_LEN {
            let mut end = MAX_DISPLAY_LEN;
            while !line.is_char_boundary(end) && end > 0 {
                end -= 1;
            }
            format!("{} … ({} chars)", &line[..end], line.len())
        } else {
            line.to_owned()
        };
        let len = display_text.len();
        return LineHighlight {
            display_text,
            spans: vec![HighlightedSpan {
                start: 0,
                end: len,
                kind: TokenKind::Normal,
            }],
        };
    }

    let mut spans = Vec::new();
    match language {
        "json" => highlight_json(line, &mut spans),
        "toml" | "yaml" => highlight_kv(line, language == "toml", &mut spans),
        "markdown" => highlight_markdown(line, &mut spans),
        _ => highlight_code(line, language, 0, &mut spans),
    }

    if spans.is_empty() {
        push_span(&mut spans, 0, 0, TokenKind::Normal);
    }

    LineHighlight {
        display_text: line.to_owned(),
        spans,
    }
}

/// Infers a syntax language identifier from filename or extension.
pub fn detect_language(path: &Path) -> &'static str {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match name.as_str() {
        "cargo.toml" | "pyproject.toml" | "cargo.lock" => return "toml",
        "dockerfile" | "makefile" | "justfile" => return "sh",
        _ => {}
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "rs" => "rust",
        "json" | "jsonc" => "json",
        "toml" => "toml",
        "js" | "mjs" | "cjs" => "javascript",
        "ts" | "mts" | "cts" | "tsx" | "jsx" => "typescript",
        "html" | "htm" | "xml" | "svg" => "html",
        "css" | "scss" => "css",
        "md" | "markdown" => "markdown",
        "py" => "python",
        "sh" | "bash" | "zsh" | "fish" => "sh",
        "yml" | "yaml" => "yaml",
        "lua" => "lua",
        "go" => "go",
        "c" | "h" | "cpp" | "hpp" | "cc" => "c",
        "sql" => "sql",
        _ => "text",
    }
}

fn highlight_markdown(line: &str, spans: &mut Vec<HighlightedSpan>) {
    let trimmed = line.trim_start();
    let kind = if trimmed.starts_with('#') {
        TokenKind::Key
    } else if trimmed.starts_with("```") {
        TokenKind::Comment
    } else {
        TokenKind::Normal
    };
    push_span(spans, 0, line.len(), kind);
}

fn highlight_kv(line: &str, is_toml: bool, spans: &mut Vec<HighlightedSpan>) {
    let trimmed = line.trim_start();
    if trimmed.starts_with('#') {
        push_span(spans, 0, line.len(), TokenKind::Comment);
        return;
    }
    if is_toml && trimmed.starts_with('[') && trimmed.ends_with(']') {
        push_span(spans, 0, line.len(), TokenKind::Key);
        return;
    }
    let sep = if is_toml { '=' } else { ':' };
    if let Some(pos) = line.find(sep) {
        let key_part = &line[..pos];
        if !key_part.trim().is_empty() && !key_part.contains('"') {
            push_span(spans, 0, pos, TokenKind::Key);
            push_span(spans, pos, pos + 1, TokenKind::Normal);
            highlight_code(&line[pos + 1..], "javascript", pos + 1, spans);
            return;
        }
    }
    highlight_code(line, "javascript", 0, spans);
}

fn highlight_json(line: &str, spans: &mut Vec<HighlightedSpan>) {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut plain_start = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            if i > plain_start {
                push_span(spans, plain_start, i, TokenKind::Normal);
            }
            let end = scan_quoted(bytes, i, b'"');
            let after = line[end..].trim_start();
            let kind = if after.starts_with(':') {
                TokenKind::Key
            } else {
                TokenKind::String
            };
            push_span(spans, i, end, kind);
            i = end;
            plain_start = i;
        } else if b.is_ascii_digit()
            || (b == b'-' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit())
        {
            let prev_ident =
                i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            if !prev_ident {
                if i > plain_start {
                    push_span(spans, plain_start, i, TokenKind::Normal);
                }
                let end = scan_number(bytes, i);
                push_span(spans, i, end, TokenKind::Number);
                i = end;
                plain_start = i;
                continue;
            }
            i += 1;
        } else if b.is_ascii_alphabetic() {
            let end = scan_ident(bytes, i);
            let word = &line[i..end];
            if matches!(word, "true" | "false" | "null") {
                if i > plain_start {
                    push_span(spans, plain_start, i, TokenKind::Normal);
                }
                push_span(spans, i, end, TokenKind::Keyword);
                i = end;
                plain_start = i;
                continue;
            }
            i = end;
        } else {
            i += 1;
        }
    }

    if plain_start < line.len() {
        push_span(spans, plain_start, line.len(), TokenKind::Normal);
    }
}

fn highlight_code(
    line: &str,
    language: &str,
    base: usize,
    spans: &mut Vec<HighlightedSpan>,
) {
    let bytes = line.as_bytes();
    let hash_cmt = matches!(language, "python" | "sh" | "toml" | "yaml");
    let dash_cmt = matches!(language, "lua" | "sql");
    let slash_cmt = !hash_cmt && !dash_cmt && language != "text";

    let mut i = 0usize;
    let mut plain_start = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if (slash_cmt && b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/')
            || (hash_cmt && b == b'#')
            || (dash_cmt && b == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'-')
        {
            if i > plain_start {
                push_span(spans, base + plain_start, base + i, TokenKind::Normal);
            }
            push_span(spans, base + i, base + line.len(), TokenKind::Comment);
            return;
        }

        if b == b'"' || b == b'\'' || b == b'`' {
            if i > plain_start {
                push_span(spans, base + plain_start, base + i, TokenKind::Normal);
            }
            let end = scan_quoted(bytes, i, b);
            push_span(spans, base + i, base + end, TokenKind::String);
            i = end;
            plain_start = i;
            continue;
        }

        if b.is_ascii_digit() {
            let prev_ident =
                i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            if !prev_ident {
                if i > plain_start {
                    push_span(spans, base + plain_start, base + i, TokenKind::Normal);
                }
                let end = scan_number(bytes, i);
                push_span(spans, base + i, base + end, TokenKind::Number);
                i = end;
                plain_start = i;
                continue;
            }
        }

        if b.is_ascii_alphabetic() || b == b'_' {
            let end = scan_ident(bytes, i);
            let word = &line[i..end];
            let kind = if is_keyword(language, word) {
                Some(TokenKind::Keyword)
            } else if word.len() > 1 && word.as_bytes()[0].is_ascii_uppercase() {
                Some(TokenKind::Type)
            } else {
                None
            };
            if let Some(k) = kind {
                if i > plain_start {
                    push_span(spans, base + plain_start, base + i, TokenKind::Normal);
                }
                push_span(spans, base + i, base + end, k);
                plain_start = end;
            }
            i = end;
            continue;
        }

        i += 1;
    }

    if plain_start < line.len() {
        push_span(spans, base + plain_start, base + line.len(), TokenKind::Normal);
    }
}

fn scan_quoted(bytes: &[u8], start: usize, quote: u8) -> usize {
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] == quote {
            return i + 1;
        }
        i += 1;
    }
    bytes.len()
}

fn scan_number(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    if bytes[i] == b'-' {
        i += 1;
    }
    while i < bytes.len()
        && (bytes[i].is_ascii_hexdigit() || matches!(bytes[i], b'.' | b'_' | b'x' | b'X'))
    {
        i += 1;
    }
    i
}

fn scan_ident(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }
    i
}

fn is_keyword(lang: &str, w: &str) -> bool {
    match lang {
        "rust" => matches!(
            w,
            "as" | "async" | "await" | "break" | "const" | "continue" | "crate" | "dyn" | "else"
                | "enum" | "extern" | "false" | "fn" | "for" | "if" | "impl" | "in" | "let"
                | "loop" | "match" | "mod" | "move" | "mut" | "pub" | "ref" | "return" | "self"
                | "Self" | "static" | "struct" | "super" | "trait" | "true" | "type" | "unsafe"
                | "use" | "where" | "while" | "Some" | "None" | "Ok" | "Err" | "Result" | "Option"
        ),
        "javascript" | "typescript" => matches!(
            w,
            "async" | "await" | "break" | "case" | "catch" | "class" | "const" | "continue"
                | "default" | "delete" | "do" | "else" | "export" | "extends" | "false" | "finally"
                | "for" | "from" | "function" | "if" | "import" | "in" | "interface" | "let"
                | "new" | "null" | "of" | "return" | "static" | "super" | "switch" | "this"
                | "throw" | "true" | "try" | "type" | "typeof" | "undefined" | "var" | "void"
                | "while" | "yield"
        ),
        "python" => matches!(
            w,
            "and" | "as" | "assert" | "async" | "await" | "break" | "class" | "continue" | "def"
                | "del" | "elif" | "else" | "except" | "False" | "finally" | "for" | "from"
                | "global" | "if" | "import" | "in" | "is" | "lambda" | "None" | "nonlocal"
                | "not" | "or" | "pass" | "raise" | "return" | "True" | "try" | "while" | "with"
                | "yield"
        ),
        "lua" => matches!(
            w,
            "and" | "break" | "do" | "else" | "elseif" | "end" | "false" | "for" | "function"
                | "goto" | "if" | "in" | "local" | "nil" | "not" | "or" | "repeat" | "return"
                | "then" | "true" | "until" | "while"
        ),
        "sh" => matches!(
            w,
            "case" | "do" | "done" | "elif" | "else" | "esac" | "export" | "fi" | "for"
                | "function" | "if" | "in" | "local" | "readonly" | "return" | "then" | "true"
                | "false" | "until" | "while"
        ),
        "go" => matches!(
            w,
            "break" | "case" | "chan" | "const" | "continue" | "default" | "defer" | "else"
                | "fallthrough" | "for" | "func" | "go" | "goto" | "if" | "import" | "interface"
                | "map" | "package" | "range" | "return" | "select" | "struct" | "switch"
                | "type" | "var" | "true" | "false" | "nil"
        ),
        "c" => matches!(
            w,
            "auto" | "break" | "case" | "char" | "const" | "continue" | "default" | "do"
                | "double" | "else" | "enum" | "extern" | "float" | "for" | "goto" | "if"
                | "inline" | "int" | "long" | "return" | "short" | "signed" | "sizeof"
                | "static" | "struct" | "switch" | "typedef" | "union" | "unsigned" | "void"
                | "volatile" | "while" | "true" | "false" | "NULL"
        ),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_DISPLAY_LEN, MAX_HIGHLIGHT_LEN, TokenKind, detect_language, highlight_line,
    };
    use std::path::Path;

    #[test]
    fn detects_languages() {
        assert_eq!(detect_language(Path::new("Cargo.toml")), "toml");
        assert_eq!(detect_language(Path::new("main.rs")), "rust");
        assert_eq!(detect_language(Path::new("tauri.conf.json")), "json");
        assert_eq!(detect_language(Path::new("Dockerfile")), "sh");
        assert_eq!(detect_language(Path::new("app.py")), "python");
        assert_eq!(detect_language(Path::new("notes.unknown")), "text");
    }

    #[test]
    fn highlights_rust_json_toml_markdown_and_long_lines() {
        let rust_hl = highlight_line("let count: MyType = 42; // note", "rust");
        assert_eq!(rust_hl.display_text, "let count: MyType = 42; // note");
        let tokens: Vec<(&str, TokenKind)> = rust_hl
            .spans
            .iter()
            .map(|s| (&rust_hl.display_text[s.start..s.end], s.kind))
            .collect();
        assert_eq!(
            tokens,
            vec![
                ("let", TokenKind::Keyword),
                (" count: ", TokenKind::Normal),
                ("MyType", TokenKind::Type),
                (" = ", TokenKind::Normal),
                ("42", TokenKind::Number),
                ("; ", TokenKind::Normal),
                ("// note", TokenKind::Comment),
            ]
        );

        let json_hl = highlight_line(r#"  "ok": true, "n": -1.5, "s": "hi""#, "json");
        let json_tokens: Vec<(&str, TokenKind)> = json_hl
            .spans
            .iter()
            .map(|s| (&json_hl.display_text[s.start..s.end], s.kind))
            .collect();
        assert!(json_tokens.contains(&("\"ok\"", TokenKind::Key)));
        assert!(json_tokens.contains(&("true", TokenKind::Keyword)));
        assert!(json_tokens.contains(&("-1.5", TokenKind::Number)));
        assert!(json_tokens.contains(&("\"hi\"", TokenKind::String)));

        let toml_hl = highlight_line("name = \"glaza\"", "toml");
        assert_eq!(&toml_hl.display_text[toml_hl.spans[0].start..toml_hl.spans[0].end], "name ");
        assert_eq!(toml_hl.spans[0].kind, TokenKind::Key);
        assert_eq!(toml_hl.spans.last().unwrap().kind, TokenKind::String);

        let md_hl = highlight_line("# Heading", "markdown");
        assert_eq!(md_hl.spans.len(), 1);
        assert_eq!(md_hl.spans[0].kind, TokenKind::Key);

        let long_line = "a".repeat(MAX_HIGHLIGHT_LEN + 10);
        let long_hl = highlight_line(&long_line, "rust");
        assert_eq!(long_hl.display_text, long_line);
        assert_eq!(long_hl.spans.len(), 1);
        assert_eq!(long_hl.spans[0].kind, TokenKind::Normal);

        let huge_line = "é".repeat(MAX_DISPLAY_LEN); // 2 bytes per char -> 8000 bytes
        let huge_hl = highlight_line(&huge_line, "rust");
        assert!(huge_hl.display_text.ends_with("… (8000 chars)"));
        assert_eq!(huge_hl.spans.len(), 1);
        assert_eq!(huge_hl.spans[0].end, huge_hl.display_text.len());
    }
}
