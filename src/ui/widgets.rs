//! Дизайн-система STRILA: палітра, векторні іконки, квадратні елементи керування в стилі професійних
//! застосунків (тонкі розділювачі, один акцентний колір, без заокруглень і емодзі).
use egui::{Align2, Color32, FontFamily, FontId, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, Vec2};

#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
    pub app: Color32,      // фон вікна
    pub panel: Color32,    // панелі (тулбар, інспектор)
    pub surface: Color32,  // робоча поверхня (транскрипт)
    pub raised: Color32,   // кнопки, поля
    pub hover: Color32,
    pub pressed: Color32,
    pub border: Color32,
    pub divider: Color32,
    pub text: Color32,
    pub text2: Color32,
    pub text3: Color32,
    pub accent: Color32,
    pub accent_dim: Color32,
    pub reverse: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub err: Color32,
    pub meter_off: Color32,
}

impl Pal {
    pub fn new(dark: bool) -> Self {
        let c = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
        // Нейтральні сірі з ледь холодним відтінком і один акцент (індиго), як у Linear: колір лише там,
        // де він щось означає (запис, помилка, напрям перекладу), решта тримається на відтінках сірого.
        if dark {
            Self {
                dark,
                app: c(0x0B0C0E),
                panel: c(0x111214),
                surface: c(0x111214),
                raised: c(0x18191C),
                hover: c(0x1D1E22),
                pressed: c(0x25262B),
                border: c(0x26282D),
                divider: c(0x1C1D21),
                text: c(0xE9EAEC),
                text2: c(0x9C9EA6),
                text3: c(0x6A6D75),
                accent: c(0x7078E0),
                accent_dim: c(0x1E2036),
                reverse: c(0xD69155),
                ok: c(0x4CB782),
                warn: c(0xE2A23F),
                err: c(0xEB5757),
                meter_off: c(0x1F2024),
            }
        } else {
            Self {
                dark,
                app: c(0xF2F2F3),
                panel: c(0xFFFFFF),
                surface: c(0xFFFFFF),
                raised: c(0xF7F7F8),
                hover: c(0xF0F0F2),
                pressed: c(0xE7E7EA),
                border: c(0xE0E1E4),
                divider: c(0xEDEDEF),
                text: c(0x1B1C1F),
                text2: c(0x60626A),
                text3: c(0x8E9098),
                accent: c(0x5E6AD2),
                accent_dim: c(0xEEF0FC),
                reverse: c(0xB4602A),
                ok: c(0x2E9E64),
                warn: c(0xB7791F),
                err: c(0xD94141),
                meter_off: c(0xE9E9EC),
            }
        }
    }

    pub fn dir(&self, reverse: bool) -> Color32 {
        if reverse { self.reverse } else { self.accent }
    }
}

/// Простий вигляд налаштувань: розділи з ADVANCED сховано (їх видно в розширеному вигляді й через Ctrl+K).
pub static SIMPLE_UI: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// Скільки розділів сховано на поточній сторінці (рахується під час малювання).
pub static HIDDEN_SECTIONS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Розділи для досвідчених: тонке налаштування, що рідко потрібне щодня.
pub const ADVANCED: &[&str] = &["aud-pass", "aud-rev", "aud-eco", "sub-fx", "sub-src", "sub-win", "sub-panel", "sub-mqtt2",
    "ses-price", "trn-gloss", "vt-models", "dx-set"];

/// Радіус кутів кнопок і полів.
pub const R: f32 = 6.0;

pub fn ui_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("ui-semibold".into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Піксельний шрифт (Press Start 2P): найчіткіший при 8 px і кратних розмірах.
pub fn pixel(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("pixel".into()))
}

/// Малий підпис великими літерами з розрядкою (як у панелях Adobe).
pub fn caps(text: &str, p: &Pal) -> RichText {
    // колись великими літерами з розрядкою; тепер звичайний регістр, Medium, приглушений колір
    RichText::new(text).font(semibold(12.0)).color(p.text3)
}

/// Заголовок сторінки (як «General» у налаштуваннях Linear).
pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("ui-bold".into()))
}

// ================================================================== іконки
#[derive(Clone, Copy, PartialEq, Debug)]
#[allow(dead_code)]
pub enum Icon {
    Play, Stop, Pause, Swap, Speaker, Mute, Subtitles, Panel, Key, Mic, Clock, Document, List, Folder,
    Export, Plus, Close, External, Contrast, Grip, Rotate, Refresh, Plug, Tone, ChevronDown, ChevronRight, MicOff, Duplex,
    Keyboard, Headphones, Search, Wave, Pill, More, Flow, Book, Import, Gear, Back,
}

fn arc(c: Pos2, r: f32, a0: f32, a1: f32, n: usize) -> Vec<Pos2> {
    (0..=n).map(|i| {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
    }).collect()
}

