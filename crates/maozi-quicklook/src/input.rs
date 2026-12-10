//! Keyboard shortcut normalization and Quick Look input handling.

use crate::state::QuickLookState;
use egui::{self, Key, Modifiers};
use maozi_preview::PreviewData;

/// Outcome of handling keyboard input inside the Quick Look viewport for one frame.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct QuickLookInputOutcome {
    pub close: bool,
    pub save: bool,
    pub step_file: isize,
}

/// Converts raw `egui::Event` keys/text into normalized Maozi/Yazi chord tokens
/// `(combo, has_primary_modifier, is_tab)`.
pub fn extract_combos_from_events(events: &[egui::Event]) -> Vec<(String, bool, bool)> {
    let mut out = Vec::new();
    let mut skip_next_space_text = false;

    for ev in events {
        match ev {
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                let has_cmd_ctrl_alt =
                    modifiers.mac_cmd || modifiers.command || modifiers.ctrl || modifiers.alt;
                let special = key_special_name(*key);
                if *key == Key::Space {
                    skip_next_space_text = true;
                }
                if (has_cmd_ctrl_alt || special.is_some())
                    && let Some(base) = special.or_else(|| key_letter_name(*key))
                {
                    let combo = format_combo(base, *modifiers, special.is_some());
                    let is_tab = *key == Key::Tab;
                    out.push((
                        combo,
                        modifiers.mac_cmd || modifiers.command || modifiers.ctrl,
                        is_tab,
                    ));
                }
            }
            egui::Event::Text(text) => {
                if text == " " && skip_next_space_text {
                    skip_next_space_text = false;
                    continue;
                }
                skip_next_space_text = false;
                if text.chars().count() == 1 {
                    let ch = text.chars().next().unwrap_or_default();
                    if !ch.is_control() && ch != ' ' {
                        out.push((text.clone(), false, false));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Maps non-editing Quick Look directional combos (`←`/`→`/`↑`/`↓`/`h`/`j`/`k`/`l`) to file deltas.
pub fn quick_look_step_for_combo(combo: &str) -> isize {
    match combo {
        "ArrowLeft" | "ArrowUp" | "h" | "k" => -1,
        "ArrowRight" | "ArrowDown" | "j" | "l" => 1,
        _ => 0,
    }
}

/// Processes keyboard events inside the Quick Look viewport and returns host commands.
pub fn process_quicklook_input(
    state: &mut QuickLookState,
    ctx: &egui::Context,
    extra_close_combos: &[String],
) -> QuickLookInputOutcome {
    let mut outcome = QuickLookInputOutcome::default();

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        if state.is_dirty() && !state.confirm_discard {
            state.confirm_discard = true;
        } else {
            outcome.close = true;
        }
        return outcome;
    }

    let events = ctx.input(|i| i.events.clone());
    let combos = extract_combos_from_events(&events);
    let text_focused = ctx.egui_wants_keyboard_input();

    for (combo, _, _) in combos {
        if combo == "Cmd+s" || combo == "Ctrl+s" {
            outcome.save = true;
            continue;
        }
        if combo == "Cmd+[" || combo == "Ctrl+[" {
            outcome.step_file = -1;
            continue;
        }
        if combo == "Cmd+]" || combo == "Ctrl+]" {
            outcome.step_file = 1;
            continue;
        }

        let has_non_shift_modifier = combo
            .split('+')
            .rev()
            .skip(1)
            .any(|m| m != "Shift");
        let is_close_combo = combo == "Space"
            || combo == "Shift+Space"
            || extra_close_combos.iter().any(|c| c == &combo);
        if is_close_combo && (!text_focused || has_non_shift_modifier || combo == "Shift+Space") {
            if state.is_dirty() && !state.confirm_discard {
                state.confirm_discard = true;
            } else {
                outcome.close = true;
            }
            return outcome;
        }

        if text_focused {
            continue;
        }

        let mut handled_pdf_key = false;
        if let PreviewData::Pdf { page_count, .. } = state.data.as_ref() {
            let total_pages = (*page_count).max(1);
            match combo.as_str() {
                "+" | "=" | "Cmd+=" | "Ctrl+=" => {
                    state.pdf_step_zoom_in();
                    handled_pdf_key = true;
                }
                "-" | "Cmd+-" | "Ctrl+-" => {
                    state.pdf_step_zoom_out();
                    handled_pdf_key = true;
                }
                "0" | "Cmd+0" | "Ctrl+0" | "1" | "Cmd+1" | "Ctrl+1" => {
                    state.pdf_reset_fit_width();
                    handled_pdf_key = true;
                }
                "PageDown" | "]" if total_pages > 1 => {
                    let target = (state.pdf_current_page + 1).min(total_pages);
                    if target != state.pdf_current_page {
                        state.pdf_current_page = target;
                        state.pdf_scroll_to_page = Some(target);
                    }
                    handled_pdf_key = true;
                }
                "PageUp" | "[" if total_pages > 1 => {
                    let target = state.pdf_current_page.saturating_sub(1).max(1);
                    if target != state.pdf_current_page {
                        state.pdf_current_page = target;
                        state.pdf_scroll_to_page = Some(target);
                    }
                    handled_pdf_key = true;
                }
                _ => {}
            }
        } else if state.data.raster_dimensions().is_some() {
            let mut handled_video = false;
            if let Some(vp) = &mut state.video_player {
                match combo.as_str() {
                    "p" | "Enter" => {
                        vp.player.toggle_play();
                        handled_video = true;
                    }
                    "m" => {
                        let m = !vp.player.is_muted();
                        vp.player.set_muted(m);
                        handled_video = true;
                    }
                    "," => {
                        let target = (vp.player.current_position_secs() - 5.0).max(0.0);
                        vp.schedule_seek(target, true);
                        handled_video = true;
                    }
                    "." => {
                        let target = vp.player.current_position_secs() + 5.0;
                        vp.schedule_seek(target, true);
                        handled_video = true;
                    }
                    _ => {}
                }
            }
            if !handled_video {
                match combo.as_str() {
                    "+" | "=" | "Cmd+=" | "Ctrl+=" => state.zoom.step_in(),
                    "-" | "Cmd+-" | "Ctrl+-" => state.zoom.step_out(),
                    "0" | "Cmd+0" | "Ctrl+0" => state.zoom.reset_fit(),
                    "1" | "Cmd+1" | "Ctrl+1" => state.zoom.set_actual_size(),
                    _ => {}
                }
            }
        }

        if !handled_pdf_key {
            let step = quick_look_step_for_combo(&combo);
            if step != 0 {
                outcome.step_file = step;
            }
        }
    }

    outcome
}

fn format_combo(base: &str, mods: Modifiers, is_special: bool) -> String {
    let mut parts = Vec::new();
    if mods.mac_cmd || (cfg!(target_os = "macos") && mods.command) {
        parts.push("Cmd");
    } else if mods.command || mods.ctrl {
        parts.push("Ctrl");
    }
    if mods.ctrl && (mods.mac_cmd || (cfg!(target_os = "macos") && mods.command)) {
        parts.push("Ctrl");
    }
    if mods.alt {
        parts.push("Alt");
    }
    if mods.shift && (is_special || mods.mac_cmd || mods.command || mods.ctrl || mods.alt) {
        parts.push("Shift");
    }
    parts.push(base);
    parts.join("+")
}

fn key_special_name(key: Key) -> Option<&'static str> {
    match key {
        Key::Space => Some("Space"),
        Key::Enter => Some("Enter"),
        Key::Escape => Some("Escape"),
        Key::Tab => Some("Tab"),
        Key::Backspace => Some("Backspace"),
        Key::Delete => Some("Delete"),
        Key::Insert => Some("Insert"),
        Key::ArrowUp => Some("ArrowUp"),
        Key::ArrowDown => Some("ArrowDown"),
        Key::ArrowLeft => Some("ArrowLeft"),
        Key::ArrowRight => Some("ArrowRight"),
        Key::PageUp => Some("PageUp"),
        Key::PageDown => Some("PageDown"),
        Key::Home => Some("Home"),
        Key::End => Some("End"),
        Key::F1 => Some("F1"),
        Key::F2 => Some("F2"),
        Key::F3 => Some("F3"),
        Key::F4 => Some("F4"),
        Key::F5 => Some("F5"),
        Key::F6 => Some("F6"),
        Key::F7 => Some("F7"),
        Key::F8 => Some("F8"),
        Key::F9 => Some("F9"),
        Key::F10 => Some("F10"),
        Key::F11 => Some("F11"),
        Key::F12 => Some("F12"),
        Key::Backslash => Some("\\"),
        _ => None,
    }
}

fn key_letter_name(key: Key) -> Option<&'static str> {
    match key {
        Key::A => Some("a"),
        Key::B => Some("b"),
        Key::C => Some("c"),
        Key::D => Some("d"),
        Key::E => Some("e"),
        Key::F => Some("f"),
        Key::G => Some("g"),
        Key::H => Some("h"),
        Key::I => Some("i"),
        Key::J => Some("j"),
        Key::K => Some("k"),
        Key::L => Some("l"),
        Key::M => Some("m"),
        Key::N => Some("n"),
        Key::O => Some("o"),
        Key::P => Some("p"),
        Key::Q => Some("q"),
        Key::R => Some("r"),
        Key::S => Some("s"),
        Key::T => Some("t"),
        Key::U => Some("u"),
        Key::V => Some("v"),
        Key::W => Some("w"),
        Key::X => Some("x"),
        Key::Y => Some("y"),
        Key::Z => Some("z"),
        Key::Num0 => Some("0"),
        Key::Num1 => Some("1"),
        Key::Num2 => Some("2"),
        Key::Num3 => Some("3"),
        Key::Num4 => Some("4"),
        Key::Num5 => Some("5"),
        Key::Num6 => Some("6"),
        Key::Num7 => Some("7"),
        Key::Num8 => Some("8"),
        Key::Num9 => Some("9"),
        Key::Slash => Some("/"),
        Key::Period => Some("."),
        Key::Comma => Some(","),
        Key::Semicolon => Some(";"),
        Key::Minus => Some("-"),
        Key::Equals => Some("="),
        Key::Quote => Some("'"),
        Key::Backtick => Some("`"),
        Key::OpenBracket => Some("["),
        Key::CloseBracket => Some("]"),
        _ => None,
    }
}
