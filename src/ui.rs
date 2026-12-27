//! Controller-first Gizlet OS Store Installer UI rendered with `rayui::paint::Painter`.
//!
//! Logical coordinate space: short side is 720 units, long side at least 960 units
//! (exact 960×720 on 4:3 displays like 640×480 handhelds and 1024×768 Store captures).
//!
//! This edition adds: a global font scale (`App.font_scale`, ≥1 on 640×480 handhelds
//! so text stays readable), touch/tap zones for devices with a working touchscreen,
//! and a full Quark netdisk screen (browse / search / download / QR login) that is
//! 100% operable by buttons alone.

use crate::app::{App, BannerKind, FilterTab, GameRow, PanDl, Playability, RowState, Screen, ToastKind, TABS};
use crate::input::{Button, Controls};
use crate::text::Lang;
use raylib_sys::Color;
pub use rayui::geom::Rect;
use rayui::paint::Painter;
use rayui::platform::fonts::Weight;

const M: f32 = 30.0;

fn row_h(fs: f32) -> f32 {
    74.0 * fs
}
fn row_gap(fs: f32) -> f32 {
    10.0 * fs
}
fn row_stride(fs: f32) -> f32 {
    row_h(fs) + row_gap(fs)
}

/// On-screen keyboard rows for pan filename search (flattened for kb_char()).
pub const KB_ROWS: [&str; 4] = ["1234567890", "abcdefghij", "klmnopqrst", "uvwxyz.-_ "];

/// Actions attached to tap zones (touchscreen / mouse clicks).
#[derive(Clone, Copy, Debug)]
pub enum TapAction {
    OpenPan,
    ClosePan,
    Tab(usize),
    Row(usize),
    PanRow(usize),
    PanUpDir,
    PanRefresh,
    PanSearch,
    PanLoginStart,
    PanLoginRegen,
    PanKbKey(usize),
    RefreshIndex,
    BatchInstall,
    /// Manual-match candidate row (tap selects, second tap confirms).
    ManualRow(usize),
}

/// Character for a flat keyboard index (char rows only).
pub fn kb_char(i: usize) -> Option<char> {
    let mut k = i;
    for r in KB_ROWS.iter() {
        if k < r.len() {
            return r.chars().nth(k);
        }
        k -= r.len();
    }
    None
}

/// Function-key flat indices shared by button navigation and taps.
pub const KB_BACKSPACE: usize = usize::MAX;
pub const KB_CLEAR: usize = usize::MAX - 1;
pub const KB_SEARCH: usize = usize::MAX - 2;
pub const KB_CANCEL: usize = usize::MAX - 3;

const fn rgb(hex: u32) -> Color {
    Color { r: (hex >> 16) as u8, g: (hex >> 8) as u8, b: hex as u8, a: 255 }
}

fn alpha(c: Color, a: f32) -> Color {
    Color { a: (c.a as f32 * a.clamp(0.0, 1.0)) as u8, ..c }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: (a.r as f32 + (b.r as f32 - a.r as f32) * t).round() as u8,
        g: (a.g as f32 + (b.g as f32 - a.g as f32) * t).round() as u8,
        b: (a.b as f32 + (b.b as f32 - a.b as f32) * t).round() as u8,
        a: 255,
    }
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

#[derive(Clone, Copy)]
struct Palette {
    bg_top: Color,
    bg_bot: Color,
    panel: Color,
    panel_hi: Color,
    panel_dim: Color,
    line: Color,
    line_hi: Color,
    text: Color,
    muted: Color,
    faint: Color,
    ink: Color,
    white: Color,
    emerald: Color,
    emerald_fg: Color,
    emerald_soft: Color,
    royal: Color,
    royal_fg: Color,
    royal_soft: Color,
    amber: Color,
    amber_fg: Color,
    amber_soft: Color,
    coral: Color,
    coral_fg: Color,
    coral_soft: Color,
    slate: Color,
    slate_soft: Color,
}

impl Palette {
    fn dark() -> Self {
        Self {
            bg_top: rgb(0x111923),
            bg_bot: rgb(0x0a0f16),
            panel: rgb(0x141d28),
            panel_hi: rgb(0x1c293a),
            panel_dim: rgb(0x101720),
            line: rgb(0x253447),
            line_hi: rgb(0x3a4f6b),
            text: rgb(0xeef3f9),
            muted: rgb(0x9cb0c7),
            faint: rgb(0x63758c),
            ink: rgb(0x071018),
            white: rgb(0xffffff),
            emerald: rgb(0x10b981),
            emerald_fg: rgb(0x34d399),
            emerald_soft: rgb(0x0c2e25),
            royal: rgb(0x2563eb),
            royal_fg: rgb(0x60a5fa),
            royal_soft: rgb(0x12274a),
            amber: rgb(0xf59e0b),
            amber_fg: rgb(0xfbbf24),
            amber_soft: rgb(0x33240d),
            coral: rgb(0xf43f5e),
            coral_fg: rgb(0xfb7185),
            coral_soft: rgb(0x35141d),
            slate: rgb(0x64748b),
            slate_soft: rgb(0x1a222e),
        }
    }

    fn light() -> Self {
        Self {
            bg_top: rgb(0xf4f7fb),
            bg_bot: rgb(0xe9eef6),
            panel: rgb(0xffffff),
            panel_hi: rgb(0xf1f5fc),
            panel_dim: rgb(0xf6f8fb),
            line: rgb(0xd4dde9),
            line_hi: rgb(0x94a3b8),
            text: rgb(0x0f172a),
            muted: rgb(0x475569),
            faint: rgb(0x94a3b8),
            ink: rgb(0x0f172a),
            white: rgb(0xffffff),
            emerald: rgb(0x059669),
            emerald_fg: rgb(0x047857),
            emerald_soft: rgb(0xd1fae5),
            royal: rgb(0x2563eb),
            royal_fg: rgb(0x1d4ed8),
            royal_soft: rgb(0xdbeafe),
            amber: rgb(0xd97706),
            amber_fg: rgb(0xb45309),
            amber_soft: rgb(0xfef3c7),
            coral: rgb(0xe11d48),
            coral_fg: rgb(0xbe123c),
            coral_soft: rgb(0xffe4e6),
            slate: rgb(0x64748b),
            slate_soft: rgb(0xe2e8f0),
        }
    }
}

pub fn clear_color(light: bool) -> Color {
    if light {
        Palette::light().bg_bot
    } else {
        Palette::dark().bg_bot
    }
}

pub fn draw(app: &mut App, p: &mut Painter, c: &Controls) {
    app.tap_zones.clear();
    let pal = if app.light_theme { Palette::light() } else { Palette::dark() };
    let accent = app.catalog.accent;
    let lang = app.lang;
    match app.screen {
        Screen::Main => draw_main(app, p, c, &pal, accent, lang),
        Screen::Pan => draw_pan(app, p, c, &pal, accent, lang),
        Screen::Manual => draw_manual(app, p, c, &pal, accent, lang),
    }
}

fn draw_common_chrome(app: &mut App, p: &mut Painter, pal: &Palette, accent: Color, lang: Lang) {
    let fs = app.font_scale;
    let (w, h) = (p.w, p.h);
    p.gradient_v(0.0, 0.0, w, h, pal.bg_top, pal.bg_bot);
    p.gradient_v(0.0, 0.0, w, 150.0, alpha(accent, if app.light_theme { 0.10 } else { 0.16 }), alpha(accent, 0.0));
    let grid = alpha(pal.line, if app.light_theme { 0.35 } else { 0.22 });
    let mut gx = 0.0;
    while gx < w {
        p.rect(gx, 0.0, 1.0, h, 0.0, grid);
        gx += 64.0;
    }
    let mut gy = 0.0;
    while gy < h {
        p.rect(0.0, gy, w, 1.0, 0.0, grid);
        gy += 64.0;
    }
    let _ = (fs, lang);
}

fn draw_toast(app: &mut App, p: &mut Painter, pal: &Palette) {
    let fs = app.font_scale;
    if let Some(toast) = &app.toast {
        let (bg, fg) = match toast.kind {
            ToastKind::Success => (pal.emerald, pal.white),
            ToastKind::Info => (pal.royal, pal.white),
            ToastKind::Warn => (pal.amber, pal.ink),
            ToastKind::Error => (pal.coral, pal.white),
        };
        let (w, h) = (p.w, p.h);
        let txt = p.fit(&toast.text, w - 4.0 * M, 17.0 * fs, Weight::Bold);
        let tw = p.measure(&txt, 17.0 * fs, Weight::Bold) + 38.0;
        let th = 40.0 * fs;
        let (tx, ty) = ((w - tw) / 2.0, h - 100.0 * fs);
        p.shadow(tx, ty, tw, th, 20.0, 12.0, 0.55);
        p.rect(tx, ty, tw, th, 20.0, bg);
        p.text_center(&txt, w / 2.0, ty + th / 2.0, 17.0 * fs, Weight::Bold, fg);
    }
}

// ---------------------------------------------------------------------------
// Main screen
// ---------------------------------------------------------------------------

