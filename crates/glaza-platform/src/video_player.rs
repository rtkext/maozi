//! Cross-platform streaming video/audio player backed by `ffmpeg`/`ffprobe` and `cpal`.

use crate::media::find_tool_bin;
use anyhow::{Context, Result, anyhow};
use cpal::{
    SampleFormat, SizedSample, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    collections::VecDeque,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const MAX_QUEUED_VIDEO_FRAMES: usize = 5;

/// Metadata probed from the video container required for synchronized playback.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoStreamMeta {
    pub orig_width: usize,
    pub orig_height: usize,
    pub frame_width: usize,
    pub frame_height: usize,
    pub fps: f64,
    pub duration_secs: f64,
    pub has_audio: bool,
}

/// Single decoded RGBA8 video frame tagged with its presentation timestamp.
#[derive(Debug, Clone)]
pub struct VideoFrame {
    pub pts_secs: f64,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Computes even-aligned `(width, height)` scaling down to `max_dim` while preserving aspect ratio.
pub fn scaled_even_dimensions(orig_w: usize, orig_h: usize, max_dim: u32) -> (usize, usize) {
    let max_d = max_dim.max(16) as f64;
    let ow = orig_w.max(2) as f64;
    let oh = orig_h.max(2) as f64;
    let scale = (max_d / ow.max(oh)).min(1.0);
    let mut w = ((ow * scale).round() as usize).max(2);
    let mut h = ((oh * scale).round() as usize).max(2);
    w = (w & !1).max(2);
    h = (h & !1).max(2);
    (w, h)
}

/// Probes source dimensions, FPS, duration, and audio presence using `ffprobe`.
pub fn probe_video_stream(path: &Path, max_dim: u32) -> Result<VideoStreamMeta> {
    let ffprobe = find_tool_bin("ffprobe").ok_or_else(|| anyhow!("ffprobe binary not found"))?;
    let out = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,width,height,avg_frame_rate,r_frame_rate",
            "-show_entries",
            "format=duration",
            "-of",
            "default",
        ])
        .arg(path)
        .output()
        .context("Failed to execute ffprobe")?;
    if !out.status.success() {
        return Err(anyhow!(
            "ffprobe failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    parse_stream_meta(&String::from_utf8_lossy(&out.stdout), max_dim)
}

fn parse_fraction(raw: &str) -> Option<f64> {
    let (n, d) = raw.split_once('/')?;
    let num: f64 = n.trim().parse().ok()?;
    let den: f64 = d.trim().parse().ok()?;
    if den > 0.0 && num > 0.0 {
        Some(num / den)
    } else {
        None
    }
}

fn parse_stream_meta(stdout: &str, max_dim: u32) -> Result<VideoStreamMeta> {
    let mut in_stream = false;
    let mut cur_type: Option<String> = None;
    let mut cur_w: Option<usize> = None;
    let mut cur_h: Option<usize> = None;
    let mut cur_avg_fps: Option<f64> = None;
    let mut cur_r_fps: Option<f64> = None;

    let mut orig_w = 0usize;
    let mut orig_h = 0usize;
    let mut fps = 30.0f64;
    let mut has_audio = false;
    let mut duration_secs = 0.0f64;

    let mut flush = |st: &mut Option<String>,
                 w: &mut Option<usize>,
                 h: &mut Option<usize>,
                 avg_fps: &mut Option<f64>,
                 r_fps: &mut Option<f64>| {
        match st.as_deref() {
            Some("video") if orig_w == 0 => {
                orig_w = w.unwrap_or(0);
                orig_h = h.unwrap_or(0);
                fps = avg_fps
                    .or(*r_fps)
                    .unwrap_or(30.0)
                    .clamp(1.0, 120.0);
            }
            Some("audio") => {
                has_audio = true;
            }
            _ => {}
        }
        *st = None;
        *w = None;
        *h = None;
        *avg_fps = None;
        *r_fps = None;
    };

    for raw in stdout.lines() {
        let line = raw.trim();
        if line == "[STREAM]" {
            flush(&mut cur_type, &mut cur_w, &mut cur_h, &mut cur_avg_fps, &mut cur_r_fps);
            in_stream = true;
            continue;
        }
        if line == "[/STREAM]" {
            flush(&mut cur_type, &mut cur_w, &mut cur_h, &mut cur_avg_fps, &mut cur_r_fps);
            in_stream = false;
            continue;
        }
        if line == "[FORMAT]" || line == "[/FORMAT]" {
            in_stream = false;
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim();
        if v.is_empty() || v == "N/A" {
            continue;
        }
        if in_stream {
            match k {
                "codec_type" => cur_type = Some(v.to_owned()),
                "width" => cur_w = v.parse().ok(),
                "height" => cur_h = v.parse().ok(),
                "avg_frame_rate" => cur_avg_fps = parse_fraction(v),
                "r_frame_rate" => cur_r_fps = parse_fraction(v),
                _ => {}
            }
        } else if k == "duration" {
            duration_secs = v.parse::<f64>().unwrap_or(0.0).max(0.0);
        }
    }
    flush(&mut cur_type, &mut cur_w, &mut cur_h, &mut cur_avg_fps, &mut cur_r_fps);

    if orig_w == 0 || orig_h == 0 {
        return Err(anyhow!("No decodable video stream found"));
    }
    let (frame_width, frame_height) = scaled_even_dimensions(orig_w, orig_h, max_dim);
    Ok(VideoStreamMeta {
        orig_width: orig_w,
        orig_height: orig_h,
        frame_width,
        frame_height,
        fps,
        duration_secs,
        has_audio,
    })
}

struct SharedState {
    gen_id: AtomicU64,
    playing: AtomicBool,
    muted: AtomicBool,
    volume_bits: AtomicU32,
    audio_frames_played: AtomicU64,
    audio_sample_rate: AtomicU64,
    audio_active: AtomicBool,
    audio_eof: AtomicBool,
    video_eof: AtomicBool,
    frames: Mutex<VecDeque<VideoFrame>>,
    frames_cv: Condvar,
}

impl SharedState {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            gen_id: AtomicU64::new(1),
            playing: AtomicBool::new(false),
            muted: AtomicBool::new(false),
            volume_bits: AtomicU32::new(1.0f32.to_bits()),
            audio_frames_played: AtomicU64::new(0),
            audio_sample_rate: AtomicU64::new(0),
            audio_active: AtomicBool::new(false),
            audio_eof: AtomicBool::new(false),
            video_eof: AtomicBool::new(false),
            frames: Mutex::new(VecDeque::with_capacity(MAX_QUEUED_VIDEO_FRAMES)),
            frames_cv: Condvar::new(),
        })
    }
}

