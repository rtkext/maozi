mod file_ops;
mod inspect;
mod open_shell;
mod search;
mod settings;

use crate::{app::GlazaApp, state::ModalState, ui::theme_bridge::UiTheme, ui::widgets::draw_pill};
use eframe::egui::{
    self, Align, CornerRadius, Frame, Layout, Margin, Pos2, RichText, Stroke, Ui, Vec2,
};
use glaza_yazi::Entry;

/// Shared modal rendering context passed to modal section handlers.
pub(super) struct ModalCtx<'a> {
    pub app: &'a mut GlazaApp,
    pub ctx: &'a egui::Context,
    pub theme: &'a UiTheme,
    pub pane_id: usize,
    pub close_win: &'a mut bool,
    pub open_with_entry: &'a mut Option<Entry>,
}

/// Renders the currently active modal dialog window, if any.
pub(crate) fn draw_modals(app: &mut GlazaApp, ctx: &egui::Context) {
    let Some(mut modal) = app.modal.take() else {
        return;
    };
    let t = app.ui_theme.clone();
    let mut keep_open = true;
    let mut close_win = false;
    let mut open_with_entry: Option<Entry> = None;
    let pane_id = app.workspace.active_pane;

    let title = modal_title(&modal);
    let is_custom_chrome = matches!(
        modal,
        ModalState::Settings { .. }
            | ModalState::QuickLook(..)
            | ModalState::Find { .. }
            | ModalState::Search { .. }
            | ModalState::Zoxide { .. }
            | ModalState::Fzf { .. }
            | ModalState::Shell { .. }
    );

    let base_frame = Frame::window(&ctx.style_of(if t.is_light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    }));
    let frame = if is_custom_chrome {
        base_frame
            .fill(t.bg)
            .stroke(Stroke::new(1.0, t.border_strong))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::ZERO)
    } else {
        base_frame
            .fill(t.elevated_bg)
            .stroke(Stroke::new(1.0, t.border_strong))
    };

    let mut win = egui::Window::new(title)
        .id(egui::Id::unique(modal_window_id(&modal)))
        .collapsible(false)
        .movable(true)
        .resizable(is_resizable(&modal))
        .default_pos(default_modal_pos(ctx, &modal))
        .frame(frame);

    if is_custom_chrome {
        win = win.title_bar(false);
        if matches!(modal, ModalState::Settings { .. } | ModalState::QuickLook(..)) {
            win = win
                .default_size(Vec2::new(880.0, 600.0))
                .min_width(580.0)
                .min_height(380.0);
        } else if matches!(modal, ModalState::Find { .. }) {
            win = win
                .default_width(480.0)
                .min_width(380.0);
        } else {
            win = win.default_width(680.0).min_width(460.0);
        }
    } else {
        win = win.default_width(modal_default_width(&modal));
    }

    win.open(&mut keep_open).show(ctx, |ui| {
        let mut mc = ModalCtx {
            app,
            ctx,
            theme: &t,
            pane_id,
            close_win: &mut close_win,
            open_with_entry: &mut open_with_entry,
        };
        match &mut modal {
            ModalState::Create {
                input,
                focus_requested,
            } => file_ops::draw_create(&mut mc, ui, input, focus_requested),
            ModalState::Rename {
                from,
                orig_name,
                is_dir,
                input,
                focus_requested,
            } => file_ops::draw_rename(&mut mc, ui, from, orig_name, *is_dir, input, focus_requested),
            ModalState::BulkRename {
                items,
                focus_requested,
            } => file_ops::draw_bulk_rename(&mut mc, ui, items, focus_requested),
            ModalState::DeletePermanent { targets } => {
                file_ops::draw_delete_permanent(&mut mc, ui, targets);
            }
            ModalState::OverwritePaste {
                conflicts,
                copy_to_other_pane,
                dst_pane,
            } => file_ops::draw_overwrite_paste(
                &mut mc,
                ui,
                conflicts,
                *copy_to_other_pane,
                *dst_pane,
            ),
            ModalState::Find {
                query,
                previous,
                focus_requested,
            } => search::draw_find(&mut mc, ui, query, *previous, focus_requested),
            ModalState::OpenWith {
                path,
                openers,
                apps,
                custom_cmd,
                focus_requested,
                ..
            } => open_shell::draw_open_with(&mut mc, ui, path, openers, apps, custom_cmd, focus_requested),
            ModalState::Shell {
                cmd,
                interactive,
                running,
                exit_code,
                output,
                focus_requested,
            } => open_shell::draw_shell(
                &mut mc,
                ui,
                cmd,
                *interactive,
                running,
                exit_code,
                output,
                focus_requested,
            ),
            ModalState::Zoxide {
                filter,
                entries,
                loading,
                error,
                selected_idx,
                focus_requested,
            } => search::draw_zoxide(
                &mut mc,
                ui,
                filter,
                entries,
                *loading,
                error.as_deref(),
                selected_idx,
                focus_requested,
            ),
            ModalState::Fzf {
                query,
                entries,
                loading,
                error,
                selected_idx,
                focus_requested,
            } => search::draw_fzf(
                &mut mc,
                ui,
                query,
                entries,
                *loading,
                error.as_deref(),
                selected_idx,
                focus_requested,
            ),
            ModalState::Spot(inner) => {
                inspect::draw_spot(&mut mc, ui, inner);
            }
            ModalState::Tasks => inspect::draw_tasks(&mut mc, ui),
            ModalState::Search {
                query,
                mode,
                searching,
                results,
                error,
                seq,
                focus_requested,
            } => search::draw_search(
                &mut mc,
                ui,
                query,
                mode,
                searching,
                results,
                error,
                seq,
                focus_requested,
            ),
            ModalState::Settings {
                tab,
                filter,
                capturing,
                recorded,
                editor,
                plugin_args,
                write_to_yazi,
                custom_rule,
            } => settings::draw_settings(
                &mut mc,
                ui,
                tab,
                filter,
                capturing,
                recorded,
                editor,
                plugin_args,
                write_to_yazi,
                custom_rule,
            ),
            ModalState::QuickLook(ql) => {
                inspect::draw_quick_look(&mut mc, ui, ql);
            }
        }
    });

    if let Some(entry) = open_with_entry {
        app.open_with_modal(&entry);
    } else if keep_open && !close_win {
        app.modal = Some(modal);
    }
}