fn draw_main(app: &mut App, p: &mut Painter, c: &Controls, pal: &Palette, accent: Color, lang: Lang) {
    let fs = app.font_scale;
    let (w, h) = (p.w, p.h);
    draw_common_chrome(app, p, pal, accent, lang);

    draw_header(app, p, c, pal, accent, lang, fs, w);

    // --- 2. FILTER PILL BAR (L1 / R1) ---
    let filter_y = 96.0;
    draw_filter_bar(app, p, c, pal, accent, lang, fs, w, filter_y);

    // --- 3. OPTIONAL INLINE BANNER ---
    let mut list_top = filter_y + 38.0 * fs + 12.0;
    if let Some(banner) = app.active_banner() {
        draw_banner(p, pal, &banner, list_top, app.now, fs, w);
        list_top += 40.0 * fs + 8.0;
    }

    // --- 4. SCROLLABLE GAME LIST ---
    let list_bottom = h - 64.0 * fs;
    let view_h = (list_bottom - list_top).max(row_h(fs));
    let rh = row_h(fs);
    let stride = row_stride(fs);

    let tab_idx = app.tab.index();
    let visible_count = app.count_for_tab(app.tab);
    let total_h = if visible_count == 0 { 0.0 } else { visible_count as f32 * stride - row_gap(fs) + 6.0 };
    let max_scroll = (total_h - view_h).max(0.0);
    if visible_count > 0 {
        let sel = app.selected[tab_idx].min(visible_count - 1);
        let sel_top = sel as f32 * stride;
        let sel_bot = sel_top + rh + 4.0;
        let mut target = app.target_scroll[tab_idx].clamp(0.0, max_scroll);
        if sel_top < target + 6.0 {
            target = (sel_top - 6.0).max(0.0);
        } else if sel_bot > target + view_h - 6.0 {
            target = (sel_bot - view_h + 6.0).min(max_scroll);
        }
        app.target_scroll[tab_idx] = target;
        app.scroll[tab_idx] = app.scroll[tab_idx].clamp(0.0, max_scroll);
    }

    let scroll_y = app.scroll[tab_idx];
    let selected_idx = app.selected[tab_idx];
    let fade = ease_out(((app.now - app.tab_since) / 0.16) as f32);
    p.opacity = fade;

    let visible_rows: Vec<GameRow> = app.visible_rows().into_iter().cloned().collect();
    if visible_rows.is_empty() {
        draw_empty_state(app, p, pal, lang, list_top, list_bottom, fs);
    } else {
        let has_scrollbar = total_h > view_h + 1.0;
        let row_w = w - 2.0 * M - if has_scrollbar { 14.0 } else { 0.0 };
        p.push_clip(Rect { x: 0.0, y: list_top - 4.0, w, h: view_h + 8.0 });
        for (i, row) in visible_rows.iter().enumerate() {
            let y = list_top + 2.0 + i as f32 * stride - scroll_y;
            if y + rh < list_top - 12.0 || y > list_bottom + 12.0 {
                continue;
            }
            let focused = i == selected_idx;
            if y >= list_top && y + rh <= list_bottom {
                app.tap_zones.push((Rect { x: M, y, w: row_w, h: rh }, TapAction::Row(i)));
            }
            draw_game_row(p, c, pal, accent, lang, row, M, y, row_w, rh, focused, app.now, fs);
        }
        p.pop_clip();

        if has_scrollbar {
            let track_x = w - M - 4.0;
            let track_h = view_h - 4.0;
            let thumb_h = (track_h * view_h / total_h).max(36.0);
            let frac = (scroll_y / max_scroll).clamp(0.0, 1.0);
            let thumb_y = list_top + 2.0 + frac * (track_h - thumb_h);
            p.rect(track_x, list_top + 2.0, 4.0, track_h, 2.0, alpha(pal.line, 0.8));
            p.rect(track_x, thumb_y, 4.0, thumb_h, 2.0, accent);
        }
    }
    p.opacity = 1.0;

    draw_toast(app, p, pal);

    // --- 6. FOOTER LEGEND ---
    draw_footer(app, p, c, pal, lang, fs);
}

fn draw_header(app: &mut App, p: &mut Painter, c: &Controls, pal: &Palette, accent: Color, lang: Lang, fs: f32, w: f32) {
    // Left brand bar + title + subtitle.
    p.rect(M, 22.0 * fs, 7.0, 52.0 * fs, 3.5, accent);
    let title = app.catalog.localized_title(lang);
    let title_fit = p.fit(title, w * 0.42, 30.0 * fs, Weight::Display);
    let tw = p.text(&title_fit, M + 18.0, 14.0 * fs, 30.0 * fs, Weight::Display, pal.text);

    if app.is_demo && !app.hide_demo_badge {
        let tag = lang.pick("演示", "DEMO");
        let tag_w = p.measure(tag, 12.0 * fs, Weight::Bold) + 14.0;
        let tx = M + 28.0 + tw;
        let tag_h = 20.0 * fs;
        p.rect(tx, 25.0 * fs, tag_w, tag_h, 10.0, alpha(accent, 0.22));
        p.outline(tx, 25.0 * fs, tag_w, tag_h, 10.0, 1.0, alpha(accent, 0.7));
        p.text_center(tag, tx + tag_w / 2.0, 25.0 * fs + tag_h / 2.0, 12.0 * fs, Weight::Bold, accent);
    }

    let sub = if app.catalog.subtitle.is_empty() {
        match lang {
            Lang::Zh => format!("共 {} 款收录游戏", app.catalog.games.len()),
            Lang::En => format!("{} catalog games", app.catalog.games.len()),
        }
    } else {
        app.catalog.subtitle.clone()
    };
    let sub_fit = p.fit(&sub, w * 0.44, 15.0 * fs, Weight::Regular);
    p.text(&sub_fit, M + 18.0, 58.0 * fs, 15.0 * fs, Weight::Regular, pal.muted);

    let right_edge = w - M;
    // Top-right: Quark pan entry pill (tap or START) — always visible.
    let pan_label = match lang {
        Lang::Zh => "夸克网盘",
        Lang::En => "Quark Drive",
    };
    let start_key = c.label(Button::Start);
    let mut pw = p.measure(pan_label, 15.0 * fs, Weight::Bold) + 30.0;
    if !start_key.is_empty() {
        pw += p.measure(start_key, 13.0 * fs, Weight::Bold) + 20.0;
    }
    let pph = 34.0 * fs;
    let px = right_edge - pw;
    let py = 14.0 * fs;
    let active = app.screen == Screen::Pan;
    let (bg, fg) = if active { (pal.royal, pal.white) } else { (pal.panel, pal.text) };
    app.tap_zones.push((Rect { x: px, y: py, w: pw, h: pph }, TapAction::OpenPan));
    p.rect(px, py, pw, pph, 17.0, bg);
    p.outline(px, py, pw, pph, 17.0, 1.4, alpha(pal.royal, if active { 1.0 } else { 0.8 }));
    let mut cursor = px + 10.0;
    if !start_key.is_empty() {
        let kw = (p.measure(start_key, 13.0 * fs, Weight::Bold) + 12.0).max(26.0 * fs);
        p.rect(cursor, py + 5.0 * fs, kw, pph - 10.0 * fs, 6.0, alpha(pal.royal, 0.45));
        p.text_center(start_key, cursor + kw / 2.0, py + pph / 2.0, 13.0 * fs, Weight::Bold, if active { pal.white } else { pal.royal_fg });
        cursor += kw + 8.0;
    }
    p.text_mid(pan_label, cursor + 4.0, py + pph / 2.0, 15.0 * fs, Weight::Bold, if active { pal.white } else { pal.text });

    // Batch install CTA badge (X 批量安装 (N)) sits to the left of the pan pill.
    let installable_n = app.installable_repos().len();
    let mut right2 = px - 12.0;
    if installable_n > 0 {
        let key = c.label(Button::X);
        let label = match lang {
            Lang::Zh => format!("批量安装 ({installable_n})"),
            Lang::En => format!("Install All ({installable_n})"),
        };
        let key_w = (p.measure(key, 13.0 * fs, Weight::Bold) + 12.0).max(24.0 * fs);
        let lbl_w = p.measure(&label, 15.0 * fs, Weight::Bold);
        let pill_w = key_w + lbl_w + 30.0;
        let px2 = right2 - pill_w;
        let py2 = 14.0 * fs;
        app.tap_zones.push((Rect { x: px2, y: py2, w: pill_w, h: pph }, TapAction::BatchInstall));
        p.rect(px2, py2, pill_w, pph, 17.0, pal.royal);
        p.rect(px2 + 6.0, py2 + 5.0 * fs, key_w, pph - 10.0 * fs, 6.0, alpha(pal.white, 0.22));
        p.text_center(key, px2 + 6.0 + key_w / 2.0, py2 + pph / 2.0, 13.0 * fs, Weight::Bold, pal.white);
        p.text_mid(&label, px2 + 14.0 + key_w, py2 + pph / 2.0, 15.0 * fs, Weight::Bold, pal.white);
        right2 = px2 - 12.0;
    }

    // Row 2: Mounted volume L1 index pills.
    let py = 56.0 * fs;
    let ph = 26.0 * fs;
    let mut cursor_x = right2;
    if app.volumes.is_empty() {
        let label = lang.pick("未挂载存储卷", "No volumes");
        let pw = p.measure(label, 13.0 * fs, Weight::Regular) + 22.0;
        cursor_x -= pw;
        p.rect(cursor_x, py, pw, ph, 13.0 * fs, pal.panel);
        p.outline(cursor_x, py, pw, ph, 13.0 * fs, 1.0, pal.line);
        p.text_center(label, cursor_x + pw / 2.0, py + ph / 2.0, 13.0 * fs, Weight::Regular, pal.faint);
    } else {
        let max_shown = 2;
        if app.volumes.len() > max_shown {
            let extra = format!("+{}", app.volumes.len() - max_shown);
            let ew = p.measure(&extra, 13.0 * fs, Weight::Bold) + 16.0;
            cursor_x -= ew;
            p.rect(cursor_x, py, ew, ph, 13.0 * fs, pal.panel);
            p.outline(cursor_x, py, ew, ph, 13.0 * fs, 1.0, pal.line);
            p.text_center(&extra, cursor_x + ew / 2.0, py + ph / 2.0, 13.0 * fs, Weight::Bold, pal.muted);
            cursor_x -= 8.0;
        }
        for vol in app.volumes.iter().take(max_shown).rev() {
            let (dot, bg, border, fg, text) = if vol.indexed {
                let count = format_count(vol.indexed_files);
                let txt = match lang {
                    Lang::Zh => format!("{} · {} 文件", vol.label, count),
                    Lang::En => format!("{} · {} files", vol.label, count),
                };
                (pal.emerald, pal.emerald_soft, alpha(pal.emerald, 0.55), pal.emerald_fg, txt)
            } else {
                let y_key = c.label(Button::Y);
                let txt = match lang {
                    Lang::Zh => format!("{} · 未索引 ({} 刷新)", vol.label, y_key),
                    Lang::En => format!("{} · Unindexed ({} refresh)", vol.label, y_key),
                };
                (pal.amber, pal.amber_soft, alpha(pal.amber, 0.65), pal.amber_fg, txt)
            };
            let fit_txt = p.fit(&text, 230.0 * fs, 13.0 * fs, Weight::Bold);
            let pw = p.measure(&fit_txt, 13.0 * fs, Weight::Bold) + 28.0;
            cursor_x -= pw;
            p.rect(cursor_x, py, pw, ph, 13.0 * fs, bg);
            p.outline(cursor_x, py, pw, ph, 13.0 * fs, 1.2, border);
            p.circle(cursor_x + 12.0, py + ph / 2.0, 3.8, dot);
            p.text_mid(&fit_txt, cursor_x + 21.0, py + ph / 2.0, 13.0 * fs, Weight::Bold, fg);
            cursor_x -= 8.0;
        }
    }
}