struct ChildGuard(Option<Child>);

impl ChildGuard {
    fn take(&mut self) -> Option<Child> {
        self.0.take()
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Cross-platform streaming video/audio player driven by `ffmpeg` pipes and `cpal` audio.
pub struct PlatformVideoPlayer {
    path: PathBuf,
    ffmpeg_bin: PathBuf,
    pub meta: VideoStreamMeta,
    shared: Arc<SharedState>,
    base_pts_secs: f64,
    accum_play_secs: f64,
    resumed_at: Option<Instant>,
    last_frame_pts: f64,
    finished: bool,
}

impl PlatformVideoPlayer {
    /// Probes `path` and prepares a paused player ready at timestamp `0.0`.
    pub fn open(path: &Path, max_dim: u32) -> Result<Self> {
        let ffmpeg_bin =
            find_tool_bin("ffmpeg").ok_or_else(|| anyhow!("ffmpeg binary not found"))?;
        let meta = probe_video_stream(path, max_dim)?;
        Ok(Self {
            path: path.to_path_buf(),
            ffmpeg_bin,
            meta,
            shared: SharedState::new(),
            base_pts_secs: 0.0,
            accum_play_secs: 0.0,
            resumed_at: None,
            last_frame_pts: 0.0,
            finished: false,
        })
    }

    /// Returns `true` when playback is currently active.
    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Ordering::Relaxed)
    }

    /// Returns `true` when audio output is muted.
    pub fn is_muted(&self) -> bool {
        self.shared.muted.load(Ordering::Relaxed)
    }

    /// Toggles audio mute state.
    pub fn set_muted(&self, muted: bool) {
        self.shared.muted.store(muted, Ordering::Relaxed);
    }

    /// Returns linear audio volume in `[0.0, 1.0]`.
    pub fn volume(&self) -> f32 {
        f32::from_bits(self.shared.volume_bits.load(Ordering::Relaxed))
    }

