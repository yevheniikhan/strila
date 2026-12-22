//! Віджет-пігулка поверх усіх вікон (за зразком Flow Bar у Wispr Flow): у спокої тонка смужка внизу екрана,
//! під час роботи стан («слухаю», «озвучую», «готую голос»), хвиля рівня звуку й мови. Клік показує
//! над нею останній рядок перекладу, права кнопка відкриває меню. Пігулку можна перетягнути.

use super::state::Shared;
use super::widgets::*;
use crate::i18n::t;
use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2, ViewportBuilder, ViewportCommand, ViewportId};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PILL_ID: &str = "strila-pill";
static HIDE_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);

const BG: Color32 = Color32::from_rgba_premultiplied(20, 22, 26, 238);
const FG: Color32 = Color32::from_rgb(0xF1, 0xF3, 0xF6);
const FG2: Color32 = Color32::from_rgb(0xA9, 0xB0, 0xBC);

/// Чи сховано пігулку на годину з її меню.
pub fn hidden() -> bool {
    let mut g = HIDE_UNTIL.lock().unwrap();
    match *g {
        Some(t0) if Instant::now() < t0 => true,
        Some(_) => { *g = None; false }
        None => false,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode { Idle, Listening, Speaking, Preparing, Paused }

/// Стан для пігулки з того, що відбувається в застосунку.
pub fn mode_of(running: bool, paused: bool, out_backlog: f32, speaker_playing: bool, speaker_busy: bool) -> Mode {
    if speaker_playing || (running && !paused && out_backlog > 0.25) {
        Mode::Speaking
    } else if running && paused {
        Mode::Paused
    } else if running {
        Mode::Listening
    } else if speaker_busy {
        Mode::Preparing
    } else {
        Mode::Idle
    }
}

pub fn show_pill(ctx: &egui::Context, shared: Arc<Shared>, _dark: bool) {
    if hidden() {
        ctx.request_repaint_after(Duration::from_secs(30));
        return;
    }
    let builder = ViewportBuilder::default()
        .with_title("STRILA · pill")
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_resizable(false)
        .with_inner_size([120.0, 30.0]);
    ctx.show_viewport_deferred(ViewportId::from_hash_of(PILL_ID), builder, move |ctx, _class| {
        pill_frame(ctx, &shared);
    });
}

fn db_to_k(db: f32) -> f32 {
    ((db + 60.0) / 50.0).clamp(0.0, 1.0)
}

fn pill_frame(ctx: &egui::Context, sh: &Arc<Shared>) {
    let mut s = sh.settings.lock().unwrap().clone();
    let before = (s.pill_enabled, s.pill_caption, s.spk_floating, s.pill_x, s.pill_y);
    let (running, levels, out_backlog, caption) = {
        let l = sh.live.lock().unwrap();
        let running = l.running || l.running_rev;
        let backlog = l.metrics.as_ref().map(|m| m.out_backlog).unwrap_or(0.0);
        let last_tr = l.lines[1].iter().rev().find(|x| !x.event).map(|x| x.text.clone()).unwrap_or_default();
        let last_src = l.lines[0].iter().rev().find(|x| !x.event).map(|x| x.text.clone()).unwrap_or_default();
        let tr = if l.partial[1].is_empty() { last_tr } else { l.partial[1].clone() };
        let src = if l.partial[0].is_empty() { last_src } else { l.partial[0].clone() };
        (running, l.levels, backlog, (src, tr))
    };
    let running = running || sh.is_running() || sh.captions_on() || sh.meeting_info().is_some();
    let paused = sh.ctrl.paused.load(std::sync::atomic::Ordering::Relaxed);
    let playing = sh.speaker.now_playing();
    let mode = mode_of(running, paused, out_backlog, playing.is_some(), sh.speaker.busy());
    let e = s.effective();
    let langs = if s.parallel_reverse {
        format!("{} ⇄ {}", s.source_lang.to_uppercase(), s.target_lang.to_uppercase())
    } else {
        format!("{} → {}", e.source_lang.to_uppercase(), e.target_lang.to_uppercase())
    };
    let menu_id = egui::Id::new("pill-menu");
    let mut menu_open: bool = ctx.data(|d| d.get_temp(menu_id)).unwrap_or(false);
    if menu_open && ctx.input(|i| i.viewport().focused) == Some(false) {
        menu_open = false;
    }
    let now = ctx.input(|i| i.time);
    let mut measured = Vec2::ZERO;
    let mut close_main_menu = false;
    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(0.0, 8.0);
        let r = ui.vertical_centered(|ui| {
            // ---------- меню (над пігулкою, щоб вікно не виходило за низ екрана)
            if menu_open {
                let fr = egui::Frame::new().fill(Color32::from_rgba_premultiplied(26, 29, 34, 246)).corner_radius(12)
                    .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(22))).inner_margin(egui::Margin::same(6));
                fr.show(ui, |ui| {
                    ui.set_width(268.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let item = |ui: &mut egui::Ui, label: &str, key: &str| -> bool {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(268.0, 32.0), Sense::click());
                        if resp.hovered() { ui.painter().rect_filled(rect, 7.0, Color32::from_white_alpha(18)); }
                        ui.painter().text(Pos2::new(rect.left() + 10.0, rect.center().y), Align2::LEFT_CENTER, label, ui_font(13.0), FG);
                        if !key.is_empty() {
                            ui.painter().text(Pos2::new(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, key, mono(11.0), FG2);
                        }
                        resp.clicked()
                    };
                    let sep = |ui: &mut egui::Ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(268.0, 9.0), Sense::hover());
                        ui.painter().line_segment([Pos2::new(rect.left() + 6.0, rect.center().y), Pos2::new(rect.right() - 6.0, rect.center().y)],
                                                  Stroke::new(1.0_f32, Color32::from_white_alpha(24)));
                    };
                    if item(ui, if running { t("nav.stop_live") } else { t("nav.start_live") }, "F9") {
                        sh.toggle_run();
                        close_main_menu = true;
                    }
                    if running && item(ui, t("tog.pause"), "F10") { sh.toggle_pause(); close_main_menu = true; }
                    if item(ui, t("cmd.swap"), "F8") { sh.toggle_direction(); close_main_menu = true; }
                    sep(ui);
                    if item(ui, &format!("{}: {}", t("pill.caption"), if s.pill_caption { t("cmd.hide") } else { t("cmd.show") }), "") {
                        s.pill_caption = !s.pill_caption;
                        close_main_menu = true;
                    }
                    if item(ui, t("nav.speak"), "Ctrl Shift Y") { s.spk_floating = !s.spk_floating; close_main_menu = true; }
                    sep(ui);
                    if item(ui, t("pill.hide_hour"), "") {
                        *HIDE_UNTIL.lock().unwrap() = Some(Instant::now() + Duration::from_secs(3600));
                        close_main_menu = true;
                    }
                    if item(ui, t("pill.off"), "") { s.pill_enabled = false; close_main_menu = true; }
                    if item(ui, t("panel.open_main"), "") {
                        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
                        close_main_menu = true;
                    }
                });
            }
            // ---------- живий текст
            if s.pill_caption && running && !(caption.0.is_empty() && caption.1.is_empty()) {
                let fr = egui::Frame::new().fill(BG).corner_radius(14).inner_margin(egui::Margin::symmetric(16, 12));
                fr.show(ui, |ui| {
                    ui.set_width(520.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let tail = |x: &str, n: usize| -> String {
                        let c = x.chars().count();
                        if c > n { format!("…{}", x.chars().skip(c - n).collect::<String>()) } else { x.to_string() }
                    };
                    if !caption.0.is_empty() {
                        ui.add(egui::Label::new(egui::RichText::new(tail(&caption.0, 140)).font(ui_font(12.5)).color(FG2)).wrap());
                    }
                    if !caption.1.is_empty() {
                        ui.add(egui::Label::new(egui::RichText::new(tail(&caption.1, 160)).font(ui_font(16.0)).color(FG)).wrap());
                    }
                });
            }
            // ---------- сама пігулка
            let idle = mode == Mode::Idle;
            let (label, dot) = match mode {
                Mode::Idle => ("", FG2),
                Mode::Listening => (t("pill.listening"), Color32::from_rgb(0xEF, 0x5A, 0x5A)),
                Mode::Paused => (t("pill.paused"), Color32::from_rgb(0xE9, 0xA2, 0x3B)),
                Mode::Speaking => (t("pill.speaking"), Color32::from_rgb(0x3D, 0xBE, 0x7A)),
                Mode::Preparing => (t("pill.preparing"), Color32::from_rgb(0x4C, 0x8D, 0xF6)),
            };
            let size = if idle {
                Vec2::new(72.0, 18.0)
            } else {
                let lw = ui.painter().layout_no_wrap(label.to_string(), semibold(13.0), FG).size().x;
                let cw = ui.painter().layout_no_wrap(langs.clone(), semibold(11.0), FG).size().x + 14.0;
                Vec2::new(12.0 + 22.0 + 10.0 + 60.0 + 10.0 + lw + 10.0 + cw + 12.0, 42.0)
            };
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
            let painter = ui.painter();
            painter.rect_filled(rect, rect.height() / 2.0, BG);
            painter.rect_stroke(rect, rect.height() / 2.0, Stroke::new(1.0_f32, Color32::from_white_alpha(if resp.hovered() { 40 } else { 20 })), egui::StrokeKind::Inside);
            if idle {
                painter.rect_filled(Rect::from_center_size(rect.center(), Vec2::new(40.0, 4.0)), 2.0, Color32::from_white_alpha(if resp.hovered() { 200 } else { 130 }));
            } else {
                let c = Pos2::new(rect.left() + 12.0 + 11.0, rect.center().y);
                painter.circle_filled(c, 11.0, dot);
                let icon = match mode { Mode::Speaking => Icon::Speaker, Mode::Paused => Icon::Pause, Mode::Preparing => Icon::Refresh, _ => Icon::Mic };
                paint_icon(painter, Rect::from_center_size(c, Vec2::splat(12.0)), icon, Color32::WHITE);
                // хвиля: висота за рівнем звуку, легке коливання
                let lvl = match mode {
                    Mode::Speaking => db_to_k(levels.1).max(if playing.is_some() { 0.55 } else { 0.0 }),
                    Mode::Listening => db_to_k(levels.0),
                    Mode::Preparing => 0.25,
                    _ => 0.08,
                };
                let x0 = c.x + 11.0 + 10.0;
                for i in 0..12 {
                    let ph = (now * 6.0 + i as f64 * 0.9).sin() as f32 * 0.5 + 0.5;
                    let shape = [0.45, 0.7, 1.0, 0.6, 0.85, 1.0, 0.5, 0.75, 0.95, 0.4, 0.65, 0.35][i];
                    let h = (3.0 + 17.0 * lvl * shape * (0.55 + 0.45 * ph)).min(22.0);
                    let x = x0 + i as f32 * 5.0 + 1.5;
                    let col = match mode { Mode::Speaking => Color32::from_rgb(0x8C, 0xDB, 0xAA), Mode::Preparing => Color32::from_rgb(0x9C, 0xBE, 0xF8), _ => FG };
                    painter.line_segment([Pos2::new(x, rect.center().y - h / 2.0), Pos2::new(x, rect.center().y + h / 2.0)], Stroke::new(3.0_f32, col));
                }
                let tx = x0 + 60.0 + 10.0;
                let g = painter.layout_no_wrap(label.to_string(), semibold(13.0), FG);
                let lw = g.size().x;
                painter.galley(Pos2::new(tx, rect.center().y - g.size().y / 2.0), g, FG);
                let chip = Rect::from_min_size(Pos2::new(tx + lw + 10.0, rect.center().y - 10.0),
                                               Vec2::new(rect.right() - 12.0 - (tx + lw + 10.0), 20.0));
                painter.rect_filled(chip, 10.0, Color32::from_white_alpha(30));
                painter.text(chip.center(), Align2::CENTER_CENTER, &langs, semibold(11.0), FG);
            }
            if resp.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if resp.secondary_clicked() || (resp.clicked() && !running) {
                menu_open = !menu_open;
            } else if resp.clicked() {
                s.pill_caption = !s.pill_caption;
                menu_open = false;
            }
            if resp.double_clicked() {
                ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
            }
        });
        measured = r.response.rect.size();
    });
    if close_main_menu { menu_open = false; }
    ctx.data_mut(|d| d.insert_temp(menu_id, menu_open));
    if mode != Mode::Idle {
        ctx.request_repaint_after(Duration::from_millis(50));
    }
    // розмір під вміст; низ і центр пігулки стоять на місці
    let info = ctx.input(|i| i.viewport().clone());
    let size = Vec2::new(measured.x.ceil().max(40.0), measured.y.ceil().max(18.0));
    let size_key = egui::Id::new("pill-size");
    let last: Option<Vec2> = ctx.data(|d| d.get_temp(size_key));
    let resized = last.map_or(true, |l| (l - size).length() > 0.5);
    if resized && info.inner_rect.is_some() {
        ctx.data_mut(|d| d.insert_temp(size_key, size));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
    }
    if let Some(outer) = info.outer_rect {
        let monitor = info.monitor_size.unwrap_or(Vec2::new(1920.0, 1080.0));
        if s.pill_x < 0.0 || s.pill_y < 0.0 {
            s.pill_x = monitor.x / 2.0;
            s.pill_y = monitor.y - 64.0;
        }
        let moved_key = egui::Id::new("pill-moved-at");
        let moved_at: f64 = ctx.data(|d| d.get_temp(moved_key)).unwrap_or(-10.0);
        if resized || ctx.cumulative_pass_nr() < 3 {
            // змінився розмір (або перший кадр): ставимо вікно так, щоб центр низу лишився на місці
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(s.pill_x - size.x / 2.0, s.pill_y - size.y)));
            ctx.data_mut(|d| d.insert_temp(moved_key, now));
        } else if now - moved_at > 0.6 && (outer.size() - size).length() < 4.0 {
            // вікно перетягнули: запам'ятовуємо новий центр низу
            let anchor = Pos2::new(outer.center().x, outer.max.y);
            if (anchor - Pos2::new(s.pill_x, s.pill_y)).length() > 2.0 {
                s.pill_x = anchor.x;
                s.pill_y = anchor.y;
            }
        }
        if now - moved_at < 0.7 {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
    if before != (s.pill_enabled, s.pill_caption, s.spk_floating, s.pill_x, s.pill_y) {
        let mut g = sh.settings.lock().unwrap();
        g.pill_enabled = s.pill_enabled;
        g.pill_caption = s.pill_caption;
        g.spk_floating = s.spk_floating;
        g.pill_x = s.pill_x;
        g.pill_y = s.pill_y;
        drop(g);
        ctx.request_repaint_of(ViewportId::ROOT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_mode_follows_activity() {
        assert_eq!(mode_of(false, false, 0.0, false, false), Mode::Idle);
        assert_eq!(mode_of(true, false, 0.0, false, false), Mode::Listening);
        assert_eq!(mode_of(true, false, 1.2, false, false), Mode::Speaking);
        assert_eq!(mode_of(true, true, 1.2, false, false), Mode::Paused);
        assert_eq!(mode_of(false, false, 0.0, false, true), Mode::Preparing);
        assert_eq!(mode_of(false, false, 0.0, true, false), Mode::Speaking);
    }
}
