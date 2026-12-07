//! RotaSim's loading screen (no interface theme with a logo of its own: that one keeps the
//! layout it was made for, `loading`). The map's picture fills the screen, darkened; the
//! wordmark small at the top left; the map's name large at the bottom left; under it a line
//! with stops along it, which a bus drives as the map loads; and on the right a card of tips
//! the player turns with ← and → (or a click on its arrows, or on the card), which then stands
//! a while before the next comes by itself.

use super::*;
use std::path::{Path, PathBuf};

/// The stops along the line (the start and the end among them).
const STOPS: usize = 6;
/// The longest side the map's picture is kept at (it is darkened and stretched: no more is
/// seen).
const PICTURE_MAX: u32 = 1024;

/// What the loading screen shows, apart from its look.
pub struct LoadingShown<'a> {
    pub title: &'a str,
    pub progress: f32,
    pub opacity: f32,
    pub clock: f32,
    /// The tip, how far it is faded in, its number (from 0) and how many there are.
    pub tip: (&'a str, f32, usize, usize),
    /// The map's `picture.jpg`, where it has one.
    pub picture: Option<&'a Path>,
    /// Where the mouse is (screen pixels), for the arrows lit under it.
    pub cursor: (f32, f32),
    /// How far the live scene behind (`loading_scene`) has come up, 0..1: the background
    /// and the picture give way to it, and a shade under the texts keeps them readable.
    pub live: f32,
}

/// A vertical shade, `h` pixels: clear at the top, `rgb` at `alpha` at the bottom.
pub(super) fn scrim(h: u32, rgb: [u8; 3], alpha: u8) -> Vec<u8> {
    let mut px = Vec::with_capacity(h as usize * 4);
    for y in 0..h {
        let t = (y as f32 + 0.5) / h.max(1) as f32;
        // (eased: most of the shade low down, where the texts are)
        let k = t * t * (3.0 - 2.0 * t);
        px.extend_from_slice(&[rgb[0], rgb[1], rgb[2], (alpha as f32 * k).round() as u8]);
    }
    px
}

/// Where the tip card's arrows were drawn (screen pixels), for a click.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TipHits {
    pub prev: [f32; 4],
    pub next: [f32; 4],
    pub card: [f32; 4],
}

impl TipHits {
    /// The way a click at `(x, y)` turns the tips: -1, 1, or none.
    pub fn at(&self, x: f32, y: f32) -> Option<i32> {
        let inside = |r: [f32; 4]| x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3];
        if inside(self.prev) {
            Some(-1)
        } else if inside(self.next) || inside(self.card) {
            Some(1)
        } else {
            None
        }
    }
}

/// The map's picture, decoded once and kept small (RGBA, its size).
pub(super) type Picture = (PathBuf, u32, u32, Vec<u8>);

fn read_picture(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::open(path).ok()?;
    let img = img.thumbnail(PICTURE_MAX, PICTURE_MAX).to_rgba8();
    Some((img.width(), img.height(), img.into_raw()))
}

/// The picture darkened towards `bg` (more at the bottom and the left, where the texts are),
/// with its alpha `alpha`.
pub(super) fn shade_picture(w: u32, h: u32, px: &[u8], bg: [u8; 3], alpha: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(px.len());
    for y in 0..h {
        let fy = y as f32 / h.max(1) as f32;
        for x in 0..w {
            let fx = x as f32 / w.max(1) as f32;
            // how much of the picture shows: 45 % at the top right, 10 % at the bottom left
            let keep = (0.45 - 0.28 * fy * fy - 0.12 * (1.0 - fx)).clamp(0.08, 0.45);
            let i = ((y * w + x) * 4) as usize;
            for c in 0..3 {
                let v = px[i + c] as f32 * keep + bg[c] as f32 * (1.0 - keep);
                out.push(v.round().clamp(0.0, 255.0) as u8);
            }
            out.push(alpha);
        }
    }
    out
}

/// A disc of `d` pixels across, `color`, with a hole of `hole` of its size (0: none).
pub(super) fn disc(d: u32, color: [u8; 4], hole: f32) -> Vec<u8> {
    let r = d as f32 * 0.5;
    let inner = r * hole;
    let mut out = Vec::with_capacity((d * d * 4) as usize);
    for y in 0..d {
        for x in 0..d {
            let dist = ((x as f32 + 0.5 - r).powi(2) + (y as f32 + 0.5 - r).powi(2)).sqrt();
            let outer = (r - dist + 0.5).clamp(0.0, 1.0);
            let cut = if hole > 0.0 { (dist - inner + 0.5).clamp(0.0, 1.0) } else { 1.0 };
            let a = (color[3] as f32 * outer * cut).round() as u8;
            out.extend_from_slice(&[color[0], color[1], color[2], a]);
        }
    }
    out
}

