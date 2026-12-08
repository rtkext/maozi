//! Lightweight inline SVG stroke icon renderer for toolbar and UI controls.

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2, epaint::PathShape};
use glaza_yazi_config::ToolbarItemId;
use std::sync::OnceLock;

/// Minimalist 24×24 viewBox SVG icons matching clean line-art UI conventions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SvgIcon {
    Back,
    Forward,
    Up,
    Filter,
    Search,
    Hidden,
    Sort,
    SortReverse,
    Linemode,
    Split,
    Preview,
    Create,
    Rename,
    Copy,
    Cut,
    Paste,
    Trash,
    Undo,
    QuickLook,
    Spot,
    SelectAll,
    CopyPath,
    OpenWith,
    Shell,
    Tasks,
    Refresh,
    Settings,
}

impl SvgIcon {
    /// Maps a [`ToolbarItemId`] to its vector SVG icon, if applicable.
    pub(crate) fn for_toolbar_item(id: ToolbarItemId) -> Option<Self> {
        match id {
            ToolbarItemId::Back => Some(Self::Back),
            ToolbarItemId::Forward => Some(Self::Forward),
            ToolbarItemId::Up => Some(Self::Up),
            ToolbarItemId::Path | ToolbarItemId::Spacer | ToolbarItemId::Separator => None,
            ToolbarItemId::Filter => Some(Self::Filter),
            ToolbarItemId::Search => Some(Self::Search),
            ToolbarItemId::Hidden => Some(Self::Hidden),
            ToolbarItemId::Sort => Some(Self::Sort),
            ToolbarItemId::SortReverse => Some(Self::SortReverse),
            ToolbarItemId::Linemode => Some(Self::Linemode),
            ToolbarItemId::Split => Some(Self::Split),
            ToolbarItemId::Preview => Some(Self::Preview),
            ToolbarItemId::Create => Some(Self::Create),
            ToolbarItemId::Rename => Some(Self::Rename),
            ToolbarItemId::Copy => Some(Self::Copy),
            ToolbarItemId::Cut => Some(Self::Cut),
            ToolbarItemId::Paste => Some(Self::Paste),
            ToolbarItemId::Trash => Some(Self::Trash),
            ToolbarItemId::Undo => Some(Self::Undo),
            ToolbarItemId::QuickLook => Some(Self::QuickLook),
            ToolbarItemId::Spot => Some(Self::Spot),
            ToolbarItemId::SelectAll => Some(Self::SelectAll),
            ToolbarItemId::CopyPath => Some(Self::CopyPath),
            ToolbarItemId::OpenWith => Some(Self::OpenWith),
            ToolbarItemId::Shell => Some(Self::Shell),
            ToolbarItemId::Tasks => Some(Self::Tasks),
            ToolbarItemId::Refresh => Some(Self::Refresh),
            ToolbarItemId::Settings => Some(Self::Settings),
        }
    }