fn draw_filter_bar(app: &mut App, p: &mut Painter, c: &Controls, pal: &Palette, accent: Color, lang: Lang, fs: f32, w: f32, y: f32) {
    let h = 38.0 * fs;

    let l1_w = keycap(p, pal, M, y + h / 2.0, c.label(Button::L1), fs);
    let r1_lbl = c.label(Button::R1);
    let r1_w = (p.measure(r1_lbl, 14.0 * fs, Weight::Bold) + 16.0).max(32.0 * fs);
    keycap(p, pal, w - M - r1_w, y + h / 2.0, r1_lbl, fs);

    let x0 = M + l1_w + 12.0;
    let x1 = w - M - r1_w - 12.0;
    let gap = 8.0;
    let tab_w = (x1 - x0 - gap * (TABS as f32 - 1.0)) / TABS as f32;

    for t in 0..TABS {
        let tab = FilterTab::from_index(t);
        let x = x0 + t as f32 * (tab_w + gap);
        let active = app.tab == tab;
        let count = app.count_for_tab(tab);
        let label = format!("{} ({count})", tab.label(lang));
        let rect = Rect { x, y, w: tab_w, h };
        app.tap_zones.push((rect, TapAction::Tab(t)));

        let dot_color = match tab {
            FilterTab::All => accent,
            FilterTab::Installable => pal.royal,
            FilterTab::Installed => pal.emerald,
            FilterTab::NotFound => pal.slate,
        };

        if active {
            p.rect(x, y, tab_w, h, 19.0, accent);
            let fit = p.fit(&label, tab_w - 20.0, 16.0 * fs, Weight::Bold);
            p.text_center(&fit, x + tab_w / 2.0, y + h / 2.0, 16.0 * fs, Weight::Bold, pal.white);
        } else {
            p.rect(x, y, tab_w, h, 19.0, pal.panel);
            p.outline(x, y, tab_w, h, 19.0, 1.2, pal.line);
            let fit = p.fit(&label, tab_w - 30.0, 16.0 * fs, Weight::Bold);
            let tw = p.measure(&fit, 16.0 * fs, Weight::Bold);
            let start_x = x + (tab_w - tw - 12.0) / 2.0;
            p.circle(start_x + 4.0, y + h / 2.0, 4.0, dot_color);
            p.text_mid(&fit, start_x + 13.0, y + h / 2.0, 16.0 * fs, Weight::Bold, pal.muted);
        }
    }
}

fn draw_banner(p: &mut Painter, pal: &Palette, banner: &crate::app::Banner, y: f32, now: f64, fs: f32, w: f32) {
    let h = 38.0 * fs;
    let (bg, border, fg, dot) = match banner.kind {
        BannerKind::Error => (pal.coral_soft, alpha(pal.coral, 0.7), pal.coral_fg, pal.coral),
        BannerKind::Warn => (pal.amber_soft, alpha(pal.amber, 0.7), pal.amber_fg, pal.amber),
        BannerKind::Busy => (pal.royal_soft, alpha(pal.royal, 0.7), pal.royal_fg, pal.royal),
    };
    p.rect(M, y, w - 2.0 * M, h, 10.0, bg);
    p.outline(M, y, w - 2.0 * M, h, 10.0, 1.2, border);
    if banner.kind == BannerKind::Busy {
        let pulse = 0.45 + 0.55 * ((now * 5.0).sin() as f32 * 0.5 + 0.5);
        p.circle(M + 18.0, y + h / 2.0, 5.0, alpha(dot, pulse));
    } else {
        p.circle(M + 18.0, y + h / 2.0, 4.5, dot);
    }
    let text = p.fit(&banner.text, w - 2.0 * M - 46.0, 15.0 * fs, Weight::Bold);
    p.text_mid(&text, M + 32.0, y + h / 2.0, 15.0 * fs, Weight::Bold, fg);
}

