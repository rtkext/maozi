//! Quick Look viewer state, zoom model, PDF page cache, and async loading controller.

use egui::{self, ColorImage, TextureHandle, TextureOptions, Vec2};
use glaza_platform::PlatformVideoPlayer;
use glaza_preview::{
    PreviewData, PreviewLimits, read_pdf_page_from_source, read_preview_with_limits,
};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

/// Minimal file descriptor required by Quick Look (independent of Yazi).
#[derive(Debug, Clone, PartialEq)]
pub struct QuickLookEntry {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub mtime: Option<f64>,
}

/// Loader limits and visibility flags passed by the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuickLookConfig {
    pub max_file_mb: u64,
    pub show_hidden: bool,
}

impl Default for QuickLookConfig {
    fn default() -> Self {
        Self {
            max_file_mb: 128,
            show_hidden: false,
        }
    }
}

/// Navigation availability in the host file list (for `<` and `>` header buttons).
#[derive(Debug, Clone, Copy, Default)]
pub struct QuickLookNav {
    pub has_prev: bool,
    pub has_next: bool,
}

/// Action output emitted from a Quick Look frame back to the host application.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct QuickLookOutput {
    pub close: bool,
    pub step_file: isize,
    pub open_with_path: Option<String>,
    pub saved_path: Option<String>,
}

/// Zoom state for raster image and video frame Quick Look previews.
#[derive(Debug, Clone)]
pub struct QuickLookZoom {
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
    pub const MIN_SCALE: f32 = 0.10;
    pub const MAX_SCALE: f32 = 8.0;

    /// Returns `(effective_scale, fit_scale)` for media of `orig_w x orig_h` inside `avail`.
    pub fn compute_scales(&mut self, orig_w: usize, orig_h: usize, avail: Vec2) -> (f32, f32) {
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
    pub fn step_in(&mut self) {
        let base = if self.fit { self.last_fit_scale } else { self.scale };
        self.fit = false;
        self.scale = (base * 1.25).clamp(Self::MIN_SCALE, Self::MAX_SCALE);
    }

    /// Zooms out by 25%, leaving `Fit` mode if currently active.
    pub fn step_out(&mut self) {
        let base = if self.fit { self.last_fit_scale } else { self.scale };
        self.fit = false;
        self.scale = (base / 1.25).clamp(Self::MIN_SCALE, Self::MAX_SCALE);
    }

    /// Resets scaling back to fit-to-window mode.
    pub fn reset_fit(&mut self) {
        self.fit = true;
        self.scale = self.last_fit_scale;
    }

    /// Sets explicit 100% (1:1 point) zoom.
    pub fn set_actual_size(&mut self) {
        self.fit = false;
        self.scale = 1.0;
    }
}

/// Complete Quick Look modal/window viewer state for the currently displayed entry.
pub struct QuickLookState {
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
    pub auto_size_pending: bool,
    pub user_resized: bool,
    pub last_requested_vp_size: Option<Vec2>,
    pub last_observed_vp_size: Option<Vec2>,
    pub video_player: Option<QuickLookVideoState>,
    pub video_init_started: bool,
    pub video_error: Option<String>,
}

/// Interactive streaming video playback state owned by [`QuickLookState`].
pub struct QuickLookVideoState {
    pub player: PlatformVideoPlayer,
    pub scrub_secs: Option<f64>,
    pub pending_seek: Option<(f64, Instant)>,
}

impl QuickLookVideoState {
    /// Wraps an initialized [`PlatformVideoPlayer`].
    pub fn new(player: PlatformVideoPlayer) -> Self {
        Self {
            player,
            scrub_secs: None,
            pending_seek: None,
        }
    }

    /// Queues a seek target with brief debouncing while scrubbing, or commits immediately.
    pub fn schedule_seek(&mut self, secs: f64, immediate: bool) {
        if immediate {
            self.pending_seek = None;
            self.scrub_secs = None;
            self.player.seek(secs);
        } else {
            self.scrub_secs = Some(secs);
            self.pending_seek = Some((secs, Instant::now() + Duration::from_millis(60)));
        }
    }