/// Shared terminal-styled modal chrome (titlebar + padded body + status bar) matching Settings & Quick Look.
pub(super) fn draw_terminal_modal_chrome(
    mc: &mut ModalCtx<'_>,
    ui: &mut Ui,
    badge: &str,
    title: &str,
    subtitle: &str,
    status_hint: &str,
    body: impl FnOnce(&mut ModalCtx<'_>, &mut Ui),
) {
    let t = mc.theme.clone();
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let total_w = ui.available_width().max(360.0);

    ui.vertical(|ui| {
        let hdr_resp = Frame::new()
            .fill(t.toolbar_bg)
            .corner_radius(CornerRadius {
                nw: 10,
                ne: 10,
                sw: 0,
                se: 0,
            })
            .inner_margin(Margin::symmetric(12, 7))
            .show(ui, |ui| {
                ui.set_width((total_w - 24.0).max(200.0));
                // Titlebar text must not hijack window drag for text selection.
                ui.style_mut().interaction.selectable_labels = false;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    draw_pill(ui, badge, t.elevated_bg, t.accent);
                    ui.label(
                        RichText::new(title)
                            .monospace()
                            .size(12.0)
                            .strong()
                            .color(t.text_bright),
                    );
                    if !subtitle.is_empty() {
                        ui.label(
                            RichText::new(subtitle)
                                .monospace()
                                .size(11.0)
                                .color(t.text_muted),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("×").monospace().size(13.0).color(t.text_dim),
                                )
                                .fill(t.elevated_bg)
                                .stroke(Stroke::new(1.0, t.border))
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .on_hover_text("Close (Esc)")
                            .clicked()
                        {
                            *mc.close_win = true;
                        }
                        Frame::new()
                            .fill(t.elevated_bg)
                            .stroke(Stroke::new(1.0, t.border))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(6, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("Esc")
                                        .monospace()
                                        .size(10.5)
                                        .color(t.text_muted),
                                );
                            });
                    });
                });
            });
        let hrect = hdr_resp.response.rect;
        ui.painter().line_segment(
            [
                Pos2::new(hrect.left(), hrect.bottom()),
                Pos2::new(hrect.right(), hrect.bottom()),
            ],
            Stroke::new(1.0, t.border),
        );

        Frame::new()
            .fill(t.bg)
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width((total_w - 28.0).max(200.0));
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                body(mc, ui);
            });

        let st_resp = Frame::new()
            .fill(t.panel_bg)
            .corner_radius(CornerRadius {
                nw: 0,
                ne: 0,
                sw: 10,
                se: 10,
            })
            .inner_margin(Margin::symmetric(12, 4))
            .show(ui, |ui| {
                ui.set_width((total_w - 24.0).max(200.0));
                // Titlebar text must not hijack window drag for text selection.
                ui.style_mut().interaction.selectable_labels = false;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    draw_pill(ui, "YAZI", t.mode_normal_bg, t.mode_normal_fg);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(status_hint)
                                .monospace()
                                .size(10.5)
                                .color(t.text_muted),
                        );
                    });
                });
            });
        let srect = st_resp.response.rect;
        ui.painter().line_segment(
            [
                Pos2::new(srect.left(), srect.top()),
                Pos2::new(srect.right(), srect.top()),
            ],
            Stroke::new(1.0, t.border),
        );
    });
}

