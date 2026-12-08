mod commands;
mod events;
mod input;
mod preview_ctrl;
mod yazi_bridge;

pub(crate) use input::extract_combos_from_events;

use crate::{
    state::{
        AppEvent, ContextTarget, HistoryOp, ModalState, NavInputState, PreviewController,
        TaskRegistry, ToastMessage, WorkspaceState,
    },
    ui::{
        self,
        theme_bridge::{UiTheme, apply_to_egui, try_apply_font},
    },
};
use eframe::egui::{self, Ui};
use glaza_keymap::KeymapStore;
use glaza_platform::{DiscoveredFont, QuickLookHandle, discover_system_fonts, home_directory};
use glaza_quicklook::{QuickLookPalette, QuickLookSession};
use glaza_theme::ThemeManager;
use glaza_yazi::{Action, Client, Session};
use glaza_yazi_config::{GlazaConfig, YaziConfig};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

pub(crate) struct GlazaApp {
    pub(crate) runtime: Arc<tokio::runtime::Runtime>,
    pub(crate) op_lock: Arc<tokio::sync::Mutex<()>>,
    pub(crate) tx: Sender<AppEvent>,
    pub(crate) rx: Receiver<AppEvent>,
    pub(crate) session: Option<Session>,
    pub(crate) client: Option<Client>,
    pub(crate) system_quicklook: Arc<Mutex<Option<QuickLookHandle>>>,
    pub(crate) home_dir: Option<String>,
    pub(crate) cwd_file: Option<PathBuf>,
    pub(crate) yazi_base_config: YaziConfig,
    pub(crate) glaza_config: GlazaConfig,
    pub(crate) yazi_config: YaziConfig,

    pub(crate) workspace: WorkspaceState,
    pub(crate) nav_input: NavInputState,
    pub(crate) preview: PreviewController,
    pub(crate) quicklook: Option<QuickLookSession>,
    pub(crate) ql_palette: QuickLookPalette,

    pub(crate) keymap: KeymapStore,
    pub(crate) theme_mgr: ThemeManager,
    pub(crate) ui_theme: UiTheme,
    pub(crate) pending_keys: Vec<String>,

    pub(crate) tasks: TaskRegistry,
    pub(crate) modal: Option<ModalState>,
    pub(crate) context_target: Option<ContextTarget>,
    pub(crate) toast: Option<ToastMessage>,
    pub(crate) plugin_init_error: Option<String>,
    pub(crate) font_draft: String,
    pub(crate) font_error: Option<String>,
    pub(crate) system_fonts: Option<Vec<DiscoveredFont>>,
}

impl Drop for GlazaApp {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.system_quicklook.lock() {
            guard.take();
        }
        self.session.take();
    }
}

impl GlazaApp {
    pub(crate) fn new(
        cc: &eframe::CreationContext<'_>,
        runtime: Arc<tokio::runtime::Runtime>,
        start_dir: anyhow::Result<PathBuf>,
        cwd_file: Option<PathBuf>,
    ) -> Self {
        let yazi_base_config = YaziConfig::load_from_env();
        let glaza_config = GlazaConfig::load_from_env();
        let app = Self::from_loaded(
            &cc.egui_ctx,
            runtime.clone(),
            cwd_file,
            yazi_base_config,
            glaza_config,
        );
        let ctx_clone = cc.egui_ctx.clone();
        let tx_start = app.tx.clone();
        let cfg_for_session = app.yazi_config.clone();

        runtime.spawn(async move {
            let res = start_dir
                .and_then(|dir| Session::start_with_config(&dir, &cfg_for_session))
                .map_err(|e| format!("{e:#}"));
            let _ = tx_start.send(AppEvent::SessionStarted { result: res });
            ctx_clone.request_repaint();
        });

        app
    }

    pub(crate) fn from_loaded(
        ctx: &egui::Context,
        runtime: Arc<tokio::runtime::Runtime>,
        cwd_file: Option<PathBuf>,
        yazi_base_config: YaziConfig,
        glaza_config: GlazaConfig,
    ) -> Self {
        let yazi_config = yazi_base_config.merged_with_glaza(&glaza_config);
        glaza_platform::set_tool_overrides(&glaza_config.tools);

        let theme_mgr = ThemeManager::load_with_config(&glaza_config);
        apply_to_egui(&theme_mgr.theme, ctx, true);
        let ui_theme = UiTheme::from(&theme_mgr.theme);
        let ql_palette = QuickLookPalette::from(&theme_mgr.theme);

        let (stage_ratio, parent_ratio) = compute_workspace_ratios(yazi_config.mgr.ratio);
        let font_draft = glaza_config.ui.font_family.clone().unwrap_or_default();

        let (tx, rx) = mpsc::channel();
        let home_dir = home_directory();

        let keymap = KeymapStore::load(&yazi_base_config, &glaza_config);
        let mut preview = PreviewController::default();
        if let Some(show) = glaza_config.ui.show_preview {
            preview.show_preview = show;
        }
        if let Some(show_meta) = glaza_config.ui.show_metadata {
            preview.show_metadata = show_meta;
        }

        Self {
            runtime,
            op_lock: Arc::new(tokio::sync::Mutex::new(())),
            tx,
            rx,
            session: None,
            client: None,
            system_quicklook: Arc::new(Mutex::new(None)),
            home_dir,
            cwd_file,
            yazi_base_config,
            glaza_config,
            yazi_config,
            workspace: WorkspaceState::new(stage_ratio, parent_ratio),
            nav_input: NavInputState::default(),
            preview,
            quicklook: None,
            ql_palette,
            keymap,
            theme_mgr,
            ui_theme,
            pending_keys: Vec::new(),
            tasks: TaskRegistry::default(),
            modal: None,
            context_target: None,
            toast: None,
            plugin_init_error: None,
            font_draft,
            font_error: None,
            system_fonts: None,
        }
    }