    /// Commits any pending debounced seek whose deadline has elapsed.
    pub fn flush_seek(&mut self) -> bool {
        if let Some((target, due)) = self.pending_seek
            && Instant::now() >= due
        {
            self.pending_seek = None;
            self.player.seek(target);
            return true;
        }
        false
    }

    /// Returns the UI repaint cadence in milliseconds matching the video's frame rate.
    pub fn frame_interval_ms(&self) -> u64 {
        let period = (1000.0 / self.player.meta.fps.max(1.0)).round() as u64;
        period.clamp(8, 33)
    }
}

impl QuickLookState {
    pub const MAX_PDF_CACHED_PAGES: usize = 12;

    /// Creates a new loading state for `entry`.
    pub fn new_loading(entry: &QuickLookEntry) -> Self {
        Self::new_loading_with_seq(entry, 0)
    }

    /// Creates a new loading state tagged with cancellation sequence `seq`.
    pub fn new_loading_with_seq(entry: &QuickLookEntry, seq: u64) -> Self {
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
            auto_size_pending: false,
            user_resized: false,
            last_requested_vp_size: None,
            last_observed_vp_size: None,
            video_player: None,
            video_init_started: false,
            video_error: None,
        }
    }

    /// Applies decoded preview content and resets zoom, PDF page cache, and viewport auto-sizing.
    pub fn apply_preview(
        &mut self,
        data: Arc<PreviewData>,
        texture: Option<TextureHandle>,
        fallback_bytes: u64,
    ) {
        self.apply_preview_inner(data, texture, fallback_bytes, true);
    }

    /// Upgrades preview resolution in-place without resetting current zoom or scroll position.
    pub fn apply_preview_preserving_zoom(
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
        reset_view: bool,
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
        if reset_view {
            self.zoom = QuickLookZoom::default();
            self.pdf_pages.clear();
            self.pdf_pending.clear();
            self.pdf_current_page = 1;
            self.pdf_scroll_to_page = None;
            self.pdf_fit_width = true;
            self.pdf_zoom_factor = 1.0;
            self.auto_size_pending = true;
            self.video_player = None;
            self.video_init_started = false;
            self.video_error = None;
        }
        if let PreviewData::Pdf { page, .. } = self.data.as_ref()
            && let Some(tex) = texture
        {
            self.insert_pdf_page_texture(*page, tex);
        }
        self.loading = false;
    }

