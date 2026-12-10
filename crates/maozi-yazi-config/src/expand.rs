//! Platform-quoted command template expansion for Yazi opener placeholders.

/// Expands `$@`, `%s`, `%h`, and `%d` placeholders in `template` using the host platform shell quoting.
pub fn expand_yazi_command(
    template: &str,
    hovered: Option<&str>,
    selected: &[String],
    cwd: &str,
) -> String {
    let h_quoted = hovered.map(maozi_platform::shell_quote).unwrap_or_default();
    let s_list: Vec<String> = if selected.is_empty() {
        hovered.into_iter().map(maozi_platform::shell_quote).collect()
    } else {
        selected
            .iter()
            .map(|p| maozi_platform::shell_quote(p))
            .collect()
    };
    let s_joined = s_list.join(" ");
    let d_quoted = maozi_platform::shell_quote(cwd);

    template
        .replace("$@", &s_joined)
        .replace("%s", &s_joined)
        .replace("%h", &h_quoted)
        .replace("%d", &d_quoted)
}
