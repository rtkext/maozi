//! Filename and content search using `fd`/`rg` with Yazi-compatible pure-Rust fallbacks.

use crate::model::{MAX_SEARCH_RESULTS, SearchResult};
use anyhow::{Result, bail, ensure};
use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::Stdio,
    time::Duration,
};
use tokio::{process::Command, time};

const MAX_FZF_CANDIDATES: usize = 500;

/// Matches `haystack` against `pattern` using Yazi `--smart` rules:
/// - case-insensitive (Unicode) when `pattern` contains no uppercase letters;
/// - case-sensitive when any uppercase letter is present;
/// - supports `|` alternatives, `^`/`$` anchors, `.*`/`*`/`?` wildcards, and `\.` literal dot.
pub fn yazi_smart_matches(haystack: &str, pattern: &str) -> bool {
    let raw = pattern.trim();
    if raw.is_empty() {
        return true;
    }
    let case_sensitive = raw.chars().any(char::is_uppercase);
    let hay = if case_sensitive {
        haystack.to_owned()
    } else {
        haystack.to_lowercase()
    };
    let hay_chars: Vec<char> = hay.chars().collect();
    for branch in split_unescaped_pipes(raw) {
        let pat_str = if case_sensitive {
            branch.to_owned()
        } else {
            branch.to_lowercase()
        };
        if branch_matches(&hay_chars, &pat_str) {
            return true;
        }
    }
    false
}

/// Matches `haystack` against all whitespace-separated tokens using Yazi smart-case rules.
pub fn yazi_smart_tokens_match(haystack: &str, query: &str) -> bool {
    let tokens: Vec<&str> = query.split_whitespace().collect();
    if tokens.is_empty() {
        return true;
    }
    tokens.iter().all(|tok| yazi_smart_matches(haystack, tok))
}

fn split_unescaped_pipes(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut escaped = false;
    for (idx, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
        } else if ch == '|' {
            parts.push(&s[start..idx]);
            start = idx + 1;
        }
    }
    parts.push(&s[start..]);
    parts
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WildToken {
    AnySeq,
    AnyChar,
    Lit(char),
}

fn branch_matches(hay_chars: &[char], raw_branch: &str) -> bool {
    if raw_branch.is_empty() {
        return true;
    }
    let (anchored_start, after_start) = match raw_branch.strip_prefix('^') {
        Some(rest) => (true, rest),
        None => (false, raw_branch),
    };
    let (anchored_end, core) = if let Some(rest) = after_start.strip_suffix('$') {
        if !after_start.ends_with("\\$") {
            (true, rest)
        } else {
            (false, after_start)
        }
    } else {
        (false, after_start)
    };

    let mut tokens = Vec::new();
    if !anchored_start {
        tokens.push(WildToken::AnySeq);
    }
    let mut chars = core.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next_c) = chars.next() {
                    tokens.push(WildToken::Lit(next_c));
                } else {
                    tokens.push(WildToken::Lit('\\'));
                }
            }
            '.' if chars.peek() == Some(&'*') => {
                chars.next();
                tokens.push(WildToken::AnySeq);
            }
            '*' => tokens.push(WildToken::AnySeq),
            '?' => tokens.push(WildToken::AnyChar),
            other => tokens.push(WildToken::Lit(other)),
        }
    }
    if !anchored_end {
        tokens.push(WildToken::AnySeq);
    }

    wildcard_match(hay_chars, &tokens)
}

fn wildcard_match(text: &[char], pat: &[WildToken]) -> bool {
    let (mut ti, mut pi) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < text.len() {
        if pi < pat.len() {
            match pat[pi] {
                WildToken::AnyChar => {
                    ti += 1;
                    pi += 1;
                    continue;
                }
                WildToken::Lit(c) if pat[pi] == WildToken::Lit(text[ti]) && c == text[ti] => {
                    ti += 1;
                    pi += 1;
                    continue;
                }
                WildToken::AnySeq => {
                    star_pi = Some(pi);
                    star_ti = ti;
                    pi += 1;
                    continue;
                }
                _ => {}
            }
        }
        if let Some(sp) = star_pi {
            star_ti += 1;
            ti = star_ti;
            pi = sp + 1;
        } else {
            return false;
        }
    }
    while pi < pat.len() && pat[pi] == WildToken::AnySeq {
        pi += 1;
    }
    pi == pat.len()
}