#[allow(clippy::too_many_arguments)]
fn draw_game_row(
    p: &mut Painter,
    c: &Controls,
    pal: &Palette,
    accent: Color,
    lang: Lang,
    row: &GameRow,
    x: f32,
    y: f32,
    w: f32,
    rh: f32,
    focused: bool,
    now: f64,
    fs: f32,
) {
    let is_dimmed = match &row.state {
        RowState::NotFound { pan_hit: Some(_), .. } => false,
        RowState::NotFound { .. } => true,
        _ => false,
    };

    let (bar_color, badge_bg, badge_border, badge_fg, badge_text, detail_text, detail_color, action_pill) = match &row
        .state
    {
        RowState::Installed { playability, loc } => {
            if playability.is_ready() {
                let detail = match loc {
                    Some(m) => format_location(m),
                    None => match lang {
                        Lang::Zh => format!("已就绪 · {}", row.game.id),
                        Lang::En => format!("Ready · {}", row.game.id),
                    },
                };
                let act =
                    Some((pal.emerald, pal.white, format!("{} {}", c.label(Button::A), lang.pick("启动", "Launch"))));
                (
                    pal.emerald,
                    pal.emerald_soft,
                    alpha(pal.emerald, 0.65),
                    pal.emerald_fg,
                    lang.pick("已安装", "Installed").to_string(),
                    detail,
                    pal.muted,
                    act,
                )
            } else {
                let (badge, detail) = match playability {
                    Playability::Offline => (
                        lang.pick("已安装 · 离线", "Installed · Offline").to_string(),
                        lang.pick("⚠ 存储卷未挂载，请插入对应存储卡", "⚠ Storage volume offline").to_string(),
                    ),
                    _ => (
                        lang.pick("已安装 · 缺资源", "Installed · Missing").to_string(),
                        lang.pick("⚠ 缺少必需的本地游戏文件", "⚠ Required local game data missing").to_string(),
                    ),
                };
                let act = Some((
                    pal.amber_soft,
                    pal.amber_fg,
                    format!("{} {}", c.label(Button::A), lang.pick("需修复", "Check")),
                ));
                (pal.amber, pal.amber_soft, alpha(pal.amber, 0.7), pal.amber_fg, badge, detail, pal.amber_fg, act)
            }
        }
        RowState::Installable { loc } => {
            let badge = if loc.manual {
                match lang {
                    Lang::Zh => format!("手动匹配 · {}", loc.volume_label),
                    Lang::En => format!("Manual · {}", loc.volume_label),
                }
            } else {
                match lang {
                    Lang::Zh => format!("可安装 · {}", loc.volume_label),
                    Lang::En => format!("Installable · {}", loc.volume_label),
                }
            };
            let detail = format_location(loc);
            let act = Some((pal.royal, pal.white, format!("{} {}", c.label(Button::A), lang.pick("安装", "Install"))));
            (pal.royal, pal.royal_soft, alpha(pal.royal, 0.75), pal.royal_fg, badge, detail, pal.muted, act)
        }
        RowState::Installing { percent, stage: _, loc } => {
            let pulse = 0.65 + 0.35 * ((now * 4.5).sin() as f32 * 0.5 + 0.5);
            let badge = match percent {
                Some(pct) => match lang {
                    Lang::Zh => format!("安装中 {pct}%"),
                    Lang::En => format!("Installing {pct}%"),
                },
                None => lang.pick("安装中…", "Installing…").to_string(),
            };
            let detail = match loc {
                Some(m) => match lang {
                    Lang::Zh => format!("正在后台下载并绑定 · {}", format_location(m)),
                    Lang::En => format!("Downloading & binding · {}", format_location(m)),
                },
                None => lang.pick("正在质子商店队列中安装…", "Queued in Gizlet Store downloads…").to_string(),
            };
            (
                alpha(pal.amber, pulse),
                pal.amber_soft,
                alpha(pal.amber, 0.75),
                pal.amber_fg,
                badge,
                detail,
                pal.amber_fg,
                None,
            )
        }
        RowState::NotFound { missing_slots, found_preview, pan_hit } => {
            if let Some(entry) = pan_hit {
                let detail = match lang {
                    Lang::Zh => format!("夸克网盘 · {} · {}", entry.name, human_size(entry.size)),
                    Lang::En => format!("Quark Drive · {} · {}", entry.name, human_size(entry.size)),
                };
                let act = Some((
                    pal.amber_soft,
                    pal.amber_fg,
                    format!("{} {}", c.label(Button::A), lang.pick("网盘下载", "Download")),
                ));
                (
                    pal.amber,
                    pal.amber_soft,
                    alpha(pal.amber, 0.7),
                    pal.amber_fg,
                    lang.pick("网盘可下载", "On Drive").to_string(),
                    detail,
                    pal.amber_fg,
                    act,
                )
            } else {
                let detail = if let Some(preview) = found_preview {
                    let missing = missing_slots.join(", ");
                    match lang {
                        Lang::Zh => format!("缺少 {missing} · 已找到 {preview}"),
                        Lang::En => format!("Missing {missing} · Found {preview}"),
                    }
                } else {
                    lang.pick("未在已索引存储卷中找到匹配文件", "No matching local files found on indexed volumes")
                        .to_string()
                };
                let act = Some((
                    pal.royal_soft,
                    pal.royal_fg,
                    format!("{} {}", c.label(Button::X), lang.pick("手动匹配", "Match Manually")),
                ));
                (
                    pal.slate,
                    pal.slate_soft,
                    alpha(pal.slate, 0.45),
                    pal.muted,
                    lang.pick("未找到", "Not Found").to_string(),
                    detail,
                    pal.faint,
                    act,
                )
            }
        }
    };

    let card_bg = if focused {
        mix(pal.panel_hi, bar_color, if is_dimmed { 0.04 } else { 0.09 })
    } else if is_dimmed {
        pal.panel_dim
    } else {
        pal.panel
    };
    let card_border = if focused {
        if is_dimmed {
            pal.line_hi
        } else {
            mix(bar_color, accent, 0.25)
        }
    } else {
        alpha(pal.line, if is_dimmed { 0.55 } else { 0.9 })
    };
    let border_w = if focused { 2.2 } else { 1.0 };

    if focused {
        p.shadow(x, y, w, rh, 12.0, 10.0, if pal.ink.r < 30 { 0.35 } else { 0.14 });
    }
    p.rect(x, y, w, rh, 12.0, card_bg);
    p.outline(x, y, w, rh, 12.0, border_w, card_border);

    let bar_alpha = if is_dimmed && !focused { 0.45 } else { 1.0 };
    p.rect(x + 7.0, y + 11.0, 5.0, rh - 22.0, 2.5, alpha(bar_color, bar_alpha));

    let mut right_cursor = x + w - 14.0;
    if focused {
        if let Some((abg, afg, atxt)) = action_pill {
            let aw = p.measure(&atxt, 14.0 * fs, Weight::Bold) + 22.0;
            right_cursor -= aw;
            p.rect(right_cursor, y + 20.0, aw, 32.0 * fs, 16.0, abg);
            if is_dimmed {
                p.outline(right_cursor, y + 20.0, aw, 32.0 * fs, 16.0, 1.0, alpha(pal.line_hi, 0.5));
            }
            p.text_center(&atxt, right_cursor + aw / 2.0, y + 20.0 + 16.0 * fs, 14.0 * fs, Weight::Bold, afg);
            right_cursor -= 10.0;
        }
    }

    let badge_fit = p.fit(&badge_text, 200.0, 14.0 * fs, Weight::Bold);
    let bw = p.measure(&badge_fit, 14.0 * fs, Weight::Bold) + 22.0;
    right_cursor -= bw;
    p.rect(right_cursor, y + 21.0, bw, 30.0 * fs, 15.0, badge_bg);
    p.outline(right_cursor, y + 21.0, bw, 30.0 * fs, 15.0, 1.2, badge_border);
    p.text_center(&badge_fit, right_cursor + bw / 2.0, y + 21.0 + 15.0 * fs, 14.0 * fs, Weight::Bold, badge_fg);

    let text_x = x + 22.0;
    let text_max_w = (right_cursor - text_x - 16.0).max(120.0);

    let title_color = if is_dimmed && !focused { pal.muted } else { pal.text };
    let primary_name = row.game.display_name(lang);
    let title_fit = p.fit(primary_name, text_max_w, 20.0 * fs, Weight::Bold);
    let primary_w = p.text(&title_fit, text_x, y + 12.0, 20.0 * fs, Weight::Bold, title_color);

    let mut meta_x = text_x + primary_w + 10.0;
    if row.game.slots.len() > 1 {
        let slot_tag = row.game.slots.iter().map(|s| s.asset.to_ascii_uppercase()).collect::<Vec<_>>().join("+");
        let stw = p.measure(&slot_tag, 11.0 * fs, Weight::Bold) + 12.0;
        if meta_x + stw < text_x + text_max_w {
            p.rect(meta_x, y + 16.0, stw, 18.0 * fs, 9.0, alpha(pal.line, 0.7));
            p.text_center(&slot_tag, meta_x + stw / 2.0, y + 16.0 + 9.0 * fs, 11.0 * fs, Weight::Bold, pal.muted);
            meta_x += stw + 8.0;
        }
    }
    if let Some(sec) = row.game.secondary_name(lang) {
        let avail = text_x + text_max_w - meta_x;
        if avail > 70.0 {
            let sec_fit = p.fit(sec, avail, 14.0 * fs, Weight::Regular);
            p.text(&sec_fit, meta_x, y + 17.0, 14.0 * fs, Weight::Regular, pal.faint);
        }
    }

    let detail_fit = p.fit(&detail_text, text_max_w, 14.0 * fs, Weight::Regular);
    p.text(&detail_fit, text_x, y + rh - 30.0 * fs, 14.0 * fs, Weight::Regular, detail_color);

    if let RowState::Installing { percent, .. } = &row.state {
        let bar_x = x + 22.0;
        let bar_w = w - 36.0;
        let bar_y = y + rh - 5.0;
        p.rect(bar_x, bar_y, bar_w, 3.0, 1.5, alpha(pal.amber, 0.22));
        let frac = match percent {
            Some(pct) => (*pct as f32 / 100.0).clamp(0.05, 1.0),
            None => 0.25 + 0.15 * ((now * 2.5).sin() as f32 * 0.5 + 0.5),
        };
        p.rect(bar_x, bar_y, bar_w * frac, 3.0, 1.5, pal.amber);
    }
}

fn format_location(m: &crate::app::MatchSummary) -> String {
    let base = match &m.zip_entry {
        Some(entry) => format!("{} / {} → {}", m.volume_label, m.display_path, entry),
        None => format!("{} / {}", m.volume_label, m.display_path),
    };
    if m.extra_slots.is_empty() {
        base
    } else {
        format!("{base} (+ {})", m.extra_slots.join(", "))
    }
}

