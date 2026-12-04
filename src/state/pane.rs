use glaza_yazi::{Entry, Snapshot};
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SplitMode {
    Single,
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoryOp {
    Push,
    None,
}

pub(crate) struct PaneState {
    pub id: usize,
    pub tab_index: usize,
    pub snapshot: Option<Arc<Snapshot>>,
    pub filter: String,
    pub nav_seq: u64,
    pub latest_nav_seq: Arc<AtomicU64>,
    pub yank_seq: u64,
    pub pending_cwd: Option<String>,
    pub history_back: VecDeque<String>,
    pub history_forward: Vec<String>,
    pub anchor_index: Option<usize>,
    pub visual_anchor: Option<usize>,
    pub scroll_to_cursor: bool,
    pub scroll_offset_y: f32,
    pub viewport_h: f32,
}

impl PaneState {
    pub(crate) fn new(id: usize) -> Self {
        Self {
            id,
            tab_index: 0,
            snapshot: None,
            filter: String::new(),
            nav_seq: 0,
            latest_nav_seq: Arc::new(AtomicU64::new(0)),
            yank_seq: 0,
            pending_cwd: None,
            history_back: VecDeque::new(),
            history_forward: Vec::new(),
            anchor_index: None,
            visual_anchor: None,
            scroll_to_cursor: false,
            scroll_offset_y: 0.0,
            viewport_h: 0.0,
        }
    }

    pub(crate) fn bump_nav_seq(&mut self) -> u64 {
        self.nav_seq += 1;
        self.latest_nav_seq.store(self.nav_seq, Ordering::Relaxed);
        self.nav_seq
    }

    pub(crate) fn filter_visible_entries<'a>(
        snap: &'a Snapshot,
        filter: &str,
    ) -> Vec<(usize, &'a Entry)> {
        let q = filter.trim().to_ascii_lowercase();
        snap.files
            .iter()
            .enumerate()
            .filter(|(_, e)| q.is_empty() || e.name.to_ascii_lowercase().contains(&q))
            .collect()
    }

    pub(crate) fn visible_entries(&self) -> Vec<(usize, &Entry)> {
        let Some(snap) = &self.snapshot else {
            return Vec::new();
        };
        Self::filter_visible_entries(snap, &self.filter)
    }

    pub(crate) fn hovered_entry(&self) -> Option<&Entry> {
        let snap = self.snapshot.as_ref()?;
        if snap.files.is_empty() {
            return None;
        }
        let idx = snap.cursor.min(snap.files.len() - 1);
        snap.files.get(idx)
    }
}

pub(crate) struct WorkspaceState {
    pub panes: [PaneState; 2],
    pub active_pane: usize,
    pub split_mode: SplitMode,
    pub last_split: SplitMode,
    pub stage_ratio: f32,
    pub parent_ratio: f32,
    pub split_ratio: f32,
}

impl WorkspaceState {
    pub(crate) fn new(stage_ratio: f32, parent_ratio: f32) -> Self {
        Self {
            panes: [PaneState::new(0), PaneState::new(1)],
            active_pane: 0,
            split_mode: SplitMode::Single,
            last_split: SplitMode::Horizontal,
            stage_ratio,
            parent_ratio,
            split_ratio: 0.50,
        }
    }

    pub(crate) fn active_pane(&self) -> &PaneState {
        &self.panes[self.active_pane]
    }

    pub(crate) fn inactive_pane_idx(&self) -> usize {
        if self.active_pane == 0 { 1 } else { 0 }
    }

    pub(crate) fn affected_targets(&self, pane_id: usize) -> Vec<String> {
        let Some(snap) = &self.panes[pane_id].snapshot else {
            return Vec::new();
        };
        if !snap.selected.is_empty() {
            snap.selected.clone()
        } else if let Some(h) = &snap.hovered {
            vec![h.clone()]
        } else {
            Vec::new()
        }
    }
}
