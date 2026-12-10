//! Translation between Yazi `keymap.toml` syntax and Maozi actions/combos.

use crate::actions::ActionId;

/// Maps a Yazi `run` command sequence to a built-in [`ActionId`], if recognized.
pub fn map_yazi_run_to_action(runs: &[String]) -> Option<ActionId> {
    if runs.len() == 2 && runs[0].trim() == "toggle" && runs[1].trim() == "arrow 1" {
        return Some(ActionId::SelectToggle);
    }
    if runs.len() != 1 {
        return None;
    }
    let cmd = runs[0].trim();
    let mut parts = cmd.split_whitespace();
    let head = parts.next()?;
    let args: Vec<&str> = parts.collect();

    match head {
        "arrow" => match args.as_slice() {
            ["1"] => Some(ActionId::CursorDown),
            ["-1"] => Some(ActionId::CursorUp),
            ["-50%"] | ["-100%"] => Some(ActionId::HalfPageUp),
            ["50%"] | ["100%"] => Some(ActionId::HalfPageDown),
            ["top"] | ["-99999999"] => Some(ActionId::Top),
            ["bot"] | ["99999999"] => Some(ActionId::Bottom),
            _ => None,
        },
        "leave" => Some(ActionId::Leave),
        "enter" => Some(ActionId::EnterDir),
        "open" => {
            if args.contains(&"--interactive") {
                Some(ActionId::OpenInteractive)
            } else {
                Some(ActionId::OpenSelected)
            }
        }
        "back" => Some(ActionId::HistoryBack),
        "forward" => Some(ActionId::HistoryForward),
        "cd" => match args.as_slice() {
            ["~"] => Some(ActionId::GoHome),
            ["~/.config"] => Some(ActionId::GoConfig),
            ["~/Downloads"] => Some(ActionId::GoDownloads),
            ["/"] => Some(ActionId::GoRoot),
            ["--interactive"] => Some(ActionId::EditPath),
            _ => None,
        },
        "seek" => match args.first().copied() {
            Some(v) if v.starts_with('-') => Some(ActionId::PreviewUp),
            Some(_) => Some(ActionId::PreviewDown),
            None => None,
        },
        "toggle" if args.is_empty() => Some(ActionId::SelectToggle),
        "visual_mode" => {
            if args.contains(&"--unset") {
                Some(ActionId::DeselectAll)
            } else {
                Some(ActionId::VisualMode)
            }
        }
        "toggle_all" => {
            if args.contains(&"--state=on") {
                Some(ActionId::SelectAll)
            } else if args.is_empty() {
                Some(ActionId::SelectInvert)
            } else {
                None
            }
        }
        "yank" => {
            if args.contains(&"--cut") {
                Some(ActionId::Cut)
            } else {
                Some(ActionId::Yank)
            }
        }
        "unyank" => Some(ActionId::Unyank),
        "paste" => {
            if args.contains(&"--force") {
                Some(ActionId::PasteForce)
            } else {
                Some(ActionId::Paste)
            }
        }
        "create" => Some(ActionId::Create),
        "rename" => Some(ActionId::Rename),
        "remove" => {
            if args.contains(&"--permanently") {
                Some(ActionId::DeletePermanent)
            } else {
                Some(ActionId::Trash)
            }
        }
        "copy" => match args.first().copied() {
            Some("path") => Some(ActionId::CopyPath),
            Some("dirname") | Some("dirpath") => Some(ActionId::CopyDir),
            Some("filename") => Some(ActionId::CopyName),
            Some("name_without_ext") => Some(ActionId::CopyNameNoExt),
            _ => None,
        },
        "hidden" if args == ["toggle"] => Some(ActionId::ToggleHidden),
        "find" => {
            if args.contains(&"--previous") {
                Some(ActionId::FindPrev)
            } else {
                Some(ActionId::FindNext)
            }
        }
        "find_arrow" => {
            if args.contains(&"--previous") {
                Some(ActionId::FindPrevMatch)
            } else {
                Some(ActionId::FindNextMatch)
            }
        }
        "filter" => Some(ActionId::Filter),
        "search" => {
            if args.contains(&"--via=rg") || args.contains(&"rg") {
                Some(ActionId::SearchContent)
            } else {
                Some(ActionId::Search)
            }
        }
        "plugin" => match args.first().copied() {
            Some("zoxide") => Some(ActionId::Zoxide),
            Some("fzf") => Some(ActionId::Fzf),
            _ => None,
        },
        "sort" => {
            let rev = args.contains(&"--reverse") || args.contains(&"--reverse=yes");
            let explicit_no_rev = args.contains(&"--reverse=no");
            if !rev && !explicit_no_rev && args.len() > 1 {
                return None;
            }
            match args.first().copied() {
                Some("mtime") => Some(if rev { ActionId::SortMtimeRev } else { ActionId::SortMtime }),
                Some("btime") => Some(if rev { ActionId::SortBtimeRev } else { ActionId::SortBtime }),
                Some("extension") => Some(if rev { ActionId::SortExtRev } else { ActionId::SortExt }),
                Some("alphabetical") => Some(if rev { ActionId::SortAlphaRev } else { ActionId::SortAlpha }),
                Some("natural") => Some(if rev { ActionId::SortNaturalRev } else { ActionId::SortNatural }),
                Some("size") => Some(if rev { ActionId::SortSizeRev } else { ActionId::SortSize }),
                _ => None,
            }
        }
        "linemode" => match args.first().copied() {
            Some("size") => Some(ActionId::LinemodeSize),
            Some("permissions") => Some(ActionId::LinemodePerms),
            Some("btime") => Some(ActionId::LinemodeBtime),
            Some("mtime") => Some(ActionId::LinemodeMtime),
            Some("owner") => Some(ActionId::LinemodeOwner),
            Some("none") => Some(ActionId::LinemodeNone),
            _ => None,
        },
        "refresh" => Some(ActionId::Refresh),
        "shell" if args.contains(&"--interactive") => {
            if args.contains(&"--block") {
                Some(ActionId::ShellInteractive)
            } else {
                Some(ActionId::ShellBg)
            }
        }
        "tab_create" => Some(ActionId::TabNew),
        "close" => Some(ActionId::TabClose),
        "tab_switch" if args.contains(&"--relative") => match args.first().copied() {
            Some("-1") => Some(ActionId::TabPrev),
            Some("1") => Some(ActionId::TabNext),
            _ => None,
        },
        "spot" => Some(ActionId::Spot),
        "tasks:show" => Some(ActionId::TasksShow),
        "escape" => {
            if args == ["--select"] {
                Some(ActionId::DeselectAll)
            } else if args.is_empty() {
                Some(ActionId::Escape)
            } else {
                None
            }
        }
        "help" => Some(ActionId::Help),
        "quit" => {
            if args.contains(&"--no-cwd-file") {
                Some(ActionId::QuitNoCwd)
            } else {
                Some(ActionId::Quit)
            }
        }
        "maozi:quick_look" => Some(ActionId::QuickLook),
        "maozi:toggle_preview" => Some(ActionId::TogglePreview),
        "maozi:undo" => Some(ActionId::Undo),
        "maozi:split_toggle" => Some(ActionId::SplitToggle),
        "maozi:split_orientation" => Some(ActionId::SplitOrientation),
        "maozi:split_focus" => Some(ActionId::SplitFocus),
        "maozi:copy_to_other_pane" => Some(ActionId::CopyToOtherPane),
        _ => None,
    }
}