/// A rectangle of `w` x `h` with corners of `radius`, `color`.
pub(super) fn rounded(w: u32, h: u32, radius: f32, color: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    let rad = radius.min(w as f32 * 0.5).min(h as f32 * 0.5);
    for y in 0..h {
        for x in 0..w {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let cx = px.clamp(rad, w as f32 - rad);
            let cy = py.clamp(rad, h as f32 - rad);
            let dist = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            let a = (rad - dist + 0.5).clamp(0.0, 1.0);
            out.extend_from_slice(&[color[0], color[1], color[2], (color[3] as f32 * a).round() as u8]);
        }
    }
    out
}

/// One of the game's icons (`directions_bus`), `size` pixels, in `color`.
fn icon(name: &str, size: u32, color: [u8; 4]) -> Vec<u8> {
    let mask = omsi_ui::icons::rasterize(name, size).unwrap_or_else(|| vec![0; (size * size) as usize]);
    let mut out = Vec::with_capacity(mask.len() * 4);
    for m in mask {
        out.extend_from_slice(&[color[0], color[1], color[2], (color[3] as u32 * m as u32 / 255) as u8]);
    }
    out
}

/// The tip cut into lines of at most `width` pixels (at most `max` lines, the last cut short).
pub(super) fn wrap(tc: &TextCache, text: &str, px: f32, width: f32, max: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if tc.width(&next, px) <= width || line.is_empty() {
            line = next;
        } else {
            lines.push(std::mem::take(&mut line));
            line = word.to_string();
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.len() > max {
        let rest = lines[max - 1..].join(" ");
        lines.truncate(max - 1);
        lines.push(clip_to(tc, &rest, px, width));
    }
    lines
}

impl Ui {
    /// RotaSim's loading screen (see the module).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn loading_rotasim(&mut self, r: &Renderer, scene: &mut Scene, width: f32, height: f32, scale: f32, look: &super::loading::LoadingLook, v: &LoadingShown) {
        let s = scale.max(0.5);
        let k = (v.opacity.clamp(0.0, 1.0) * 16.0).round() / 16.0;
        if k <= 0.0 {
            self.loading_hits = None;
            return;
        }
        let a = |x: f32| (x * k).round().clamp(0.0, 255.0) as u8;
        let with = |c: [u8; 3], al: u8| [c[0], c[1], c[2], al];
        let p = v.progress.clamp(0.0, 1.0);
        // (in steps: each one is a texture of its own)
        let live = (v.live.clamp(0.0, 1.0) * 8.0).round() / 8.0;
        let back = 255.0 * (1.0 - live);
        // the background: the map's picture, darkened, or the plain colour (giving way to the
        // live scene behind as it comes up)
        if back > 0.0 {
            let bg = self.text.solid(r, scene, with(look.bg, a(back)));
            scene.overlays.push((bg, [0.0, 0.0, width, height]));
        }
        if live > 0.0 {
            // the shade under the texts, and a lighter one under the wordmark
            let sh = 96;
            let low = self.text.cached(r, scene, ("\u{0}scrim-low".to_string(), 1, with(look.bg, a(235.0 * live))), (1, sh), || scrim(sh, look.bg, a(235.0 * live)));
            scene.overlays.push((low, [0.0, height * 0.45, width, height]));
            let high = self.text.cached(r, scene, ("\u{0}scrim-high".to_string(), 1, with(look.bg, a(150.0 * live))), (1, sh), || {
                let mut px = scrim(sh, look.bg, a(150.0 * live));
                // (upside down: dark at the top)
                let rows: Vec<[u8; 4]> = px.chunks(4).rev().map(|c| [c[0], c[1], c[2], c[3]]).collect();
                px = rows.concat();
                px
            });
            scene.overlays.push((high, [0.0, 0.0, width, (160.0 * scale.max(0.5)).min(height * 0.3)]));
        }
        if let Some(path) = v.picture.filter(|_| back > 0.0) {
            if self.loading_picture.as_ref().is_none_or(|p| p.0 != path) {
                self.loading_picture = read_picture(path).map(|(w, h, px)| (path.to_path_buf(), w, h, px));
                if self.loading_picture.is_none() {
                    // (none to read: not tried again every frame)
                    self.loading_picture = Some((path.to_path_buf(), 0, 0, Vec::new()));
                }
            }
            if let Some((_, pw, ph, px)) = self.loading_picture.as_ref().filter(|p| p.1 > 0) {
                let (pw, ph) = (*pw, *ph);
                let key = (format!("\u{0}loading-picture {}", path.display()), pw, with(look.bg, a(back)));
                let (bgc, al) = (look.bg, a(back));
                let tex = self.text.cached(r, scene, key, (pw, ph), || shade_picture(pw, ph, px, bgc, al));
                // ("cover": the screen filled, the picture's middle kept)
                let fit = (width / pw as f32).max(height / ph as f32);
                let (dw, dh) = (pw as f32 * fit, ph as f32 * fit);
                let (x0, y0) = ((width - dw) * 0.5, (height - dh) * 0.5);
                scene.overlays.push((tex, [x0, y0, x0 + dw, y0 + dh]));
            }
        }
        let margin = (56.0 * s).round();
        // the wordmark, small, top left
        let lw = (200.0 * s).min(width * 0.3).round() as u32;
        let lh = (lw as f32 * 303.0 / 1142.0).round().max(1.0) as u32;
        let ka = a(255.0);
        let mark = self.text.cached(r, scene, ("\u{0}wordmark".to_string(), lw, [255, 255, 255, ka]), (lw, lh), || {
            let mut px = omsi_ui::icons::rasterize_rgba(super::loading::WORDMARK, lw, lh).unwrap_or_else(|| vec![0; (lw * lh * 4) as usize]);
            for q in px.chunks_mut(4) {
                q[3] = (q[3] as u32 * ka as u32 / 255) as u8;
            }
            px
        });
        let top = (40.0 * s).round();
        scene.overlays.push((mark, [margin, top, margin + lw as f32, top + lh as f32]));
        // the line along the bottom: a track, the part done in the accent, the stops, the bus
        let narrow = width < 900.0 * s;
        let line_w = (width - margin * 2.0).round();
        let line_y = (height - margin - 18.0 * s).round();
        let thick = (4.0 * s).round().max(2.0);
        // (rounded ends: a bar of its own size, the part done drawn over the track)
        let (lw_px, th_px) = (line_w.max(1.0) as u32, thick as u32);
        let track = self.text.cached(r, scene, ("\u{0}bar-track".to_string(), lw_px * 4096 + th_px, with(look.track, a(255.0))), (lw_px, th_px), || rounded(lw_px, th_px, thick * 0.5, with(look.track, a(255.0))));
        scene.overlays.push((track, [margin, line_y - thick * 0.5, margin + line_w, line_y + thick * 0.5]));
        let bus_x = (margin + line_w * p).round();
        let done_w = (bus_x - margin).max(0.0);
        if done_w >= thick {
            // (a plain bar between two round caps: its width changes every frame)
            let r0 = thick * 0.5;
            let fill = self.text.solid(r, scene, with(look.accent, a(255.0)));
            scene.overlays.push((fill, [margin + r0, line_y - r0, bus_x - r0, line_y + r0]));
            let cap = self.text.cached(r, scene, ("\u{0}bar-cap".to_string(), th_px, with(look.accent, a(255.0))), (th_px, th_px), || disc(th_px, with(look.accent, a(255.0)), 0.0));
            scene.overlays.push((cap, [margin, line_y - r0, margin + thick, line_y + r0]));
            scene.overlays.push((cap, [bus_x - thick, line_y - r0, bus_x, line_y + r0]));
        }
        let dot = (14.0 * s).round() as u32;
        for i in 0..STOPS {
            let at = i as f32 / (STOPS - 1) as f32;
            let reached = p + 1e-3 >= at;
            let (c, hole) = if reached { (look.accent, 0.0) } else { (look.track, 0.45) };
            let tex = self.text.cached(r, scene, (format!("\u{0}stop{hole}"), dot, with(c, a(255.0))), (dot, dot), || disc(dot, with(c, a(255.0)), hole));
            let x = margin + line_w * at - dot as f32 * 0.5;
            scene.overlays.push((tex, [x, line_y - dot as f32 * 0.5, x + dot as f32, line_y + dot as f32 * 0.5]));
        }
        // the bus in an accent disc riding on the line, bobbing as it goes
        let badge = (40.0 * s).round() as u32;
        let bob = if p < 1.0 { (v.clock * 7.0).sin() * 1.5 * s } else { 0.0 };
        let by = (line_y - badge as f32 - 10.0 * s + bob).round();
        let bx = (bus_x - badge as f32 * 0.5).clamp(margin - badge as f32 * 0.5, margin + line_w - badge as f32 * 0.5);
        let disc_tex = self.text.cached(r, scene, ("\u{0}busdisc".to_string(), badge, with(look.accent, a(255.0))), (badge, badge), || disc(badge, with(look.accent, a(255.0)), 0.0));
        scene.overlays.push((disc_tex, [bx, by, bx + badge as f32, by + badge as f32]));
        let isz = (badge as f32 * 0.6).round() as u32;
        let ink_dark = [20, 16, 8];
        let bus = self.text.cached(r, scene, ("\u{0}busicon".to_string(), isz, with(ink_dark, a(255.0))), (isz, isz), || icon("directions_bus", isz, with(ink_dark, a(255.0))));
        let ix = bx + (badge - isz) as f32 * 0.5;
        let iy = by + (badge - isz) as f32 * 0.5;
        scene.overlays.push((bus, [ix, iy, ix + isz as f32, iy + isz as f32]));
        // the per cent at the end of the line
        let pct = self.text.label_op(r, scene, &format!("{:.0} %", p * 100.0), (18.0 * s).round() as u32 | BOLD, with(look.ink, 0), k);
        let py = line_y - 22.0 * s - pct.h as f32;
        scene.overlays.push((pct.tex, [margin + line_w - pct.w as f32, py, margin + line_w, py + pct.h as f32]));
        // the tip card: right, over the line (on a narrow screen: the whole width)
        let card_w = if narrow { line_w } else { (460.0 * s).min(width * 0.38).round() };
        let tip_px = (15.0 * s).round();
        let pad = (18.0 * s).round();
        let lines = wrap(&self.text, &omsi_ui::tr(v.tip.0), tip_px, card_w - pad * 2.0, 3);
        let line_h = (tip_px * 1.4).round();
        let head_px = (12.0 * s).round() as u32 | BOLD;
        let card_h = (pad * 2.0 + 20.0 * s + line_h * 3.0 + 14.0 * s).round();
        let cx = margin + line_w - card_w;
        let cy = (py - 18.0 * s - card_h).round();
        let card = self.text.cached(r, scene, (format!("\u{0}tipcard{card_h}"), card_w as u32, with(look.card, a(215.0))), (card_w as u32, card_h as u32), || rounded(card_w as u32, card_h as u32, 14.0 * s, with(look.card, a(215.0))));
        scene.overlays.push((card, [cx, cy, cx + card_w, cy + card_h]));
        let (_, fade, no, count) = v.tip;
        let head = format!("{}  {}/{}", omsi_ui::tr("Tips").to_uppercase(), no + 1, count);
        let hl = self.text.label_op(r, scene, &head, head_px, with(look.accent, 0), k);
        scene.overlays.push((hl.tex, [cx + pad, cy + pad, cx + pad + hl.w as f32, cy + pad + hl.h as f32]));
        // the arrows, at the top right of the card (lit under the mouse)
        let arrow = (26.0 * s).round();
        let mut hits = TipHits { card: [cx, cy, cx + card_w, cy + card_h], ..Default::default() };
        for (i, name) in ["chevron_left", "chevron_right"].into_iter().enumerate() {
            let ax = cx + card_w - pad - arrow * (2 - i) as f32 - 6.0 * s * (1 - i) as f32;
            let ay = cy + pad - 4.0 * s;
            let rect = [ax, ay, ax + arrow, ay + arrow];
            let hover = v.cursor.0 >= rect[0] && v.cursor.0 <= rect[2] && v.cursor.1 >= rect[1] && v.cursor.1 <= rect[3];
            let bgc = if hover { look.accent } else { look.track };
            let tex = self.text.cached(r, scene, (format!("\u{0}arrowbg{hover}"), arrow as u32, with(bgc, a(255.0))), (arrow as u32, arrow as u32), || disc(arrow as u32, with(bgc, a(255.0)), 0.0));
            scene.overlays.push((tex, rect));
            let isz = (arrow * 0.75).round() as u32;
            let ic = if hover { ink_dark } else { look.ink };
            let glyph = if omsi_ui::icons::svg(name).is_some() { name } else { "arrow_forward" };
            let it = self.text.cached(r, scene, (format!("\u{0}arrow{glyph}"), isz, with(ic, a(255.0))), (isz, isz), || icon(glyph, isz, with(ic, a(255.0))));
            let o = (arrow - isz as f32) * 0.5;
            scene.overlays.push((it, [ax + o, ay + o, ax + o + isz as f32, ay + o + isz as f32]));
            if i == 0 {
                hits.prev = rect;
            } else {
                hits.next = rect;
            }
        }
        self.loading_hits = Some(hits);
        let mut ty = cy + pad + 20.0 * s + 6.0 * s;
        for l in &lines {
            let t = self.text.label_op(r, scene, l, tip_px as u32, with(look.text, 0), k * fade);
            scene.overlays.push((t.tex, [cx + pad, ty, cx + pad + t.w as f32, ty + t.h as f32]));
            ty += line_h;
        }
        let hint = self.text.label_op(r, scene, &omsi_ui::tr("← → or a click: the next tip"), (11.0 * s).round() as u32, with(look.text, 0), k * 0.7);
        let hy = cy + card_h - pad - hint.h as f32 + 4.0 * s;
        scene.overlays.push((hint.tex, [cx + pad, hy, cx + pad + hint.w as f32, hy + hint.h as f32]));
        // the map's name, large, bottom left (over the card where the screen is narrow)
        let label = self.text.label_op(r, scene, &omsi_ui::tr("Loading the map").to_uppercase(), head_px, with(look.accent, 0), k);
        let title_px = (if narrow { 30.0 } else { 44.0 } * s).round() as u32 | BOLD;
        let room = if narrow { line_w } else { line_w - card_w - 32.0 * s };
        let title = clip_to(&self.text, v.title, (title_px & !BOLD) as f32, room);
        let t = self.text.label_op(r, scene, &title, title_px, with(look.ink, 0), k);
        let title_bottom = if narrow { cy - 14.0 * s } else { py - 6.0 * s };
        let ty = title_bottom - t.h as f32;
        let ly = ty - label.h as f32 - 6.0 * s;
        scene.overlays.push((label.tex, [margin, ly, margin + label.w as f32, ly + label.h as f32]));
        scene.overlays.push((t.tex, [margin, ty, margin + t.w as f32, ty + t.h as f32]));
    }

    /// A click on the loading screen at `(x, y)`: the way it turns the tips, if it does.
    pub fn loading_click(&self, x: f32, y: f32) -> Option<i32> {
        self.loading_hits?.at(x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_turns_the_tips_back_on_the_left_arrow_and_on_elsewhere_on_the_card() {
        let h = TipHits { prev: [10.0, 10.0, 20.0, 20.0], next: [30.0, 10.0, 40.0, 20.0], card: [0.0, 0.0, 50.0, 50.0] };
        assert_eq!(h.at(15.0, 15.0), Some(-1));
        assert_eq!(h.at(35.0, 15.0), Some(1));
        assert_eq!(h.at(25.0, 40.0), Some(1));
        assert_eq!(h.at(60.0, 60.0), None);
    }

    #[test]
    fn the_shade_is_clear_at_the_top_and_dark_at_the_bottom() {
        let px = scrim(32, [10, 20, 30], 200);
        assert_eq!(px.len(), 32 * 4);
        assert!(px[3] < 5, "top {}", px[3]);
        assert!(px[31 * 4 + 3] > 190, "bottom {}", px[31 * 4 + 3]);
        assert!(px.chunks(4).zip(px.chunks(4).skip(1)).all(|(a, b)| a[3] <= b[3]));
    }

    #[test]
    fn shapes_are_their_size_and_round() {
        let d = disc(10, [255, 0, 0, 255], 0.0);
        assert_eq!(d.len(), 400);
        assert_eq!(d[3], 0, "the corner is outside");
        assert_eq!(d[(5 * 10 + 5) * 4 + 3], 255, "the middle is filled");
        let ring = disc(10, [255, 0, 0, 255], 0.5);
        assert_eq!(ring[(5 * 10 + 5) * 4 + 3], 0, "a ring has a hole");
        let r = rounded(20, 10, 4.0, [0, 0, 0, 200]);
        assert_eq!(r.len(), 800);
        assert_eq!(r[3], 0);
        assert_eq!(r[(5 * 20 + 10) * 4 + 3], 200);
        let p = shade_picture(2, 2, &[255; 16], [0, 0, 0], 255);
        assert!(p.chunks(4).all(|c| c[0] < 120 && c[3] == 255), "darkened");
    }
}