/// Малює лінійну іконку в квадраті rect (сітка 16×16).
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, col: Color32) {
    let s = rect.width().min(rect.height()) / 16.0;
    let o = rect.center() - Vec2::splat(8.0 * s);
    let p = |x: f32, y: f32| Pos2::new(o.x + x * s, o.y + y * s);
    let st = Stroke::new(1.4 * s.max(0.8), col);
    let line = |a: Pos2, b: Pos2| painter.line_segment([a, b], st);
    let poly = |pts: Vec<Pos2>| painter.add(Shape::line(pts, st));
    let fill = |pts: Vec<Pos2>| painter.add(Shape::convex_polygon(pts, col, Stroke::NONE));
    match icon {
        Icon::Play => { fill(vec![p(4.0, 2.5), p(13.0, 8.0), p(4.0, 13.5)]); }
        Icon::Stop => { painter.rect_filled(Rect::from_min_max(p(3.5, 3.5), p(12.5, 12.5)), 0.0, col); }
        Icon::Pause => {
            painter.rect_filled(Rect::from_min_max(p(4.0, 3.0), p(6.8, 13.0)), 0.0, col);
            painter.rect_filled(Rect::from_min_max(p(9.2, 3.0), p(12.0, 13.0)), 0.0, col);
        }
        Icon::Swap => {
            line(p(2.0, 5.5), p(13.5, 5.5)); poly(vec![p(10.5, 2.5), p(13.5, 5.5), p(10.5, 8.5)]);
            line(p(14.0, 10.5), p(2.5, 10.5)); poly(vec![p(5.5, 7.5), p(2.5, 10.5), p(5.5, 13.5)]);
        }
        Icon::Speaker | Icon::Mute => {
            poly(vec![p(2.0, 6.0), p(5.0, 6.0), p(8.5, 3.0), p(8.5, 13.0), p(5.0, 10.0), p(2.0, 10.0), p(2.0, 6.0)]);
            if icon == Icon::Speaker {
                poly(arc(p(8.5, 8.0), 3.2 * s, -0.9, 0.9, 8));
                poly(arc(p(8.5, 8.0), 5.8 * s, -0.9, 0.9, 10));
            } else {
                line(p(10.5, 5.5), p(14.5, 10.5));
                line(p(14.5, 5.5), p(10.5, 10.5));
            }
        }
        Icon::Subtitles => {
            painter.rect_stroke(Rect::from_min_max(p(1.5, 3.0), p(14.5, 13.0)), 0.0, st, egui::StrokeKind::Inside);
            line(p(4.0, 8.5), p(12.0, 8.5));
            line(p(5.5, 10.8), p(10.5, 10.8));
        }
        Icon::Panel => {
            painter.rect_stroke(Rect::from_min_max(p(1.5, 4.0), p(14.5, 12.0)), 0.0, st, egui::StrokeKind::Inside);
            painter.rect_filled(Rect::from_min_max(p(1.5, 4.0), p(14.5, 6.6)), 0.0, col);
        }
        Icon::Key => {
            poly(arc(p(5.0, 8.0), 3.0 * s, 0.0, std::f32::consts::TAU, 20));
            line(p(8.0, 8.0), p(14.5, 8.0));
            line(p(12.5, 8.0), p(12.5, 10.5));
            line(p(10.5, 8.0), p(10.5, 10.0));
        }
        Icon::Mic | Icon::MicOff => {
            painter.rect_stroke(Rect::from_min_max(p(6.0, 1.5), p(10.0, 9.5)), 0.0, st, egui::StrokeKind::Inside);
            poly(vec![p(3.5, 7.5), p(3.5, 9.0), p(5.0, 11.5), p(11.0, 11.5), p(12.5, 9.0), p(12.5, 7.5)]);
            line(p(8.0, 11.5), p(8.0, 14.5));
            line(p(5.5, 14.5), p(10.5, 14.5));
            if icon == Icon::MicOff {
                // перекреслення
                line(p(2.0, 2.0), p(14.0, 14.0));
            }
        }
        Icon::Gear => {
            poly(arc(p(8.0, 8.0), 2.4 * s, 0.0, std::f32::consts::TAU, 20));
            poly(arc(p(8.0, 8.0), 5.0 * s, 0.0, std::f32::consts::TAU, 28));
            for k in 0..6 {
                let a = k as f32 * std::f32::consts::TAU / 6.0;
                line(p(8.0 + 5.0 * a.cos(), 8.0 + 5.0 * a.sin()), p(8.0 + 6.8 * a.cos(), 8.0 + 6.8 * a.sin()));
            }
        }
        Icon::Back => {
            line(p(13.0, 8.0), p(3.5, 8.0));
            poly(vec![p(7.5, 4.0), p(3.5, 8.0), p(7.5, 12.0)]);
        }
        Icon::Clock => {
            poly(arc(p(8.0, 8.0), 6.3 * s, 0.0, std::f32::consts::TAU, 28));
            line(p(8.0, 8.0), p(8.0, 4.0));
            line(p(8.0, 8.0), p(11.0, 9.5));
        }
        Icon::Document => {
            poly(vec![p(3.5, 1.5), p(9.5, 1.5), p(12.5, 4.5), p(12.5, 14.5), p(3.5, 14.5), p(3.5, 1.5)]);
            line(p(6.0, 7.0), p(10.0, 7.0));
            line(p(6.0, 9.5), p(10.0, 9.5));
            line(p(6.0, 12.0), p(9.0, 12.0));
        }
        Icon::List => {
            for y in [4.0, 8.0, 12.0] {
                painter.rect_filled(Rect::from_min_max(p(2.0, y - 0.9), p(3.8, y + 0.9)), 0.0, col);
                line(p(6.0, y), p(14.0, y));
            }
        }
        Icon::Folder => {
            poly(vec![p(1.5, 3.5), p(6.0, 3.5), p(7.5, 5.0), p(14.5, 5.0), p(14.5, 13.0), p(1.5, 13.0), p(1.5, 3.5)]);
        }
        Icon::Export => {
            line(p(8.0, 1.5), p(8.0, 10.0));
            poly(vec![p(5.0, 7.0), p(8.0, 10.0), p(11.0, 7.0)]);
            poly(vec![p(2.0, 10.0), p(2.0, 14.0), p(14.0, 14.0), p(14.0, 10.0)]);
        }
        Icon::Plus => { line(p(8.0, 2.5), p(8.0, 13.5)); line(p(2.5, 8.0), p(13.5, 8.0)); }
        Icon::Close => { line(p(3.5, 3.5), p(12.5, 12.5)); line(p(12.5, 3.5), p(3.5, 12.5)); }
        Icon::External => {
            poly(vec![p(9.0, 2.5), p(2.5, 2.5), p(2.5, 13.5), p(13.5, 13.5), p(13.5, 7.0)]);
            line(p(7.5, 8.5), p(14.0, 2.0));
            poly(vec![p(10.0, 2.0), p(14.0, 2.0), p(14.0, 6.0)]);
        }
        Icon::Contrast => {
            poly(arc(p(8.0, 8.0), 6.0 * s, 0.0, std::f32::consts::TAU, 28));
            let mut half = arc(p(8.0, 8.0), 6.0 * s, -std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2, 16);
            half.push(p(8.0, 8.0));
            fill(half);
        }
        Icon::Grip => {
            for (x, y) in [(6.0, 4.0), (10.0, 4.0), (6.0, 8.0), (10.0, 8.0), (6.0, 12.0), (10.0, 12.0)] {
                painter.rect_filled(Rect::from_center_size(p(x, y), Vec2::splat(1.8 * s)), 0.0, col);
            }
        }
        Icon::Rotate | Icon::Refresh => {
            poly(arc(p(8.0, 8.0), 5.5 * s, -2.4, 2.6, 24));
            let tip = arc(p(8.0, 8.0), 5.5 * s, 2.6, 2.6, 1)[0];
            poly(vec![Pos2::new(tip.x - 3.0 * s, tip.y - 0.5 * s), tip, Pos2::new(tip.x + 0.4 * s, tip.y - 3.2 * s)]);
        }
        Icon::Plug => {
            line(p(6.0, 1.5), p(6.0, 5.0)); line(p(10.0, 1.5), p(10.0, 5.0));
            poly(vec![p(3.5, 5.0), p(12.5, 5.0), p(12.5, 8.5), p(9.5, 11.5), p(6.5, 11.5), p(3.5, 8.5), p(3.5, 5.0)]);
            line(p(8.0, 11.5), p(8.0, 14.5));
        }
        Icon::Tone => {
            let pts: Vec<Pos2> = (0..=32).map(|i| {
                let x = 1.5 + 13.0 * i as f32 / 32.0;
                p(x, 8.0 - 4.5 * ((x - 1.5) / 13.0 * std::f32::consts::TAU * 2.0).sin())
            }).collect();
            poly(pts);
        }
        Icon::Duplex => {
            // дві репліки назустріч одна одній
            poly(vec![p(1.5, 3.0), p(9.5, 3.0), p(9.5, 8.0), p(5.0, 8.0), p(2.5, 10.5), p(2.5, 8.0), p(1.5, 8.0), p(1.5, 3.0)]);
            poly(vec![p(11.5, 6.0), p(14.5, 6.0), p(14.5, 11.0), p(13.5, 11.0), p(13.5, 13.5), p(11.0, 11.0), p(6.5, 11.0), p(6.5, 10.0)]);
        }
        Icon::Keyboard => {
            // клавіатура: рамка, два ряди клавіш і пробіл
            painter.rect_stroke(Rect::from_min_max(p(1.0, 4.0), p(15.0, 12.5)), 1.5 * s, st, egui::StrokeKind::Inside);
            for (y, xs) in [(6.6, [3.5, 6.0, 8.5, 11.0, 13.0]), (8.6, [4.5, 7.0, 9.5, 12.0, 12.0])] {
                for x in xs { painter.rect_filled(Rect::from_center_size(p(x, y), Vec2::splat(1.3 * s)), 0.0, col); }
            }
            line(p(5.0, 10.6), p(11.0, 10.6));
        }
        Icon::Headphones => {
            // дуга оголів'я й дві чашки
            poly(arc(p(8.0, 9.0), 5.5 * s, std::f32::consts::PI, 2.0 * std::f32::consts::PI, 14));
            painter.rect_filled(Rect::from_min_max(p(1.8, 8.6), p(4.6, 13.6)), 1.0 * s, col);
            painter.rect_filled(Rect::from_min_max(p(11.4, 8.6), p(14.2, 13.6)), 1.0 * s, col);
        }
        Icon::Flow => {
            // три вузли, з'єднані лініями
            painter.rect_stroke(Rect::from_min_max(p(1.5, 2.0), p(6.0, 6.5)), 1.2 * s, st, egui::StrokeKind::Middle);
            painter.rect_stroke(Rect::from_min_max(p(10.0, 9.5), p(14.5, 14.0)), 1.2 * s, st, egui::StrokeKind::Middle);
            painter.rect_stroke(Rect::from_min_max(p(10.0, 2.0), p(14.5, 6.5)), 1.2 * s, st, egui::StrokeKind::Middle);
            line(p(6.0, 4.25), p(10.0, 4.25));
            poly(vec![p(3.75, 6.5), p(3.75, 11.75), p(10.0, 11.75)]);
        }
        Icon::Book => {
            poly(vec![p(8.0, 4.0), p(5.0, 2.8), p(2.0, 3.0), p(2.0, 13.0), p(5.0, 12.8), p(8.0, 14.0), p(11.0, 12.8), p(14.0, 13.0), p(14.0, 3.0), p(11.0, 2.8), p(8.0, 4.0)]);
            line(p(8.0, 4.0), p(8.0, 14.0));
        }
        Icon::Import => {
            line(p(8.0, 2.0), p(8.0, 10.0)); poly(vec![p(4.8, 7.0), p(8.0, 10.2), p(11.2, 7.0)]);
            poly(vec![p(2.5, 10.5), p(2.5, 13.5), p(13.5, 13.5), p(13.5, 10.5)]);
        }
        Icon::More => {
            for x in [3.5, 8.0, 12.5] { painter.circle_filled(p(x, 8.0), 1.4 * s, col); }
        }
        Icon::Search => {
            painter.circle_stroke(p(7.0, 7.0), 4.5 * s, st);
            line(p(10.3, 10.3), p(14.0, 14.0));
        }
        Icon::Wave => {
            for (x, h) in [(2.5, 2.0), (5.0, 5.0), (7.5, 8.0), (10.0, 4.5), (12.5, 6.5)] {
                line(p(x, 8.0 - h / 2.0 - 0.5), p(x, 8.0 + h / 2.0 + 0.5));
            }
        }
        Icon::Pill => {
            painter.rect_stroke(Rect::from_min_max(p(1.5, 5.0), p(14.5, 11.0)), 3.0 * s, st, egui::StrokeKind::Inside);
            painter.circle_filled(p(4.6, 8.0), 1.3 * s, col);
            line(p(7.5, 7.0), p(7.5, 9.0)); line(p(9.5, 6.3), p(9.5, 9.7)); line(p(11.5, 7.0), p(11.5, 9.0));
        }
        Icon::ChevronDown => { poly(vec![p(4.0, 6.0), p(8.0, 10.0), p(12.0, 6.0)]); }
        Icon::ChevronRight => { poly(vec![p(6.0, 4.0), p(10.0, 8.0), p(6.0, 12.0)]); }
    }
}

