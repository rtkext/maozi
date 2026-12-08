//! Standalone `glaza-ql` binary — independent Quick Look viewer & quick text editor.

use eframe::egui::{self, CentralPanel, Frame, Key};
use glaza_quicklook::{
    QuickLookConfig, QuickLookEntry, QuickLookNav, QuickLookOutput, QuickLookPalette,
    QuickLookSession, apply_monospace_font, compute_target_viewport_size, process_quicklook_input,
};
use glaza_theme::ThemeManager;
use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::Arc,
};

struct StandaloneQuickLookApp {
    entries: Vec<QuickLookEntry>,
    index: usize,
    cfg: QuickLookConfig,
    palette: QuickLookPalette,
    session: QuickLookSession,
    initialized: bool,
    last_window_applied: Option<egui::Vec2>,
}

impl StandaloneQuickLookApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        runtime: Arc<tokio::runtime::Runtime>,
        entries: Vec<QuickLookEntry>,
        index: usize,
    ) -> Self {
        let theme_mgr = ThemeManager::load();
        let palette = QuickLookPalette::from(&theme_mgr.theme);
        let _ = apply_monospace_font(&cc.egui_ctx, None);
        let cfg = QuickLookConfig::default();
        let initial = entries[index].clone();
        let session = QuickLookSession::new(runtime, &initial);
        Self {
            entries,
            index,
            cfg,
            palette,
            session,
            initialized: false,
            last_window_applied: None,
        }
    }

    fn step(&mut self, delta: isize, ctx: &egui::Context) {
        if self.entries.is_empty() {
            return;
        }
        let target = self.index as isize + delta;
        if target < 0 || target as usize >= self.entries.len() {
            return;
        }
        self.index = target as usize;
        let entry = self.entries[self.index].clone();
        self.session.load_entry(&entry, self.cfg, None, ctx);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "Quick Look — {}",
            entry.name
        )));
    }
}

impl eframe::App for StandaloneQuickLookApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.initialized {
            self.initialized = true;
            let entry = self.entries[self.index].clone();
            self.session.load_entry(&entry, self.cfg, None, &ctx);
        }

        self.session.poll(&ctx);

        if ctx.input(|i| i.viewport().close_requested()) {
            if self.session.state.is_dirty() && !self.session.state.confirm_discard {
                self.session.state.confirm_discard = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            } else {
                self.session.cancel_loads();
            }
        }

        if self.session.state.auto_size_pending && !self.session.state.loading {
            self.session.state.auto_size_pending = false;
            let target = compute_target_viewport_size(
                &self.session.state.data,
                ctx.input(|i| i.viewport().monitor_size),
                ctx.pixels_per_point(),
            );
            if self.last_window_applied != Some(target) {
                self.last_window_applied = Some(target);
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(target));
            }
        }

        let key_res = process_quicklook_input(&mut self.session.state, &ctx, &[]);
        let mut output = QuickLookOutput::default();
        if key_res.close || ctx.input(|i| i.key_pressed(Key::Q) && (i.modifiers.command || i.modifiers.ctrl)) {
            output.close = true;
        }
        if key_res.save
            && let Ok(saved) = self.session.state.save_text()
        {
            output.saved_path = Some(saved);
        }
        if key_res.step_file != 0 {
            output.step_file = key_res.step_file;
        }

        let nav = QuickLookNav {
            has_prev: self.index > 0,
            has_next: self.index + 1 < self.entries.len(),
        };

        CentralPanel::default()
            .frame(Frame::NONE.fill(self.palette.bg))
            .show(ui, |ui| {
                self.session.draw_contents(
                    ui,
                    &ctx,
                    &self.palette,
                    nav,
                    self.cfg,
                    &mut output,
                );
            });

        if output.close && self.session.request_close() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if output.step_file != 0 {
            self.step(output.step_file, &ctx);
        }
    }
}

fn entry_from_path(path: &Path) -> Option<QuickLookEntry> {
    let meta = fs::metadata(path).ok()?;
    let abs = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let name = abs
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_owned)
        .unwrap_or_else(|| abs.to_string_lossy().into_owned());
    Some(QuickLookEntry {
        path: abs.to_string_lossy().into_owned(),
        name,
        size: meta.len(),
        mtime: None,
    })
}

fn collect_cli_entries() -> (Vec<QuickLookEntry>, usize) {
    let args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    if args.is_empty() {
        eprintln!("Usage: glaza-ql <file> [<file2> ...]");
        std::process::exit(2);
    }

    if args.len() > 1 {
        let list: Vec<QuickLookEntry> = args.iter().filter_map(|p| entry_from_path(p)).collect();
        return (list, 0);
    }

    let target = &args[0];
    let target_abs = fs::canonicalize(target).unwrap_or_else(|_| target.clone());
    if let Some(parent) = target_abs.parent()
        && let Ok(rd) = fs::read_dir(parent)
    {
        let mut siblings: Vec<QuickLookEntry> = rd
            .filter_map(|res| res.ok())
            .filter_map(|de| entry_from_path(&de.path()))
            .filter(|e| !e.name.starts_with('.'))
            .collect();
        siblings.sort_by_key(|a| a.name.to_lowercase());
        let target_str = target_abs.to_string_lossy();
        if let Some(pos) = siblings.iter().position(|e| e.path == target_str.as_ref()) {
            return (siblings, pos);
        }
    }

    let single = entry_from_path(&target_abs).into_iter().collect();
    (single, 0)
}

fn main() -> eframe::Result<()> {
    let (entries, index) = collect_cli_entries();
    if entries.is_empty() {
        eprintln!("glaza-ql: no readable file provided");
        std::process::exit(1);
    }
    let title = format!("Quick Look — {}", entries[index].name);
    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime"),
    );

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([920.0, 680.0])
            .with_min_inner_size([560.0, 380.0]),
        ..Default::default()
    };

    eframe::run_native(
        &title,
        options,
        Box::new(move |cc| Ok(Box::new(StandaloneQuickLookApp::new(cc, runtime, entries, index)))),
    )
}