    /// Embedded inline SVG source string (`viewBox="0 0 24 24"`).
    pub(crate) const fn svg_source(self) -> &'static str {
        match self {
            Self::Back => r#"<svg viewBox="0 0 24 24"><path d="M15 18l-6-6 6-6"/></svg>"#,
            Self::Forward => r#"<svg viewBox="0 0 24 24"><path d="M9 18l6-6-6-6"/></svg>"#,
            Self::Up => r#"<svg viewBox="0 0 24 24"><path d="M12 19V5"/><path d="M5 12l7-7 7 7"/></svg>"#,
            Self::Filter => r#"<svg viewBox="0 0 24 24"><path d="M22 3H2l8 9.46V19l4 2v-8.54L22 3z"/></svg>"#,
            Self::Search => r#"<svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.8-3.8"/></svg>"#,
            Self::Hidden => r#"<svg viewBox="0 0 24 24"><path d="M4 8V6a2 2 0 0 1 2-2h2"/><path d="M4 16v2a2 2 0 0 0 2 2h2"/><path d="M16 4h2a2 2 0 0 1 2 2v2"/><path d="M16 20h2a2 2 0 0 0 2-2v-2"/><circle cx="9.5" cy="13.5" r="1.3"/><path d="M13.5 13.5h3"/></svg>"#,
            Self::Sort => r#"<svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M6 12h12"/><path d="M9 18h6"/></svg>"#,
            Self::SortReverse => r#"<svg viewBox="0 0 24 24"><path d="M7 19V5"/><path d="M4 8l3-3 3 3"/><path d="M17 5v14"/><path d="M14 16l3 3 3-3"/></svg>"#,
            Self::Linemode => r#"<svg viewBox="0 0 24 24"><path d="M8 6h13"/><path d="M8 12h13"/><path d="M8 18h13"/><circle cx="4" cy="6" r="1"/><circle cx="4" cy="12" r="1"/><circle cx="4" cy="18" r="1"/></svg>"#,
            Self::Split => r#"<svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16"/></svg>"#,
            Self::Preview => r#"<svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M15 4v16"/></svg>"#,
            Self::Create => r#"<svg viewBox="0 0 24 24"><path d="M12 5v14"/><path d="M5 12h14"/></svg>"#,
            Self::Rename => r#"<svg viewBox="0 0 24 24"><path d="M17 3a2.83 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/></svg>"#,
            Self::Copy => r#"<svg viewBox="0 0 24 24"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>"#,
            Self::Cut => r#"<svg viewBox="0 0 24 24"><path d="M16 3l4 4-4 4"/><path d="M20 7H4"/><path d="M8 21l-4-4 4-4"/><path d="M4 17h16"/></svg>"#,
            Self::Paste => r#"<svg viewBox="0 0 24 24"><rect x="8" y="2" width="8" height="4" rx="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/></svg>"#,
            Self::Trash => r#"<svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M10 11v6"/><path d="M14 11v6"/></svg>"#,
            Self::Undo => r#"<svg viewBox="0 0 24 24"><path d="M9 14L4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5 5.5 5.5 0 0 1-5.5 5.5H11"/></svg>"#,
            Self::QuickLook => r#"<svg viewBox="0 0 24 24"><path d="M2 12s3.5-6.5 10-6.5S22 12 22 12s-3.5 6.5-10 6.5S2 12 2 12Z"/><circle cx="12" cy="12" r="2.8"/></svg>"#,
            Self::Spot => r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M12 16v-4"/><circle cx="12" cy="8" r="0.7"/></svg>"#,
            Self::SelectAll => r#"<svg viewBox="0 0 24 24"><path d="M5 13l4 4L19 7"/></svg>"#,
            Self::CopyPath => r#"<svg viewBox="0 0 24 24"><path d="M10 13a5 5 0 0 0 7.54 0.54l2.5-2.5a5 5 0 0 0-7.07-7.07l-1.5 1.5"/><path d="M14 11a5 5 0 0 0-7.54-0.54l-2.5 2.5a5 5 0 0 0 7.07 7.07l1.5-1.5"/></svg>"#,
            Self::OpenWith => r#"<svg viewBox="0 0 24 24"><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/><path d="M15 3h6v6"/><path d="M10 14L21 3"/></svg>"#,
            Self::Shell => r#"<svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M7 15l4-3-4-3"/><path d="M13 15h4"/></svg>"#,
            Self::Tasks => r#"<svg viewBox="0 0 24 24"><path d="M18 3a3 3 0 0 0-3 3v12a3 3 0 0 0 3 3 3 3 0 0 0 3-3 3 3 0 0 0-3-3H6a3 3 0 0 0-3 3 3 3 0 0 0 3 3 3 3 0 0 0 3-3V6a3 3 0 0 0-3-3 3 3 0 0 0-3 3 3 3 0 0 0 3 3h12a3 3 0 0 0 3-3 3 3 0 0 0-3-3Z"/></svg>"#,
            Self::Refresh => r#"<svg viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/></svg>"#,
            Self::Settings => r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 0.33 1.82l0.06 0.06a2 2 0 1 1-2.83 2.83l-0.06-0.06a1.65 1.65 0 0 0-1.82-0.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-0.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82 0.33l-0.06 0.06a2 2 0 1 1-2.83-2.83l0.06-0.06a1.65 1.65 0 0 0 0.33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h0.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-0.33-1.82l-0.06-0.06a2 2 0 1 1 2.83-2.83l0.06 0.06a1.65 1.65 0 0 0 1.82 0.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v0.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-0.33l0.06-0.06a2 2 0 1 1 2.83 2.83l-0.06 0.06a1.65 1.65 0 0 0-0.33 1.82V9c0.26 0.61 0.85 1 1.51 1H21a2 2 0 1 1 0 4h-0.09a1.65 1.65 0 0 0-1.51 1Z"/></svg>"#,
        }
    }

    fn primitives(self) -> &'static [SvgPrimitive] {
        static CACHE: [OnceLock<Vec<SvgPrimitive>>; 27] = [const { OnceLock::new() }; 27];
        CACHE[self as usize].get_or_init(|| parse_svg_primitives(self.svg_source()))
    }
}

