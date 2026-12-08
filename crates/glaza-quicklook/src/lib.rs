//! Standalone Quick Look viewer crate (`glaza-quicklook`).
//!
//! Designed so it can run embedded inside Glaza's OS viewport OR as the standalone
//! `glaza-ql` desktop binary without pulling Yazi dependencies.

pub mod input;
pub mod sizing;
pub mod state;
pub mod theme;
pub mod view;

pub use input::{
    QuickLookInputOutcome, extract_combos_from_events, process_quicklook_input,
    quick_look_step_for_combo,
};
pub use sizing::{MIN_VIEWPORT_SIZE, compute_target_viewport_size};
pub use state::{
    QuickLookConfig, QuickLookEntry, QuickLookEvent, QuickLookNav, QuickLookOutput,
    QuickLookSession, QuickLookState, QuickLookVideoState, QuickLookZoom,
    is_cache_usable_for_quicklook,
};
pub use theme::{
    QuickLookPalette, QuickLookSyntaxPalette, apply_monospace_font, build_multiline_highlight_job,
    draw_hex_dump, draw_pill, format_size, highlight_to_layout_job, to_color32,
};

#[cfg(test)]
mod tests {
    use super::*;
    use glaza_preview::PreviewData;
    use glaza_theme::GlazaTheme;
    use std::sync::Arc;

    #[test]
    fn quick_look_zoom_computes_fit_and_steps_cleanly() {
        let mut z = QuickLookZoom::default();
        let (eff, fit) = z.compute_scales(2000, 1000, egui::Vec2::new(1000.0, 800.0));
        assert!((fit - 0.5).abs() < 0.01);
        assert!((eff - 0.5).abs() < 0.01);

        z.step_in();
        assert!(!z.fit);
        assert!((z.scale - 0.625).abs() < 0.01);

        z.set_actual_size();
        assert!((z.scale - 1.0).abs() < f32::EPSILON);

        z.reset_fit();
        assert!(z.fit);

        for _ in 0..30 {
            z.step_out();
        }
        assert!((z.scale - QuickLookZoom::MIN_SCALE).abs() < 1e-4);
        for _ in 0..40 {
            z.step_in();
        }
        assert!((z.scale - QuickLookZoom::MAX_SCALE).abs() < 1e-4);
    }

    #[test]
    fn quick_look_state_guards_truncated_text_and_tracks_dirty_edits() {
        let entry = QuickLookEntry {
            path: "/tmp/.zshenv".to_owned(),
            name: ".zshenv".to_owned(),
            size: 170,
            mtime: None,
        };
        let mut ql = QuickLookState::new_loading(&entry);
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

    #[test]
    fn viewport_sizing_respects_true_image_scale_and_full_pdf_page() {
        let mon = Some(egui::Vec2::new(1512.0, 982.0));
        let medium_img = PreviewData::Image {
            orig_width: 1100,
            orig_height: 760,
            tex_width: 1100,
            tex_height: 760,
            rgba: Vec::new(),
            mime: "image/png".to_owned(),
            total_bytes: 1024,
        };
        let sz_img = compute_target_viewport_size(&medium_img, mon, 2.0);
        // Should open larger than the legacy 880x600 modal so 1100x760 displays at 1:1 points.
        assert!(sz_img.x >= 1100.0 && sz_img.y >= 800.0, "got {sz_img:?}");

        let a4_pdf = PreviewData::Pdf {
            page: 1,
            page_count: 5,
            page_sizes: vec![(595, 842); 5],
            source_pdf_bytes: None,
            orig_width: 595,
            orig_height: 842,
            tex_width: 595,
            tex_height: 842,
            rgba: Vec::new(),
            total_bytes: 1024,
        };
        let sz_pdf = compute_target_viewport_size(&a4_pdf, mon, 2.0);
        assert!(sz_pdf.y >= 780.0, "PDF window should show full page height: {sz_pdf:?}");
    }

    #[test]
    fn palette_converts_from_theme_and_state_tracks_dirty_edits() {
        let theme = GlazaTheme::kaku_oled();
        let _palette = QuickLookPalette::from(&theme);

        let entry = QuickLookEntry {
            path: "/tmp/sample.rs".to_owned(),
            name: "sample.rs".to_owned(),
            size: 16,
            mtime: None,
        };
        let mut st = QuickLookState::new_loading(&entry);
        st.apply_preview(
            Arc::new(PreviewData::Text {
                language: "rust".to_owned(),
                content: "fn main() {}\n".to_owned(),
                lines: 1,
                total_bytes: 13,
                truncated: false,
            }),
            None,
            13,
        );
        assert!(!st.is_dirty());
        st.text_buffer.as_mut().unwrap().push_str("// edit\n");
        assert!(st.is_dirty());
        st.revert_text();
        assert!(!st.is_dirty());
    }

    #[test]
    fn multiline_highlight_job_preserves_exact_source_bytes() {
        let palette = QuickLookPalette::from(&GlazaTheme::kaku_oled());
        let font = egui::FontId::monospace(12.5);
        let long_line = "x".repeat(4500);
        let sample = format!(
            "# comment line\nexport CLOUD_CODE_URL=\"https://example.com\"\n\n\tindented = true\n{long_line}\nend"
        );
        let job = build_multiline_highlight_job(&sample, "sh", &font, &palette.syntax);
        assert_eq!(job.text, sample);
    }

    #[test]
    fn video_transport_shortcuts_toggle_play_mute_and_seek() {
        let dir = std::env::temp_dir().join(format!("glaza-ql-video-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mp4 = dir.join("sample.mp4");
        let generated = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=2.0:size=160x120:rate=15",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&mp4)
            .status()
            .is_ok_and(|s| s.success());
        if !generated {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }

        let player = glaza_platform::PlatformVideoPlayer::open(&mp4, 1280).unwrap();
        let entry = QuickLookEntry {
            path: mp4.to_string_lossy().into_owned(),
            name: "sample.mp4".to_owned(),
            size: 1024,
            mtime: None,
        };
        let mut st = QuickLookState::new_loading(&entry);
        st.apply_preview(
            Arc::new(PreviewData::Video {
                orig_width: 160,
                orig_height: 120,
                tex_width: 160,
                tex_height: 120,
                rgba: Vec::new(),
                duration_text: Some("2.0 s".to_owned()),
                codec: Some("h264".to_owned()),
                mime: "video/mp4".to_owned(),
                total_bytes: 1024,
            }),
            None,
            1024,
        );
        st.video_player = Some(QuickLookVideoState::new(player));

        let ctx = egui::Context::default();
        let run_ev = |st: &mut QuickLookState, ev: egui::Event| {
            let raw = egui::RawInput {
                events: vec![ev],
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                let _ = process_quicklook_input(st, ui.ctx(), &[]);
            });
            out.textures_delta.clear();
        };

        run_ev(&mut st, egui::Event::Text("p".to_owned()));
        assert!(st.video_player.as_ref().unwrap().player.is_playing());
        run_ev(&mut st, egui::Event::Text("m".to_owned()));
        assert!(st.video_player.as_ref().unwrap().player.is_muted());
        run_ev(&mut st, egui::Event::Text(".".to_owned()));
        st.video_player = None;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
