//! Віджет-пігулка поверх усіх вікон (за зразком Flow Bar у Wispr Flow). Тут зібрано все, що потрібно під
//! час розмови, без головного вікна:
//! * у спокої тонка смужка внизу екрана; під курсором розгортається в «Почати · F9», клавіатуру й меню;
//! * під час роботи: що саме йде (переклад, розмова, субтитри, запис наради), скільки триває і скільки
//!   коштує, жива хвиля рівня звуку, пульс запису, кнопки «Пауза» і «Зупинити»; підказка до кнопки
//!   з'являється в самій пігулці (спливні підказки в такому маленькому вікні обрізаються);
//! * клавіатура відкриває над пігулкою картку «Написати й озвучити» (те саме, що окреме вікно);
//! * клік по назві під час роботи показує над пігулкою останній рядок; права кнопка або «⋯»: меню.

use super::state::Shared;
use super::widgets::*;
use crate::i18n::t;
use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, Vec2, ViewportBuilder, ViewportCommand, ViewportId};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PILL_ID: &str = "strila-pill";
static HIDE_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);

const BG: Color32 = Color32::from_rgba_premultiplied(20, 22, 26, 240);
const FG: Color32 = Color32::from_rgb(0xF1, 0xF3, 0xF6);
const FG2: Color32 = Color32::from_rgb(0xA9, 0xB0, 0xBC);
const RED: Color32 = Color32::from_rgb(0xEF, 0x5A, 0x5A);
const GREEN: Color32 = Color32::from_rgb(0x3D, 0xBE, 0x7A);
const AMBER: Color32 = Color32::from_rgb(0xE9, 0xA2, 0x3B);
const BLUE: Color32 = Color32::from_rgb(0x4C, 0x8D, 0xF6);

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

/// Що саме запущено (від цього залежать назва, час і кнопка «Зупинити»).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Job { None, Translate, Captions, Meeting }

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
    ((db + 58.0) / 46.0).clamp(0.0, 1.0)
}

fn hms(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Кругла кнопка пігулки; повертає (натиснуто, наведено).
fn round_btn(ui: &mut egui::Ui, icon: Icon, fill: Option<Color32>, d: f32) -> (bool, bool) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(d), Sense::click());
    let painter = ui.painter();
    let hov = resp.hovered();
    let bg = match fill {
        Some(c) => if hov { c.gamma_multiply(0.85) } else { c },
        None => Color32::from_white_alpha(if hov { 34 } else { 16 }),
    };
    painter.circle_filled(rect.center(), d / 2.0, bg);
    paint_icon(painter, Rect::from_center_size(rect.center(), Vec2::splat(d * 0.45)), icon, Color32::WHITE);
    (resp.clicked(), hov)
}

fn open_main(ctx: &egui::Context) {
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
}