// ================================================================== елементи керування
/// Квадратна кнопка-іконка (тулбари, рейка інспектора).
pub fn icon_button(ui: &mut Ui, p: &Pal, icon: Icon, size: f32, active: bool, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let painter = ui.painter();
    let bg = if resp.is_pointer_button_down_on() { p.pressed } else if resp.hovered() { p.hover } else if active { p.raised } else { Color32::TRANSPARENT };
    painter.rect_filled(rect.shrink(1.0), R, bg);
    let col = if active || resp.hovered() { p.text } else { p.text2 };
    let ic = (size * 0.5).clamp(12.0, 16.0);
    paint_icon(painter, Rect::from_center_size(rect.center(), Vec2::splat(ic)), icon, col);
    resp.on_hover_text(tip)
}

/// Кнопка з іконкою і підписом. variant: 0 звичайна, 1 акцентна, 2 небезпечна (червона).
pub fn button(ui: &mut Ui, p: &Pal, icon: Option<Icon>, label: &str, variant: u8, min_w: f32, h: f32) -> Response {
    // variant: 0 вторинна (сіра з рамкою), 1 основна (акцент), 2 небезпечна (стримана, червоний текст),
    // 3 зворотний напрям (як основна, але кольором напряму)
    let h = h.min(32.0);
    let font = semibold(12.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, Color32::WHITE);
    let icon_w = if icon.is_some() { if label.is_empty() { 14.0 } else { 20.0 } } else { 0.0 };
    let w = (galley.size().x + icon_w + 20.0).max(min_w);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let (base, fg, stroke) = match variant {
        1 => (p.accent, Color32::WHITE, Color32::TRANSPARENT),
        3 => (p.reverse, Color32::WHITE, Color32::TRANSPARENT),
        2 => (p.err.gamma_multiply(if p.dark { 0.14 } else { 0.08 }), p.err, p.err.gamma_multiply(0.35)),
        _ => (p.raised, p.text, p.border),
    };
    let enabled = ui.is_enabled();
    let bg = if !enabled { base } else if resp.is_pointer_button_down_on() {
        if variant == 0 { p.pressed } else { base.gamma_multiply(0.85) }
    } else if resp.hovered() {
        match variant { 0 => p.hover, 2 => p.err.gamma_multiply(if p.dark { 0.22 } else { 0.12 }), _ => base.gamma_multiply(1.12) }
    } else { base };
    let painter = ui.painter();
    painter.rect_filled(rect, R, bg);
    if stroke != Color32::TRANSPARENT {
        painter.rect_stroke(rect, R, Stroke::new(1.0_f32, stroke), egui::StrokeKind::Inside);
    }
    let fg = if enabled { fg } else { fg.gamma_multiply(0.5) };
    let total = galley.size().x + icon_w;
    let x0 = rect.center().x - total / 2.0;
    if let Some(ic) = icon {
        let ic_col = if variant == 0 { p.text2 } else { fg };
        paint_icon(painter, Rect::from_center_size(Pos2::new(x0 + 7.0, rect.center().y), Vec2::splat(13.0)), ic, ic_col);
    }
    painter.galley_with_override_text_color(Pos2::new(x0 + icon_w, rect.center().y - galley.size().y / 2.0), galley, fg);
    resp
}

