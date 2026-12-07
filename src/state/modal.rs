use eframe::egui::{Pos2, TextureHandle, Vec2};
use glaza_keymap::ActionId;
use glaza_preview::{FileMetadata, PreviewData, SearchResult};
use glaza_yazi::Entry;
use glaza_yazi_config::OpenerRule;
use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::Instant,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchMode {
    Name,
    Content,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    General,
    Appearance,
    Keybindings,
    Plugins,
    ConfigFiles,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct CustomRuleDraft {
    pub key: String,
    pub run: String,
    pub desc: String,
}

#[derive(Debug, Clone)]
pub(crate) struct QuickLookZoom {
    pub fit: bool,
    pub scale: f32,
    pub last_fit_scale: f32,
}

impl Default for QuickLookZoom {
    fn default() -> Self {
        Self {
            fit: true,
            scale: 1.0,
            last_fit_scale: 1.0,
        }
    }
}

impl QuickLookZoom {
    pub(crate) const MIN_SCALE: f32 = 0.10;
    pub(crate) const MAX_SCALE: f32 = 8.0;

    /// Returns `(effective_scale, fit_scale)` for an image of `orig_w x orig_h` inside `avail`.
    pub(crate) fn compute_scales(&mut self, orig_w: usize, orig_h: usize, avail: Vec2) -> (f32, f32) {
        let fit_scale = if orig_w > 0 && orig_h > 0 && avail.x > 16.0 && avail.y > 16.0 {
            (avail.x / orig_w as f32)
                .min(avail.y / orig_h as f32)
                .clamp(Self::MIN_SCALE, 1.0)
        } else {
            1.0
        };
        self.last_fit_scale = fit_scale;
        let effective = if self.fit { fit_scale } else { self.scale };
        (effective, fit_scale)
    }

    /// Zooms in by 25%, leaving `Fit` mode if currently active.
    pub(crate) fn step_in(&mut self) {
        let base = if self.fit { self.last_fit_scale } else { self.scale };
        self.fit = false;
        self.scale = (base * 1.25).clamp(Self::MIN_SCALE, Self::MAX_SCALE);
    }

    /// Zooms out by 25%, leaving `Fit` mode if currently active.
    pub(crate) fn step_out(&mut self) {
        let base = if self.fit { self.last_fit_scale } else { self.scale };
        self.fit = false;
        self.scale = (base / 1.25).clamp(Self::MIN_SCALE, Self::MAX_SCALE);
    }

    /// Resets image scaling back to fit-to-window mode.
    pub(crate) fn reset_fit(&mut self) {
        self.fit = true;
        self.scale = self.last_fit_scale;
    }

    /// Sets explicit 100% (1:1 pixel) zoom.
    pub(crate) fn set_actual_size(&mut self) {
        self.fit = false;
        self.scale = 1.0;
    }
}

pub(crate) struct QuickLookState {
    pub seq: u64,
    pub path: String,
    pub name: String,
    pub total_bytes: u64,
    pub data: Arc<PreviewData>,
    pub texture: Option<TextureHandle>,
    pub text_buffer: Option<String>,
    pub text_original: String,
    pub text_truncated: bool,
    pub save_error: Option<String>,
    pub save_flash_until: Option<Instant>,
    pub confirm_discard: bool,
    pub zoom: QuickLookZoom,
    pub loading: bool,
    pub pdf_pages: BTreeMap<usize, TextureHandle>,
    pub pdf_pending: HashSet<usize>,
    pub pdf_current_page: usize,
    pub pdf_scroll_to_page: Option<usize>,
    pub pdf_fit_width: bool,
    pub pdf_zoom_factor: f32,
}

impl QuickLookState {
    pub(crate) fn new_loading(entry: &Entry) -> Self {
        Self::new_loading_with_seq(entry, 0)
    }

    pub(crate) fn new_loading_with_seq(entry: &Entry, seq: u64) -> Self {
        Self {
            seq,
            path: entry.path.clone(),
            name: entry.name.clone(),
            total_bytes: entry.size,
            data: Arc::new(PreviewData::Empty {
                message: "Loading Quick Look…".to_owned(),
            }),
            texture: None,
            text_buffer: None,
            text_original: String::new(),
            text_truncated: false,
            save_error: None,
            save_flash_until: None,
            confirm_discard: false,
            zoom: QuickLookZoom::default(),
            loading: true,
            pdf_pages: BTreeMap::new(),
            pdf_pending: HashSet::new(),
            pdf_current_page: 1,
            pdf_scroll_to_page: None,
            pdf_fit_width: true,
            pdf_zoom_factor: 1.0,
        }
    }

    pub(crate) fn apply_preview(
        &mut self,
        data: Arc<PreviewData>,
        texture: Option<TextureHandle>,
        fallback_bytes: u64,
    ) {
        self.apply_preview_inner(data, texture, fallback_bytes, true);
    }

    pub(crate) fn apply_preview_preserving_zoom(
        &mut self,
        data: Arc<PreviewData>,
        texture: Option<TextureHandle>,
        fallback_bytes: u64,
    ) {
        self.apply_preview_inner(data, texture, fallback_bytes, false);
    }

    fn apply_preview_inner(
        &mut self,
        data: Arc<PreviewData>,
        texture: Option<TextureHandle>,
        fallback_bytes: u64,
        reset_zoom: bool,
    ) {
        self.total_bytes = match data.as_ref() {
            PreviewData::Text { total_bytes, .. }
            | PreviewData::Image { total_bytes, .. }
            | PreviewData::Video { total_bytes, .. }
            | PreviewData::Pdf { total_bytes, .. }
            | PreviewData::Document { total_bytes, .. }
            | PreviewData::Archive { total_bytes, .. }
            | PreviewData::Binary { total_bytes, .. }
            | PreviewData::Plugin { total_bytes, .. } => *total_bytes,
            PreviewData::Directory { .. }
            | PreviewData::Empty { .. }
            | PreviewData::Cancelled => fallback_bytes,
        };
        match data.as_ref() {
            PreviewData::Text {
                content, truncated, ..
            } => {
                self.text_truncated = *truncated;
                self.text_original = content.clone();
                self.text_buffer = (!*truncated).then(|| content.clone());
            }
            _ => {
                self.text_truncated = false;
                self.text_original.clear();
                self.text_buffer = None;
            }
        }
        self.texture = texture.clone();
        self.data = data;
        self.save_error = None;
        self.save_flash_until = None;
        self.confirm_discard = false;
        if reset_zoom {
            self.zoom = QuickLookZoom::default();
            self.pdf_pages.clear();
            self.pdf_pending.clear();
            self.pdf_current_page = 1;
            self.pdf_scroll_to_page = None;
            self.pdf_fit_width = true;
            self.pdf_zoom_factor = 1.0;
        }
        if let PreviewData::Pdf { page, .. } = self.data.as_ref()
            && let Some(tex) = texture
        {
            self.insert_pdf_page_texture(*page, tex);
        }
        self.loading = false;
    }

    pub(crate) const MAX_PDF_CACHED_PAGES: usize = 12;

    /// Inserts a rendered PDF page texture and evicts the page farthest from `pdf_current_page`.
    pub(crate) fn insert_pdf_page_texture(&mut self, page: usize, texture: TextureHandle) {
        self.pdf_pages.insert(page, texture);
        while self.pdf_pages.len() > Self::MAX_PDF_CACHED_PAGES {
            let anchor = self.pdf_current_page;
            let Some(&evict_page) = self
                .pdf_pages
                .keys()
                .filter(|&&p| p != page)
                .max_by_key(|&&p| (p.abs_diff(anchor), p))
            else {
                break;
            };
            self.pdf_pages.remove(&evict_page);
        }
    }

    /// Zooms the continuous PDF reader in by 25%.
    pub(crate) fn pdf_step_zoom_in(&mut self) {
        self.pdf_fit_width = false;
        self.pdf_zoom_factor = (self.pdf_zoom_factor * 1.25).clamp(0.35, 3.0);
    }

    /// Zooms the continuous PDF reader out by 25%.
    pub(crate) fn pdf_step_zoom_out(&mut self) {
        self.pdf_fit_width = false;
        self.pdf_zoom_factor = (self.pdf_zoom_factor / 1.25).clamp(0.35, 3.0);
    }

    /// Resets the continuous PDF reader back to fit-width (`100%`).
    pub(crate) fn pdf_reset_fit_width(&mut self) {
        self.pdf_fit_width = true;
        self.pdf_zoom_factor = 1.0;
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.text_buffer
            .as_ref()
            .is_some_and(|buf| buf != &self.text_original)
    }

    pub(crate) fn revert_text(&mut self) {
        if let Some(buf) = &mut self.text_buffer {
            *buf = self.text_original.clone();
        }
        self.save_error = None;
        self.confirm_discard = false;
    }
}

pub(crate) struct SpotModalState {
    pub entry: Entry,
    pub meta: Option<FileMetadata>,
    pub plugin_name: Option<String>,
    pub plugin_rows: Vec<(String, String)>,
    pub plugin_lines: Vec<String>,
    pub spot_loading: bool,
}

pub(crate) struct ConfigEditorState {
    pub title: String,
    pub path: Option<PathBuf>,
    pub content: String,
    pub original: String,
    pub is_toml: bool,
    pub needs_session_restart: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ContextTarget {
    pub pane_id: usize,
    pub entry: Option<Entry>,
    pub pos: Pos2,
}

pub(crate) enum ModalState {
    Create {
        input: String,
        focus_requested: bool,
    },
    Rename {
        from: String,
        orig_name: String,
        is_dir: bool,
        input: String,
        focus_requested: bool,
    },
    BulkRename {
        items: Vec<(String, String, String)>,
        focus_requested: bool,
    },
    DeletePermanent {
        targets: Vec<String>,
    },
    OverwritePaste {
        conflicts: Vec<String>,
        copy_to_other_pane: bool,
        dst_pane: usize,
    },
    Find {
        query: String,
        previous: bool,
        focus_requested: bool,
    },
    OpenWith {
        path: String,
        name: String,
        openers: Vec<(String, OpenerRule)>,
        apps: Vec<(String, PathBuf)>,
        custom_cmd: String,
        focus_requested: bool,
    },
    Shell {
        cmd: String,
        interactive: bool,
        running: bool,
        exit_code: Option<i32>,
        output: Option<String>,
        focus_requested: bool,
    },
    Zoxide {
        filter: String,
        entries: Vec<String>,
        loading: bool,
        error: Option<String>,
        selected_idx: usize,
        focus_requested: bool,
    },
    Fzf {
        query: String,
        entries: Vec<SearchResult>,
        loading: bool,
        error: Option<String>,
        selected_idx: usize,
        focus_requested: bool,
    },
    Spot(Box<SpotModalState>),
    Tasks,
    Search {
        query: String,
        mode: SearchMode,
        searching: bool,
        results: Vec<SearchResult>,
        error: Option<String>,
        seq: u64,
        focus_requested: bool,
    },
    Settings {
        tab: SettingsTab,
        filter: String,
        capturing: Option<ActionId>,
        recorded: Vec<String>,
        editor: Option<ConfigEditorState>,
        plugin_args: String,
        write_to_yazi: bool,
        custom_rule: CustomRuleDraft,
    },
    QuickLook(Box<QuickLookState>),
}

#[cfg(test)]
mod tests {
    use super::{QuickLookState, QuickLookZoom};
    use eframe::egui::Vec2;
    use glaza_preview::PreviewData;
    use glaza_yazi::Entry;
    use std::sync::Arc;

    fn dummy_entry(name: &str, size: u64) -> Entry {
        Entry {
            name: name.to_owned(),
            path: format!("/tmp/{name}"),
            dir: false,
            hidden: false,
            link: false,
            link_to: None,
            exec: false,
            size,
            mtime: None,
            btime: None,
            perm: None,
            owner: None,
            badge: None,
        }
    }

    #[test]
    fn quick_look_zoom_computes_fit_and_steps_cleanly() {
        let mut zoom = QuickLookZoom::default();
        let (eff, fit) = zoom.compute_scales(1024, 1024, Vec2::new(1000.0, 788.0));
        assert!((fit - (788.0 / 1024.0)).abs() < 1e-4);
        assert!((eff - fit).abs() < 1e-4);
        assert_eq!((eff * 100.0).round() as usize, 77);

        zoom.step_in();
        assert!(!zoom.fit);
        assert!(zoom.scale > fit);

        zoom.reset_fit();
        assert!(zoom.fit);
        let (eff_back, _) = zoom.compute_scales(1024, 1024, Vec2::new(1000.0, 788.0));
        assert!((eff_back - fit).abs() < 1e-4);

        zoom.set_actual_size();
        assert!(!zoom.fit);
        assert!((zoom.scale - 1.0).abs() < 1e-4);

        for _ in 0..30 {
            zoom.step_out();
        }
        assert!((zoom.scale - QuickLookZoom::MIN_SCALE).abs() < 1e-4);
        for _ in 0..40 {
            zoom.step_in();
        }
        assert!((zoom.scale - QuickLookZoom::MAX_SCALE).abs() < 1e-4);
    }

    #[test]
    fn quick_look_state_guards_truncated_text_and_tracks_dirty_edits() {
        let mut ql = QuickLookState::new_loading(&dummy_entry(".zshenv", 170));
        ql.apply_preview(
            Arc::new(PreviewData::Text {
                language: "sh".to_owned(),
                content: "export A=1\n".to_owned(),
                lines: 1,
                total_bytes: 170,
                truncated: false,
            }),
            None,
            170,
        );
        assert_eq!(ql.total_bytes, 170);
        assert!(!ql.is_dirty());

        ql.text_buffer.as_mut().unwrap().push_str("export B=2\n");
        assert!(ql.is_dirty());
        ql.revert_text();
        assert!(!ql.is_dirty());
        assert_eq!(ql.text_buffer.as_deref(), Some("export A=1\n"));

        // Truncated files must stay read-only so saving cannot overwrite tail bytes.
        ql.apply_preview(
            Arc::new(PreviewData::Text {
                language: "text".to_owned(),
                content: "partial".to_owned(),
                lines: 1,
                total_bytes: 500_000,
                truncated: true,
            }),
            None,
            500_000,
        );
        assert!(ql.text_buffer.is_none());
        assert!(ql.text_truncated);
    }
}
