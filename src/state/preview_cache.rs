use eframe::egui::TextureHandle;
use glaza_preview::{FileMetadata, PreviewData};
use glaza_yazi::Entry;
use std::{
    collections::VecDeque,
    sync::{Arc, atomic::AtomicU64},
    time::Instant,
};

const MAX_PREVIEW_CACHE_ENTRIES: usize = 8;
const MAX_PREVIEW_CACHE_BYTES: usize = 16 * 1024 * 1024;

pub(crate) enum PreviewState {
    Idle,
    Loading {
        path: String,
        mtime: Option<f64>,
        show_hidden: bool,
        metadata: Option<FileMetadata>,
    },
    Loaded {
        path: String,
        mtime: Option<f64>,
        show_hidden: bool,
        data: Arc<PreviewData>,
        texture: Option<TextureHandle>,
        rendered_lines: usize,
        lines_cache: Arc<Vec<String>>,
        metadata: Option<FileMetadata>,
    },
    Error(String),
}

pub(crate) struct CachedPreview {
    pub path: String,
    pub mtime: Option<f64>,
    pub show_hidden: bool,
    pub data: Arc<PreviewData>,
    pub texture: Option<TextureHandle>,
    pub lines_cache: Arc<Vec<String>>,
    pub metadata: Option<FileMetadata>,
    pub approx_bytes: usize,
}

pub(crate) struct PreviewController {
    pub word_wrap: bool,
    pub show_preview: bool,
    pub show_metadata: bool,
    pub state: PreviewState,
    pub seq: u64,
    pub latest_seq: Arc<AtomicU64>,
    pub cache: VecDeque<CachedPreview>,
    pub debounce: Option<(Instant, usize, Entry)>,
    pub scroll_delta: f32,
}

impl Default for PreviewController {
    fn default() -> Self {
        Self {
            word_wrap: false,
            show_preview: true,
            show_metadata: true,
            state: PreviewState::Idle,
            seq: 0,
            latest_seq: Arc::new(AtomicU64::new(0)),
            cache: VecDeque::new(),
            debounce: None,
            scroll_delta: 0.0,
        }
    }
}

impl PreviewController {
    pub(crate) fn invalidate_path(&mut self, path: &str) {
        self.cache.retain(|e| e.path != path);
        let reset_state = match &self.state {
            PreviewState::Loading { path: p, .. } | PreviewState::Loaded { path: p, .. } => {
                p == path
            }
            _ => false,
        };
        if reset_state {
            self.state = PreviewState::Idle;
        }
    }

    pub(crate) fn insert_cache(&mut self, item: CachedPreview) {
        self.cache.retain(|e| e.path != item.path);
        self.cache.push_back(item);
        let mut total_bytes: usize = self.cache.iter().map(|e| e.approx_bytes).sum();
        while self.cache.len() > MAX_PREVIEW_CACHE_ENTRIES
            || (self.cache.len() > 1 && total_bytes > MAX_PREVIEW_CACHE_BYTES)
        {
            if let Some(evicted) = self.cache.pop_front() {
                total_bytes = total_bytes.saturating_sub(evicted.approx_bytes);
            }
        }
    }

    pub(crate) fn take_cached(
        &mut self,
        path: &str,
        mtime: Option<f64>,
        show_hidden: bool,
    ) -> Option<CachedPreview> {
        let pos = self.cache.iter().position(|c| {
            c.path == path && c.mtime == mtime && c.show_hidden == show_hidden
        })?;
        let item = self.cache.remove(pos)?;
        // Clone handle back into LRU tail so repeated switching is 0 ms while bounded.
        self.cache.push_back(CachedPreview {
            path: item.path.clone(),
            mtime: item.mtime,
            show_hidden: item.show_hidden,
            data: item.data.clone(),
            texture: item.texture.clone(),
            lines_cache: item.lines_cache.clone(),
            metadata: item.metadata.clone(),
            approx_bytes: item.approx_bytes,
        });
        Some(item)
    }
}