/// Перемикач у тулбарі: іконка + підпис, увімкнений стан = світліший фон і акцентна лінія знизу.
pub fn toggle(ui: &mut Ui, p: &Pal, icon: Icon, label: &str, on: bool, tip: &str) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), semibold(12.5), Color32::WHITE);
    let w = galley.size().x + 34.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    let painter = ui.painter();
    let bg = if resp.is_pointer_button_down_on() { p.pressed } else if on { p.raised } else if resp.hovered() { p.hover } else { Color32::TRANSPARENT };
    painter.rect_filled(rect, R, bg);
    if on { painter.rect_stroke(rect, R, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside); }
    let fg = if on || resp.hovered() { p.text } else { p.text2 };
    paint_icon(painter, Rect::from_center_size(Pos2::new(rect.left() + 14.0, rect.center().y), Vec2::splat(14.0)), icon, fg);
    painter.galley_with_override_text_color(Pos2::new(rect.left() + 26.0, rect.center().y - galley.size().y / 2.0), galley, fg);
    resp.on_hover_text(tip)
}

/// Сегментований вибір: заокруглена доріжка, вибраний сегмент виділено; повертає true при зміні.
pub fn segmented(ui: &mut Ui, p: &Pal, value: &mut String, options: &[(&str, String)], colours: Option<&[Color32]>) -> bool {
    // як вкладки Linear: заглиблена доріжка, вибраний сегмент світліший з тонкою рамкою, без кольорової заливки;
    // колір (якщо заданий) показує лише маленька крапка біля вибраного
    let mut changed = false;
    let font = semibold(12.5);
    let widths: Vec<f32> = options.iter().map(|(_, label)| {
        ui.painter().layout_no_wrap(label.clone(), font.clone(), Color32::WHITE).size().x + 20.0
    }).collect();
    let total = widths.iter().sum::<f32>() + 4.0;
    let (track, tr) = ui.allocate_exact_size(Vec2::new(total, 28.0), Sense::hover());
    let well = if p.dark { Color32::from_rgb(0x0D, 0x0E, 0x10) } else { Color32::from_rgb(0xEF, 0xEF, 0xF1) };
    ui.painter().rect_filled(track, R + 1.0, well);
    ui.painter().rect_stroke(track, R + 1.0, Stroke::new(1.0_f32, p.divider), egui::StrokeKind::Inside);
    let mut x = track.left() + 2.0;
    for (i, (code, label)) in options.iter().enumerate() {
        let sel = value == code;
        let rect = Rect::from_min_size(Pos2::new(x, track.top() + 2.0), Vec2::new(widths[i], 24.0));
        x += widths[i];
        let resp = ui.interact(rect, tr.id.with(i), Sense::click());
        let painter = ui.painter();
        if sel {
            painter.rect_filled(rect, R, if p.dark { Color32::from_rgb(0x22, 0x23, 0x28) } else { Color32::WHITE });
            painter.rect_stroke(rect, R, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
        } else if resp.hovered() {
            painter.rect_filled(rect, R, p.hover);
        }
        let galley = painter.layout_no_wrap(label.clone(), font.clone(), Color32::WHITE);
        let dot = sel && colours.and_then(|c| c.get(i)).is_some();
        let off = if dot { 5.0 } else { 0.0 };
        let pos = Pos2::new(rect.center().x - galley.size().x / 2.0 + off, rect.center().y - galley.size().y / 2.0);
        if dot {
            painter.circle_filled(Pos2::new(pos.x - 8.0, rect.center().y), 3.0, colours.unwrap()[i]);
        }
        painter.galley_with_override_text_color(pos, galley, if sel { p.text } else if resp.hovered() { p.text } else { p.text2 });
        if resp.clicked() && !sel {
            *value = code.to_string();
            changed = true;
        }
    }
    changed
}

/// Тонкий вертикальний розділювач у рядку.
pub fn vsep(ui: &mut Ui, p: &Pal, h: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(13.0, h), Sense::hover());
    ui.painter().line_segment([Pos2::new(rect.center().x, rect.top()), Pos2::new(rect.center().x, rect.bottom())],
                              Stroke::new(1.0_f32, p.divider));
}