    pub(crate) fn ensure_system_fonts(&mut self) -> &[DiscoveredFont] {
        self.system_fonts.get_or_insert_with(discover_system_fonts)
    }

    pub(crate) fn apply_validated_font(
        &mut self,
        spec: &str,
        ctx: &egui::Context,
    ) -> Result<(), String> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            self.glaza_config.ui.font_family = None;
            self.font_draft.clear();
            self.font_error = None;
            self.apply_ui_config(ctx, true);
            return Ok(());
        }
        try_apply_font(ctx, Some(trimmed)).inspect_err(|err| {
            self.font_error = Some(err.clone());
        })?;
        self.glaza_config.ui.font_family = Some(trimmed.to_owned());
        self.font_draft = trimmed.to_owned();
        self.font_error = None;
        self.apply_ui_config(ctx, false);
        Ok(())
    }

    pub(crate) fn show_toast(&mut self, text: impl Into<String>, is_error: bool) {
        let ttl = if is_error { 5 } else { 3 };
        self.toast = Some(ToastMessage {
            text: text.into(),
            is_error,
            expires: Instant::now() + Duration::from_secs(ttl),
        });
    }

    pub(crate) fn set_theme(&mut self, id: &str, ctx: &egui::Context) {
        self.theme_mgr.set_theme(id, &mut self.glaza_config);
        apply_to_egui(&self.theme_mgr.theme, ctx, false);
        self.ui_theme = UiTheme::from(&self.theme_mgr.theme);
        self.ql_palette = QuickLookPalette::from(&self.theme_mgr.theme);
    }

    pub(crate) fn reload_theme(&mut self, ctx: &egui::Context) {
        self.theme_mgr.reload(&self.glaza_config);
        self.font_draft = self.glaza_config.ui.font_family.clone().unwrap_or_default();
        self.font_error = None;
        apply_to_egui(&self.theme_mgr.theme, ctx, true);
        self.ui_theme = UiTheme::from(&self.theme_mgr.theme);
        self.ql_palette = QuickLookPalette::from(&self.theme_mgr.theme);
    }

    pub(crate) fn apply_ui_config(&mut self, ctx: &egui::Context, reload_font: bool) {
        self.glaza_config.save_config_toml();
        self.theme_mgr.reload(&self.glaza_config);
        apply_to_egui(&self.theme_mgr.theme, ctx, reload_font);
        self.ui_theme = UiTheme::from(&self.theme_mgr.theme);
        self.ql_palette = QuickLookPalette::from(&self.theme_mgr.theme);
    }

    pub(crate) fn apply_mgr_overlay_live(&mut self, ctx: &egui::Context) {
        self.glaza_config.save_config_toml();
        self.yazi_config = self.yazi_base_config.merged_with_glaza(&self.glaza_config);
        let (stage_ratio, parent_ratio) = compute_workspace_ratios(self.yazi_config.mgr.ratio);
        self.workspace.stage_ratio = stage_ratio;
        self.workspace.parent_ratio = parent_ratio;
        self.sync_live_yazi_prefs(ctx);
    }

    pub(crate) fn apply_yazi_toml_key_live(
        &mut self,
        section: &str,
        key: &str,
        value_toml: &str,
        ctx: &egui::Context,
    ) {
        if let Err(err) = self
            .yazi_base_config
            .upsert_yazi_toml_key(section, key, value_toml)
        {
            self.show_toast(err, true);
            return;
        }
        self.yazi_base_config = match &self.yazi_base_config.config_dir {
            Some(dir) => YaziConfig::load_from_dir(dir),
            None => YaziConfig::load_from_env(),
        };
        self.yazi_config = self.yazi_base_config.merged_with_glaza(&self.glaza_config);
        let (stage_ratio, parent_ratio) = compute_workspace_ratios(self.yazi_config.mgr.ratio);
        self.workspace.stage_ratio = stage_ratio;
        self.workspace.parent_ratio = parent_ratio;
        self.sync_live_yazi_prefs(ctx);
    }

    pub(crate) fn reload_all_configs(&mut self, ctx: &egui::Context) {
        self.yazi_base_config = match &self.yazi_base_config.config_dir {
            Some(dir) => YaziConfig::load_from_dir(dir),
            None => YaziConfig::load_from_env(),
        };
        self.glaza_config = match &self.glaza_config.config_dir {
            Some(dir) => GlazaConfig::load_from_dir(dir),
            None => GlazaConfig::load_from_env(),
        };
        self.yazi_config = self.yazi_base_config.merged_with_glaza(&self.glaza_config);
        glaza_platform::set_tool_overrides(&self.glaza_config.tools);
        self.keymap.reload(&self.yazi_base_config, &self.glaza_config);
        self.font_draft = self.glaza_config.ui.font_family.clone().unwrap_or_default();
        self.font_error = None;
        self.reload_theme(ctx);
        if let Some(show) = self.glaza_config.ui.show_preview {
            self.preview.show_preview = show;
        }
        if let Some(show_meta) = self.glaza_config.ui.show_metadata {
            self.preview.show_metadata = show_meta;
        }
        let (stage_ratio, parent_ratio) = compute_workspace_ratios(self.yazi_config.mgr.ratio);
        self.workspace.stage_ratio = stage_ratio;
        self.workspace.parent_ratio = parent_ratio;
        self.sync_live_yazi_prefs(ctx);
    }

    pub(crate) fn restart_yazi_session(&mut self, ctx: &egui::Context) {
        let cwd = self
            .workspace
            .active_pane()
            .snapshot
            .as_ref()
            .map(|s| PathBuf::from(&s.cwd))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from(glaza_platform::default_root_dir()));
        self.client = None;
        self.session = None;
        self.plugin_init_error = None;
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let cfg = self.yazi_config.clone();
        self.runtime.spawn(async move {
            let res = Session::start_with_config(&cwd, &cfg).map_err(|e| format!("{e:#}"));
            let _ = tx.send(AppEvent::SessionStarted { result: res });
            ctx_clone.request_repaint();
        });
    }

    fn sync_live_yazi_prefs(&self, ctx: &egui::Context) {
        let Some((client, switch_to)) = self.ensure_tab_prefix(self.workspace.active_pane) else {
            return;
        };
        let pane_id = self.workspace.active_pane;
        let nav_seq = self.workspace.panes[pane_id].nav_seq;
        let hidden_mode = if self.yazi_config.mgr.show_hidden {
            "show".to_owned()
        } else {
            "hide".to_owned()
        };
        let sort_by = self.yazi_config.mgr.sort_by.clone();
        let sort_reverse = self.yazi_config.mgr.sort_reverse;
        let dir_first = self.yazi_config.mgr.sort_dir_first;
        let linemode = self.yazi_config.mgr.linemode.clone();

        self.spawn_yazi(pane_id, nav_seq, HistoryOp::None, ctx, async move {
            if let Some(tab) = switch_to {
                client.dispatch(Action::TabSwitch { index: tab }).await?;
            }
            let _ = client
                .dispatch(Action::Hidden {
                    mode: Some(hidden_mode),
                })
                .await;
            let _ = client.dispatch(Action::Linemode { mode: linemode }).await;
            client
                .dispatch(Action::Sort {
                    by: sort_by,
                    reverse: sort_reverse,
                    dir_first,
                })
                .await
        });
    }

    pub(crate) fn expand_home_path(&self, raw: &str) -> String {
        let trimmed = raw.trim();
        if trimmed == "~" {
            self.home_dir
                .clone()
                .unwrap_or_else(glaza_platform::default_root_dir)
        } else if let Some(rest) = trimmed
            .strip_prefix("~/")
            .or_else(|| trimmed.strip_prefix("~\\"))
        {
            match &self.home_dir {
                Some(h) => PathBuf::from(h).join(rest).to_string_lossy().into_owned(),
                None => trimmed.to_owned(),
            }
        } else {
            trimmed.to_owned()
        }
    }

    pub(crate) fn quit_app(&mut self, write_cwd_file: bool, ctx: &egui::Context) {
        if write_cwd_file
            && let Some(cwd_path) = &self.cwd_file
            && let Some(cwd) = self.workspace.active_pane().snapshot.as_ref().map(|s| s.cwd.as_str())
        {
            let _ = fs::write(cwd_path, cwd);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

fn compute_workspace_ratios(ratio: [u16; 3]) -> (f32, f32) {
    let [r0, r1, r2] = ratio;
    let total_r = (r0 as f32 + r1 as f32 + r2 as f32).max(1.0);
    let stage_r = (r0 as f32 + r1 as f32).max(1.0);
    let stage_ratio = (stage_r / total_r).clamp(0.28, 0.78);
    let parent_ratio = (r0 as f32 / stage_r).clamp(0.15, 0.55);
    (stage_ratio, parent_ratio)
}

impl eframe::App for GlazaApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_events(&ctx);
        self.handle_keyboard(&ctx);
        ui::topbar::draw_topbar(self, ui);
        ui::toolbar::draw_toolbar(self, ui);
        ui::statusbar::draw_statusbar(self, ui);
        ui::workspace::draw_workspace(self, ui);
        ui::context_menu::draw_context_menu(self, &ctx);
        ui::which_key::draw_which_popup(self, &ctx);
        ui::modals::draw_modals(self, &ctx);
        self.draw_quicklook(&ctx);
    }
}