fn draw_empty_state(app: &App, p: &mut Painter, pal: &Palette, lang: Lang, top: f32, bottom: f32, fs: f32) {
    let w = p.w;
    let cy = (top + bottom) / 2.0;
    let box_w = (w - 2.0 * M).min(560.0);
    let box_h = 132.0 * fs;
    let bx = (w - box_w) / 2.0;
    let by = cy - box_h / 2.0;
    p.rect(bx, by, box_w, box_h, 16.0, pal.panel);
    p.outline(bx, by, box_w, box_h, 16.0, 1.2, pal.line);

    let (title, sub) = if app.catalog.games.is_empty() {
        (
            lang.pick("此安装器规则清单为空", "No entries in this installer catalog"),
            lang.pick("请等待商店规则更新或检查规则文件", "Check bundled rules/asset-rules.json"),
        )
    } else {
        match app.tab {
            FilterTab::Installable => (
                lang.pick("当前没有可安装的游戏", "No installable games right now"),
                lang.pick("放入本地游戏文件后按 Y 刷新存储卷 L1 索引", "Add local game files and press Y to refresh the L1 index"),
            ),
            FilterTab::Installed => (
                lang.pick("尚未安装此平台的游戏", "No installed games for this platform yet"),
                lang.pick("切换到「可安装」并按 A 或 X 安装匹配的游戏", "Switch to Installable and press A or X to install matched games"),
            ),
            FilterTab::NotFound => (
                lang.pick("所有收录游戏均已匹配或安装", "Every catalog game is matched or installed"),
                lang.pick("切换到「可安装」或「已安装」查看", "Switch to Installable or Installed to browse"),
            ),
            FilterTab::All => (
                lang.pick("列表为空", "No games to display"),
                lang.pick("按 Y 刷新存储卷索引", "Press Y to refresh storage index"),
            ),
        }
    };

    p.text_center(title, w / 2.0, by + 44.0 * fs, 21.0 * fs, Weight::Bold, pal.text);
    let sub_fit = p.fit(sub, box_w - 40.0, 15.0 * fs, Weight::Regular);
    p.text_center(&sub_fit, w / 2.0, by + 84.0 * fs, 15.0 * fs, Weight::Regular, pal.muted);
}

fn draw_footer(app: &mut App, p: &mut Painter, c: &Controls, pal: &Palette, lang: Lang, fs: f32) {
    let (w, h) = (p.w, p.h);
    let fy = h - 32.0 * fs;
    p.rect(M, h - 60.0 * fs, w - 2.0 * M, 1.2, 0.0, pal.line);

    let hints: [(&str, &str); 7] = [
        (c.label(Button::A), lang.pick("安装/启动", "Install/Launch")),
        // X is contextual: batch install normally, manual match on a not-found row.
        (
            c.label(Button::X),
            if app.screen == Screen::Main && app.selected_row_is_not_found() {
                lang.pick("手动匹配", "Match Manually")
            } else {
                lang.pick("批量安装", "Install All")
            },
        ),
        (c.label(Button::Y), lang.pick("刷新 L1 索引", "Refresh L1")),
        ("L1/R1", lang.pick("筛选", "Filter")),
        (c.label(Button::Start), lang.pick("夸克网盘", "Quark Drive")),
        (c.label(Button::Select), lang.pick("切换语言", "Language")),
        (c.label(Button::B), lang.pick("退出", "Quit")),
    ];

    let mut x = M;
    for (key, label) in hints {
        if key.is_empty() {
            continue;
        }
        let kw = keycap(p, pal, x, fy, key, fs);
        x += kw + 7.0;
        let lw = p.text_mid(label, x, fy, 15.0 * fs, Weight::Regular, pal.muted);
        x += lw + 18.0;
        if x > w - M - 40.0 {
            break;
        }
    }
}

fn keycap(p: &mut Painter, pal: &Palette, x: f32, cy: f32, key: &str, fs: f32) -> f32 {
    let w = (p.measure(key, 13.0 * fs, Weight::Bold) + 14.0).max(26.0 * fs);
    let h = 26.0 * fs;
    p.rect(x, cy - h / 2.0, w, h, 6.0, pal.panel_hi);
    p.outline(x, cy - h / 2.0, w, h, 6.0, 1.2, pal.line_hi);
    p.text_center(key, x + w / 2.0, cy, 13.0 * fs, Weight::Bold, pal.text);
    w
}

fn format_count(n: usize) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

// ---------------------------------------------------------------------------
// Quark netdisk screen
// ---------------------------------------------------------------------------

fn human_size(n: u64) -> String {
    if n >= 1_048_576 * 1024 {
        format!("{:.1} GB", n as f64 / (1_048_576.0 * 1024.0))
    } else if n >= 1_048_576 {
        format!("{:.1} MB", n as f64 / 1_048_576.0)
    } else if n >= 1024 {
        format!("{:.0} KB", n as f64 / 1024.0)
    } else {
        format!("{n} B")
    }
}

fn draw_pan(app: &mut App, p: &mut Painter, c: &Controls, pal: &Palette, accent: Color, lang: Lang) {
    let fs = app.font_scale;
    let (w, h) = (p.w, p.h);
    draw_common_chrome(app, p, pal, accent, lang);

    // Header: title + status pill + close pill.
    p.rect(M, 22.0 * fs, 7.0, 52.0 * fs, 3.5, pal.royal);
    let title = lang.pick("夸克网盘", "Quark Drive");
    p.text(title, M + 18.0, 14.0 * fs, 30.0 * fs, Weight::Display, pal.text);

    let (st_bg, st_fg, st_txt) = if app.pan_logged_in {
        (pal.emerald_soft, pal.emerald_fg, lang.pick("已登录", "Signed in"))
    } else {
        (pal.amber_soft, pal.amber_fg, lang.pick("未登录", "Not signed in"))
    };
    let stw = p.measure(st_txt, 14.0 * fs, Weight::Bold) + 26.0;
    let stx = w - M - stw;
    p.rect(stx, 20.0 * fs, stw, 30.0 * fs, 15.0, st_bg);
    p.outline(stx, 20.0 * fs, stw, 30.0 * fs, 15.0, 1.2, alpha(if app.pan_logged_in { pal.emerald } else { pal.amber }, 0.6));
    p.text_center(st_txt, stx + stw / 2.0, 20.0 * fs + 15.0 * fs, 14.0 * fs, Weight::Bold, st_fg);

    if app.is_demo {
        let tag = lang.pick("演示网盘", "DEMO CLOUD");
        let tw = p.measure(tag, 12.0 * fs, Weight::Bold) + 16.0;
        p.rect(stx - tw - 10.0, 24.0 * fs, tw, 22.0 * fs, 11.0, alpha(accent, 0.22));
        p.outline(stx - tw - 10.0, 24.0 * fs, tw, 22.0 * fs, 11.0, 1.0, alpha(accent, 0.7));
        p.text_center(tag, stx - tw / 2.0 - 10.0, 24.0 * fs + 11.0 * fs, 12.0 * fs, Weight::Bold, accent);
    }

    // Sub-header: breadcrumb / search state + root dir info.
    let sub_y = 74.0 * fs;
    let crumb = if app.pan_in_search {
        format!("{} {}", lang.pick("搜索", "Search"), app.pan_query)
    } else if app.pan_path.is_empty() {
        format!("{}", app.pan_cfg_root)
    } else {
        let segs: Vec<&str> = app.pan_path.iter().map(|s| s.name.as_str()).filter(|s| !s.is_empty()).collect();
        segs.join(" → ")
    };
    let crumb_fit = p.fit(&crumb, w * 0.6, 17.0 * fs, Weight::Bold);
    let crumb_rect = Rect { x: M + 18.0, y: sub_y - 6.0, w: (w * 0.6).min(340.0), h: 30.0 * fs };
    app.tap_zones.push((crumb_rect, TapAction::PanUpDir));
    p.text(&crumb_fit, M + 18.0, sub_y, 17.0 * fs, Weight::Bold, pal.muted);
    let dest_note = format!("{}：{}", lang.pick("下载到", "Downloads"), app.pan_cfg_dir);
    let note_fit = p.fit(&dest_note, w * 0.34, 13.0 * fs, Weight::Regular);
    let nw = p.measure(&note_fit, 13.0 * fs, Weight::Regular);
    let note_x = w - M - nw;
    app.tap_zones.push((Rect { x: note_x - 8.0, y: sub_y - 4.0, w: nw + 16.0, h: 26.0 * fs }, TapAction::PanSearch));
    p.text(&note_fit, note_x, sub_y + 3.0 * fs, 13.0 * fs, Weight::Regular, pal.faint);

    // List area.
    let list_top = 108.0 * fs;
    let dl_strip_h = active_dl_count(&app.pan_downloads) as f32 * (26.0 * fs) + 6.0;
    let list_bottom = h - 64.0 * fs - dl_strip_h;
    let rh = row_h(fs);
    let stride = row_stride(fs);
    let count = app.pan_items.len();
    let view_h = (list_bottom - list_top).max(rh);
    let total_h = count as f32 * stride - row_gap(fs) + 6.0;
    let max_scroll = (total_h - view_h).max(0.0);
    if count > 0 {
        let sel_top = app.pan_selected.min(count - 1) as f32 * stride;
        let sel_bot = sel_top + rh + 4.0;
        let mut target = app.pan_target_scroll.clamp(0.0, max_scroll);
        if sel_top < target + 6.0 {
            target = (sel_top - 6.0).max(0.0);
        } else if sel_bot > target + view_h - 6.0 {
            target = (sel_bot - view_h + 6.0).min(max_scroll);
        }
        app.pan_target_scroll = target;
        app.pan_scroll = app.pan_scroll.clamp(0.0, max_scroll);
    }

    if let Some(busy) = &app.pan_busy {
        draw_banner(
            p,
            pal,
            &crate::app::Banner { kind: BannerKind::Busy, text: busy.clone() },
            list_top + 4.0,
            app.now,
            fs,
            w,
        );
    }

    if app.pan_items.is_empty() {
        let (t1, t2) = if !app.pan_logged_in {
            (lang.pick("未登录夸克网盘", "Not signed in"), lang.pick("按 A 扫码登录后即可浏览", "Press A to sign in with QR"))
        } else if app.pan_busy.is_some() {
            (lang.pick("正在读取…", "Loading…"), lang.pick("请稍候", "Please wait"))
        } else {
            (lang.pick("目录为空", "Empty folder"), lang.pick("按 X 搜索文件名，或 B 返回", "Press X to search, B to go back"))
        };
        let cy = (list_top + list_bottom) / 2.0;
        let box_w = (w - 2.0 * M).min(560.0);
        let box_h = 120.0 * fs;
        p.rect((w - box_w) / 2.0, cy - box_h / 2.0, box_w, box_h, 16.0, pal.panel);
        p.outline((w - box_w) / 2.0, cy - box_h / 2.0, box_w, box_h, 16.0, 1.2, pal.line);
        p.text_center(t1, w / 2.0, cy - 16.0 * fs, 20.0 * fs, Weight::Bold, pal.text);
        p.text_center(t2, w / 2.0, cy + 22.0 * fs, 15.0 * fs, Weight::Regular, pal.muted);
        if !app.pan_logged_in && app.pan_busy.is_none() {
            app.tap_zones.push((Rect { x: (w - box_w) / 2.0, y: cy - box_h / 2.0, w: box_w, h: box_h }, TapAction::PanLoginStart));
        }
    } else {
        p.push_clip(Rect { x: 0.0, y: list_top - 4.0, w, h: view_h + 8.0 });
        let items: Vec<crate::pan::PanEntry> = app.pan_items.clone();
        for (i, e) in items.iter().enumerate() {
            let y = list_top + 2.0 + i as f32 * stride - app.pan_scroll;
            if y + rh < list_top - 12.0 || y > list_bottom + 12.0 {
                continue;
            }
            let focused = i == app.pan_selected;
            if y >= list_top && y + rh <= list_bottom {
                app.tap_zones.push((Rect { x: M, y, w: w - 2.0 * M, h: rh }, TapAction::PanRow(i)));
            }
            draw_pan_row(p, c, pal, lang, e, M, y, w - 2.0 * M, rh, focused, fs);
        }
        p.pop_clip();

        let has_scrollbar = total_h > view_h + 1.0;
        if has_scrollbar {
            let track_x = w - M - 4.0;
            let track_h = view_h - 4.0;
            let thumb_h = (track_h * view_h / total_h).max(36.0);
            let frac = (app.pan_scroll / max_scroll).clamp(0.0, 1.0);
            let thumb_y = list_top + 2.0 + frac * (track_h - thumb_h);
            p.rect(track_x, list_top + 2.0, 4.0, track_h, 2.0, alpha(pal.line, 0.8));
            p.rect(track_x, thumb_y, 4.0, thumb_h, 2.0, pal.royal);
        }
    }

    // Download strip.
    let strip_y = h - 64.0 * fs - dl_strip_h + 6.0;
    let mut dy = strip_y;
    for dl in app.pan_downloads.iter().filter(|d| !d.finished).take(3) {
        draw_dl_bar(p, pal, dl, M, dy, w - 2.0 * M, fs);
        dy += 26.0 * fs;
    }

    draw_toast(app, p, pal);
    draw_pan_footer(app, p, c, pal, lang, fs);

    // Overlays.
    if app.pan_qr.is_some() {
        draw_qr_overlay(app, p, c, pal, accent, lang, fs);
    }
    if app.pan_kb.is_some() {
        draw_kb_overlay(app, p, c, pal, lang, fs);
    }
}