/// Горизонтальна лінія на всю ширину.
pub fn hrule(ui: &mut Ui, p: &Pal) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.divider);
}

/// Сегментний індикатор рівня (−60…0 дБ), як у звукових програмах.
#[allow(dead_code)]
pub fn meter(ui: &mut Ui, p: &Pal, db: f32, w: f32, h: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    paint_meter(ui.painter(), p, rect, db);
}

/// Два індикатори (вхід / вихід) з підписами в одному блоці тулбара.
pub fn meter_pair(ui: &mut Ui, p: &Pal, labels: [&str; 2], dbs: [f32; 2], w: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::hover());
    let painter = ui.painter();
    let lw = 40.0;
    for k in 0..2 {
        let y = rect.top() + 5.0 + k as f32 * 12.0;
        painter.text(Pos2::new(rect.left(), y + 2.0), Align2::LEFT_CENTER, labels[k], ui_font(10.5), p.text3);
        paint_meter(painter, p, Rect::from_min_size(Pos2::new(rect.left() + lw, y), Vec2::new(w - lw, 4.0)), dbs[k]);
    }
    resp
}

pub fn paint_meter(painter: &egui::Painter, p: &Pal, rect: Rect, db: f32) {
    // суцільна тонка смужка: сірий рівень, жовтий і червоний лише біля перевантаження
    let k = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    painter.rect_filled(rect, rect.height() / 2.0, p.meter_off);
    if k > 0.0 {
        let col = if db > -3.0 { p.err } else if db > -12.0 { p.warn } else { p.text2 };
        let r = Rect::from_min_size(rect.min, Vec2::new((rect.width() * k).max(rect.height()), rect.height()));
        painter.rect_filled(r, rect.height() / 2.0, col);
    }
}

