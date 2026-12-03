//! Shell-quoted command template expansion for Yazi opener placeholders.

/// Expands `$@`, `%s`, `%h`, and `%d` placeholders in `template` using POSIX single-quote escaping.
pub fn expand_yazi_command(
    template: &str,
    hovered: Option<&str>,
    selected: &[String],
    cwd: &str,
) -> String {
    let shell_quote = |s: &str| -> String {
        format!("'{}'", s.replace('\'', "'\"'\"'"))
    };
    let h_quoted = hovered.map(shell_quote).unwrap_or_default();
    let s_list: Vec<String> = if selected.is_empty() {
        hovered.into_iter().map(shell_quote).collect()
    } else {
        selected.iter().map(|p| shell_quote(p)).collect()
    };
    let s_joined = s_list.join(" ");
    let d_quoted = shell_quote(cwd);

    template
        .replace("$@", &s_joined)
        .replace("%s", &s_joined)
        .replace("%h", &h_quoted)
        .replace("%d", &d_quoted)
}
