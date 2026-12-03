mod file_ops;
mod inspect;
mod open_shell;
mod search;
mod settings;

use crate::{app::GlazaApp, state::ModalState, ui::theme_bridge::UiTheme};
use eframe::egui::{self, CornerRadius, Frame, Margin, Stroke, Vec2};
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
        ModalState::Settings { .. } | ModalState::QuickLook(..)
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
        .collapsible(false)
        .resizable(is_resizable(&modal))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(frame);

    if is_custom_chrome {
        win = win
            .title_bar(false)
            .default_size(Vec2::new(880.0, 600.0))
            .min_width(580.0)
            .min_height(380.0);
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