/// Квадратний індикатор стану (LED).
pub fn led(ui: &mut Ui, col: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size + 6.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), size / 2.0, col);
}

/// Значення з підписом (таймкод, лічильники) для тулбара.
pub fn readout(ui: &mut Ui, p: &Pal, label: &str, value: &str, value_col: Color32, min_w: f32) -> Response {
    let lw = ui.painter().layout_no_wrap(label.to_string(), ui_font(10.5), p.text3).size().x;
    let vw = ui.painter().layout_no_wrap(value.to_string(), mono(13.0), value_col).size().x;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(min_w.max(lw).max(vw), 32.0), Sense::hover());
    let painter = ui.painter();
    painter.text(Pos2::new(rect.left(), rect.top() + 2.0), Align2::LEFT_TOP, label, ui_font(10.5), p.text3);
    painter.text(Pos2::new(rect.left(), rect.bottom()), Align2::LEFT_BOTTOM, value, mono(13.0), value_col);
    resp
}

/// Заголовок секції інспектора: верхня лінія + назва великими літерами; повертає стан розгортання.
pub fn section_header(ui: &mut Ui, p: &Pal, id: &str, title: &str, default_open: bool) -> bool {
    use std::sync::atomic::Ordering;
    if SIMPLE_UI.load(Ordering::Relaxed) && ADVANCED.contains(&id) {
        HIDDEN_SECTIONS.fetch_add(1, Ordering::Relaxed);
        return false;
    }
    let had_card = close_card(ui);
    let key = egui::Id::new(("sec", id));
    let mut open = ui.data_mut(|d| *d.get_persisted_mut_or(key, default_open));
    ui.add_space(if had_card { 22.0 } else { 14.0 });
    // заголовок розділу (як у налаштуваннях Linear): звичайний регістр, напівжирний, без лінії;
    // шеврон поруч із назвою показує, що розділ згортається
    let g = ui.painter().layout_no_wrap(title.to_string(), strong(13.5), p.text);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
    let painter = ui.painter();
    let tx = rect.left();
    let col = if resp.hovered() { p.text } else if open { p.text } else { p.text2 };
    let gw = g.size().x;
    painter.galley_with_override_text_color(Pos2::new(tx, rect.center().y - g.size().y / 2.0), g, col);
    paint_icon(painter, Rect::from_center_size(Pos2::new(tx + gw + 12.0, rect.center().y + 0.5), Vec2::splat(10.0)),
               if open { Icon::ChevronDown } else { Icon::ChevronRight }, if resp.hovered() { p.text2 } else { p.text3 });
    if resp.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_persisted(key, open));
    }
    if open {
        ui.add_space(6.0);
        open_card(ui);
    }
    open
}

// ------------------------------------------------------------------ картки розділів
// Вміст відкритого розділу лежить на картці (заливка, тонка рамка, радіус 8), як групи в налаштуваннях
// Linear. Картку малюємо заднім числом: на початку резервуємо місце у списку фігур (Shape::Noop), а коли
// розділ закінчується (наступний заголовок або кінець сторінки), вписуємо туди прямокутник потрібної висоти.
struct OpenCard {
    painter: egui::Painter,
    idx: egui::layers::ShapeIdx,
    top: f32,
    left: f32,
    right: f32,
    rows: u32,
}

thread_local! {
    static CARD: std::cell::RefCell<Option<OpenCard>> = const { std::cell::RefCell::new(None) };
    static CARD_PAL: std::cell::Cell<(Color32, Color32)> = const { std::cell::Cell::new((Color32::TRANSPARENT, Color32::TRANSPARENT)) };
}

/// Скільки картка виступає за межі вмісту ліворуч і праворуч (поля сторінки мають бути ширшими).
pub const CARD_PAD: f32 = 14.0;

/// Кольори карток для поточного кадру (виклик на початку кадру).
pub fn card_colours(p: &Pal) {
    let fill = if p.dark { Color32::from_rgb(0x15, 0x16, 0x19) } else { Color32::from_rgb(0xFC, 0xFC, 0xFD) };
    CARD_PAL.with(|c| c.set((fill, p.divider)));
    CARD.with(|c| *c.borrow_mut() = None);
}

fn open_card(ui: &mut Ui) {
    let idx = ui.painter().add(Shape::Noop);
    let r = ui.max_rect();
    let top = ui.cursor().top();
    CARD.with(|c| *c.borrow_mut() = Some(OpenCard { painter: ui.painter().clone(), idx, top, left: r.left(), right: r.right(), rows: 0 }));
    ui.add_space(10.0);
}

/// Закриває відкриту картку (якщо є) біля поточної позиції; повертає, чи була вона.
pub fn close_card(ui: &mut Ui) -> bool {
    let Some(card) = CARD.with(|c| c.borrow_mut().take()) else { return false };
    ui.add_space(4.0);
    let bottom = ui.cursor().top();
    let (fill, stroke) = CARD_PAL.with(|c| c.get());
    let rect = Rect::from_min_max(Pos2::new(card.left - CARD_PAD, card.top), Pos2::new(card.right + CARD_PAD, bottom.max(card.top + 12.0)));
    card.painter.set(card.idx, egui::epaint::RectShape::new(rect, 8.0, fill, Stroke::new(1.0_f32, stroke), egui::StrokeKind::Inside));
    true
}

