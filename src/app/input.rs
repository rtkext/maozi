use super::GlazaApp;
use crate::state::{HistoryOp, ModalState, SettingsTab, SplitMode};
use eframe::egui::{self, Key, Modifiers};
use glaza_keymap::ActionId;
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
                        self.cancel_quick_look_loads();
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
                    let has_non_shift_modifier = combo
                        .split('+')
                        .rev()
                        .skip(1)
                        .any(|m| m != "Shift");
                    let is_toggle = self
                        .keymap
                        .match_step(std::slice::from_ref(&combo))
                        .action
                        == Some(ActionId::QuickLook);
                    if is_toggle && (!text_focused || has_non_shift_modifier || combo == "Shift+Space") {
                        self.trigger_quick_look(ctx);
                        return;
                    }
                    if text_focused {
                        continue;
                    }
                    let mut stepped: isize = 0;
                    if let Some(ModalState::QuickLook(ql)) = &mut self.modal {
                        let mut handled_pdf_key = false;
                        if let glaza_preview::PreviewData::Pdf { page_count, .. } = ql.data.as_ref()
                        {
                            let total_pages = (*page_count).max(1);
                            match combo.as_str() {
                                "+" | "=" | "Cmd+=" | "Ctrl+=" => {
                                    ql.pdf_step_zoom_in();
                                    handled_pdf_key = true;
                                }
                                "-" | "Cmd+-" | "Ctrl+-" => {
                                    ql.pdf_step_zoom_out();
                                    handled_pdf_key = true;
                                }
                                "0" | "Cmd+0" | "Ctrl+0" | "1" | "Cmd+1" | "Ctrl+1" => {
                                    ql.pdf_reset_fit_width();
                                    handled_pdf_key = true;
                                }
                                "PageDown" | "]" if total_pages > 1 => {
                                    let target = (ql.pdf_current_page + 1).min(total_pages);
                                    if target != ql.pdf_current_page {
                                        ql.pdf_current_page = target;
                                        ql.pdf_scroll_to_page = Some(target);
                                    }
                                    handled_pdf_key = true;
                                }
                                "PageUp" | "[" if total_pages > 1 => {
                                    let target = ql.pdf_current_page.saturating_sub(1).max(1);
                                    if target != ql.pdf_current_page {
                                        ql.pdf_current_page = target;
                                        ql.pdf_scroll_to_page = Some(target);
                                    }
                                    handled_pdf_key = true;
                                }
                                _ => {}
                            }
                        } else if ql.data.raster_dimensions().is_some() {
                            match combo.as_str() {
                                "+" | "=" | "Cmd+=" | "Ctrl+=" => ql.zoom.step_in(),
                                "-" | "Cmd+-" | "Ctrl+-" => ql.zoom.step_out(),
                                "0" | "Cmd+0" | "Ctrl+0" => ql.zoom.reset_fit(),
                                "1" | "Cmd+1" | "Ctrl+1" => ql.zoom.set_actual_size(),
                                _ => {}
                            }
                        }
                        if !handled_pdf_key {
                            stepped = quick_look_step_for_combo(&combo);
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
/// Maps a normalized key combo to a Quick Look file step (`-1` previous, `1` next, `0` none).
pub(crate) fn quick_look_step_for_combo(combo: &str) -> isize {
    match combo {
        "ArrowLeft" | "ArrowUp" | "h" | "k" => -1,
        "ArrowRight" | "ArrowDown" | "j" | "l" => 1,
        _ => 0,
    }
}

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

#[cfg(test)]
mod tests {
    use crate::{
        app::GlazaApp,
        state::{ModalState, PreviewState},
    };
    use eframe::egui::{self, Event, Key, Modifiers, RawInput, Rect, Vec2};
    use glaza_keymap::ActionId;
    use glaza_preview::PreviewData;
    use glaza_yazi::{Entry, Snapshot};
    use glaza_yazi_config::{GlazaConfig, YaziConfig};
    use std::{fs, path::PathBuf, sync::Arc};

    struct TestDir(PathBuf);
    impl TestDir {
        fn new(tag: &str) -> Self {
            static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "glaza-input-{tag}-{}-{n}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn key_event(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn make_entry(dir: &std::path::Path, name: &str, content: &str) -> Entry {
        let p = dir.join(name);
        fs::write(&p, content).unwrap();
        Entry {
            name: name.to_owned(),
            path: p.to_string_lossy().into_owned(),
            dir: false,
            hidden: false,
            link: false,
            link_to: None,
            exec: false,
            size: content.len() as u64,
            mtime: None,
            btime: None,
            perm: None,
            owner: None,
            badge: None,
        }
    }

    fn setup_app_with_files(ctx: &egui::Context) -> (TestDir, GlazaApp, Vec<Entry>) {
        let root = TestDir::new("ql");
        let files_dir = root.0.join("files");
        let yazi_dir = root.0.join("yazi");
        let glaza_dir = root.0.join("glaza");
        fs::create_dir_all(&files_dir).unwrap();
        fs::create_dir_all(&yazi_dir).unwrap();
        fs::create_dir_all(&glaza_dir).unwrap();

        let entries = vec![
            make_entry(&files_dir, "alpha.txt", "alpha content"),
            make_entry(&files_dir, "beta.txt", "beta content"),
            make_entry(&files_dir, "gamma.txt", "gamma content"),
        ];
        let mut snap = Snapshot::default();
        snap.cwd = files_dir.to_string_lossy().into_owned();
        snap.cursor = 0;
        snap.hovered = Some(entries[0].path.clone());
        snap.files = entries.clone();

        let runtime = Arc::new(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
        );
        let yazi_cfg = YaziConfig::load_from_dir(&yazi_dir);
        let glaza_cfg = GlazaConfig::load_from_dir(&glaza_dir);
        let mut app = GlazaApp::from_loaded(ctx, runtime, None, yazi_cfg, glaza_cfg);
        app.workspace.panes[0].snapshot = Some(Arc::new(snap));
        // Warm cached previews so QuickLook transitions synchronously inside tests.
        app.preview.state = PreviewState::Loaded {
            path: entries[0].path.clone(),
            mtime: entries[0].mtime,
            show_hidden: false,
            data: Arc::new(PreviewData::Text {
                language: "text".to_owned(),
                content: "alpha content".to_owned(),
                lines: 1,
                total_bytes: 13,
                truncated: false,
            }),
            texture: None,
            rendered_lines: 1,
            lines_cache: Arc::new(vec!["alpha content".to_owned()]),
            metadata: None,
        };
        (root, app, entries)
    }

    fn dispatch_key(app: &mut GlazaApp, ctx: &egui::Context, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1000.0, 700.0))),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            app.handle_keyboard(ui.ctx());
        });
        out.textures_delta.clear();
    }

    #[test]
    fn quick_look_hotkey_toggles_open_and_closed_and_navigates_files() {
        let ctx = egui::Context::default();
        let (_root, mut app, entries) = setup_app_with_files(&ctx);

        // Bind custom Space hotkey to ActionId::QuickLook.
        app.keymap.remove_binding(ActionId::SelectToggle, "Space");
        app.keymap.add_binding(ActionId::QuickLook, "Space");

        // 1. First Space opens QuickLook on alpha.txt.
        dispatch_key(&mut app, &ctx, vec![key_event(Key::Space, Modifiers::NONE)]);
        match &app.modal {
            Some(ModalState::QuickLook(ql)) => assert_eq!(ql.path, entries[0].path),
            _ => panic!("expected QuickLook modal to open on first hotkey press"),
        }

        // 2. Navigate next via ArrowDown / ArrowRight / j / l and previous via ArrowUp / ArrowLeft / k / h.
        dispatch_key(&mut app, &ctx, vec![key_event(Key::ArrowDown, Modifiers::NONE)]);
        match &app.modal {
            Some(ModalState::QuickLook(ql)) => assert_eq!(ql.path, entries[1].path),
            _ => panic!("expected QuickLook to remain open on beta.txt"),
        }
        assert_eq!(app.workspace.active_pane().snapshot.as_ref().unwrap().cursor, 1);

        dispatch_key(&mut app, &ctx, vec![key_event(Key::ArrowRight, Modifiers::NONE)]);
        match &app.modal {
            Some(ModalState::QuickLook(ql)) => assert_eq!(ql.path, entries[2].path),
            _ => panic!("expected QuickLook to remain open on gamma.txt"),
        }
        assert_eq!(app.workspace.active_pane().snapshot.as_ref().unwrap().cursor, 2);

        dispatch_key(&mut app, &ctx, vec![key_event(Key::ArrowUp, Modifiers::NONE)]);
        match &app.modal {
            Some(ModalState::QuickLook(ql)) => assert_eq!(ql.path, entries[1].path),
            _ => panic!("expected QuickLook to step back to beta.txt"),
        }
        assert_eq!(app.workspace.active_pane().snapshot.as_ref().unwrap().cursor, 1);

        dispatch_key(&mut app, &ctx, vec![Event::Text("j".into())]);
        match &app.modal {
            Some(ModalState::QuickLook(ql)) => assert_eq!(ql.path, entries[2].path),
            _ => panic!("expected QuickLook to step to gamma.txt on j"),
        }
        dispatch_key(&mut app, &ctx, vec![Event::Text("k".into())]);
        match &app.modal {
            Some(ModalState::QuickLook(ql)) => assert_eq!(ql.path, entries[1].path),
            _ => panic!("expected QuickLook to step back to beta.txt on k"),
        }
        dispatch_key(
            &mut app,
            &ctx,
            vec![key_event(Key::OpenBracket, Modifiers::COMMAND)],
        );
        match &app.modal {
            Some(ModalState::QuickLook(ql)) => assert_eq!(ql.path, entries[0].path),
            _ => panic!("expected QuickLook to step back to alpha.txt on Cmd+["),
        }

        // 3. Second Space press closes QuickLook cleanly!
        dispatch_key(&mut app, &ctx, vec![key_event(Key::Space, Modifiers::NONE)]);
        assert!(app.modal.is_none(), "second hotkey press must close QuickLook");

        // 4. Default Shift+Space also opens and toggles closed.
        dispatch_key(&mut app, &ctx, vec![key_event(Key::Space, Modifiers::SHIFT)]);
        assert!(matches!(app.modal, Some(ModalState::QuickLook(_))));
        dispatch_key(&mut app, &ctx, vec![key_event(Key::Space, Modifiers::SHIFT)]);
        assert!(app.modal.is_none(), "second Shift+Space press must close QuickLook");
    }

    #[test]
    fn yazi_hotkey_parity_dispatch_and_visual_cut_enter_flow() {
        let ctx = egui::Context::default();
        let (root, mut app, _entries) = setup_app_with_files(&ctx);

        // Include a subdirectory in the snapshot alongside files (`00_sub` at index 0).
        let sub_dir = root.0.join("files").join("00_sub");
        fs::create_dir_all(&sub_dir).unwrap();
        let sub_entry = Entry {
            name: "00_sub".to_owned(),
            path: sub_dir.to_string_lossy().into_owned(),
            dir: true,
            hidden: false,
            link: false,
            link_to: None,
            exec: false,
            size: 0,
            mtime: None,
            btime: None,
            perm: None,
            owner: None,
            badge: None,
        };
        if let Some(snap) = app.workspace.panes[0].snapshot.as_mut() {
            let snap = Arc::make_mut(snap);
            snap.files.insert(0, sub_entry);
            snap.cursor = 1; // alpha.txt
            snap.hovered = Some(snap.files[1].path.clone());
        }

        // 1. Cursor movement (`j`, `ArrowDown`, `k`, `g g`, `G`).
        dispatch_key(&mut app, &ctx, vec![Event::Text("j".into())]);
        assert_eq!(app.workspace.active_pane().snapshot.as_ref().unwrap().cursor, 2);
        dispatch_key(&mut app, &ctx, vec![key_event(Key::ArrowUp, Modifiers::NONE)]);
        assert_eq!(app.workspace.active_pane().snapshot.as_ref().unwrap().cursor, 1);
        dispatch_key(&mut app, &ctx, vec![Event::Text("G".into())]);
        assert_eq!(app.workspace.active_pane().snapshot.as_ref().unwrap().cursor, 3);
        dispatch_key(
            &mut app,
            &ctx,
            vec![Event::Text("g".into()), Event::Text("g".into())],
        );
        assert_eq!(app.workspace.active_pane().snapshot.as_ref().unwrap().cursor, 0);

        // 2. Visual mode (`v`) -> select 2 files (`j`, `j`) -> cut (`x`) -> move up to `00_sub` (`g g`) -> Enter via `l` / `ArrowRight`.
        dispatch_key(&mut app, &ctx, vec![Event::Text("j".into())]); // cursor = 1 (alpha.txt)
        dispatch_key(&mut app, &ctx, vec![Event::Text("v".into())]);
        assert_eq!(app.workspace.active_pane().visual_anchor, Some(1));
        dispatch_key(&mut app, &ctx, vec![Event::Text("j".into())]); // cursor = 2 (beta.txt)
        dispatch_key(&mut app, &ctx, vec![Event::Text("j".into())]); // cursor = 3 (gamma.txt)
        assert_eq!(
            app.workspace.active_pane().snapshot.as_ref().unwrap().selected.len(),
            3
        );
        dispatch_key(&mut app, &ctx, vec![Event::Text("x".into())]);
        assert!(app.workspace.active_pane().visual_anchor.is_none());
        let yanked = &app.workspace.active_pane().snapshot.as_ref().unwrap().yanked;
        assert!(yanked.is_cut);
        assert_eq!(yanked.paths.len(), 3);

        // Navigate back to `00_sub` (index 0) and press `l` -> must schedule browse into `00_sub` (`pending_cwd`), not get blocked.
        dispatch_key(
            &mut app,
            &ctx,
            vec![Event::Text("g".into()), Event::Text("g".into())],
        );
        assert_eq!(app.workspace.active_pane().snapshot.as_ref().unwrap().cursor, 0);
        // Even with headless `client: None`, `l` calls `open_hovered_or_selected` -> dir check succeeds;
        // also check modal-opening Yazi hotkeys (`a`, `r`, `/`, `?`, `s`, `S`, `F1`).
        type ModalCheck = (Event, fn(&ModalState) -> bool);
        let checks: [ModalCheck; 6] = [
            (Event::Text("a".into()), |m| matches!(m, ModalState::Create { .. })),
            (Event::Text("/".into()), |m| matches!(m, ModalState::Find { previous: false, .. })),
            (Event::Text("?".into()), |m| matches!(m, ModalState::Find { previous: true, .. })),
            (Event::Text("s".into()), |m| matches!(m, ModalState::Search { .. })),
            (Event::Text("S".into()), |m| matches!(m, ModalState::Search { .. })),
            (key_event(Key::F1, Modifiers::NONE), |m| matches!(m, ModalState::Settings { .. })),
        ];
        for (ev, check_fn) in checks {
            app.modal = None;
            dispatch_key(&mut app, &ctx, vec![ev]);
            assert!(
                app.modal.as_ref().is_some_and(check_fn),
                "Yazi hotkey failed to open expected modal"
            );
            dispatch_key(&mut app, &ctx, vec![key_event(Key::Escape, Modifiers::NONE)]);
            assert!(app.modal.is_none());
        }

        // Verify Yazi chord (`c` prefix sets pending_keys and clears cleanly after `c`).
        dispatch_key(&mut app, &ctx, vec![Event::Text("c".into())]);
        assert_eq!(app.pending_keys, vec!["c"]);
        dispatch_key(&mut app, &ctx, vec![Event::Text("c".into())]);
        assert!(app.pending_keys.is_empty());
    }

    #[test]
    fn preview_and_quick_look_avoid_stale_content_and_seq_races() {
        let ctx = egui::Context::default();
        let (_root, mut app, entries) = setup_app_with_files(&ctx);

        // Cursor moves optimistically to beta.txt while preview.state still holds alpha.txt
        // (e.g. inside the 25ms cursor debounce window or before PreviewLoaded arrives).
        app.move_cursor_to(0, 1, &ctx);
        assert_eq!(
            app.workspace.active_pane().hovered_entry().map(|e| e.path.as_str()),
            Some(entries[1].path.as_str())
        );

        app.open_quick_look_for_entry(&entries[1], &ctx);
        let ql_seq_beta = match &app.modal {
            Some(ModalState::QuickLook(ql)) => {
                assert_eq!(ql.path, entries[1].path);
                assert!(
                    ql.loading,
                    "QuickLook must not reuse previous file alpha.txt PreviewState::Loaded for beta.txt"
                );
                assert_ne!(ql.text_buffer.as_deref(), Some("alpha content"));
                ql.seq
            }
            _ => panic!("expected QuickLook modal"),
        };

        // Late QuickLookLoaded from an older seq (even matching the same path) must be ignored.
        let _ = app.tx.send(crate::state::AppEvent::QuickLookLoaded {
            seq: ql_seq_beta.saturating_sub(1),
            path: entries[1].path.clone(),
            fallback_bytes: entries[1].size,
            result: Box::new(Ok(PreviewData::Text {
                language: "text".to_owned(),
                content: "STALE ALPHA".to_owned(),
                lines: 1,
                total_bytes: 11,
                truncated: false,
            })),
        });
        app.poll_events(&ctx);
        match &app.modal {
            Some(ModalState::QuickLook(ql)) => {
                assert!(ql.loading, "stale seq event must be dropped");
                assert_ne!(ql.text_buffer.as_deref(), Some("STALE ALPHA"));
            }
            _ => panic!("expected QuickLook modal"),
        }

        // Matching seq delivers beta.txt cleanly.
        let _ = app.tx.send(crate::state::AppEvent::QuickLookLoaded {
            seq: ql_seq_beta,
            path: entries[1].path.clone(),
            fallback_bytes: entries[1].size,
            result: Box::new(Ok(PreviewData::Text {
                language: "text".to_owned(),
                content: "beta content".to_owned(),
                lines: 1,
                total_bytes: 12,
                truncated: false,
            })),
        });
        app.poll_events(&ctx);
        match &app.modal {
            Some(ModalState::QuickLook(ql)) => {
                assert!(!ql.loading);
                assert_eq!(ql.text_buffer.as_deref(), Some("beta content"));
            }
            _ => panic!("expected QuickLook modal"),
        }

        // In-flight PreviewState::Loading for beta.txt must not be cancelled/restarted
        // when apply_snapshot triggers schedule_shared_preview(0) again for the same entry.
        app.preview.debounce = None;
        app.start_preview_load(&entries[1], &ctx);
        let seq_first = app.preview.seq;
        app.start_preview_load(&entries[1], &ctx);
        assert_eq!(app.preview.seq, seq_first);
    }

    #[test]
    fn native_trash_plugin_routes_gui_trash_action_when_enabled() {
        use glaza_yazi::Action;
        let ctx = egui::Context::default();
        let (root, mut app, _entries) = setup_app_with_files(&ctx);
        let yazi_dir = root.0.join("yazi");

        // Disabled by default -> standard Yazi remove.
        assert!(matches!(
            app.resolve_trash_action(),
            Action::Remove { permanently: false }
        ));

        // Install native-trash.yazi into test yazi_dir and switch setting to Auto -> Finder.
        glaza_yazi_config::install_bundled_plugin_to(&yazi_dir, "native-trash", false).unwrap();
        app.yazi_base_config = YaziConfig::load_from_dir(&yazi_dir);
        app.glaza_config.plugins.native_trash = glaza_yazi_config::NativeTrashBackend::Auto;
        app.yazi_config = app.yazi_base_config.merged_with_glaza(&app.glaza_config);
        match app.resolve_trash_action() {
            Action::Plugin { name, args } => {
                assert_eq!(name, "native-trash");
                assert!(args.is_empty());
            }
            other => panic!("expected native-trash plugin action, got {other:?}"),
        }

        app.glaza_config.plugins.native_trash = glaza_yazi_config::NativeTrashBackend::Finder;
        match app.resolve_trash_action() {
            Action::Plugin { name, args } => {
                assert_eq!(name, "native-trash");
                assert_eq!(args, vec!["--", "--backend=finder"]);
            }
            other => panic!("expected native-trash Finder plugin action, got {other:?}"),
        }

        // Disabling native-trash in [plugins].disabled falls back cleanly to Yazi remove.
        app.glaza_config.plugins.disabled.push("native-trash".to_owned());
        app.yazi_config = app.yazi_base_config.merged_with_glaza(&app.glaza_config);
        assert!(matches!(
            app.resolve_trash_action(),
            Action::Remove { permanently: false }
        ));
    }

    #[test]
    fn quick_look_pdf_scroll_cache_and_file_navigation_work_together() {
        use glaza_preview::PreviewData;
        let ctx = egui::Context::default();
        let (_root, mut app, entries) = setup_app_with_files(&ctx);

        app.open_quick_look_for_entry(&entries[0], &ctx);
        let ql_seq = match &app.modal {
            Some(ModalState::QuickLook(ql)) => ql.seq,
            _ => panic!("expected QuickLook modal"),
        };

        let make_pdf_page = |page: usize| PreviewData::Pdf {
            page,
            page_count: 15,
            page_sizes: vec![(595, 842); 15],
            source_pdf_bytes: None,
            orig_width: 595,
            orig_height: 842,
            tex_width: 2,
            tex_height: 2,
            rgba: vec![255; 16],
            total_bytes: entries[0].size,
        };

        let _ = app.tx.send(crate::state::AppEvent::QuickLookLoaded {
            seq: ql_seq,
            path: entries[0].path.clone(),
            fallback_bytes: entries[0].size,
            result: Box::new(Ok(make_pdf_page(1))),
        });
        app.poll_events(&ctx);

        // Stale seq PDF page event is dropped cleanly.
        let _ = app.tx.send(crate::state::AppEvent::QuickLookPdfPageLoaded {
            seq: ql_seq.saturating_sub(1),
            path: entries[0].path.clone(),
            page: 2,
            result: Box::new(Ok(make_pdf_page(2))),
        });
        app.poll_events(&ctx);
        if let Some(ModalState::QuickLook(ql)) = &app.modal {
            assert!(!ql.pdf_pages.contains_key(&2));
        }

        // Valid page loads populate the per-page texture cache and bound it at MAX_PDF_CACHED_PAGES.
        for p in 2..=15 {
            let _ = app.tx.send(crate::state::AppEvent::QuickLookPdfPageLoaded {
                seq: ql_seq,
                path: entries[0].path.clone(),
                page: p,
                result: Box::new(Ok(make_pdf_page(p))),
            });
        }
        app.poll_events(&ctx);
        if let Some(ModalState::QuickLook(ql)) = &app.modal {
            assert_eq!(
                ql.pdf_pages.len(),
                crate::state::QuickLookState::MAX_PDF_CACHED_PAGES
            );
            assert!(ql.pdf_pages.contains_key(&15));
            assert!(ql.pdf_pages.contains_key(&1));
            assert!(!ql.pdf_pages.contains_key(&14));
            assert_eq!(ql.pdf_current_page, 1);
        } else {
            panic!("expected QuickLook modal");
        }

        // PageDown / ] / + / - / 0 control PDF scrolling and zoom while keeping alpha.txt open.
        dispatch_key(&mut app, &ctx, vec![key_event(Key::PageDown, Modifiers::NONE)]);
        if let Some(ModalState::QuickLook(ql)) = &app.modal {
            assert_eq!(ql.path, entries[0].path);
            assert_eq!(ql.pdf_current_page, 2);
            assert_eq!(ql.pdf_scroll_to_page, Some(2));
        }
        dispatch_key(&mut app, &ctx, vec![Event::Text("+".into())]);
        if let Some(ModalState::QuickLook(ql)) = &app.modal {
            assert!(!ql.pdf_fit_width);
            assert!(ql.pdf_zoom_factor > 1.2);
        }
        dispatch_key(&mut app, &ctx, vec![Event::Text("0".into())]);
        if let Some(ModalState::QuickLook(ql)) = &app.modal {
            assert!(ql.pdf_fit_width);
            assert!((ql.pdf_zoom_factor - 1.0).abs() < f32::EPSILON);
        }

        // ArrowRight still steps Quick Look to the next file and resets PDF cache state.
        dispatch_key(&mut app, &ctx, vec![key_event(Key::ArrowRight, Modifiers::NONE)]);
        match &app.modal {
            Some(ModalState::QuickLook(ql)) => {
                assert_eq!(ql.path, entries[1].path);
                assert!(ql.pdf_pages.is_empty());
                assert_eq!(ql.pdf_current_page, 1);
            }
            _ => panic!("expected QuickLook modal"),
        }
    }
}