fn active_dl_count(dls: &[PanDl]) -> usize {
    dls.iter().filter(|d| !d.finished).count().min(3)
}

/// Manual path-matching picker: loose-rule candidates for one not-found game.
fn draw_manual(app: &mut App, p: &mut Painter, c: &Controls, pal: &Palette, accent: Color, lang: Lang) {
    let fs = app.font_scale;
    let (w, h) = (p.w, p.h);
    draw_common_chrome(app, p, pal, accent, lang);

    // Header: title + game name pill.
    p.rect(M, 22.0 * fs, 7.0, 52.0 * fs, 3.5, accent);
    let title = lang.pick("手动匹配", "Manual Match");
    p.text(title, M + 18.0, 14.0 * fs, 30.0 * fs, Weight::Display, pal.text);
    if let Some(pick) = &app.manual_pick {
        let name_fit = p.fit(&pick.game_name, w * 0.45, 15.0 * fs, Weight::Bold);
        let nw = p.measure(&name_fit, 15.0 * fs, Weight::Bold) + 26.0;
        let nx = w - M - nw;
        p.rect(nx, 20.0 * fs, nw, 30.0 * fs, 15.0, pal.panel_hi);
        p.outline(nx, 20.0 * fs, nw, 30.0 * fs, 15.0, 1.2, alpha(accent, 0.7));
        p.text_center(&name_fit, nx + nw / 2.0, 20.0 * fs + 15.0 * fs, 15.0 * fs, Weight::Bold, pal.text);
    }

    // Sub-header.
    let sub = lang.pick(
        "从宽松匹配候选中选择该游戏的本地数据目录（不限目录名，按特征文件识别）",
        "Pick this game's local data root from loose content-signature candidates",
    );
    let sub_fit = p.fit(&sub, w - 2.0 * M - 18.0, 14.0 * fs, Weight::Regular);
    p.text(&sub_fit, M + 18.0, 74.0 * fs, 14.0 * fs, Weight::Regular, pal.muted);

    let list_top = 108.0 * fs;
    let list_bottom = h - 64.0 * fs;
    let rh = row_h(fs);
    let stride = row_stride(fs);

    if app.manual_busy {
        draw_banner(
            p,
            pal,
            &crate::app::Banner {
                kind: BannerKind::Busy,
                text: lang
                    .pick("正在按内容特征宽松扫描全部存储卷…", "Loose content-signature scan in progress…")
                    .to_string(),
            },
            list_top + 4.0,
            app.now,
            fs,
            w,
        );
    } else if let Some(pick) = &app.manual_pick {
        let count = pick.candidates.len();
        if count == 0 {
            let cy = (list_top + list_bottom) / 2.0;
            let box_w = (w - 2.0 * M).min(560.0);
            let box_h = 132.0 * fs;
            let bx = (w - box_w) / 2.0;
            let by = cy - box_h / 2.0;
            p.rect(bx, by, box_w, box_h, 16.0, pal.panel);
            p.outline(bx, by, box_w, box_h, 16.0, 1.2, pal.line);
            let t1 = lang.pick("没有找到候选目录", "No candidates found");
            let t2 = lang.pick(
                "确认游戏数据已拷入存储卡后按 B 返回，再按 Y 刷新索引",
                "Copy the game data onto the card, B to go back, then Y to refresh",
            );
            p.text_center(t1, w / 2.0, by + 44.0 * fs, 20.0 * fs, Weight::Bold, pal.text);
            let t2_fit = p.fit(t2, box_w - 40.0, 14.0 * fs, Weight::Regular);
            p.text_center(&t2_fit, w / 2.0, by + 84.0 * fs, 14.0 * fs, Weight::Regular, pal.muted);
        } else {
            let view_h = (list_bottom - list_top).max(rh);
            let total_h = count as f32 * stride - row_gap(fs) + 6.0;
            let max_scroll = (total_h - view_h).max(0.0);
            // Keep the selection in view (mirrors the pan list logic).
            let pick = app.manual_pick.as_mut().expect("manual_pick checked above");
            let sel_top = pick.selected.min(count - 1) as f32 * stride;
            let sel_bot = sel_top + rh + 4.0;
            let mut target = pick.target_scroll.clamp(0.0, max_scroll);
            if sel_top < target + 6.0 {
                target = (sel_top - 6.0).max(0.0);
            } else if sel_bot > target + view_h - 6.0 {
                target = (sel_bot - view_h + 6.0).min(max_scroll);
            }
            pick.target_scroll = target;
            let scroll = pick.scroll.clamp(0.0, max_scroll);

            let candidates: Vec<crate::host::ScanMatch> = pick.candidates.clone();
            let selected = pick.selected;
            p.push_clip(Rect { x: 0.0, y: list_top - 4.0, w, h: view_h + 8.0 });
            for (i, m) in candidates.iter().enumerate() {
                let y = list_top + 2.0 + i as f32 * stride - scroll;
                if y + rh < list_top - 12.0 || y > list_bottom + 12.0 {
                    continue;
                }
                let focused = i == selected;
                let detail = format!("{}/{}", m.label, m.display_path);
                let detail_fit = p.fit(&detail, w - 2.0 * M - 160.0 * fs, 15.0 * fs, Weight::Bold);
                let bg = if focused { mix(pal.panel_hi, accent, 0.12) } else { pal.panel };
                p.rect(M, y, w - 2.0 * M, rh, 14.0, bg);
                if focused {
                    p.outline(M, y, w - 2.0 * M, rh, 14.0, 1.4, alpha(accent, 0.85));
                }
                p.rect(M, y, 5.0, rh, 14.0, if focused { accent } else { pal.royal });
                p.text(&detail_fit, M + 20.0, y + rh / 2.0 - 4.0 * fs, 15.0 * fs, Weight::Bold, pal.text);
                if focused {
                    let act = format!("{} {}", c.label(Button::A), lang.pick("确认绑定", "Bind"));
                    let aw = p.measure(&act, 13.0 * fs, Weight::Bold) + 22.0;
                    let ax = w - M - aw - 12.0;
                    p.rect(ax, y + rh / 2.0 - 12.0 * fs, aw, 24.0 * fs, 12.0, alpha(accent, 0.85));
                    p.text_center(&act, ax + aw / 2.0, y + rh / 2.0, 13.0 * fs, Weight::Bold, pal.white);
                    app.tap_zones.push((Rect { x: M, y, w: w - 2.0 * M, h: rh }, TapAction::ManualRow(i)));
                } else {
                    app.tap_zones.push((Rect { x: M, y, w: w - 2.0 * M, h: rh }, TapAction::ManualRow(i)));
                }
            }
            p.pop_clip();

            let has_scrollbar = total_h > view_h + 1.0;
            if has_scrollbar {
                let track_x = w - M - 4.0;
                let track_h = view_h - 4.0;
                let thumb_h = (track_h * view_h / total_h).max(36.0);
                let frac = (scroll / max_scroll).clamp(0.0, 1.0);
                let thumb_y = list_top + 2.0 + frac * (track_h - thumb_h);
                p.rect(track_x, list_top + 2.0, 4.0, track_h, 2.0, alpha(pal.line, 0.8));
                p.rect(track_x, thumb_y, 4.0, thumb_h, 2.0, accent);
            }
        }
    }

    draw_toast(app, p, pal);

    // Footer hints.
    let fy = h - 32.0 * fs;
    p.rect(M, h - 60.0 * fs, w - 2.0 * M, 1.2, 0.0, pal.line);
    let hints: [(&str, &str); 3] = [
        (c.label(Button::A), lang.pick("确认绑定", "Bind")),
        (c.label(Button::B), lang.pick("返回", "Back")),
        (c.label(Button::Select), lang.pick("切换语言", "Language")),
    ];
    let mut x = M;
    for (key, label) in hints {
        if key.is_empty() {
            continue;
        }
        let kw = keycap(p, pal, x, fy, key, fs);
        x += kw + 7.0;
        let lw = p.text_mid(label, x, fy, 15.0 * fs, Weight::Regular, pal.muted);
        x += lw + 18.0;
        if x > w - M - 40.0 {
            break;
        }
    }
}