/// Рядок форми: підпис ліворуч фіксованої ширини, елемент праворуч.
pub fn row<R>(ui: &mut Ui, p: &Pal, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    // у картці рядки розділено тонкими лініями на всю її ширину
    let line = CARD.with(|c| {
        let mut c = c.borrow_mut();
        let card = c.as_mut()?;
        card.rows += 1;
        (card.rows > 1).then(|| (card.left - CARD_PAD, card.right + CARD_PAD))
    });
    if let Some((l, r)) = line {
        let y = ui.cursor().top() - ui.spacing().item_spacing.y / 2.0 - 1.0;
        let (_, stroke) = CARD_PAL.with(|c| c.get());
        ui.painter().line_segment([Pos2::new(l + 1.0, y), Pos2::new(r - 1.0, y)], Stroke::new(1.0_f32, stroke));
    }
    ui.horizontal(|ui| {
        let g = ui.painter().layout(label.to_string(), ui_font(13.0), p.text, 156.0);
        let h = g.size().y.max(28.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(164.0, h), Sense::hover());
        ui.painter().galley(Pos2::new(rect.left(), rect.center().y - g.size().y / 2.0), g, p.text);
        add(ui)
    }).inner
}

pub fn hint(ui: &mut Ui, p: &Pal, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).font(ui_font(12.0)).color(p.text3)).wrap());
}

/// Логотип STRILA «еквалайзер»: п'ять вертикальних смуг різної висоти в силуеті кола.
/// Кожна смуга: (лівий край, правий край, відступ зверху й знизу) у системі координат 0–100, коло r = 46.
pub const LOGO_BARS: [(f32, f32, f32); 5] = [(4.0, 20.0, 20.0), (24.0, 40.0, 8.0), (44.0, 56.0, 0.0), (60.0, 76.0, 12.0), (80.0, 96.0, 26.0)];
pub const LOGO_R: f32 = 46.0;

/// Чи належить точка (у координатах 0–100) логотипу.
pub fn logo_contains(x: f32, y: f32) -> bool {
    let (dx, dy) = (x - 50.0, y - 50.0);
    dx * dx + dy * dy <= LOGO_R * LOGO_R
        && LOGO_BARS.iter().any(|&(a, b, t)| x >= a && x <= b && y >= 4.0 + t && y <= 96.0 - t)
}

pub fn paint_logo(painter: &egui::Painter, rect: Rect, fill: Color32) {
    let side = rect.width().min(rect.height());
    let k = side / 100.0;
    let o = Pos2::new(rect.center().x - side / 2.0, rect.center().y - side / 2.0);
    for &(a, b, t) in &LOGO_BARS {
        // перетин прямокутника смуги з колом (опукла фігура)
        let steps = 8;
        let mut top = Vec::new();
        let mut bottom = Vec::new();
        for i in 0..=steps {
            let x = a + (b - a) * i as f32 / steps as f32;
            let h = (LOGO_R * LOGO_R - (x - 50.0) * (x - 50.0)).max(0.0).sqrt();
            let y0 = (50.0 - h).max(4.0 + t);
            let y1 = (50.0 + h).min(96.0 - t);
            if y1 > y0 {
                top.push(o + Vec2::new(x * k, y0 * k));
                bottom.push(o + Vec2::new(x * k, y1 * k));
            }
        }
        bottom.reverse();
        top.extend(bottom);
        if top.len() >= 3 {
            painter.add(Shape::convex_polygon(top, fill, Stroke::NONE));
        }
    }
}

/// Рядок бічної панелі: іконка, назва, необов'язкова підказка праворуч (гаряча клавіша або лічильник).
pub fn nav_item(ui: &mut Ui, p: &Pal, icon: Icon, label: &str, hint: &str, active: bool) -> Response {
    nav_item_state(ui, p, icon, label, hint, if active { NavState::On } else { NavState::Off })
}

/// Стан пункту бічної панелі.
#[derive(Clone, Copy, PartialEq)]
pub enum NavState {
    Off,
    /// відкрита сторінка
    On,
    /// робоча сторінка, над якою зараз відкриті налаштування: тонка риска зліва замість фону
    Behind,
    /// інші робочі пункти, поки відкриті налаштування: приглушені
    Dim,
}