    /// Sets linear audio volume clamped to `[0.0, 1.0]`.
    pub fn set_volume(&self, vol: f32) {
        self.shared
            .volume_bits
            .store(vol.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// Returns `true` after reaching the end of the media stream.
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Starts or resumes playback cleanly (restarting from `0.0` if already finished).
    pub fn play(&mut self) {
        if self.finished {
            self.seek(0.0);
        }
        let workers_started = self.resumed_at.is_some()
            || !self.shared.frames.lock().map_or(true, |q| q.is_empty())
            || self.shared.video_eof.load(Ordering::Relaxed)
            || self.last_frame_pts > 0.0
            || self.base_pts_secs > 0.0;

        self.shared.playing.store(true, Ordering::Release);
        self.resumed_at = Some(Instant::now());
        if !workers_started {
            self.start_workers_from(self.base_pts_secs);
        }
    }

    /// Pauses playback in-place without tearing down or seeking decoders.
    pub fn pause(&mut self) {
        if let Some(started) = self.resumed_at.take() {
            self.accum_play_secs += started.elapsed().as_secs_f64();
        }
        self.shared.playing.store(false, Ordering::Release);
    }

    /// Toggles between playing and paused states.
    pub fn toggle_play(&mut self) {
        if self.is_playing() {
            self.pause();
        } else {
            self.play();
        }
    }

    /// Seeks to `target_secs`, restarting video/audio pipes cleanly from that timestamp.
    pub fn seek(&mut self, target_secs: f64) {
        let max_t = if self.meta.duration_secs > 0.1 {
            (self.meta.duration_secs - 0.05).max(0.0)
        } else {
            target_secs.max(0.0)
        };
        let clamped = target_secs.clamp(0.0, max_t);
        let was_playing = self.is_playing();
        self.base_pts_secs = clamped;
        self.accum_play_secs = 0.0;
        self.last_frame_pts = clamped;
        self.finished = false;
        self.resumed_at = was_playing.then(Instant::now);
        self.start_workers_from(clamped);
    }

    /// Returns the synchronized playback timestamp in seconds.
    pub fn current_position_secs(&self) -> f64 {
        let sr = self.shared.audio_sample_rate.load(Ordering::Relaxed);
        let audio_frames = self.shared.audio_frames_played.load(Ordering::Relaxed);
        if self.shared.audio_active.load(Ordering::Relaxed) && sr > 0 && audio_frames > 0 {
            let pos = self.base_pts_secs + (audio_frames as f64 / sr as f64);
            return if self.meta.duration_secs > 0.0 {
                pos.min(self.meta.duration_secs)
            } else {
                pos
            };
        }
        let elapsed = self.accum_play_secs
            + self
                .resumed_at
                .map_or(0.0, |t| t.elapsed().as_secs_f64());
        let pos = self.base_pts_secs + elapsed;
        if self.meta.duration_secs > 0.0 {
            pos.min(self.meta.duration_secs)
        } else {
            pos
        }
    }

    /// Polls for the latest frame synchronized to the master playback clock.
    pub fn poll_frame(&mut self) -> Option<VideoFrame> {
        let clock = self.current_position_secs();
        let frame_period = 1.0 / self.meta.fps.max(1.0);
        let mut latest_ready: Option<VideoFrame> = None;
        let mut reached_eof = false;

        if let Ok(mut queue) = self.shared.frames.lock() {
            while let Some(front) = queue.front() {
                if front.pts_secs <= clock + frame_period * 0.35 {
                    let frame = queue.pop_front().unwrap();
                    self.last_frame_pts = frame.pts_secs;
                    latest_ready = Some(frame);
                } else {
                    break;
                }
            }
            if latest_ready.is_some() {
                self.shared.frames_cv.notify_all();
            }
            reached_eof = queue.is_empty()
                && self.shared.video_eof.load(Ordering::Acquire)
                && (!self.shared.audio_active.load(Ordering::Acquire)
                    || self.shared.audio_eof.load(Ordering::Acquire))
                && clock + frame_period >= self.meta.duration_secs.max(self.last_frame_pts);
        }
        if reached_eof {
            self.finished = true;
            self.pause();
        }
        latest_ready
    }

    fn start_workers_from(&mut self, start_sec: f64) {
        let gen_id = self.shared.gen_id.fetch_add(1, Ordering::AcqRel) + 1;
        self.shared.audio_frames_played.store(0, Ordering::Release);
        self.shared.audio_sample_rate.store(0, Ordering::Release);
        self.shared.audio_active.store(false, Ordering::Release);
        self.shared.audio_eof.store(false, Ordering::Release);
        self.shared.video_eof.store(false, Ordering::Release);
        if let Ok(mut queue) = self.shared.frames.lock() {
            queue.clear();
        }
        self.shared.frames_cv.notify_all();

        spawn_video_worker(
            self.ffmpeg_bin.clone(),
            self.path.clone(),
            self.meta.frame_width,
            self.meta.frame_height,
            self.meta.fps,
            start_sec,
            gen_id,
            Arc::clone(&self.shared),
        );

        if self.meta.has_audio {
            spawn_audio_worker(
                self.ffmpeg_bin.clone(),
                self.path.clone(),
                start_sec,
                gen_id,
                Arc::clone(&self.shared),
            );
        } else {
            self.shared.audio_eof.store(true, Ordering::Release);
        }
    }
}

impl Drop for PlatformVideoPlayer {
    fn drop(&mut self) {
        self.shared.playing.store(false, Ordering::Release);
        self.shared.gen_id.fetch_add(1, Ordering::AcqRel);
        self.shared.frames_cv.notify_all();
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_video_worker(
    ffmpeg: PathBuf,
    path: PathBuf,
    width: usize,
    height: usize,
    fps: f64,
    start_sec: f64,
    gen_id: u64,
    shared: Arc<SharedState>,
) {
    thread::spawn(move || {
        let vf = format!("fps={fps:.3},scale={width}:{height}");
        let start_arg = format!("{start_sec:.3}");
        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-v", "error", "-nostdin"]);
        if start_sec > 0.01 {
            cmd.args(["-ss", &start_arg]);
        }
        cmd.arg("-i")
            .arg(&path)
            .args([
                "-an",
                "-vf",
                &vf,
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let Ok(mut child) = cmd.spawn() else {
            shared.video_eof.store(true, Ordering::Release);
            return;
        };
        let Some(mut stdout) = child.stdout.take() else {
            shared.video_eof.store(true, Ordering::Release);
            return;
        };
        let mut child_guard = ChildGuard(Some(child));
        let frame_bytes = width * height * 4;
        let mut frame_idx: u64 = 0;

        loop {
            if shared.gen_id.load(Ordering::Acquire) != gen_id {
                break;
            }
            let mut buf = vec![0u8; frame_bytes];
            let mut filled = 0usize;
            while filled < frame_bytes {
                match stdout.read(&mut buf[filled..]) {
                    Ok(0) => break,
                    Ok(n) => filled += n,
                    Err(_) => {
                        filled = 0;
                        break;
                    }
                }
            }
            if filled < frame_bytes {
                break;
            }
            let pts_secs = start_sec + (frame_idx as f64 / fps.max(1.0));
            frame_idx += 1;

            let Ok(mut queue) = shared.frames.lock() else {
                break;
            };
            while queue.len() >= MAX_QUEUED_VIDEO_FRAMES
                && shared.gen_id.load(Ordering::Acquire) == gen_id
            {
                let (next_q, _) = shared
                    .frames_cv
                    .wait_timeout(queue, Duration::from_millis(30))
                    .unwrap_or_else(|p| p.into_inner());
                queue = next_q;
            }
            if shared.gen_id.load(Ordering::Acquire) != gen_id {
                break;
            }
            queue.push_back(VideoFrame {
                pts_secs,
                width,
                height,
                rgba: buf,
            });
            shared.frames_cv.notify_all();
        }

        drop(stdout);
        if let Some(mut c) = child_guard.take() {
            if shared.gen_id.load(Ordering::Acquire) == gen_id {
                let _ = c.wait();
            } else {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
        if shared.gen_id.load(Ordering::Acquire) == gen_id {
            shared.video_eof.store(true, Ordering::Release);
        }
    });
}

fn spawn_audio_worker(
    ffmpeg: PathBuf,
    path: PathBuf,
    start_sec: f64,
    gen_id: u64,
    shared: Arc<SharedState>,
) {
    thread::spawn(move || {
        let host = cpal::default_host();
        let Some(device) = host.default_output_device() else {
            shared.audio_eof.store(true, Ordering::Release);
            return;
        };
        let Ok(default_cfg) = device.default_output_config() else {
            shared.audio_eof.store(true, Ordering::Release);
            return;
        };
        let channels = default_cfg.channels().max(1);
        let sample_rate = default_cfg.sample_rate().max(8_000);
        let sample_format = default_cfg.sample_format();
        let stream_cfg: StreamConfig = default_cfg.into();

        shared.audio_sample_rate.store(sample_rate as u64, Ordering::Release);
        let max_samples = (sample_rate as usize * channels as usize) / 2; // ~0.5s PCM buffer
        let pcm = Arc::new((Mutex::new(VecDeque::<f32>::with_capacity(max_samples)), Condvar::new()));

        let stream = match build_audio_stream(
            &device,
            &stream_cfg,
            sample_format,
            channels as usize,
            gen_id,
            Arc::clone(&shared),
            Arc::clone(&pcm),
        ) {
            Some(s) => s,
            None => {
                shared.audio_eof.store(true, Ordering::Release);
                return;
            }
        };
        if stream.play().is_err() {
            shared.audio_eof.store(true, Ordering::Release);
            return;
        }
        shared.audio_active.store(true, Ordering::Release);

        let start_arg = format!("{start_sec:.3}");
        let ch_arg = channels.to_string();
        let sr_arg = sample_rate.to_string();
        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-v", "error", "-nostdin"]);
        if start_sec > 0.01 {
            cmd.args(["-ss", &start_arg]);
        }
        cmd.arg("-i")
            .arg(&path)
            .args([
                "-vn",
                "-f",
                "f32le",
                "-ac",
                &ch_arg,
                "-ar",
                &sr_arg,
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let Ok(mut child) = cmd.spawn() else {
            shared.audio_eof.store(true, Ordering::Release);
            return;
        };
        let Some(mut stdout) = child.stdout.take() else {
            shared.audio_eof.store(true, Ordering::Release);
            return;
        };
        let mut child_guard = ChildGuard(Some(child));
        let mut raw_buf = [0u8; 8192];

        loop {
            if shared.gen_id.load(Ordering::Acquire) != gen_id {
                break;
            }
            let read_len = match stdout.read(&mut raw_buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            let usable = read_len - (read_len % 4);
            if usable == 0 {
                continue;
            }

            let (lock, cv) = &*pcm;
            let Ok(mut q) = lock.lock() else {
                break;
            };
            while q.len() >= max_samples && shared.gen_id.load(Ordering::Acquire) == gen_id {
                let (nq, _) = cv
                    .wait_timeout(q, Duration::from_millis(25))
                    .unwrap_or_else(|p| p.into_inner());
                q = nq;
            }
            if shared.gen_id.load(Ordering::Acquire) != gen_id {
                break;
            }
            for bytes in raw_buf[..usable].chunks_exact(4) {
                let s = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                q.push_back(s);
            }
        }

        drop(stdout);
        if let Some(mut c) = child_guard.take() {
            if shared.gen_id.load(Ordering::Acquire) == gen_id {
                let _ = c.wait();
            } else {
                let _ = c.kill();
                let _ = c.wait();
            }
        }

        // Wait briefly for remaining buffered audio to drain unless stopped/seeked.
        while shared.gen_id.load(Ordering::Acquire) == gen_id {
            let empty = pcm.0.lock().map_or(true, |q| q.is_empty());
            if empty {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }

        if shared.gen_id.load(Ordering::Acquire) == gen_id {
            shared.audio_eof.store(true, Ordering::Release);
        }
        drop(stream);
    });
}

fn build_audio_stream(
    device: &cpal::Device,
    cfg: &StreamConfig,
    format: SampleFormat,
    channels: usize,
    gen_id: u64,
    shared: Arc<SharedState>,
    pcm: Arc<(Mutex<VecDeque<f32>>, Condvar)>,
) -> Option<cpal::Stream> {
    match format {
        SampleFormat::F32 => build_typed_stream::<f32>(device, cfg, channels, gen_id, shared, pcm),
        SampleFormat::I16 => build_typed_stream::<i16>(device, cfg, channels, gen_id, shared, pcm),
        SampleFormat::I32 => build_typed_stream::<i32>(device, cfg, channels, gen_id, shared, pcm),
        SampleFormat::U16 => build_typed_stream::<u16>(device, cfg, channels, gen_id, shared, pcm),
        SampleFormat::F64 => build_typed_stream::<f64>(device, cfg, channels, gen_id, shared, pcm),
        _ => None,
    }
}

fn build_typed_stream<T: SizedSample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    cfg: &StreamConfig,
    channels: usize,
    gen_id: u64,
    shared: Arc<SharedState>,
    pcm: Arc<(Mutex<VecDeque<f32>>, Condvar)>,
) -> Option<cpal::Stream> {
    device
        .build_output_stream(
            *cfg,
            move |data: &mut [T], _| {
                let active_gen = shared.gen_id.load(Ordering::Relaxed) == gen_id;
                let playing = active_gen && shared.playing.load(Ordering::Relaxed);
                let muted = shared.muted.load(Ordering::Relaxed);
                let vol = f32::from_bits(shared.volume_bits.load(Ordering::Relaxed));

                if !playing {
                    for slot in data.iter_mut() {
                        *slot = T::from_sample(0.0);
                    }
                    return;
                }

                let (lock, cv) = &*pcm;
                let mut popped_samples = 0usize;
                if let Ok(mut q) = lock.lock() {
                    let avail = q.len() - (q.len() % channels.max(1));
                    let take = data.len().min(avail);
                    for slot in data[..take].iter_mut() {
                        let raw = q.pop_front().unwrap_or(0.0);
                        let out_s = if muted { 0.0 } else { (raw * vol).clamp(-1.0, 1.0) };
                        *slot = T::from_sample(out_s);
                    }
                    popped_samples = take;
                    if take > 0 {
                        cv.notify_all();
                    }
                }
                for slot in data[popped_samples..].iter_mut() {
                    *slot = T::from_sample(0.0);
                }
                if popped_samples > 0 {
                    shared
                        .audio_frames_played
                        .fetch_add((popped_samples / channels.max(1)) as u64, Ordering::Relaxed);
                }
            },
            |_| {},
            None,
        )
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn parses_ffprobe_stream_meta_and_scales_even_dimensions() {
        assert_eq!(scaled_even_dimensions(3840, 2160, 1280), (1280, 720));
        assert_eq!(scaled_even_dimensions(1921, 1081, 1280), (1280, 720));
        assert_eq!(scaled_even_dimensions(640, 360, 1280), (640, 360));

        let sample = "\
[STREAM]
codec_type=video
width=1920
height=1080
r_frame_rate=30000/1001
avg_frame_rate=30000/1001
[/STREAM]
[STREAM]
codec_type=audio
[/STREAM]
[FORMAT]
duration=12.500000
[/FORMAT]
";
        let meta = parse_stream_meta(sample, 1280).unwrap();
        assert_eq!((meta.orig_width, meta.orig_height), (1920, 1080));
        assert_eq!((meta.frame_width, meta.frame_height), (1280, 720));
        assert!((meta.fps - 29.97).abs() < 0.05);
        assert!((meta.duration_secs - 12.5).abs() < 0.01);
        assert!(meta.has_audio);
    }

    #[test]
    fn streams_synthetic_ffmpeg_video_with_play_pause_and_seek() {
        let Some(ffmpeg) = find_tool_bin("ffmpeg") else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("glaza-video-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mp4 = dir.join("clip.mp4");

        let status = Command::new(&ffmpeg)
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=duration=1.2:size=320x240:rate=15",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1.2",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&mp4)
            .status()
            .unwrap();
        if !status.success() {
            let _ = fs::remove_dir_all(&dir);
            return;
        }

        let mut player = PlatformVideoPlayer::open(&mp4, 1280).unwrap();
        assert_eq!(player.meta.frame_width, 320);
        assert_eq!(player.meta.frame_height, 240);
        assert!(player.meta.has_audio);
        assert!(player.meta.duration_secs >= 1.0);

        player.play();
        assert!(player.is_playing());
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut first_frame = None;
        while Instant::now() < deadline {
            if let Some(f) = player.poll_frame() {
                first_frame = Some(f);
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        let f = first_frame.expect("expected decoded video frame from ffmpeg pipe");
        assert_eq!((f.width, f.height), (320, 240));
        assert_eq!(f.rgba.len(), 320 * 240 * 4);

        player.pause();
        assert!(!player.is_playing());

        player.seek(0.5);
        player.play();
        let seek_deadline = Instant::now() + Duration::from_secs(3);
        let mut seek_frame = None;
        while Instant::now() < seek_deadline {
            if let Some(f2) = player.poll_frame()
                && f2.pts_secs >= 0.45
            {
                seek_frame = Some(f2);
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        assert!(seek_frame.is_some(), "expected seeked frame >= 0.45s");

        drop(player);
        let _ = fs::remove_dir_all(&dir);
    }
}