fn draw_dl_bar(p: &mut Painter, pal: &Palette, dl: &PanDl, x: f32, y: f32, w: f32, fs: f32) {
    let h = 20.0 * fs;
    p.rect(x, y, w, h, 8.0, pal.panel_dim);
    let pct = if dl.total > 0 { (dl.done as f32 / dl.total as f32).clamp(0.0, 1.0) } else { 0.15 };
    p.rect(x, y, w * pct, h, 8.0, alpha(pal.royal, 0.75));
    let label = format!("{}  {:.0}%  {}", dl.name, pct * 100.0, human_size(dl.done));
    let fit = p.fit(&label, w - 20.0, 12.0 * fs, Weight::Bold);
    p.text_center(&fit, x + w / 2.0, y + h / 2.0, 12.0 * fs, Weight::Bold, pal.white);
}

#[allow(clippy::too_many_arguments)]
fn draw_pan_row(
    p: &mut Painter,
    c: &Controls,
    pal: &Palette,
    lang: Lang,
    e: &crate::pan::PanEntry,
    x: f32,
    y: f32,
    w: f32,
    rh: f32,
    focused: bool,
    fs: f32,
) {
    let accent = if e.is_dir { pal.amber } else { pal.royal };
    let card_bg = if focused { mix(pal.panel_hi, accent, 0.09) } else { pal.panel };
    let border = if focused { mix(accent, pal.amber, 0.25) } else { alpha(pal.line, 0.9) };
    if focused {
        p.shadow(x, y, w, rh, 12.0, 10.0, if pal.ink.r < 30 { 0.35 } else { 0.14 });
    }
    p.rect(x, y, w, rh, 12.0, card_bg);
    p.outline(x, y, w, rh, 12.0, if focused { 2.2 } else { 1.0 }, border);
    p.rect(x + 7.0, y + 11.0, 5.0, rh - 22.0, 2.5, accent);

    // Icon block: pure shapes (no font-dependent glyphs).
    let icon_cy = y + rh / 2.0;
    p.circle(x + 34.0, icon_cy, 20.0 * fs, alpha(accent, 0.16));
    if e.is_dir {
        // Folder: outlined square with a tab.
        let s = 14.0 * fs;
        p.rect(x + 34.0 - s / 2.0, icon_cy - s / 2.0 + 3.0 * fs, s, s, 3.0, accent);
        p.rect(x + 34.0 - s / 2.0, icon_cy - s / 2.0, s * 0.55, 5.0 * fs, 2.0, accent);
    } else {
        // File: filled circle with a lighter core.
        p.circle(x + 34.0, icon_cy, 8.0 * fs, accent);
        p.circle(x + 34.0, icon_cy, 3.5 * fs, alpha(pal.white, 0.85));
    }

    let mut right_cursor = x + w - 14.0;
    if focused {
        let atxt = if e.is_dir {
            format!("{} {}", c.label(Button::A), lang.pick("打开", "Open"))
        } else {
            format!("{} {}", c.label(Button::A), lang.pick("下载", "Download"))
        };
        let aw = p.measure(&atxt, 14.0 * fs, Weight::Bold) + 22.0;
        right_cursor -= aw;
        p.rect(right_cursor, y + 20.0, aw, 32.0 * fs, 16.0, accent);
        p.text_center(&atxt, right_cursor + aw / 2.0, y + 20.0 + 16.0 * fs, 14.0 * fs, Weight::Bold, pal.white);
        right_cursor -= 10.0;
    }

    let meta = if e.is_dir {
        lang.pick("文件夹", "Folder").to_string()
    } else {
        human_size(e.size)
    };
    let mw = p.measure(&meta, 14.0 * fs, Weight::Bold) + 22.0;
    right_cursor -= mw;
    p.rect(right_cursor, y + 21.0, mw, 30.0 * fs, 15.0, pal.panel_dim);
    p.outline(right_cursor, y + 21.0, mw, 30.0 * fs, 15.0, 1.0, alpha(pal.line, 0.8));
    p.text_center(&meta, right_cursor + mw / 2.0, y + 21.0 + 15.0 * fs, 14.0 * fs, Weight::Bold, pal.muted);

    let text_x = x + 62.0;
    let text_max_w = (right_cursor - text_x - 16.0).max(140.0);
    let name_fit = p.fit(&e.name, text_max_w, 20.0 * fs, Weight::Bold);
    p.text(&name_fit, text_x, y + 12.0, 20.0 * fs, Weight::Bold, if focused { pal.text } else { pal.muted });
    let sub = if e.is_dir {
        lang.pick("按 A 进入目录", "Press A to enter")
    } else {
        lang.pick("按 A 下载到本机", "Press A to download")
    };
    let sub_fit = p.fit(sub, text_max_w, 13.0 * fs, Weight::Regular);
    p.text(&sub_fit, text_x, y + rh - 30.0 * fs, 13.0 * fs, Weight::Regular, pal.faint);
}

fn draw_pan_footer(app: &mut App, p: &mut Painter, c: &Controls, pal: &Palette, lang: Lang, fs: f32) {
    let (w, h) = (p.w, p.h);
    let fy = h - 32.0 * fs;
    p.rect(M, h - 60.0 * fs, w - 2.0 * M, 1.2, 0.0, pal.line);

    let a_label = if app.pan_qr.is_some() {
        lang.pick("关闭", "Close")
    } else {
        lang.pick("打开/下载", "Open/Download")
    };
    let hints: [(&str, &str); 7] = [
        (c.label(Button::A), a_label),
        ("X", lang.pick("搜索", "Search")),
        ("Y", lang.pick("刷新", "Refresh")),
        ("L2/R2", lang.pick("翻页", "Page")),
        (c.label(Button::Start), lang.pick("回主界面", "Main")),
        (c.label(Button::Select), lang.pick("语言", "Lang")),
        (c.label(Button::B), lang.pick("返回", "Back")),
    ];
    let mut x = M;
    for (key, label) in hints {
        if key.is_empty() {
            continue;
        }
        let kw = keycap(p, pal, x, fy, key, fs);
        x += kw + 7.0;
        let lw = p.text_mid(label, x, fy, 15.0 * fs, Weight::Regular, pal.muted);
        x += lw + 18.0;
        if x > w - M - 40.0 {
            break;
        }
    }
}