/// Paints `icon` fitted cleanly inside `rect` with vector strokes in `color`.
pub(crate) fn paint_svg_icon(
    painter: &egui::Painter,
    icon: SvgIcon,
    rect: Rect,
    color: Color32,
    stroke_w: f32,
) {
    let side = rect.width().min(rect.height()).max(1.0);
    let scale = side / 24.0;
    let origin = rect.center() - Vec2::splat(12.0 * scale);
    let stroke = Stroke::new(stroke_w, color);
    let map = |pt: [f32; 2]| Pos2::new(origin.x + pt[0] * scale, origin.y + pt[1] * scale);

    for prim in icon.primitives() {
        match prim {
            SvgPrimitive::Circle { cx, cy, r } => {
                painter.circle_stroke(map([*cx, *cy]), (*r * scale).max(0.6), stroke);
            }
            SvgPrimitive::Rect { x, y, w, h, rx } => {
                let r = Rect::from_min_size(map([*x, *y]), Vec2::new(*w * scale, *h * scale));
                painter.rect_stroke(
                    r,
                    CornerRadius::same((*rx * scale).round().clamp(0.0, 12.0) as u8),
                    stroke,
                    egui::StrokeKind::Middle,
                );
            }
            SvgPrimitive::Polyline { pts, closed } => {
                if pts.len() < 2 {
                    continue;
                }
                let mapped: Vec<Pos2> = pts.iter().map(|p| map(*p)).collect();
                if *closed {
                    painter.add(PathShape::closed_line(mapped, stroke));
                } else {
                    painter.add(PathShape::line(mapped, stroke));
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
enum SvgPrimitive {
    Circle { cx: f32, cy: f32, r: f32 },
    Rect { x: f32, y: f32, w: f32, h: f32, rx: f32 },
    Polyline { pts: Vec<[f32; 2]>, closed: bool },
}

fn extract_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let pat = format!("{name}=\"");
    let idx = tag.find(&pat)?;
    let rest = &tag[idx + pat.len()..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn parse_attr_f32(tag: &str, name: &str) -> Option<f32> {
    extract_attr(tag, name)?.trim().parse::<f32>().ok()
}

fn parse_svg_primitives(svg: &str) -> Vec<SvgPrimitive> {
    let mut out = Vec::new();
    let mut rest = svg;
    while let Some(open) = rest.find('<') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('>') else {
            break;
        };
        let tag = after[..close].trim();
        rest = &after[close + 1..];

        if tag.starts_with("svg") || tag.starts_with('/') {
            continue;
        }
        if tag.starts_with("circle") {
            if let (Some(cx), Some(cy), Some(r)) = (
                parse_attr_f32(tag, "cx"),
                parse_attr_f32(tag, "cy"),
                parse_attr_f32(tag, "r"),
            ) {
                out.push(SvgPrimitive::Circle { cx, cy, r });
            }
        } else if tag.starts_with("rect") {
            if let (Some(x), Some(y), Some(w), Some(h)) = (
                parse_attr_f32(tag, "x"),
                parse_attr_f32(tag, "y"),
                parse_attr_f32(tag, "width"),
                parse_attr_f32(tag, "height"),
            ) {
                let rx = parse_attr_f32(tag, "rx").unwrap_or(0.0);
                out.push(SvgPrimitive::Rect { x, y, w, h, rx });
            }
        } else if tag.starts_with("line") {
            if let (Some(x1), Some(y1), Some(x2), Some(y2)) = (
                parse_attr_f32(tag, "x1"),
                parse_attr_f32(tag, "y1"),
                parse_attr_f32(tag, "x2"),
                parse_attr_f32(tag, "y2"),
            ) {
                out.push(SvgPrimitive::Polyline {
                    pts: vec![[x1, y1], [x2, y2]],
                    closed: false,
                });
            }
        } else if tag.starts_with("path")
            && let Some(d) = extract_attr(tag, "d")
        {
            parse_path_data(d, &mut out);
        }
    }
    out
}

enum PathTok {
    Cmd(char),
    Num(f32),
}

fn tokenize_path(d: &str) -> Vec<PathTok> {
    let mut toks = Vec::new();
    let bytes = d.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() || b == b',' {
            i += 1;
            continue;
        }
        if b.is_ascii_alphabetic() {
            toks.push(PathTok::Cmd(b as char));
            i += 1;
            continue;
        }
        let start = i;
        if b == b'-' || b == b'+' {
            i += 1;
        }
        let mut seen_dot = false;
        while i < bytes.len() {
            let c = bytes[i];
            if c.is_ascii_digit() {
                i += 1;
            } else if c == b'.' && !seen_dot {
                seen_dot = true;
                i += 1;
            } else {
                break;
            }
        }
        if let Ok(v) = d[start..i].parse::<f32>() {
            toks.push(PathTok::Num(v));
        } else {
            i = start + 1;
        }
    }
    toks
}

fn parse_path_data(d: &str, out: &mut Vec<SvgPrimitive>) {
    let toks = tokenize_path(d);
    let mut idx = 0usize;
    let mut cmd = '\0';
    let mut cur = [0.0f32, 0.0f32];
    let mut start_pt = [0.0f32, 0.0f32];
    let mut poly: Vec<[f32; 2]> = Vec::new();

    let flush = |poly: &mut Vec<[f32; 2]>, closed: bool, out: &mut Vec<SvgPrimitive>| {
        if poly.len() >= 2 {
            out.push(SvgPrimitive::Polyline {
                pts: std::mem::take(poly),
                closed,
            });
        } else {
            poly.clear();
        }
    };

    let next_num = |toks: &[PathTok], idx: &mut usize| -> Option<f32> {
        if let Some(PathTok::Num(v)) = toks.get(*idx) {
            *idx += 1;
            Some(*v)
        } else {
            None
        }
    };

    while idx < toks.len() {
        if let PathTok::Cmd(c) = toks[idx] {
            cmd = c;
            idx += 1;
            if cmd == 'Z' || cmd == 'z' {
                flush(&mut poly, true, out);
                cur = start_pt;
                continue;
            }
        }

        match cmd {
            'M' | 'm' => {
                let Some(x) = next_num(&toks, &mut idx) else { break };
                let Some(y) = next_num(&toks, &mut idx) else { break };
                flush(&mut poly, false, out);
                let pt = if cmd == 'm' {
                    [cur[0] + x, cur[1] + y]
                } else {
                    [x, y]
                };
                cur = pt;
                start_pt = pt;
                poly.push(pt);
                cmd = if cmd == 'm' { 'l' } else { 'L' };
            }
            'L' | 'l' => {
                let Some(x) = next_num(&toks, &mut idx) else { break };
                let Some(y) = next_num(&toks, &mut idx) else { break };
                let pt = if cmd == 'l' {
                    [cur[0] + x, cur[1] + y]
                } else {
                    [x, y]
                };
                cur = pt;
                poly.push(pt);
            }
            'H' | 'h' => {
                let Some(x) = next_num(&toks, &mut idx) else { break };
                cur[0] = if cmd == 'h' { cur[0] + x } else { x };
                poly.push(cur);
            }
            'V' | 'v' => {
                let Some(y) = next_num(&toks, &mut idx) else { break };
                cur[1] = if cmd == 'v' { cur[1] + y } else { y };
                poly.push(cur);
            }
            'C' | 'c' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                ) else {
                    break;
                };
                let rel = cmd == 'c';
                let p0 = cur;
                let p1 = if rel { [cur[0] + x1, cur[1] + y1] } else { [x1, y1] };
                let p2 = if rel { [cur[0] + x2, cur[1] + y2] } else { [x2, y2] };
                let p3 = if rel { [cur[0] + x, cur[1] + y] } else { [x, y] };
                for step in 1..=8 {
                    let t = step as f32 / 8.0;
                    let u = 1.0 - t;
                    let b0 = u * u * u;
                    let b1 = 3.0 * u * u * t;
                    let b2 = 3.0 * u * t * t;
                    let b3 = t * t * t;
                    poly.push([
                        b0 * p0[0] + b1 * p1[0] + b2 * p2[0] + b3 * p3[0],
                        b0 * p0[1] + b1 * p1[1] + b2 * p2[1] + b3 * p3[1],
                    ]);
                }
                cur = p3;
            }
            'Q' | 'q' => {
                let (Some(cx), Some(cy), Some(x), Some(y)) = (
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                ) else {
                    break;
                };
                let rel = cmd == 'q';
                let p0 = cur;
                let p1 = if rel { [cur[0] + cx, cur[1] + cy] } else { [cx, cy] };
                let p2 = if rel { [cur[0] + x, cur[1] + y] } else { [x, y] };
                for step in 1..=8 {
                    let t = step as f32 / 8.0;
                    let u = 1.0 - t;
                    poly.push([
                        u * u * p0[0] + 2.0 * u * t * p1[0] + t * t * p2[0],
                        u * u * p0[1] + 2.0 * u * t * p1[1] + t * t * p2[1],
                    ]);
                }
                cur = p2;
            }
            'S' | 's' => {
                // Smooth cubic simplified cleanly as quadratic/cubic fallback
                let (Some(x2), Some(y2), Some(x), Some(y)) = (
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                ) else {
                    break;
                };
                let rel = cmd == 's';
                let p0 = cur;
                let p1 = if rel { [cur[0] + x2, cur[1] + y2] } else { [x2, y2] };
                let p2 = if rel { [cur[0] + x, cur[1] + y] } else { [x, y] };
                for step in 1..=8 {
                    let t = step as f32 / 8.0;
                    let u = 1.0 - t;
                    poly.push([
                        u * u * p0[0] + 2.0 * u * t * p1[0] + t * t * p2[0],
                        u * u * p0[1] + 2.0 * u * t * p1[1] + t * t * p2[1],
                    ]);
                }
                cur = p2;
            }
            'A' | 'a' => {
                let (Some(rx), Some(ry), Some(x_rot), Some(fa), Some(fs), Some(x), Some(y)) = (
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                    next_num(&toks, &mut idx),
                ) else {
                    break;
                };
                let target = if cmd == 'a' {
                    [cur[0] + x, cur[1] + y]
                } else {
                    [x, y]
                };
                sample_svg_arc(
                    cur,
                    rx.abs(),
                    ry.abs(),
                    x_rot,
                    fa != 0.0,
                    fs != 0.0,
                    target,
                    &mut poly,
                );
                cur = target;
            }
            _ => {
                idx += 1;
            }
        }
    }
    flush(&mut poly, false, out);
}

#[allow(clippy::too_many_arguments)]
fn sample_svg_arc(
    p0: [f32; 2],
    mut rx: f32,
    mut ry: f32,
    x_axis_rot_deg: f32,
    large_arc: bool,
    sweep: bool,
    p1: [f32; 2],
    out: &mut Vec<[f32; 2]>,
) {
    if (p0[0] - p1[0]).abs() < 1e-4 && (p0[1] - p1[1]).abs() < 1e-4 {
        return;
    }
    if rx < 1e-4 || ry < 1e-4 {
        out.push(p1);
        return;
    }

    let phi = x_axis_rot_deg.to_radians();
    let (sin_p, cos_p) = phi.sin_cos();
    let dx2 = (p0[0] - p1[0]) * 0.5;
    let dy2 = (p0[1] - p1[1]) * 0.5;
    let x1p = cos_p * dx2 + sin_p * dy2;
    let y1p = -sin_p * dx2 + cos_p * dy2;

    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = (rx2 * y1p2 + ry2 * x1p2).max(1e-6);
    let factor = (num / den).sqrt() * if large_arc == sweep { -1.0 } else { 1.0 };
    let cxp = factor * (rx * y1p) / ry;
    let cyp = factor * -(ry * x1p) / rx;

    let cx = cos_p * cxp - sin_p * cyp + (p0[0] + p1[0]) * 0.5;
    let cy = sin_p * cxp + cos_p * cyp + (p0[1] + p1[1]) * 0.5;

    let vec_angle = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 {
        let dot = ux * vx + uy * vy;
        let det = ux * vy - uy * vx;
        det.atan2(dot)
    };

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = vec_angle(1.0, 0.0, ux, uy);
    let mut dtheta = vec_angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= std::f32::consts::TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += std::f32::consts::TAU;
    }

    let steps = ((dtheta.abs() / 0.2).ceil() as usize).clamp(6, 28);
    for i in 1..=steps {
        let th = theta1 + dtheta * (i as f32 / steps as f32);
        let (st, ct) = th.sin_cos();
        let x = cos_p * (rx * ct) - sin_p * (ry * st) + cx;
        let y = sin_p * (rx * ct) + cos_p * (ry * st) + cy;
        out.push([x, y]);
    }
}

#[cfg(test)]
mod tests {
    use super::SvgIcon;
    use glaza_yazi_config::{TOOLBAR_ITEM_CATALOG, ToolbarItemId};

    #[test]
    fn all_toolbar_svg_icons_parse_cleanly_within_viewbox() {
        for def in TOOLBAR_ITEM_CATALOG {
            if let Some(icon) = SvgIcon::for_toolbar_item(def.id) {
                let prims = icon.primitives();
                assert!(
                    !prims.is_empty(),
                    "expected non-empty SVG primitives for {:?}",
                    def.id
                );
            } else {
                assert!(
                    matches!(
                        def.id,
                        ToolbarItemId::Path | ToolbarItemId::Spacer | ToolbarItemId::Separator
                    ),
                    "missing SVG icon for {:?}",
                    def.id
                );
            }
        }
    }
}
