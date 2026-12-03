//! Filename and content search using `fd`/`rg` with pure-Rust directory walk fallbacks.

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

/// Searches under `dir_str` by `"name"` or `"content"`.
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

/// Searches for files and directories matching `query` by name (`fd` with walk fallback).
pub async fn search_by_name(
    dir: &Path,
    query: &str,
    show_hidden: bool,
) -> Result<Vec<SearchResult>> {
    let mut cmd = Command::new("fd");
    cmd.arg("--color=never")
        .arg("--max-results")
        .arg(MAX_SEARCH_RESULTS.to_string());
    if show_hidden {
        cmd.arg("--hidden");
    }
    cmd.arg("--")
        .arg(query)
        .arg(dir)
        .stdin(Stdio::null())
        .kill_on_drop(true);

    if let Ok(Ok(out)) = time::timeout(Duration::from_secs(4), cmd.output()).await
        && out.status.success()
    {
        let results = String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| {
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
            })
            .collect();
        return Ok(results);
    }

    Ok(walk_search_name(dir, &query.to_lowercase(), show_hidden))
}

/// Searches file contents matching `query` (`rg` with walk fallback).
pub async fn search_by_content(
    dir: &Path,
    query: &str,
    show_hidden: bool,
) -> Result<Vec<SearchResult>> {
    let mut cmd = Command::new("rg");
    cmd.arg("--line-number")
        .arg("--no-heading")
        .arg("--color=never")
        .arg("--smart-case")
        .arg("--max-count=3")
        .arg("--fixed-strings");
    if show_hidden {
        cmd.arg("--hidden");
    }
    cmd.arg("--")
        .arg(query)
        .arg(dir)
        .stdin(Stdio::null())
        .kill_on_drop(true);

    if let Ok(Ok(out)) = time::timeout(Duration::from_secs(5), cmd.output()).await
        && (out.status.success() || out.status.code() == Some(1))
    {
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

    Ok(walk_search_content(dir, &query.to_lowercase(), show_hidden))
}

/// Fallback recursive filename search matching lowercase substring `needle`.
pub fn walk_search_name(root: &Path, needle: &str, show_hidden: bool) -> Vec<SearchResult> {
    let mut stack = vec![root.to_path_buf()];
    let mut results = Vec::new();
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        visited += 1;
        if visited > 4000 || results.len() >= MAX_SEARCH_RESULTS {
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
            if name.to_lowercase().contains(needle) {
                results.push(SearchResult {
                    path: path.to_string_lossy().into_owned(),
                    name: name.clone(),
                    dir: is_dir,
                    line: None,
                    snippet: None,
                });
                if results.len() >= MAX_SEARCH_RESULTS {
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

/// Fallback recursive content search matching lowercase substring `needle`.
pub fn walk_search_content(root: &Path, needle: &str, show_hidden: bool) -> Vec<SearchResult> {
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
                if line.to_lowercase().contains(needle) {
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