fn draw_qr_overlay(app: &mut App, p: &mut Painter, c: &Controls, pal: &Palette, accent: Color, lang: Lang, fs: f32) {
    let (w, h) = (p.w, p.h);
    p.rect(0.0, 0.0, w, h, 0.0, alpha(pal.ink, 0.72));
    let cw = 470.0;
    let ch = 560.0 * fs;
    let cx = (w - cw) / 2.0;
    let cy = (h - ch) / 2.0;
    p.shadow(cx, cy, cw, ch, 24.0, 16.0, 0.6);
    p.rect(cx, cy, cw, ch, 18.0, pal.panel);
    p.outline(cx, cy, cw, ch, 18.0, 1.6, pal.line_hi);
    app.tap_zones.push((Rect { x: cx, y: cy, w: cw, h: ch }, TapAction::PanLoginRegen));

    let title = lang.pick("扫码登录夸克网盘", "Sign in to Quark Drive");
    p.text_center(title, w / 2.0, cy + 34.0 * fs, 20.0 * fs, Weight::Bold, pal.text);
    let hint = lang.pick("用手机夸克 App 扫描下方二维码", "Scan with the Quark mobile app");
    p.text_center(hint, w / 2.0, cy + 62.0 * fs, 14.0 * fs, Weight::Regular, pal.muted);

    let qr_content = app.pan_qr.clone().unwrap_or_default();
    let qr_side = 300.0 * fs;
    let qx = (w - qr_side) / 2.0;
    let qy = cy + 84.0 * fs;
    p.rect(qx - 10.0, qy - 10.0, qr_side + 20.0, qr_side + 20.0, 10.0, pal.white);
    if qr_content == "DEMO-LOGIN" {
        // Demo QR placeholder.
        for row in 0..15 {
            for col in 0..15 {
                if (row * 7 + col * 13 + row * col) % 3 == 0 {
                    p.rect(qx + col as f32 * (qr_side / 15.0), qy + row as f32 * (qr_side / 15.0), qr_side / 15.0, qr_side / 15.0, 0.0, pal.ink);
                }
            }
        }
    } else if let Ok(code) = qrcode::QrCode::new(qr_content.as_bytes()) {
        let width = code.width() as f32;
        let colors = code.to_colors();
        let cell = qr_side / width;
        for (i, col) in colors.iter().enumerate() {
            if *col == qrcode::Color::Dark {
                let cx2 = qx + (i % code.width()) as f32 * cell;
                let cy2 = qy + (i / code.width()) as f32 * cell;
                p.rect(cx2, cy2, cell + 0.3, cell + 0.3, 0.0, pal.ink);
            }
        }
    } else {
        let msg = lang.pick("二维码生成失败，按 A 重试", "QR failed; press A to retry");
        p.text_center(msg, w / 2.0, qy + qr_side / 2.0, 16.0 * fs, Weight::Bold, pal.coral_fg);
    }

    let status = &app.pan_login_state;
    let st_fit = p.fit(status, cw - 60.0, 15.0 * fs, Weight::Bold);
    p.text_center(&st_fit, w / 2.0, qy + qr_side + 34.0 * fs, 15.0 * fs, Weight::Bold, accent);

    let regen = format!("{} {}", c.label(Button::A), lang.pick("重新生成", "Regenerate"));
    let back = format!("{} {}", c.label(Button::B), lang.pick("返回", "Back"));
    let line = format!("{regen}   {back}");
    p.text_center(&line, w / 2.0, cy + ch - 40.0 * fs, 14.0 * fs, Weight::Regular, pal.faint);
}

fn draw_kb_overlay(app: &mut App, p: &mut Painter, c: &Controls, pal: &Palette, lang: Lang, fs: f32) {
    let (w, h) = (p.w, p.h);
    p.rect(0.0, 0.0, w, h, 0.0, alpha(pal.ink, 0.7));
    let (row, col) = app.pan_kb.unwrap_or((0, 0));

    let card_w = w - 2.0 * M;
    let key_w = 80.0;
    let key_h = 48.0 * fs;
    let gap = 8.0;
    let rows = KB_ROWS.len() + 2; // query line + char rows + fn row
    let card_h = 46.0 * fs + 16.0 + rows as f32 * (key_h + gap) + 24.0;
    let cx = M;
    let cy = (h - card_h) / 2.0;
    p.shadow(cx, cy, card_w, card_h, 24.0, 16.0, 0.6);
    p.rect(cx, cy, card_w, card_h, 18.0, pal.panel);
    p.outline(cx, cy, card_w, card_h, 18.0, 1.6, pal.line_hi);

    // Query line.
    let qy = cy + 22.0;
    let title = format!("{} {}{}", lang.pick("搜索", "Search"), app.pan_query, if (app.now * 2.0) as i32 % 2 == 0 { "_" } else { " " });
    let title_fit = p.fit(&title, card_w - 40.0, 18.0 * fs, Weight::Bold);
    p.text(&title_fit, cx + 20.0, qy, 18.0 * fs, Weight::Bold, pal.text);

    let mut y = cy + 40.0 * fs + 12.0;
    let mut flat = 0usize;
    for (r, keys) in KB_ROWS.iter().enumerate() {
        let n = keys.len();
        let row_x = cx + (card_w - (n as f32 * key_w + (n as f32 - 1.0) * gap)) / 2.0;
        for (k, ch) in keys.chars().enumerate() {
            let kx = row_x + k as f32 * (key_w + gap);
            let sel = r == row && k == col;
            let label = if ch == ' ' { lang.pick("空格", "Space").to_string() } else { ch.to_string() };
            p.rect(kx, y, key_w, key_h, 8.0, if sel { pal.royal } else { pal.panel_hi });
            p.outline(kx, y, key_w, key_h, 8.0, if sel { 2.0 } else { 1.0 }, if sel { pal.white } else { pal.line_hi });
            p.text_center(&label, kx + key_w / 2.0, y + key_h / 2.0, 18.0 * fs, Weight::Bold, if sel { pal.white } else { pal.text });
            app.tap_zones.push((Rect { x: kx, y, w: key_w, h: key_h }, TapAction::PanKbKey(flat)));
            flat += 1;
        }
        y += key_h + gap;
    }

    // Function row: backspace / clear / search / cancel.
    let fn_labels: [String; 4] = [
        lang.pick("⌫ 删除", "⌫ Del").to_string(),
        lang.pick("清空", "Clear").to_string(),
        format!("{} {}", c.label(Button::X), lang.pick("搜索", "Search")),
        lang.pick("取消", "Cancel").to_string(),
    ];
    let fns: [(usize, &String); 4] = [
        (KB_BACKSPACE, &fn_labels[0]),
        (KB_CLEAR, &fn_labels[1]),
        (KB_SEARCH, &fn_labels[2]),
        (KB_CANCEL, &fn_labels[3]),
    ];
    let fn_w = (card_w - 40.0 - 3.0 * gap) / 4.0;
    for (i, (code, label)) in fns.iter().enumerate() {
        let kx = cx + 20.0 + i as f32 * (fn_w + gap);
        let sel = row == KB_ROWS.len() && col == i;
        p.rect(kx, y, fn_w, key_h, 8.0, if sel { pal.royal } else { pal.panel_hi });
        p.outline(kx, y, fn_w, key_h, 8.0, if sel { 2.0 } else { 1.0 }, if sel { pal.white } else { pal.line_hi });
        let fit = p.fit(label, fn_w - 16.0, 15.0 * fs, Weight::Bold);
        p.text_center(&fit, kx + fn_w / 2.0, y + key_h / 2.0, 15.0 * fs, Weight::Bold, if sel { pal.white } else { pal.muted });
        app.tap_zones.push((Rect { x: kx, y, w: fn_w, h: key_h }, TapAction::PanKbKey(*code)));
    }
    y += key_h + gap;
    let hint = format!(
        "{} {}   {} {}   {} {}",
        c.label(Button::A),
        lang.pick("输入", "Type"),
        c.label(Button::Y),
        lang.pick("退格", "Bksp"),
        c.label(Button::B),
        lang.pick("关闭", "Close")
    );
    p.text_center(&hint, w / 2.0, y + 6.0, 13.0 * fs, Weight::Regular, pal.faint);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_thousands_counts() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1842), "1,842");
        assert_eq!(format_count(1234567), "1,234,567");
    }

    #[test]
    fn kb_grid_covers_all_chars_and_flattens() {
        let total: usize = KB_ROWS.iter().map(|r| r.len()).sum();
        assert_eq!(total, 40);
        assert_eq!(kb_char(0), Some('1'));
        assert_eq!(kb_char(9), Some('0'));
        assert_eq!(kb_char(10), Some('a'));
        assert_eq!(kb_char(33), Some('x'));
        assert_eq!(kb_char(39), Some(' '));
        assert_eq!(kb_char(40), None);
        assert_eq!(kb_char(KB_BACKSPACE), None);
        assert_eq!(kb_char(KB_CLEAR), None);
        assert_eq!(kb_char(KB_SEARCH), None);
        assert_eq!(kb_char(KB_CANCEL), None);
    }

    #[test]
    fn human_sizes_are_readable() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(2048), "2 KB");
        assert_eq!(human_size(5 * 1_048_576), "5.0 MB");
        assert_eq!(human_size(2 * 1_048_576 * 1024), "2.0 GB");
    }
}