fn modal_window_id(modal: &ModalState) -> &'static str {
    match modal {
        ModalState::Create { .. } => "modal_create",
        ModalState::Rename { .. } => "modal_rename",
        ModalState::BulkRename { .. } => "modal_bulk_rename",
        ModalState::DeletePermanent { .. } => "modal_delete_permanent",
        ModalState::OverwritePaste { .. } => "modal_overwrite_paste",
        ModalState::Find { .. } => "modal_find",
        ModalState::OpenWith { .. } => "modal_open_with",
        ModalState::Shell { .. } => "modal_shell",
        ModalState::Zoxide { .. } => "modal_zoxide",
        ModalState::Fzf { .. } => "modal_fzf",
        ModalState::Spot(..) => "modal_spot",
        ModalState::Tasks => "modal_tasks",
        ModalState::Search { .. } => "modal_search",
        ModalState::Settings { .. } => "modal_settings",
        ModalState::QuickLook(..) => "modal_quick_look",
    }
}

fn default_modal_pos(ctx: &egui::Context, modal: &ModalState) -> Pos2 {
    let vp = ctx.content_rect();
    let est = if matches!(modal, ModalState::Settings { .. } | ModalState::QuickLook(..)) {
        Vec2::new(880.0, 600.0)
    } else if matches!(
        modal,
        ModalState::Search { .. }
            | ModalState::Zoxide { .. }
            | ModalState::Fzf { .. }
            | ModalState::Shell { .. }
    ) {
        Vec2::new(680.0, 440.0)
    } else {
        Vec2::new(
            modal_default_width(modal),
            if is_resizable(modal) { 420.0 } else { 180.0 },
        )
    };
    Pos2::new(
        (vp.center().x - est.x * 0.5).max(vp.left() + 16.0),
        (vp.center().y - est.y * 0.5).max(vp.top() + 16.0),
    )
}