pub fn nav_item_state(ui: &mut Ui, p: &Pal, icon: Icon, label: &str, hint: &str, state: NavState) -> Response {
    let active = state == NavState::On;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
    let painter = ui.painter();
    let bg = if active { if p.dark { Color32::from_rgb(0x1C, 0x1D, 0x21) } else { Color32::from_rgb(0xE6, 0xE6, 0xE9) } }
             else if resp.hovered() { if p.dark { Color32::from_rgb(0x16, 0x17, 0x1A) } else { Color32::from_rgb(0xEA, 0xEA, 0xEC) } }
             else { Color32::TRANSPARENT };
    painter.rect_filled(rect, R, bg);
    if state == NavState::Behind {
        painter.rect_filled(Rect::from_min_size(Pos2::new(rect.left(), rect.top() + 7.0), Vec2::new(2.0, rect.height() - 14.0)), 1.0, p.text3);
    }
    let (fg, ic) = match state {
        NavState::On => (p.text, p.text),
        NavState::Off => (p.text2, p.text3),
        NavState::Behind => (p.text2, p.text3),
        NavState::Dim => (p.text3, p.text3.gamma_multiply(0.7)),
    };
    let fg = if resp.hovered() && state == NavState::Dim { p.text2 } else { fg };
    paint_icon(painter, Rect::from_center_size(Pos2::new(rect.left() + 15.0, rect.center().y), Vec2::splat(14.0)), icon, ic);
    let font = semibold(13.0);
    let right = if hint.is_empty() { 0.0 } else {
        let g = painter.layout_no_wrap(hint.to_string(), ui_font(11.5), p.text3);
        let w = g.size().x;
        painter.galley(Pos2::new(rect.right() - 8.0 - w, rect.center().y - g.size().y / 2.0), g, p.text3);
        w + 12.0
    };
    let max_w = rect.width() - 32.0 - right - 6.0;
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_string(), font, fg);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(20.0));
    let g = painter.layout_job(job);
    painter.galley(Pos2::new(rect.left() + 30.0, rect.center().y - g.size().y / 2.0), g, fg);
    resp
}

/// Підпис групи; `on` підсвічує групу, у якій зараз відкрита сторінка.
pub fn nav_group_on(ui: &mut Ui, p: &Pal, label: &str, on: bool) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(RichText::new(label).font(semibold(11.5)).color(if on { p.text } else { p.text3 }));
    });
}

/// Підпис групи в бічній панелі.
pub fn nav_group(ui: &mut Ui, p: &Pal, label: &str) {
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(RichText::new(label).font(semibold(11.5)).color(p.text3));
    });
    ui.add_space(0.0);
}

/// Підвал сторінки налаштувань: скільки розділів сховано в простому вигляді й перемикач вигляду.
/// Повертає true, якщо треба перемкнути вигляд.
pub fn detail_footer(ui: &mut Ui, p: &Pal) -> bool {
    use std::sync::atomic::Ordering;
    let hidden = HIDDEN_SECTIONS.swap(0, Ordering::Relaxed);
    let simple = SIMPLE_UI.load(Ordering::Relaxed);
    let had = close_card(ui);
    if simple && hidden == 0 { return false; }
    ui.add_space(if had { 22.0 } else { 14.0 });
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
    let rect = rect.expand2(Vec2::new(CARD_PAD, 0.0));
    let painter = ui.painter();
    painter.rect(rect, 8.0, if resp.hovered() { p.hover } else { Color32::TRANSPARENT }, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
    let (title, sub) = if simple {
        (crate::i18n::tf("ui.more_sections", &[&hidden]), crate::i18n::t("ui.more_sections_sub"))
    } else {
        (crate::i18n::t("ui.simple_view").to_string(), crate::i18n::t("ui.simple_view_sub"))
    };
    paint_icon(painter, Rect::from_center_size(Pos2::new(rect.left() + 20.0, rect.center().y), Vec2::splat(15.0)),
               if simple { Icon::ChevronDown } else { Icon::ChevronRight }, p.text2);
    painter.text(Pos2::new(rect.left() + 38.0, rect.center().y - 8.0), Align2::LEFT_CENTER, title, semibold(13.0), p.text);
    painter.text(Pos2::new(rect.left() + 38.0, rect.center().y + 9.0), Align2::LEFT_CENTER, sub, ui_font(11.5), p.text3);
    resp.clicked()
}

/// Повзунок з невеликою ручкою: висота взаємодії 20 px замість 28 (ручка в egui = висота / 2.5).
pub fn slim(ui: &mut Ui, slider: egui::Slider<'_>) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 20.0;
        ui.add(slider)
    }).inner
}

/// Перемикач замість прапорця (як у налаштуваннях Linear): доріжка 26×16 з кружком, далі підпис.
pub fn switch(ui: &mut Ui, on: &mut bool, label: impl Into<egui::WidgetText>) -> Response {
    let text: egui::WidgetText = label.into();
    let wrap_w = (ui.available_width() - 36.0).max(40.0);
    let galley = text.into_galley(ui, Some(egui::TextWrapMode::Wrap), wrap_w, egui::TextStyle::Body);
    let h = galley.size().y.max(22.0);
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(36.0 + galley.size().x, h), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let enabled = ui.is_enabled();
    let vis = ui.visuals().clone();
    let accent = vis.selection.stroke.color;
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let track = Rect::from_min_size(Pos2::new(rect.left(), rect.top() + (h.min(22.0) - 16.0) / 2.0 + 1.0), Vec2::new(26.0, 16.0));
    let off_col = if vis.dark_mode { Color32::from_rgb(0x2A, 0x2B, 0x31) } else { Color32::from_rgb(0xD6, 0xD7, 0xDB) };
    let lerp = |a: Color32, b: Color32| Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8);
    let mut col = lerp(off_col, accent);
    if resp.hovered() && enabled { col = col.gamma_multiply(1.1); }
    if !enabled { col = col.gamma_multiply(0.5); }
    let painter = ui.painter();
    painter.rect_filled(track, 8.0, col);
    let x = track.left() + 8.0 + t * 10.0;
    painter.circle_filled(Pos2::new(x, track.center().y), 6.0, if enabled { Color32::WHITE } else { Color32::from_gray(200) });
    let fg = if enabled { vis.text_color() } else { vis.weak_text_color() };
    painter.galley_with_override_text_color(Pos2::new(rect.left() + 36.0, rect.top() + (h - galley.size().y) / 2.0), galley, fg);
    resp
}