    /// Inserts a rendered PDF page texture and evicts the page farthest from `pdf_current_page`.
    pub fn insert_pdf_page_texture(&mut self, page: usize, texture: TextureHandle) {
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
    pub fn pdf_step_zoom_in(&mut self) {
        self.pdf_fit_width = false;
        self.pdf_zoom_factor = (self.pdf_zoom_factor * 1.25).clamp(0.35, 3.0);
    }

    /// Zooms the continuous PDF reader out by 25%.
    pub fn pdf_step_zoom_out(&mut self) {
        self.pdf_fit_width = false;
        self.pdf_zoom_factor = (self.pdf_zoom_factor / 1.25).clamp(0.35, 3.0);
    }

    /// Resets the continuous PDF reader back to fit-width (`100%`).
    pub fn pdf_reset_fit_width(&mut self) {
        self.pdf_fit_width = true;
        self.pdf_zoom_factor = 1.0;
    }

    /// Returns `true` when an editable text file has unsaved buffer changes.
    pub fn is_dirty(&self) -> bool {
        self.text_buffer
            .as_ref()
            .is_some_and(|buf| buf != &self.text_original)
    }

    /// Reverts the editable text buffer back to its on-disk content.
    pub fn revert_text(&mut self) {
        if let Some(buf) = &mut self.text_buffer {
            *buf = self.text_original.clone();
        }
        self.save_error = None;
        self.confirm_discard = false;
    }

    /// Persists dirty text edits directly to `self.path`, updating state on success or error.
    pub fn save_text(&mut self) -> Result<String, String> {
        let Some(content) = self.text_buffer.clone() else {
            return Err("No editable buffer open".to_owned());
        };
        match fs::write(&self.path, content.as_bytes()) {
            Ok(()) => {
                self.total_bytes = content.len() as u64;
                self.text_original = content;
                self.save_error = None;
                self.confirm_discard = false;
                self.save_flash_until = Some(Instant::now() + Duration::from_secs(2));
                Ok(self.path.clone())
            }
            Err(err) => {
                let msg = format!("Save failed: {err}");
                self.save_error = Some(msg.clone());
                Err(msg)
            }
        }
    }
}

/// Asynchronous background event internal to [`QuickLookSession`].
pub enum QuickLookEvent {
    Loaded {
        seq: u64,
        path: String,
        fallback_bytes: u64,
        result: Box<Result<PreviewData, String>>,
    },
    PdfPageLoaded {
        seq: u64,
        path: String,
        page: usize,
        result: Box<Result<PreviewData, String>>,
    },
    VideoReady {
        seq: u64,
        path: String,
        result: Box<Result<PlatformVideoPlayer, String>>,
    },
}

/// Self-contained Quick Look session owning background loading, cancellation, and OS viewport state.
pub struct QuickLookSession {
    runtime: Arc<tokio::runtime::Runtime>,
    seq: u64,
    latest_seq: Arc<AtomicU64>,
    pub tx: Sender<QuickLookEvent>,
    rx: Receiver<QuickLookEvent>,
    pub viewport_id: egui::ViewportId,
    pub centered_once: bool,
    pub state: QuickLookState,
}

impl QuickLookSession {
    /// Creates an inactive Quick Look session backed by `runtime` and starts loading `entry`.
    pub fn new(runtime: Arc<tokio::runtime::Runtime>, entry: &QuickLookEntry) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            runtime,
            seq: 0,
            latest_seq: Arc::new(AtomicU64::new(0)),
            tx,
            rx,
            viewport_id: egui::ViewportId::from_hash_of("glaza_quicklook_viewport"),
            centered_once: false,
            state: QuickLookState::new_loading(entry),
        }
    }

    /// Cancels all in-flight asynchronous Quick Look tasks and tears down active video playback.
    pub fn cancel_loads(&mut self) {
        self.seq = self.seq.wrapping_add(1);
        self.latest_seq.store(self.seq, Ordering::Relaxed);
        self.state.video_player = None;
    }

    /// Returns the active cancellation sequence number.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// Starts loading `entry`, optionally displaying a warm lower-resolution preview immediately.
    pub fn load_entry(
        &mut self,
        entry: &QuickLookEntry,
        cfg: QuickLookConfig,
        warm: Option<(Arc<PreviewData>, Option<TextureHandle>)>,
        ctx: &egui::Context,
    ) {
        self.seq = self.seq.wrapping_add(1);
        let seq = self.seq;
        self.latest_seq.store(seq, Ordering::Relaxed);

        let preserve_user_resized = self.state.user_resized;
        let last_obs = self.state.last_observed_vp_size;
        let last_req = self.state.last_requested_vp_size;
        self.state = QuickLookState::new_loading_with_seq(entry, seq);
        self.state.user_resized = preserve_user_resized;
        self.state.last_observed_vp_size = last_obs;
        self.state.last_requested_vp_size = last_req;

        let limits = PreviewLimits::for_quicklook(cfg.max_file_mb.clamp(1, 1024));
        if let Some((data, texture)) = warm {
            if is_cache_usable_for_quicklook(&data, &limits) {
                self.state.apply_preview(data, texture, entry.size);
                self.maybe_start_video_player(ctx);
                return;
            }
            if data.raster_dimensions().is_some() && texture.is_some() {
                self.state.apply_preview(data, texture, entry.size);
                self.maybe_start_video_player(ctx);
            }
        }

        let path = entry.path.clone();
        let fallback_bytes = entry.size;
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let latest_seq = self.latest_seq.clone();
        let show_hidden = cfg.show_hidden;
        self.runtime.spawn(async move {
            let res = read_preview_with_limits(&path, show_hidden, seq, Some(latest_seq), limits)
                .await
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(QuickLookEvent::Loaded {
                seq,
                path,
                fallback_bytes,
                result: Box::new(res),
            });
            ctx_clone.request_repaint();
        });
    }

    /// Queues an asynchronous high-DPI render for 1-based `target_page` without cancelling sibling pages.
    pub fn request_pdf_page(
        &mut self,
        target_page: usize,
        cfg: QuickLookConfig,
        ctx: &egui::Context,
    ) {
        if self.state.pdf_pages.contains_key(&target_page)
            || !self.state.pdf_pending.insert(target_page)
        {
            return;
        }
        let seq = self.state.seq;
        let limits = PreviewLimits::for_quicklook(cfg.max_file_mb.clamp(1, 1024));
        let path = self.state.path.clone();
        let source_pdf_bytes = match self.state.data.as_ref() {
            PreviewData::Pdf {
                source_pdf_bytes, ..
            } => source_pdf_bytes.clone(),
            _ => None,
        };
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let latest_seq = self.latest_seq.clone();
        self.runtime.spawn(async move {
            let res = read_pdf_page_from_source(
                &path,
                source_pdf_bytes,
                target_page,
                seq,
                Some(latest_seq),
                limits,
            )
            .await
            .map_err(|e| format!("{e:#}"));
            let _ = tx.send(QuickLookEvent::PdfPageLoaded {
                seq,
                path,
                page: target_page,
                result: Box::new(res),
            });
            ctx_clone.request_repaint();
        });
    }

    fn maybe_start_video_player(&mut self, ctx: &egui::Context) {
        if self.state.video_init_started
            || !matches!(self.state.data.as_ref(), PreviewData::Video { .. })
        {
            return;
        }
        self.state.video_init_started = true;
        let seq = self.state.seq;
        let path = self.state.path.clone();
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        self.runtime.spawn(async move {
            let path_buf = PathBuf::from(&path);
            let res = tokio::task::spawn_blocking(move || PlatformVideoPlayer::open(&path_buf, 1600))
                .await
                .map_err(|e| format!("{e}"))
                .and_then(|inner| inner.map_err(|e| format!("{e:#}")));
            let _ = tx.send(QuickLookEvent::VideoReady {
                seq,
                path,
                result: Box::new(res),
            });
            ctx_clone.request_repaint();
        });
    }

    /// Drains pending background results and live video frames into `ctx`.
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        let mut changed = false;
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                QuickLookEvent::Loaded {
                    seq,
                    path,
                    fallback_bytes,
                    result,
                } => {
                    if self.state.seq != seq || self.state.path != path {
                        continue;
                    }
                    match *result {
                        Ok(mut data) => {
                            if matches!(data, PreviewData::Cancelled) {
                                continue;
                            }
                            let texture_id = format!("ql:{path}:{seq}");
                            let texture = upload_raster_texture(ctx, &mut data, &texture_id);
                            if self.state.loading {
                                self.state.apply_preview(Arc::new(data), texture, fallback_bytes);
                            } else {
                                self.state.apply_preview_preserving_zoom(
                                    Arc::new(data),
                                    texture,
                                    fallback_bytes,
                                );
                            }
                            self.maybe_start_video_player(ctx);
                            changed = true;
                        }
                        Err(err) => {
                            self.state.apply_preview(
                                Arc::new(PreviewData::Empty {
                                    message: format!("Quick Look error: {err}"),
                                }),
                                None,
                                fallback_bytes,
                            );
                            changed = true;
                        }
                    }
                }
                QuickLookEvent::PdfPageLoaded {
                    seq,
                    path,
                    page,
                    result,
                } => {
                    if self.state.seq != seq || self.state.path != path {
                        continue;
                    }
                    self.state.pdf_pending.remove(&page);
                    if let Ok(mut data) = *result
                        && !matches!(data, PreviewData::Cancelled)
                    {
                        let texture_id = format!("ql_pdf:{path}:{page}:{seq}");
                        if let Some(tex) = upload_raster_texture(ctx, &mut data, &texture_id) {
                            self.state.insert_pdf_page_texture(page, tex);
                            changed = true;
                        }
                    }
                }
                QuickLookEvent::VideoReady { seq, path, result } => {
                    if self.state.seq != seq || self.state.path != path {
                        continue;
                    }
                    match *result {
                        Ok(mut player) => {
                            player.play();
                            self.state.video_player = Some(QuickLookVideoState::new(player));
                            self.state.video_error = None;
                            changed = true;
                        }
                        Err(err) => {
                            self.state.video_error = Some(err);
                            changed = true;
                        }
                    }
                }
            }
        }

        if let Some(vp) = &mut self.state.video_player {
            vp.flush_seek();
            if let Some(frame) = vp.player.poll_frame() {
                let img = ColorImage::from_rgba_unmultiplied(
                    [frame.width, frame.height],
                    &frame.rgba,
                );
                if let Some(tex) = &mut self.state.texture {
                    tex.set(img, TextureOptions::LINEAR);
                } else {
                    self.state.texture = Some(ctx.load_texture(
                        format!("ql_video:{}:{}", self.state.path, self.state.seq),
                        img,
                        TextureOptions::LINEAR,
                    ));
                }
                changed = true;
            }
            if vp.player.is_playing() {
                ctx.request_repaint_after(Duration::from_millis(vp.frame_interval_ms()));
            }
        }

        changed
    }

    /// Requests closing Quick Look; prompts if unsaved edits exist and returns `true` when safe to close.
    pub fn request_close(&mut self) -> bool {
        if self.state.is_dirty() && !self.state.confirm_discard {
            self.state.confirm_discard = true;
            return false;
        }
        self.cancel_loads();
        true
    }
}