fn modal_title(modal: &ModalState) -> String {
    match modal {
        ModalState::Create { .. } => "Create File or Folder".to_owned(),
        ModalState::Rename { orig_name, .. } => format!("Rename \"{orig_name}\""),
        ModalState::BulkRename { items, .. } => format!("Bulk Rename ({} files)", items.len()),
        ModalState::DeletePermanent { .. } => "Delete Permanently".to_owned(),
        ModalState::OverwritePaste { .. } => "Overwrite Existing Files?".to_owned(),
        ModalState::Find { previous, .. } => {
            if *previous {
                "Find Backward (?)".to_owned()
            } else {
                "Find Forward (/)".to_owned()
            }
        }
        ModalState::OpenWith { name, .. } => format!("Open \"{name}\" With…"),
        ModalState::Shell { interactive, .. } => {
            if *interactive {
                "Shell (Interactive / Blocking)".to_owned()
            } else {
                "Shell (Background)".to_owned()
            }
        }
        ModalState::Zoxide { .. } => "Zoxide Jump (z)".to_owned(),
        ModalState::Fzf { .. } => "Fuzzy File Finder (Z)".to_owned(),
        ModalState::Spot(inner) => format!("Spot — {}", inner.entry.name),
        ModalState::Tasks => "Background Tasks (w)".to_owned(),
        ModalState::Search { .. } => "Deep Search".to_owned(),
        ModalState::Settings { .. } => "glaza config".to_owned(),
        ModalState::QuickLook(ql) => format!("Quick Look — {}", ql.name),
    }
}

fn is_resizable(modal: &ModalState) -> bool {
    matches!(
        modal,
        ModalState::Settings { .. }
            | ModalState::Search { .. }
            | ModalState::QuickLook(..)
            | ModalState::BulkRename { .. }
            | ModalState::Shell { .. }
            | ModalState::Zoxide { .. }
            | ModalState::Fzf { .. }
            | ModalState::Tasks
    )
}

fn modal_default_width(modal: &ModalState) -> f32 {
    if matches!(modal, ModalState::Settings { .. } | ModalState::QuickLook(..)) {
        860.0
    } else if matches!(
        modal,
        ModalState::Search { .. }
            | ModalState::Shell { .. }
            | ModalState::Zoxide { .. }
            | ModalState::Fzf { .. }
            | ModalState::BulkRename { .. }
            | ModalState::Tasks
    ) {
        620.0
    } else {
        460.0
    }
}

#[cfg(test)]
mod tests {
    use super::draw_modals;
    use crate::{
        app::GlazaApp,
        state::{CustomRuleDraft, ModalState, QuickLookState, SettingsTab},
    };
    use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
    use glaza_preview::PreviewData;
    use glaza_yazi::Entry;
    use glaza_yazi_config::{GlazaConfig, YaziConfig};
    use std::sync::Arc;

    fn test_app(ctx: &egui::Context) -> GlazaApp {
        let runtime = Arc::new(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
        );
        GlazaApp::from_loaded(
            ctx,
            runtime,
            None,
            YaziConfig::default(),
            GlazaConfig::default(),
        )
    }

