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

const BG: Color32 = Color32::from_rgba_premultiplied(17, 19, 23, 244);
const HAIR: Color32 = Color32::from_rgba_premultiplied(24, 24, 24, 24);
/// 8-пунктова сітка: зовнішні відступи пігулки й проміжки між групами
const G: f32 = 8.0;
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

/// Точки контуру капсули (прямокутник із радіусом h/2) за годинниковою стрілкою, рівномірно.
fn capsule_path(r: Rect, n: usize) -> Vec<Pos2> {
    let rad = r.height() / 2.0;
    let straight = (r.width() - 2.0 * rad).max(0.0);
    let arc = std::f32::consts::PI * rad;
    let total = 2.0 * straight + 2.0 * arc;
    (0..n).map(|i| {
        let mut d = total * i as f32 / n as f32;
        // верх зліва направо
        if d < straight { return Pos2::new(r.left() + rad + d, r.top()); }
        d -= straight;
        if d < arc {
            let a = -std::f32::consts::FRAC_PI_2 + d / rad;
            return Pos2::new(r.right() - rad + rad * a.cos(), r.center().y + rad * a.sin());
        }
        d -= arc;
        if d < straight { return Pos2::new(r.right() - rad - d, r.bottom()); }
        d -= straight;
        let a = std::f32::consts::FRAC_PI_2 + d / rad;
        Pos2::new(r.left() + rad + rad * a.cos(), r.center().y + rad * a.sin())
    }).collect()
}

/// Живий градієнтний обідок (як світіння Apple Intelligence): кольори біжать по контуру, яскравість іде за звуком.
fn gradient_ring(painter: &egui::Painter, r: Rect, t: f64, energy: f32, stops: &[Color32]) {
    let pts = capsule_path(r, 160);
    let n = pts.len();
    let lerp = |a: Color32, b: Color32, k: f32| Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * k) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * k) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * k) as u8);
    let col_at = |u: f32| {
        let u = (u - (t as f32 * 0.18)).rem_euclid(1.0) * stops.len() as f32;
        let i = u as usize % stops.len();
        lerp(stops[i], stops[(i + 1) % stops.len()], u.fract())
    };
    let glow = 0.10 + 0.22 * energy;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let c = col_at(i as f32 / n as f32);
        // м'яке світіння назовні й чітка лінія
        painter.line_segment([a, b], Stroke::new(7.0_f32, c.gamma_multiply(glow * 0.5)));
        painter.line_segment([a, b], Stroke::new(1.6_f32, c.gamma_multiply(0.55 + 0.45 * energy)));
    }
}