/// Converts a normalized Maozi combo string into Yazi `keymap.toml` `on` tokens.
pub fn to_yazi_on_tokens(combo: &str) -> Vec<String> {
    combo
        .split(' ')
        .filter(|s| !s.is_empty())
        .map(|step| {
            if step.chars().count() == 1 {
                return step.to_owned();
            }
            let (mods_part, key) = match step.rsplit_once('+') {
                Some((m, k)) if !k.is_empty() => (Some(m), k),
                _ => (None, step),
            };
            let prefix: Vec<&str> = mods_part
                .map(|m| {
                    m.split('+')
                        .map(|tok| match tok {
                            "Cmd" => "D",
                            "Ctrl" => "C",
                            "Alt" => "A",
                            "Shift" => "S",
                            other => other,
                        })
                        .collect()
                })
                .unwrap_or_default();
            let y_key = key.strip_prefix("Arrow").unwrap_or(key);
            if prefix.is_empty() {
                format!("<{y_key}>")
            } else {
                format!("<{}-{y_key}>", prefix.join("-"))
            }
        })
        .collect()
}

/// Formats a normalized Maozi combo string as a Yazi `keymap.toml` `on` value.
pub fn to_yazi_toml_key(combo: &str) -> String {
    let steps = to_yazi_on_tokens(combo);
    if steps.len() == 1 {
        format!("\"{}\"", steps[0].replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        let items: Vec<String> = steps
            .into_iter()
            .map(|s| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")))
            .collect();
        format!("[ {} ]", items.join(", "))
    }
}
