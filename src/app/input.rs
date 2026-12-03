use super::GlazaApp;
use crate::state::{HistoryOp, ModalState, SettingsTab, SplitMode};
use eframe::egui::{self, Key, Modifiers};
use glaza_keymap::ActionId;
use glaza_preview::PreviewData;
use glaza_yazi::Action;

impl GlazaApp {
    /// Process keyboard events for modal dismissal, global shortcuts, and keymap sequences.
    pub(crate) fn handle_keyboard(&mut self, ctx: &egui::Context) {
        if self.modal.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                if let Some(ModalState::Settings {
                    capturing,
                    recorded,
                    editor,
                    ..
                }) = &mut self.modal
                {
                    if capturing.is_some() {
                        *capturing = None;
                        recorded.clear();
                    } else if editor.is_some() {
                        *editor = None;
                    } else {
                        self.modal = None;
                    }
                } else if let Some(ModalState::QuickLook(ql)) = &mut self.modal {
                    if ql.is_dirty() && !ql.confirm_discard {
                        ql.confirm_discard = true;
                    } else {
                        self.modal = None;
                    }
                } else {
                    self.modal = None;
                }
                return;
            }
            if matches!(self.modal, Some(ModalState::QuickLook(..))) {
                let events = ctx.input(|i| i.events.clone());
                let combos = extract_combos_from_events(&events);
                let text_focused = ctx.egui_wants_keyboard_input();
                for (combo, _, _) in combos {
                    if combo == "Cmd+s" || combo == "Ctrl+s" {
                        if let Some(ModalState::QuickLook(mut ql)) = self.modal.take() {
                            self.save_quick_look(&mut ql, ctx);
                            self.modal = Some(ModalState::QuickLook(ql));
                        }
                        continue;
                    }
                    if combo == "Cmd+[" || combo == "Ctrl+[" {
                        if let Some(ModalState::QuickLook(mut ql)) = self.modal.take() {
                            self.step_quick_look(&mut ql, -1, ctx);
                            self.modal = Some(ModalState::QuickLook(ql));
                        }
                        continue;
                    }
                    if combo == "Cmd+]" || combo == "Ctrl+]" {
                        if let Some(ModalState::QuickLook(mut ql)) = self.modal.take() {
                            self.step_quick_look(&mut ql, 1, ctx);
                            self.modal = Some(ModalState::QuickLook(ql));
                        }
                        continue;
                    }
                    if text_focused {
                        continue;
                    }
                    if combo == "Shift+Space" {
                        self.trigger_quick_look(ctx);
                        return;
                    }
                    let mut stepped: isize = 0;
                    if let Some(ModalState::QuickLook(ql)) = &mut self.modal {
                        if matches!(ql.data, PreviewData::Image { .. }) {
                            match combo.as_str() {
                                "+" | "=" | "Cmd+=" | "Ctrl+=" => ql.zoom.step_in(),
                                "-" | "Cmd+-" | "Ctrl+-" => ql.zoom.step_out(),
                                "0" | "Cmd+0" | "Ctrl+0" => ql.zoom.reset_fit(),
                                "1" | "Cmd+1" | "Ctrl+1" => ql.zoom.set_actual_size(),
                                _ => {}
                            }
                        }
                        match combo.as_str() {
                            "Left" | "h" => stepped = -1,
                            "Right" | "l" => stepped = 1,
                            _ => {}
                        }
                    }
                    if stepped != 0
                        && let Some(ModalState::QuickLook(mut ql)) = self.modal.take()
                    {
                        self.step_quick_look(&mut ql, stepped, ctx);
                        self.modal = Some(ModalState::QuickLook(ql));
                    }
                }
                return;
            }
            if let Some(ModalState::Settings {
                tab,
                capturing,
                editor,
                ..
            }) = &mut self.modal
                && capturing.is_none()
            {
                let events = ctx.input(|i| i.events.clone());
                let combos = extract_combos_from_events(&events);
                let text_focused = ctx.egui_wants_keyboard_input();
                for (combo, has_cmd_or_ctrl, _) in combos {
                    if has_cmd_or_ctrl
                        && self.keymap.match_step(std::slice::from_ref(&combo)).action
                            == Some(ActionId::Help)
                    {
                        self.modal = None;
                        return;
                    }
                    if !text_focused && editor.is_none() {
                        match combo.as_str() {
                            "1" => *tab = SettingsTab::General,
                            "2" => *tab = SettingsTab::Appearance,
                            "3" => *tab = SettingsTab::Keybindings,
                            "4" => *tab = SettingsTab::Plugins,
                            "5" => *tab = SettingsTab::ConfigFiles,
                            _ => {}
                        }
                    }
                }
            }
            return;
        }

        if self.context_target.is_some() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.context_target = None;
            return;
        }

        let events = ctx.input(|i| i.events.clone());
        let text_input_focused = ctx.egui_wants_keyboard_input();

        let combos = extract_combos_from_events(&events);
        for (combo, has_cmd_or_ctrl, is_tab) in combos {
            // Allow global Cmd/Ctrl shortcuts (except Undo/SelectAll which edit text inside inputs).
            if text_input_focused {
                if has_cmd_or_ctrl {
                    let m = self.keymap.match_step(std::slice::from_ref(&combo));
                    if matches!(
                        m.action,
                        Some(
                            ActionId::EditPath
                                | ActionId::Search
                                | ActionId::SearchContent
                                | ActionId::TabNew
                                | ActionId::TabClose
                                | ActionId::SplitToggle
                                | ActionId::SplitOrientation
                                | ActionId::TogglePreview
                                | ActionId::Help
                                | ActionId::Quit
                        )
                    ) {
                        self.pending_keys.clear();
                        if let Some(act) = m.action {
                            self.execute_action(act, ctx);
                        }
                    }
                }
                continue;
            }

            let mut seq = self.pending_keys.clone();
            seq.push(combo.clone());
            let m = self.keymap.match_step(&seq);

            if m.has_prefix {
                self.pending_keys = seq;
                continue;
            }

            if let Some(mut action_id) = m.action {
                if is_tab
                    && combo == "Tab"
                    && action_id == ActionId::Spot
                    && self.workspace.split_mode != SplitMode::Single
                {
                    action_id = ActionId::SplitFocus;
                }
                if is_tab
                    && action_id == ActionId::SplitFocus
                    && self.workspace.split_mode == SplitMode::Single
                {
                    self.pending_keys.clear();
                    continue;
                }
                self.pending_keys.clear();
                self.execute_action(action_id, ctx);
                continue;
            }

            if let Some(custom_runs) = m.custom_runs {
                self.pending_keys.clear();
                self.execute_custom_yazi_runs(&custom_runs, ctx);
                continue;
            }

            if self.pending_keys.is_empty()
                && combo.len() == 1
                && let Some(ch) = combo.chars().next()
                && ('1'..='9').contains(&ch)
            {
                let target_idx = (ch as usize) - ('1' as usize);
                let pane_id = self.workspace.active_pane;
                let tabs_len = self.workspace.panes[pane_id]
                    .snapshot
                    .as_ref()
                    .map_or(0, |s| s.tabs.len());
                if target_idx < tabs_len {
                    self.workspace.panes[pane_id].tab_index = target_idx;
                    self.dispatch_pane(
                        pane_id,
                        Action::TabSwitch { index: target_idx },
                        HistoryOp::None,
                        ctx,
                    );
                    continue;
                }
            }

            self.pending_keys.clear();
        }
    }
}

/// Extract normalized key combos `(combo, has_cmd_or_ctrl, is_tab)` from egui input events.
pub(crate) fn extract_combos_from_events(events: &[egui::Event]) -> Vec<(String, bool, bool)> {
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