fn pill_frame(ctx: &egui::Context, sh: &Arc<Shared>) {
    let mut s = sh.settings.lock().unwrap().clone();
    let before = (s.pill_enabled, s.pill_caption, s.spk_floating, s.pill_x, s.pill_y, s.spk_headphones, s.spk_vmic, s.pill_size.clone());
    {
        let c = ctx.clone();
        sh.speaker.set_on_change(Box::new(move || { c.request_repaint(); c.request_repaint_of(ViewportId::ROOT); }));
    }
    let (running_tr, levels, out_backlog, elapsed_tr, caption, problem) = {
        let l = sh.live.lock().unwrap();
        // помилка чи попередження: пігулка показує їх замість стану, щоб збій не лишився непоміченим
        let problem = matches!(l.status.1, crate::gemini::Level::Error | crate::gemini::Level::Warn)
            .then(|| (l.status.0.clone(), l.status.1 == crate::gemini::Level::Error));
        let backlog = l.metrics.as_ref().map(|m| m.out_backlog).unwrap_or(0.0);
        let el = l.metrics.as_ref().map(|m| m.elapsed).unwrap_or(0.0);
        let last_tr = l.lines[1].iter().rev().find(|x| !x.event).map(|x| x.text.clone()).unwrap_or_default();
        let last_src = l.lines[0].iter().rev().find(|x| !x.event).map(|x| x.text.clone()).unwrap_or_default();
        let tr = if l.partial[1].is_empty() { last_tr } else { l.partial[1].clone() };
        let src = if l.partial[0].is_empty() { last_src } else { l.partial[0].clone() };
        (l.running || l.running_rev, l.levels, backlog, el, (src, tr), problem)
    };
    let meeting = sh.meeting_info();
    let captions = sh.captions_on();
    let job = if meeting.is_some() { Job::Meeting } else if captions { Job::Captions }
              else if running_tr || sh.is_running() { Job::Translate } else { Job::None };
    let running = job != Job::None;
    let paused = sh.ctrl.paused.load(std::sync::atomic::Ordering::Relaxed);
    let playing = sh.speaker.now_playing();
    let mode = mode_of(running, paused && job == Job::Translate, out_backlog, playing.is_some(), sh.speaker.busy());
    let e = s.effective();
    let (title, elapsed, cost) = match job {
        Job::Translate if s.parallel_reverse => (format!("{} · {} ⇄ {}", t("pill.job_duplex"), s.source_lang.to_uppercase(), s.target_lang.to_uppercase()),
                                                 elapsed_tr, Some(sh.dialogue_cost())),
        Job::Translate => (format!("{} · {} → {}", t("pill.job_translate"), e.source_lang.to_uppercase(), e.target_lang.to_uppercase()),
                           elapsed_tr, Some(sh.dialogue_cost())),
        Job::Captions => {
            let (d, c) = sh.captions_meter();
            (format!("{} · {}", t("pill.job_captions"), s.source_lang.to_uppercase()), d, Some(c))
        }
        Job::Meeting => (t("pill.job_meeting").to_string(), meeting.map(|m| m.0).unwrap_or(0.0), None),
        Job::None => {
            let m = s.live_mode.as_str();
            let name = match m { "duplex" => t("pill.job_duplex"), "captions" => t("pill.job_captions"), "meeting" => t("pill.job_meeting"), _ => t("pill.job_translate") };
            let langs = match m {
                "duplex" => format!(" · {} ⇄ {}", s.source_lang.to_uppercase(), s.target_lang.to_uppercase()),
                "translate" => format!(" · {} → {}", e.source_lang.to_uppercase(), e.target_lang.to_uppercase()),
                _ => String::new(),
            };
            (format!("{name}{langs}"), 0.0, None)
        }
    };
    let state_word = match mode {
        Mode::Listening if job == Job::Meeting => t("pill.recording"),
        Mode::Listening => t("pill.listening"),
        Mode::Paused => t("pill.paused"),
        Mode::Speaking => t("pill.speaking"),
        Mode::Preparing => t("pill.preparing"),
        Mode::Idle => "",
    };
    let status_line = if running {
        let mut v = state_word.to_string();
        if let Some(c) = cost.filter(|c| *c > 0.0005) { v.push_str(&format!(" · USD {c:.2}")); }
        v
    } else if mode != Mode::Idle {
        state_word.to_string()
    } else {
        t("pill.idle_hint").to_string()
    };

    let status_line = match &problem {
        Some((msg, _)) if running || !msg.is_empty() => {
            let m: String = msg.chars().take(60).collect();
            if msg.chars().count() > 60 { format!("{m}…") } else { m }
        }
        _ => status_line,
    };
    let problem_err = problem.as_ref().map(|p| p.1);
    // Esc: закрити картку чи меню, зупинити озвучення
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        if sh.speaker.busy() { sh.speaker.stop(); }
        s.spk_floating = false;
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("pill-menu"), false));
    }
    let menu_id = egui::Id::new("pill-menu");
    let mut menu_open: bool = ctx.data(|d| d.get_temp(menu_id)).unwrap_or(false);
    if menu_open && ctx.input(|i| i.viewport().focused) == Some(false) {
        menu_open = false;
    }
    let hovering = ctx.input(|i| i.pointer.hover_pos().is_some());
    let compose = s.spk_floating;
    let expanded = running || mode != Mode::Idle || hovering || menu_open || compose;
    let now = ctx.input(|i| i.time);
    let p = Pal::new(true);
    let mut measured = Vec2::ZERO;
    let mut close_menu = false;
    let mut hint: Option<String> = None;
    let focus_once = egui::Id::new("spk-focus-once");
    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(0.0, 8.0);
        let r = ui.vertical_centered(|ui| {
            // ---------- меню (над пігулкою, щоб вікно не виходило за низ екрана)
            if menu_open {
                let fr = egui::Frame::new().fill(Color32::from_rgba_premultiplied(26, 29, 34, 248)).corner_radius(12)
                    .stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(22))).inner_margin(egui::Margin::same(6));
                fr.show(ui, |ui| {
                    ui.set_width(280.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let item = |ui: &mut egui::Ui, icon: Icon, label: &str, key: &str, on: bool| -> bool {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(280.0, 34.0), Sense::click());
                        if resp.hovered() { ui.painter().rect_filled(rect, 7.0, Color32::from_white_alpha(18)); }
                        paint_icon(ui.painter(), Rect::from_center_size(Pos2::new(rect.left() + 18.0, rect.center().y), Vec2::splat(14.0)),
                                   icon, if on { BLUE } else { FG2 });
                        ui.painter().text(Pos2::new(rect.left() + 34.0, rect.center().y), Align2::LEFT_CENTER, label, ui_font(13.0), FG);
                        if !key.is_empty() {
                            ui.painter().text(Pos2::new(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, key, mono(11.0), FG2);
                        }
                        resp.clicked()
                    };
                    let sep = |ui: &mut egui::Ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(280.0, 9.0), Sense::hover());
                        ui.painter().line_segment([Pos2::new(rect.left() + 6.0, rect.center().y), Pos2::new(rect.right() - 6.0, rect.center().y)],
                                                  Stroke::new(1.0_f32, Color32::from_white_alpha(24)));
                    };
                    if item(ui, if running_tr { Icon::Stop } else { Icon::Play }, if running_tr { t("pill.stop_translate") } else { t("nav.start_live") }, "F9", false) {
                        sh.toggle_run(); close_menu = true;
                    }
                    if item(ui, Icon::Subtitles, if captions { t("pill.stop_captions") } else { t("tog.captions") }, "Ctrl Shift C", captions) {
                        sh.toggle_captions(); close_menu = true;
                    }
                    if item(ui, Icon::Document, if meeting.is_some() { t("pill.stop_meeting") } else { t("tog.meeting") }, "Ctrl Shift R", meeting.is_some()) {
                        sh.toggle_meeting(); close_menu = true;
                    }
                    sep(ui);
                    if item(ui, Icon::Swap, t("cmd.swap"), "F8", false) { sh.toggle_direction(); close_menu = true; }
                    if item(ui, Icon::Duplex, t("tog.mic"), "F7", s.parallel_reverse) { sh.toggle_mic_reply(); close_menu = true; }
                    if item(ui, Icon::Subtitles, t("pill.caption"), "", s.pill_caption) { s.pill_caption = !s.pill_caption; close_menu = true; }
                    let size_name = match s.pill_size.as_str() { "compact" => t("pill.size_compact"), "mini" => t("pill.size_mini"), _ => t("pill.size_full") };
                    if item(ui, Icon::Pill, &format!("{}: {size_name}", t("pill.size")), "", false) {
                        s.pill_size = match s.pill_size.as_str() { "full" => "compact", "compact" => "mini", _ => "full" }.into();
                    }
                    if item(ui, Icon::Keyboard, t("nav.speak"), "Ctrl Shift Y", compose) {
                        s.spk_floating = !s.spk_floating;
                        if s.spk_floating { ctx.data_mut(|d| d.insert_temp(focus_once, true)); }
                        close_menu = true;
                    }
                    sep(ui);
                    if item(ui, Icon::External, t("panel.open_main"), "", false) { open_main(ctx); close_menu = true; }
                    if item(ui, Icon::Clock, t("pill.hide_hour"), "", false) {
                        *HIDE_UNTIL.lock().unwrap() = Some(Instant::now() + Duration::from_secs(3600));
                        close_menu = true;
                    }
                    if item(ui, Icon::Close, t("pill.off"), "", false) { s.pill_enabled = false; close_menu = true; }
                });
            }
            // ---------- «Написати й озвучити» прямо над пігулкою
            if compose {
                let fr = egui::Frame::new().fill(p.panel).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(18)
                    .inner_margin(egui::Margin::same(14));
                fr.show(ui, |ui| super::speak_widget::compose_compact(ui, ctx, &p, sh, &mut s));
            }
            // ---------- живий текст
            if s.pill_caption && running && !(caption.0.is_empty() && caption.1.is_empty()) {
                let fr = egui::Frame::new().fill(BG).corner_radius(14).inner_margin(egui::Margin::symmetric(16, 12));
                fr.show(ui, |ui| {
                    ui.set_width(540.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let tail = |x: &str, n: usize| -> String {
                        let c = x.chars().count();
                        if c > n { format!("…{}", x.chars().skip(c - n).collect::<String>()) } else { x.to_string() }
                    };
                    let show_src = job == Job::Translate;
                    if show_src && !caption.0.is_empty() {
                        ui.add(egui::Label::new(egui::RichText::new(tail(&caption.0, 140)).font(ui_font(12.5)).color(FG2)).wrap());
                    }
                    let main = if job == Job::Translate { &caption.1 } else { &caption.0 };
                    if !main.is_empty() {
                        ui.add(egui::Label::new(egui::RichText::new(tail(main, 160)).font(ui_font(16.0)).color(FG)).wrap());
                    }
                });
            }
            // ---------- сама пігулка
            if !expanded {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(76.0, 18.0), Sense::click_and_drag());
                let painter = ui.painter();
                painter.rect_filled(rect, 9.0, BG);
                painter.rect_filled(Rect::from_center_size(rect.center(), Vec2::new(40.0, 4.0)), 2.0, Color32::from_white_alpha(140));
                if resp.drag_started() { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
                if resp.secondary_clicked() || resp.clicked() { menu_open = !menu_open; }
                return;
            }
            // компактні розміри під час роботи; під курсором, з меню чи карткою пігулка повна
            let size_mode = if hovering || menu_open || compose || !running { "full" } else { s.pill_size.as_str() };
            if size_mode != "full" {
                let (dot, icon) = match mode {
                    Mode::Paused => (AMBER, Icon::Pause),
                    Mode::Speaking => (GREEN, Icon::Speaker),
                    Mode::Preparing => (BLUE, Icon::Refresh),
                    _ => (RED, if job == Job::Captions { Icon::Subtitles } else if job == Job::Meeting { Icon::Document } else { Icon::Mic }),
                };
                let edge = match problem_err { Some(true) => Stroke::new(1.5_f32, RED), Some(false) => Stroke::new(1.5_f32, AMBER),
                                               None => Stroke::new(1.0_f32, Color32::from_white_alpha(26)) };
                let fr = egui::Frame::new().fill(BG).corner_radius(20).stroke(edge)
                    .inner_margin(egui::Margin { left: 6, right: 12, top: 4, bottom: 4 });
                let shown = fr.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let d = if size_mode == "mini" { 24.0 } else { 30.0 };
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(d + 4.0), Sense::hover());
                        let c = r.center();
                        if matches!(mode, Mode::Listening | Mode::Speaking | Mode::Preparing) {
                            let ph = (now * 0.7).fract() as f32;
                            ui.painter().circle_stroke(c, d / 2.0 - 1.0 + 4.0 * ph, Stroke::new(2.0_f32, dot.gamma_multiply(0.55 * (1.0 - ph))));
                        }
                        ui.painter().circle_filled(c, d / 2.0 - 1.0, dot);
                        paint_icon(ui.painter(), Rect::from_center_size(c, Vec2::splat(d * 0.42)), icon, Color32::WHITE);
                        if size_mode == "compact" {
                            let lvl = match mode {
                                Mode::Speaking => db_to_k(levels.1).max(0.35),
                                Mode::Listening => 0.16 + 0.84 * db_to_k(if job == Job::Meeting { meeting.map(|m| m.1.0.max(m.1.1)).unwrap_or(-90.0) } else { levels.0 }),
                                _ => 0.06,
                            };
                            let (wr, _) = ui.allocate_exact_size(Vec2::new(45.0, 30.0), Sense::hover());
                            let col = if mode == Mode::Speaking { Color32::from_rgb(0x8C, 0xDB, 0xAA) } else { FG };
                            for i in 0..9 {
                                let ph = (now * 7.0 + i as f64 * 0.8).sin() as f32 * 0.5 + 0.5;
                                let shape = [0.5, 0.8, 1.0, 0.6, 0.9, 1.0, 0.55, 0.8, 0.4][i];
                                let h = (3.0 + 18.0 * lvl * shape * (0.45 + 0.55 * ph)).min(22.0);
                                let x = wr.left() + 2.5 + i as f32 * 5.0;
                                ui.painter().line_segment([Pos2::new(x, wr.center().y - h / 2.0), Pos2::new(x, wr.center().y + h / 2.0)], Stroke::new(3.0_f32, col));
                            }
                        }
                        ui.label(egui::RichText::new(hms(elapsed)).font(mono(if size_mode == "mini" { 13.0 } else { 14.0 })).color(FG));
                    });
                });
                let body = ui.interact(shown.response.rect, egui::Id::new("pill-body"), Sense::click_and_drag());
                if body.drag_started() { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
                if body.secondary_clicked() { menu_open = !menu_open; }
                return;
            }
            let edge = match problem_err { Some(true) => Stroke::new(1.5_f32, RED), Some(false) => Stroke::new(1.5_f32, AMBER),
                                           None => Stroke::new(1.0_f32, Color32::from_white_alpha(26)) };
            let fr = egui::Frame::new().fill(BG).corner_radius(26).stroke(edge)
                .inner_margin(egui::Margin { left: 8, right: 8, top: 6, bottom: 6 });
            let shown = fr.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // значок стану з пульсом
                    let (dot, icon) = match mode {
                        Mode::Idle => (Color32::from_white_alpha(40), Icon::Mic),
                        Mode::Listening => (RED, if job == Job::Captions { Icon::Subtitles } else if job == Job::Meeting { Icon::Document } else { Icon::Mic }),
                        Mode::Paused => (AMBER, Icon::Pause),
                        Mode::Speaking => (GREEN, Icon::Speaker),
                        Mode::Preparing => (BLUE, Icon::Refresh),
                    };
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                    let c = r.center();
                    if matches!(mode, Mode::Listening | Mode::Speaking | Mode::Preparing) {
                        let ph = (now * 0.7).fract() as f32;
                        ui.painter().circle_stroke(c, 13.0 + 6.0 * ph, Stroke::new(2.0_f32, dot.gamma_multiply(0.55 * (1.0 - ph))));
                    }
                    ui.painter().circle_filled(c, 14.0, dot);
                    paint_icon(ui.painter(), Rect::from_center_size(c, Vec2::splat(14.0)), icon, Color32::WHITE);
                    // хвиля рівня звуку
                    if running || mode != Mode::Idle {
                        let lvl = match mode {
                            Mode::Speaking => db_to_k(levels.1).max(if playing.is_some() { 0.6 } else { 0.35 }),
                            Mode::Listening => {
                                let lv = if job == Job::Meeting { meeting.map(|m| m.1.0.max(m.1.1)).unwrap_or(-90.0) } else { levels.0 };
                                0.16 + 0.84 * db_to_k(lv)
                            }
                            Mode::Preparing => 0.3,
                            _ => 0.06,
                        };
                        let (wr, _) = ui.allocate_exact_size(Vec2::new(70.0, 36.0), Sense::hover());
                        let col = match mode { Mode::Speaking => Color32::from_rgb(0x8C, 0xDB, 0xAA), Mode::Preparing => Color32::from_rgb(0x9C, 0xBE, 0xF8),
                                               Mode::Paused => AMBER.gamma_multiply(0.7), _ => FG };
                        for i in 0..14 {
                            let ph = (now * 7.0 + i as f64 * 0.8).sin() as f32 * 0.5 + 0.5;
                            let shape = [0.45, 0.7, 1.0, 0.6, 0.85, 1.0, 0.5, 0.75, 0.95, 0.4, 0.8, 0.6, 0.9, 0.35][i];
                            let h = (3.0 + 22.0 * lvl * shape * (0.45 + 0.55 * ph)).min(26.0);
                            let x = wr.left() + 2.5 + i as f32 * 5.0;
                            ui.painter().line_segment([Pos2::new(x, wr.center().y - h / 2.0), Pos2::new(x, wr.center().y + h / 2.0)],
                                                      Stroke::new(3.0_f32, col));
                        }
                    }
                    // назва й стан (або підказка до кнопки під курсором)
                    let line2_id = egui::Id::new("pill-line2");
                    let prev_hint: Option<String> = ui.data(|d| d.get_temp::<Option<String>>(line2_id)).flatten();
                    let line2 = prev_hint.clone().unwrap_or_else(|| status_line.clone());
                    let w1 = ui.painter().layout_no_wrap(title.clone(), semibold(13.5), FG).size().x;
                    let w2 = ui.painter().layout_no_wrap(line2.clone(), mono(11.5), FG2).size().x
                        .max(ui.painter().layout_no_wrap(status_line.clone(), mono(11.5), FG2).size().x);
                    let (tr, tresp) = ui.allocate_exact_size(Vec2::new(w1.max(w2).max(120.0) + 4.0, 36.0), Sense::click_and_drag());
                    ui.painter().text(Pos2::new(tr.left(), tr.top() + 1.0), Align2::LEFT_TOP, &title, semibold(13.5), FG);
                    let l2col = if prev_hint.is_some() { Color32::from_rgb(0x8F, 0xB8, 0xFA) }
                                else { match problem_err { Some(true) => RED, Some(false) => AMBER, None => FG2 } };
                    ui.painter().text(Pos2::new(tr.left(), tr.bottom() - 1.0), Align2::LEFT_BOTTOM, &line2, mono(11.5), l2col);
                    if tresp.drag_started() { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
                    if tresp.clicked() && running { s.pill_caption = !s.pill_caption; }
                    if tresp.secondary_clicked() { menu_open = !menu_open; }
                    if tresp.double_clicked() { open_main(ctx); }
                    ui.add_space(4.0);
                    // кнопки
                    if running {
                        // час: червона крапка (блимає, поки йде запис) і моноширинний таймер
                        let tm = hms(elapsed);
                        let tw = ui.painter().layout_no_wrap(tm.clone(), mono(15.0), FG).size().x;
                        let (tr2, _) = ui.allocate_exact_size(Vec2::new(tw + 16.0, 36.0), Sense::hover());
                        let blink = if paused && job == Job::Translate { 0.35 } else { 0.55 + 0.45 * ((now * 2.0).sin() as f32 * 0.5 + 0.5) };
                        ui.painter().circle_filled(Pos2::new(tr2.left() + 4.0, tr2.center().y), 4.0, RED.gamma_multiply(blink));
                        ui.painter().text(Pos2::new(tr2.left() + 14.0, tr2.center().y), Align2::LEFT_CENTER, &tm, mono(15.0), FG);
                        if job == Job::Translate {
                            let (c, h) = round_btn(ui, if paused { Icon::Play } else { Icon::Pause }, None, 34.0);
                            if h { hint = Some(if paused { t("pill.h_resume") } else { t("pill.h_pause") }.to_string()); }
                            if c { sh.toggle_pause(); }
                        }
                        // «Стоп» підписаною кнопкою: найважливіша дія має бути очевидною
                        let label = t("pill.stop");
                        let lw = ui.painter().layout_no_wrap(label.to_string(), semibold(13.0), FG).size().x;
                        let (br, bresp) = ui.allocate_exact_size(Vec2::new(lw + 40.0, 34.0), Sense::click());
                        ui.painter().rect_filled(br, 17.0, if bresp.hovered() { Color32::from_rgb(0xE4, 0xE6, 0xEA) } else { FG });
                        ui.painter().rect_filled(Rect::from_center_size(Pos2::new(br.left() + 17.0, br.center().y), Vec2::splat(10.0)), 2.0, RED);
                        ui.painter().text(Pos2::new(br.left() + 28.0, br.center().y), Align2::LEFT_CENTER, label, semibold(13.0),
                                          Color32::from_rgb(0x16, 0x18, 0x1D));
                        if bresp.hovered() {
                            hint = Some(match job { Job::Captions => t("pill.stop_captions"), Job::Meeting => t("pill.stop_meeting"), _ => t("pill.stop_translate") }.to_string());
                        }
                        if bresp.clicked() {
                            match job { Job::Captions => sh.toggle_captions(), Job::Meeting => sh.toggle_meeting(), _ => sh.toggle_run() }
                        }
                    } else {
                        // старт: помітна кнопка з підписом
                        let label = t("pill.start");
                        let lw = ui.painter().layout_no_wrap(label.to_string(), semibold(13.0), FG).size().x;
                        let (br, bresp) = ui.allocate_exact_size(Vec2::new(lw + 46.0, 34.0), Sense::click());
                        ui.painter().rect_filled(br, 17.0, if bresp.hovered() { BLUE.gamma_multiply(0.85) } else { BLUE });
                        paint_icon(ui.painter(), Rect::from_center_size(Pos2::new(br.left() + 18.0, br.center().y), Vec2::splat(12.0)), Icon::Play, Color32::WHITE);
                        ui.painter().text(Pos2::new(br.left() + 30.0, br.center().y), Align2::LEFT_CENTER, label, semibold(13.0), Color32::WHITE);
                        if bresp.hovered() { hint = Some(t("pill.h_start").to_string()); }
                        if bresp.clicked() { sh.toggle_selected(); }
                    }
                    let (c, h) = round_btn(ui, Icon::Keyboard, if compose { Some(BLUE) } else { None }, 34.0);
                    if h { hint = Some(t("pill.h_type").to_string()); }
                    if c {
                        s.spk_floating = !s.spk_floating;
                        if s.spk_floating { ctx.data_mut(|d| d.insert_temp(focus_once, true)); }
                    }
                    let (c, h) = round_btn(ui, Icon::More, if menu_open { Some(Color32::from_white_alpha(60)) } else { None }, 34.0);
                    if h { hint = Some(t("pill.h_more").to_string()); }
                    if c { menu_open = !menu_open; }
                    ui.data_mut(|d| d.insert_temp(line2_id, hint.clone()));
                });
            });
            let body = ui.interact(shown.response.rect, egui::Id::new("pill-body"), Sense::click_and_drag());
            if body.drag_started() { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
            if body.secondary_clicked() { menu_open = !menu_open; }
        });
        measured = r.response.rect.size();
    });
    if close_menu { menu_open = false; }
    ctx.data_mut(|d| d.insert_temp(menu_id, menu_open));
    if expanded {
        ctx.request_repaint_after(Duration::from_millis(if running || mode != Mode::Idle { 40 } else { 200 }));
    } else {
        ctx.request_repaint_after(Duration::from_millis(500));
    }
    // розмір під вміст; низ і центр пігулки стоять на місці
    let info = ctx.input(|i| i.viewport().clone());
    let size = Vec2::new(measured.x.ceil().max(40.0), measured.y.ceil().max(18.0));
    let size_key = egui::Id::new("pill-size");
    let last: Option<Vec2> = ctx.data(|d| d.get_temp(size_key));
    let resized = last.map_or(true, |l| (l - size).length() > 0.5);
    // висота пігулки разом із картками над нею: за нею вікно субтитрів стає вище
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("pill-height"), size.y));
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
    if before != (s.pill_enabled, s.pill_caption, s.spk_floating, s.pill_x, s.pill_y, s.spk_headphones, s.spk_vmic, s.pill_size.clone()) {
        let mut g = sh.settings.lock().unwrap();
        g.pill_enabled = s.pill_enabled;
        g.pill_caption = s.pill_caption;
        g.spk_floating = s.spk_floating;
        g.pill_x = s.pill_x;
        g.pill_y = s.pill_y;
        g.spk_headphones = s.spk_headphones;
        g.spk_vmic = s.spk_vmic;
        g.pill_size = s.pill_size.clone();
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
        assert_eq!(hms(65.0), "1:05");
        assert_eq!(hms(3725.0), "1:02:05");
    }
}