/// Checks whether cached `PreviewData` already meets Quick Look resolution/truncation limits.
pub fn is_cache_usable_for_quicklook(data: &PreviewData, limits: &PreviewLimits) -> bool {
    match data {
        PreviewData::Binary {
            total_bytes, bytes, ..
        } => {
            *total_bytes > limits.max_image_bytes
                && bytes.len() >= (*total_bytes as usize).min(limits.max_hex_bytes)
        }
        PreviewData::Image {
            orig_width,
            orig_height,
            tex_width,
            tex_height,
            total_bytes,
            ..
        }
        | PreviewData::Video {
            orig_width,
            orig_height,
            tex_width,
            tex_height,
            total_bytes,
            ..
        } => {
            if *total_bytes > limits.max_image_bytes && matches!(data, PreviewData::Image { .. }) {
                return false;
            }
            let orig_max = (*orig_width).max(*orig_height);
            let tex_max = (*tex_width).max(*tex_height);
            orig_max <= tex_max || tex_max >= limits.max_image_dim as usize
        }
        PreviewData::Pdf {
            tex_width,
            tex_height,
            ..
        } => (*tex_width).max(*tex_height) >= limits.max_pdf_dim as usize,
        PreviewData::Text {
            truncated: true,
            total_bytes,
            ..
        }
        | PreviewData::Document {
            truncated: true,
            total_bytes,
            ..
        } => *total_bytes <= limits.max_text_bytes as u64,
        _ => true,
    }
}

fn upload_raster_texture(
    ctx: &egui::Context,
    data: &mut PreviewData,
    texture_id: &str,
) -> Option<TextureHandle> {
    let (tex_width, tex_height, rgba) = data.take_raster_rgba()?;
    let img = ColorImage::from_rgba_unmultiplied([tex_width, tex_height], &rgba);
    Some(ctx.load_texture(texture_id, img, TextureOptions::LINEAR))
}