    fn run_frame(app: &mut GlazaApp, ctx: &egui::Context, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 900.0))),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            draw_modals(app, ui.ctx());
        });
        out.textures_delta.clear();
    }

    fn window_rect(ctx: &egui::Context, id: &str) -> Rect {
        ctx.memory(|m| {
            m.area_rect(egui::Id::unique(id))
                .expect("modal area rect should exist")
        })
    }

    fn drag_header(app: &mut GlazaApp, ctx: &egui::Context, id: &str, dx: f32, dy: f32) -> (Pos2, Pos2) {
        let initial = window_rect(ctx, id);
        let grab = Pos2::new(initial.center().x, initial.top() + 14.0);
        let target = Pos2::new(grab.x + dx, grab.y + dy);

        run_frame(app, ctx, vec![Event::PointerMoved(grab)]);
        run_frame(
            app,
            ctx,
            vec![Event::PointerButton {
                pos: grab,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
        );
        run_frame(app, ctx, vec![Event::PointerMoved(target)]);
        run_frame(
            app,
            ctx,
            vec![Event::PointerButton {
                pos: target,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        run_frame(app, ctx, Vec::new());
        let moved = window_rect(ctx, id);
        (initial.min, moved.min)
    }

    #[test]
    fn settings_and_quick_look_and_standard_modals_are_movable_by_dragging() {
        let ctx = egui::Context::default();
        let mut app = test_app(&ctx);

        // 1. Standard built-in titlebar modal (Tasks)
        app.modal = Some(ModalState::Tasks);
        run_frame(&mut app, &ctx, Vec::new());
        let (t_before, t_after) = drag_header(&mut app, &ctx, "modal_tasks", 60.0, 35.0);
        assert!(
            (t_after.x - t_before.x - 60.0).abs() < 2.0
                && (t_after.y - t_before.y - 35.0).abs() < 2.0,
            "Standard modal did not move cleanly: before={t_before:?} after={t_after:?}"
        );

        // 2. Settings modal
        app.modal = Some(ModalState::Settings {
            tab: SettingsTab::General,
            filter: String::new(),
            capturing: None,
            recorded: Vec::new(),
            editor: None,
            plugin_args: String::new(),
            write_to_yazi: false,
            custom_rule: CustomRuleDraft::default(),
        });
        run_frame(&mut app, &ctx, Vec::new());
        let (s_before, s_after) = drag_header(&mut app, &ctx, "modal_settings", 90.0, 50.0);
        assert!(
            (s_after.x - s_before.x - 90.0).abs() < 2.0
                && (s_after.y - s_before.y - 50.0).abs() < 2.0,
            "Settings modal did not move cleanly: before={s_before:?} after={s_after:?}"
        );

        // 3. Quick Look modal (and switching files preserves dragged position)
        let entry_a = Entry {
            name: "alpha.txt".to_owned(),
            path: "/tmp/alpha.txt".to_owned(),
            dir: false,
            hidden: false,
            link: false,
            link_to: None,
            exec: false,
            size: 12,
            mtime: None,
            btime: None,
            perm: None,
            owner: None,
            badge: None,
        };
        let mut ql = QuickLookState::new_loading(&entry_a);
        ql.apply_preview(
            Arc::new(PreviewData::Text {
                language: "text".to_owned(),
                content: "hello".to_owned(),
                lines: 1,
                total_bytes: 5,
                truncated: false,
            }),
            None,
            5,
        );
        app.modal = Some(ModalState::QuickLook(Box::new(ql)));
        run_frame(&mut app, &ctx, Vec::new());
        let (q_before, q_after) = drag_header(&mut app, &ctx, "modal_quick_look", -80.0, 45.0);
        assert!(
            (q_after.x - q_before.x + 80.0).abs() < 2.0
                && (q_after.y - q_before.y - 45.0).abs() < 2.0,
            "Quick Look modal did not move cleanly: before={q_before:?} after={q_after:?}"
        );

        if let Some(ModalState::QuickLook(ql_mut)) = &mut app.modal {
            ql_mut.name = "beta.txt".to_owned();
            ql_mut.path = "/tmp/beta.txt".to_owned();
        }
        run_frame(&mut app, &ctx, Vec::new());
        // 4. Terminal-styled Shell & Search modals
        app.modal = Some(ModalState::Shell {
            cmd: "ls -la".to_owned(),
            interactive: true,
            running: false,
            exit_code: Some(0),
            output: Some("ok".to_owned()),
            focus_requested: false,
        });
        run_frame(&mut app, &ctx, Vec::new());
        let (sh_before, sh_after) = drag_header(&mut app, &ctx, "modal_shell", -40.0, 25.0);
        assert!(
            (sh_after.x - sh_before.x + 40.0).abs() < 2.0
                && (sh_after.y - sh_before.y - 25.0).abs() < 2.0,
            "Shell modal did not move cleanly: before={sh_before:?} after={sh_after:?}"
        );

        app.modal = Some(ModalState::Search {
            query: "main".to_owned(),
            mode: crate::state::SearchMode::Name,
            searching: false,
            results: Vec::new(),
            error: None,
            seq: 0,
            focus_requested: false,
        });
        run_frame(&mut app, &ctx, Vec::new());
        let (sr_before, sr_after) = drag_header(&mut app, &ctx, "modal_search", 50.0, 30.0);
        assert!(
            (sr_after.x - sr_before.x - 50.0).abs() < 2.0
                && (sr_after.y - sr_before.y - 30.0).abs() < 2.0,
            "Search modal did not move cleanly: before={:?} after={:?}",
            window_rect(&ctx, "modal_search"),
            sr_after
        );
    }
}