/// Тонкий вертикальний роздільник між групами (інформація | керування).
fn divider(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 20.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, HAIR);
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
    // поява карток: коротке згасання-виникнення
    let menu_a = ctx.animate_bool_with_time(egui::Id::new("pill-menu-a"), menu_open, 0.16);
    let compose_a = ctx.animate_bool_with_time(egui::Id::new("pill-compose-a"), compose, 0.18);
    egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(14, 12))).show(ctx, |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(0.0, G);
        let r = ui.vertical_centered(|ui| {
            // ---------- меню (над пігулкою, щоб вікно не виходило за низ екрана)
            if menu_open { ui.scope(|ui| {
                ui.multiply_opacity(menu_a.max(0.05));
                let fr = egui::Frame::new().fill(Color32::from_rgba_premultiplied(24, 27, 32, 250)).corner_radius(14)
                    .stroke(Stroke::new(1.0_f32, HAIR)).inner_margin(egui::Margin::same(6))
                    .shadow(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(110) });
                fr.show(ui, |ui| {
                    ui.set_width(280.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let item = |ui: &mut egui::Ui, icon: Icon, label: &str, key: &str, on: bool| -> bool {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(280.0, 32.0), Sense::click());
                        if resp.hovered() { ui.painter().rect_filled(rect, 8.0, Color32::from_white_alpha(16)); }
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
            }); }
            // ---------- «Написати й озвучити» прямо над пігулкою
            if compose { ui.scope(|ui| {
                ui.multiply_opacity(compose_a.max(0.05));
                let fr = egui::Frame::new().fill(Color32::from_rgb(0x1A, 0x1D, 0x22)).stroke(Stroke::new(1.0_f32, HAIR)).corner_radius(20)
                    .inner_margin(egui::Margin::same(12))
                    .shadow(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(100) });
                fr.show(ui, |ui| super::speak_widget::compose_compact(ui, ctx, &p, sh, &mut s));
            }); }
            // ---------- живий текст
            if s.pill_caption && running && !(caption.0.is_empty() && caption.1.is_empty()) {
                let fr = egui::Frame::new().fill(BG).corner_radius(16).stroke(Stroke::new(1.0_f32, HAIR))
                    .inner_margin(egui::Margin::symmetric(16, 12))
                    .shadow(egui::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(90) });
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
            // ---------- підпис кнопки під курсором: маленька мітка над пігулкою (спливні підказки обрізаються)
            let hint_id = egui::Id::new("pill-hint");
            let prev_hint: Option<String> = ui.data(|d| d.get_temp::<Option<String>>(hint_id)).flatten();
            if let Some(h) = prev_hint.as_ref().filter(|_| expanded) {
                let g = ui.painter().layout_no_wrap(h.clone(), ui_font(12.0), FG);
                let (r, _) = ui.allocate_exact_size(g.size() + Vec2::new(20.0, 10.0), Sense::hover());
                ui.painter().rect_filled(r, 7.0, Color32::from_rgb(0x2A, 0x2C, 0x31));
                ui.painter().galley(r.min + Vec2::new(10.0, 5.0), g, FG);
            }
            // ---------- сама пігулка: стримано, як панелі запису в Loom і Fabric
            if !expanded {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(64.0, 14.0), Sense::click_and_drag());
                let painter = ui.painter();
                painter.rect_filled(rect, 7.0, BG);
                painter.rect_stroke(rect, 7.0, Stroke::new(1.0_f32, HAIR), egui::StrokeKind::Inside);
                painter.rect_filled(Rect::from_center_size(rect.center(), Vec2::new(28.0, 3.0)), 1.5, Color32::from_white_alpha(110));
                if resp.drag_started() { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
                if resp.secondary_clicked() || resp.clicked() { menu_open = !menu_open; }
                ui.data_mut(|d| d.insert_temp(hint_id, Option::<String>::None));
                return;
            }
            let edge = match problem_err { Some(true) => Stroke::new(1.0_f32, RED), Some(false) => Stroke::new(1.0_f32, AMBER),
                                           None => Stroke::new(1.0_f32, HAIR) };
            let size_mode = if hovering || menu_open || compose || !running { "full" } else { s.pill_size.as_str() };
            let fr = egui::Frame::new().fill(BG).corner_radius(20).stroke(edge)
                .inner_margin(egui::Margin { left: 12, right: 6, top: 6, bottom: 6 })
                .shadow(egui::Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(80) });
            let shown = fr.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if running || mode != Mode::Idle {
                        // крапка запису (червона, дихає) або стан озвучення (зелена)
                        let dot = match mode { Mode::Speaking => GREEN, Mode::Paused => AMBER, Mode::Preparing => BLUE, _ => RED };
                        let k = if mode == Mode::Paused { 0.5 } else { 0.6 + 0.4 * ((now * 2.2).sin() as f32 * 0.5 + 0.5) };
                        let (dr, _) = ui.allocate_exact_size(Vec2::new(10.0, 28.0), Sense::hover());
                        ui.painter().circle_filled(dr.center(), 4.0, dot.gamma_multiply(k));
                        ui.add_space(2.0);
                        if running {
                            ui.label(egui::RichText::new(hms(elapsed)).font(mono(13.0)).color(FG));
                        }
                        // хвиля: дев'ять тонких стовпчиків, тихо в паузі, вище під час мовлення
                        if size_mode != "mini" {
                            ui.add_space(6.0);
                            let lvl = match mode {
                                Mode::Speaking => db_to_k(levels.1).max(if playing.is_some() { 0.55 } else { 0.3 }),
                                Mode::Listening => 0.12 + 0.88 * db_to_k(if job == Job::Meeting { meeting.map(|m| m.1.0.max(m.1.1)).unwrap_or(-90.0) } else { levels.0 }),
                                Mode::Preparing => 0.25,
                                _ => 0.05,
                            };
                            let (wr, _) = ui.allocate_exact_size(Vec2::new(36.0, 28.0), Sense::hover());
                            let col = if mode == Mode::Speaking { GREEN } else { Color32::from_white_alpha(200) };
                            for i in 0..9 {
                                let ph = (now * 7.0 + i as f64 * 0.8).sin() as f32 * 0.5 + 0.5;
                                let shape = [0.5, 0.8, 1.0, 0.65, 0.95, 0.75, 1.0, 0.6, 0.45][i];
                                let h = (2.0 + 14.0 * lvl * shape * (0.45 + 0.55 * ph)).min(16.0);
                                let x = wr.left() + 2.0 + i as f32 * 4.0;
                                ui.painter().rect_filled(Rect::from_center_size(Pos2::new(x, wr.center().y), Vec2::new(2.0, h.max(2.0))), 1.0, col);
                            }
                        }
                        if size_mode == "full" {
                            ui.add_space(6.0);
                            let (tr, tresp) = ui.allocate_exact_size(
                                Vec2::new(ui.painter().layout_no_wrap(title.clone(), ui_font(12.5), FG2).size().x + 4.0, 28.0), Sense::click_and_drag());
                            let tcol = match problem_err { Some(true) => RED, Some(false) => AMBER, None => FG2 };
                            ui.painter().text(tr.left_center(), Align2::LEFT_CENTER, &title, ui_font(12.5), tcol);
                            if tresp.hovered() { hint = Some(status_line.clone()); }
                            if tresp.drag_started() { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
                            if tresp.clicked() && running { s.pill_caption = !s.pill_caption; }
                            if tresp.double_clicked() { open_main(ctx); }
                        }
                    } else {
                        // спокій: одна зрозуміла дія
                        let label = format!("{} · {}", t("pill.start"), title);
                        let g = ui.painter().layout_no_wrap(label.clone(), ui_font(12.5), FG);
                        let (br, bresp) = ui.allocate_exact_size(Vec2::new(g.size().x + 34.0, 28.0), Sense::click());
                        if bresp.hovered() { ui.painter().rect_filled(br, 14.0, Color32::from_white_alpha(14)); }
                        paint_icon(ui.painter(), Rect::from_center_size(Pos2::new(br.left() + 13.0, br.center().y), Vec2::splat(11.0)), Icon::Play, FG);
                        ui.painter().galley(Pos2::new(br.left() + 26.0, br.center().y - g.size().y / 2.0), g, FG);
                        if bresp.hovered() { hint = Some(t("pill.h_start").to_string()); }
                        if bresp.clicked() { sh.toggle_selected(); }
                    }
                    if size_mode == "full" {
                        ui.add_space(4.0);
                        divider(ui);
                        ui.add_space(2.0);
                        let ghost = |ui: &mut egui::Ui, icon: Icon, on: bool| -> egui::Response {
                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                            let bg = if on { Color32::from_white_alpha(28) } else if resp.hovered() { Color32::from_white_alpha(16) } else { Color32::TRANSPARENT };
                            ui.painter().rect_filled(r, 14.0, bg);
                            paint_icon(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(14.0)), icon, if on || resp.hovered() { FG } else { FG2 });
                            resp
                        };
                        if running {
                            if job == Job::Translate {
                                let r = ghost(ui, if paused { Icon::Play } else { Icon::Pause }, paused);
                                if r.hovered() { hint = Some(if paused { t("pill.h_resume") } else { t("pill.h_pause") }.to_string()); }
                                if r.clicked() { sh.toggle_pause(); }
                            }
                            // стоп: червоний квадрат, як у Loom
                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                            if resp.hovered() { ui.painter().rect_filled(r, 14.0, Color32::from_white_alpha(16)); }
                            ui.painter().rect_filled(Rect::from_center_size(r.center(), Vec2::splat(11.0)), 2.5, RED);
                            if resp.hovered() {
                                hint = Some(match job { Job::Captions => t("pill.stop_captions"), Job::Meeting => t("pill.stop_meeting"), _ => t("pill.stop_translate") }.to_string());
                            }
                            if resp.clicked() {
                                match job { Job::Captions => sh.toggle_captions(), Job::Meeting => sh.toggle_meeting(), _ => sh.toggle_run() }
                            }
                        }
                        let r = ghost(ui, Icon::Keyboard, compose);
                        if r.hovered() { hint = Some(t("pill.h_type").to_string()); }
                        if r.clicked() {
                            s.spk_floating = !s.spk_floating;
                            if s.spk_floating { ctx.data_mut(|d| d.insert_temp(focus_once, true)); }
                        }
                        let r = ghost(ui, Icon::More, menu_open);
                        if r.hovered() { hint = Some(t("pill.h_more").to_string()); }
                        if r.clicked() { menu_open = !menu_open; }
                    } else {
                        ui.add_space(6.0);
                    }
                });
            });
            ui.data_mut(|d| d.insert_temp(hint_id, hint.clone()));
            // живий градієнтний обідок під час роботи: плавно з'являється й гасне
            let on = ctx.animate_bool_with_time(egui::Id::new("pill-ring"), matches!(mode, Mode::Listening | Mode::Speaking | Mode::Preparing), 0.35);
            if on > 0.01 && problem_err.is_none() {
                let energy = match mode {
                    Mode::Speaking => db_to_k(levels.1).max(0.5),
                    Mode::Listening => db_to_k(if job == Job::Meeting { meeting.map(|m| m.1.0.max(m.1.1)).unwrap_or(-90.0) } else { levels.0 }),
                    _ => 0.3,
                } * on;
                let stops: &[Color32] = if mode == Mode::Speaking {
                    &[Color32::from_rgb(0x3D, 0xBE, 0x7A), Color32::from_rgb(0x2D, 0xC4, 0xC4), Color32::from_rgb(0x9B, 0xE1, 0x5D)]
                } else {
                    &[Color32::from_rgb(0x4C, 0x8D, 0xF6), Color32::from_rgb(0x9B, 0x6B, 0xF2), Color32::from_rgb(0xF2, 0x6B, 0xA8), Color32::from_rgb(0xF5, 0xA6, 0x4B)]
                };
                gradient_ring(ui.painter(), shown.response.rect, now, energy, stops);
            }
            let body = ui.interact(shown.response.rect, egui::Id::new("pill-body"), Sense::click_and_drag());
            if body.drag_started() { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
            if body.secondary_clicked() { menu_open = !menu_open; }
        });
        // разом із прозорим полем навколо, де малюється тінь
        measured = r.response.rect.size() + Vec2::new(28.0, 24.0);
    });
    if close_menu { menu_open = false; }
    ctx.data_mut(|d| d.insert_temp(menu_id, menu_open));
    if (menu_a > 0.0 && menu_a < 1.0) || (compose_a > 0.0 && compose_a < 1.0) {
        ctx.request_repaint();
    } else if expanded {
        ctx.request_repaint_after(Duration::from_millis(if running || mode != Mode::Idle { 33 } else { 200 }));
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