/// Lists directory candidates under `dir_str` for interactive Fzf (`Z`), honoring `show_hidden` and `sort_dir_first`.
pub async fn list_fzf_candidates(
    dir_str: &str,
    show_hidden: bool,
    sort_dir_first: bool,
) -> Result<Vec<SearchResult>> {
    let dir = Path::new(dir_str);
    ensure!(dir.is_absolute() && dir.is_dir(), "Invalid search directory: {dir_str}");

    let results = if let Some(fd_bin) = glaza_platform::find_tool("fd") {
        let mut cmd = Command::new(fd_bin);
        cmd.arg("--color=never")
            .arg("--max-results")
            .arg(MAX_FZF_CANDIDATES.to_string());
        if show_hidden {
            cmd.arg("--hidden");
        }
        cmd.arg(".")
            .arg(dir)
            .stdin(Stdio::null())
            .kill_on_drop(true);

        if let Ok(Ok(out)) = time::timeout(Duration::from_secs(4), cmd.output()).await
            && out.status.success()
        {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter(|line| !line.is_empty())
                .map(result_from_path_line)
                .collect()
        } else {
            walk_search_name_with_limit(dir, "", show_hidden, MAX_FZF_CANDIDATES)
        }
    } else {
        walk_search_name_with_limit(dir, "", show_hidden, MAX_FZF_CANDIDATES)
    };
    let mut results = results;

    if sort_dir_first {
        results.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.path.cmp(&b.path)));
    }
    Ok(results)
}

fn result_from_path_line(line: &str) -> SearchResult {
    let p = Path::new(line);
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| line.to_owned());
    SearchResult {
        path: line.to_owned(),
        name,
        dir: p.is_dir(),
        line: None,
        snippet: None,
    }
}

/// Searches under `dir_str` by `"name"` or `"content"` respecting `show_hidden` and smart-case.
pub async fn search_files(
    dir_str: &str,
    query: &str,
    mode: &str,
    show_hidden: bool,
) -> Result<Vec<SearchResult>> {
    let dir = Path::new(dir_str);
    ensure!(dir.is_absolute() && dir.is_dir(), "Invalid search directory: {dir_str}");
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }

    match mode {
        "name" => search_by_name(dir, q, show_hidden).await,
        "content" => search_by_content(dir, q, show_hidden).await,
        _ => bail!("Unknown search mode: {mode}"),
    }
}

/// Searches for files and directories matching `query` by name (`fd` smart-case/regex with Rust fallback).
pub async fn search_by_name(
    dir: &Path,
    query: &str,
    show_hidden: bool,
) -> Result<Vec<SearchResult>> {
    if let Some(fd_bin) = glaza_platform::find_tool("fd") {
        for fixed in [false, true] {
            let mut cmd = Command::new(&fd_bin);
            cmd.arg("--color=never")
                .arg("--max-results")
                .arg(MAX_SEARCH_RESULTS.to_string());
            if show_hidden {
                cmd.arg("--hidden");
            }
            if fixed {
                cmd.arg("--fixed-strings");
            }
            cmd.arg("--")
                .arg(query)
                .arg(dir)
                .stdin(Stdio::null())
                .kill_on_drop(true);

            if let Ok(Ok(out)) = time::timeout(Duration::from_secs(4), cmd.output()).await {
                if out.status.success() {
                    let results = String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .filter(|line| !line.is_empty())
                        .map(result_from_path_line)
                        .collect();
                    return Ok(results);
                }
                if !fixed && out.status.code() == Some(2) {
                    // Invalid regex pattern: retry as literal substring like Yazi/fd fallback.
                    continue;
                }
            }
            break;
        }
    }

    Ok(walk_search_name(dir, query, show_hidden))
}

/// Searches file contents matching `query` (`rg --smart-case` regex with literal/walk fallbacks).
pub async fn search_by_content(
    dir: &Path,
    query: &str,
    show_hidden: bool,
) -> Result<Vec<SearchResult>> {
    if let Some(rg_bin) = glaza_platform::find_tool("rg") {
        for fixed in [false, true] {
            let mut cmd = Command::new(&rg_bin);
            cmd.arg("--line-number")
                .arg("--no-heading")
                .arg("--color=never")
                .arg("--smart-case")
                .arg("--max-count=3");
            if fixed {
                cmd.arg("--fixed-strings");
            }
            if show_hidden {
                cmd.arg("--hidden");
            }
            cmd.arg("--")
                .arg(query)
                .arg(dir)
                .stdin(Stdio::null())
                .kill_on_drop(true);

            if let Ok(Ok(out)) = time::timeout(Duration::from_secs(5), cmd.output()).await {
                if out.status.success() || out.status.code() == Some(1) {
                    let mut results = Vec::new();
                    for line in String::from_utf8_lossy(&out.stdout).lines() {
                        if results.len() >= MAX_SEARCH_RESULTS {
                            break;
                        }
                        if let Some((file_part, rest)) = line.split_once(':')
                            && let Some((line_no_str, snippet)) = rest.split_once(':')
                        {
                            let p = Path::new(file_part);
                            let name = p
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| file_part.to_owned());
                            results.push(SearchResult {
                                path: file_part.to_owned(),
                                name,
                                dir: false,
                                line: line_no_str.parse::<usize>().ok(),
                                snippet: Some(snippet.trim().chars().take(160).collect()),
                            });
                        }
                    }
                    return Ok(results);
                }
                if !fixed && out.status.code() == Some(2) {
                    continue;
                }
            }
            break;
        }
    }

    Ok(walk_search_content(dir, query, show_hidden))
}

/// Fallback recursive filename search honoring Yazi smart-case, wildcards, and `show_hidden`.
pub fn walk_search_name(root: &Path, query: &str, show_hidden: bool) -> Vec<SearchResult> {
    walk_search_name_with_limit(root, query, show_hidden, MAX_SEARCH_RESULTS)
}

fn walk_search_name_with_limit(
    root: &Path,
    query: &str,
    show_hidden: bool,
    limit: usize,
) -> Vec<SearchResult> {
    let mut stack = vec![root.to_path_buf()];
    let mut results = Vec::new();
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        visited += 1;
        if visited > 4000 || results.len() >= limit {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            if yazi_smart_matches(&name, query) {
                results.push(SearchResult {
                    path: path.to_string_lossy().into_owned(),
                    name: name.clone(),
                    dir: is_dir,
                    line: None,
                    snippet: None,
                });
                if results.len() >= limit {
                    break;
                }
            }
            if is_dir && name != ".git" && name != "target" && name != "node_modules" {
                stack.push(path);
            }
        }
    }
    results
}

/// Fallback recursive content search honoring Yazi smart-case and `show_hidden`.
pub fn walk_search_content(root: &Path, query: &str, show_hidden: bool) -> Vec<SearchResult> {
    let mut stack = vec![root.to_path_buf()];
    let mut results = Vec::new();
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        visited += 1;
        if visited > 2500 || results.len() >= MAX_SEARCH_RESULTS {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                if name != ".git" && name != "target" && name != "node_modules" {
                    stack.push(path);
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            if entry.metadata().is_ok_and(|m| m.len() > 512 * 1024) {
                continue;
            }
            let Ok(file) = fs::File::open(&path) else { continue };
            let reader = BufReader::new(file);
            for (idx, line) in reader.lines().enumerate() {
                let Ok(line) = line else { break };
                if yazi_smart_matches(&line, query) {
                    results.push(SearchResult {
                        path: path.to_string_lossy().into_owned(),
                        name: name.clone(),
                        dir: false,
                        line: Some(idx + 1),
                        snippet: Some(line.trim().chars().take(160).collect()),
                    });
                    break;
                }
            }
            if results.len() >= MAX_SEARCH_RESULTS {
                break;
            }
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::{list_fzf_candidates, yazi_smart_matches, yazi_smart_tokens_match};
    use std::fs;

    #[test]
    fn yazi_smart_matcher_respects_smart_case_unicode_anchors_and_globs() {
        // Smart case: lowercase matches both cases; uppercase enforces exact case.
        assert!(yazi_smart_matches("Cargo.toml", "cargo"));
        assert!(!yazi_smart_matches("cargo.toml", "Cargo"));
        assert!(yazi_smart_matches("Cargo.toml", "Cargo"));

        // Unicode smart case.
        assert!(yazi_smart_matches("Документ.txt", "докум"));
        assert!(!yazi_smart_matches("документ.txt", "Докум"));

        // Anchors, wildcards, escaped dots, alternation.
        assert!(yazi_smart_matches("main.rs", r"\.rs$"));
        assert!(!yazi_smart_matches("main.rs.bak", r"\.rs$"));
        assert!(yazi_smart_matches("src_mod.rs", "^src"));
        assert!(!yazi_smart_matches("my_src.rs", "^src"));
        assert!(yazi_smart_matches("foo_bar.png", "foo*.png"));
        assert!(yazi_smart_matches("readme.md", "cargo|read"));
        assert!(yazi_smart_tokens_match("src/app/Mod.rs", "app Mod"));
        assert!(!yazi_smart_tokens_match("src/app/mod.rs", "app Mod"));
    }

    #[tokio::test]
    async fn fzf_candidate_listing_populates_entries_and_respects_hidden_and_dir_first() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir(root.join("sub")).unwrap();
        fs::write(root.join("alpha.txt"), "a").unwrap();
        fs::write(root.join(".hidden"), "h").unwrap();

        let visible = list_fzf_candidates(root.to_str().unwrap(), false, true)
            .await
            .unwrap();
        assert!(visible.iter().any(|r| r.name == "alpha.txt"));
        assert!(visible.iter().any(|r| r.name == "sub" && r.dir));
        assert!(!visible.iter().any(|r| r.name == ".hidden"));
        assert!(visible.first().is_some_and(|r| r.dir));

        let with_hidden = list_fzf_candidates(root.to_str().unwrap(), true, true)
            .await
            .unwrap();
        assert!(with_hidden.iter().any(|r| r.name == ".hidden"));
    }
}
