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

const BG: Color32 = Color32::from_rgba_premultiplied(21, 22, 25, 246);
const HAIR: Color32 = Color32::from_rgb(0x2A, 0x2B, 0x30);
/// 8-пунктова сітка: зовнішні відступи пігулки й проміжки між групами
const G: f32 = 8.0;
const FG: Color32 = Color32::from_rgb(0xE9, 0xEA, 0xEC);
const FG2: Color32 = Color32::from_rgb(0x9C, 0x9E, 0xA6);
const RED: Color32 = Color32::from_rgb(0xEB, 0x57, 0x57);
const GREEN: Color32 = Color32::from_rgb(0x4C, 0xB7, 0x82);
const AMBER: Color32 = Color32::from_rgb(0xE2, 0xA2, 0x3F);
const BLUE: Color32 = Color32::from_rgb(0x70, 0x78, 0xE0);
/// згорнута пігулка: маленька капсула з рисочкою
const MINI: Vec2 = Vec2::new(56.0, 12.0);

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

/// Розміщує картку по центру вікна за її шириною з попереднього кадру й запам'ятовує найширшу.
/// Що намальовано у вікні пігулки цього кадру (для форми вікна на Windows).
fn shape_add(ctx: &egui::Context, r: Rect, radius: f32) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<(Rect, f32)>>(egui::Id::new("pill-shapes")).push((r, radius)));
}

fn centered<R>(ui: &mut egui::Ui, key: &str, maxw: &std::cell::Cell<f32>, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let id = egui::Id::new(("pill-w", key));
    let last: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
    let pad = ((ui.available_width() - last) / 2.0).max(0.0).floor();
    let ir = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(pad);
        add(ui)
    });
    let w = ir.response.rect.width() - pad;
    ui.data_mut(|d| d.insert_temp(id, w));
    maxw.set(maxw.get().max(w));
    if (w - last).abs() > 0.5 { ui.ctx().request_repaint(); }
    ir.inner
}

const MENU_W: f32 = 300.0;
const ROW_HOVER: Color32 = Color32::from_rgb(0x22, 0x23, 0x28);
const ACCENT: Color32 = Color32::from_rgb(0x70, 0x78, 0xE0);

fn menu_label(ui: &mut egui::Ui, text: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(MENU_W, 26.0), Sense::hover());
    ui.painter().text(Pos2::new(r.left() + 10.0, r.center().y + 2.0), Align2::LEFT_CENTER, text, semibold(11.5), Color32::from_rgb(0x6A, 0x6D, 0x75));
}

fn menu_sep(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(MENU_W, 9.0), Sense::hover());
    ui.painter().line_segment([Pos2::new(r.left() + 4.0, r.center().y), Pos2::new(r.right() - 4.0, r.center().y)], Stroke::new(1.0_f32, HAIR));
}

fn menu_key(ui: &egui::Ui, r: Rect, key: &str) {
    let mut x = r.right() - 8.0;
    for part in key.split(' ').filter(|k| !k.is_empty()).rev() {
        let g = ui.painter().layout_no_wrap(part.to_string(), ui_font(10.5), FG2);
        let w = (g.size().x + 8.0).max(18.0);
        let kr = Rect::from_min_size(Pos2::new(x - w, r.center().y - 9.0), Vec2::new(w, 18.0));
        ui.painter().rect(kr, 4.0, Color32::from_rgb(0x1E, 0x1F, 0x23), Stroke::new(1.0_f32, HAIR), egui::StrokeKind::Inside);
        ui.painter().galley(Pos2::new(kr.center().x - g.size().x / 2.0, kr.center().y - g.size().y / 2.0), g, FG2);
        x -= w + 3.0;
    }
}

/// Пункт меню: значок, назва, клавіші праворуч. Повертає, чи натиснули.
fn menu_item(ui: &mut egui::Ui, icon: Icon, label: &str, key: &str, on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(MENU_W, 32.0), Sense::click());
    if resp.hovered() { ui.painter().rect_filled(r, 6.0, ROW_HOVER); }
    let ic = if icon == Icon::Stop { RED } else if on { FG } else { FG2 };
    paint_icon(ui.painter(), Rect::from_center_size(Pos2::new(r.left() + 18.0, r.center().y), Vec2::splat(14.0)), icon, ic);
    ui.painter().text(Pos2::new(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, label, ui_font(13.0), FG);
    menu_key(ui, r, key);
    resp.clicked()
}

/// Перемикач у рядку меню. Повертає, чи змінився.
fn menu_switch(ui: &mut egui::Ui, label: &str, key: &str, on: &mut bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(MENU_W, 32.0), Sense::click());
    if resp.hovered() { ui.painter().rect_filled(r, 6.0, ROW_HOVER); }
    if resp.clicked() { *on = !*on; }
    let k = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let tr = Rect::from_center_size(Pos2::new(r.left() + 20.0, r.center().y), Vec2::new(24.0, 14.0));
    let off = Color32::from_rgb(0x30, 0x31, 0x37);
    let col = Color32::from_rgb(
        (off.r() as f32 + (ACCENT.r() as f32 - off.r() as f32) * k) as u8,
        (off.g() as f32 + (ACCENT.g() as f32 - off.g() as f32) * k) as u8,
        (off.b() as f32 + (ACCENT.b() as f32 - off.b() as f32) * k) as u8);
    ui.painter().rect_filled(tr, 7.0, col);
    ui.painter().circle_filled(Pos2::new(tr.left() + 7.0 + 10.0 * k, tr.center().y), 5.0, Color32::WHITE);
    ui.painter().text(Pos2::new(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, label, ui_font(13.0), FG);
    menu_key(ui, r, key);
    resp.clicked()
}

/// Повзунок у рядку меню: назва ліворуч, доріжка праворуч, відсотки.
fn menu_slider(ui: &mut egui::Ui, label: &str, v: &mut f32, min: f32, max: f32) -> bool {
    let (r, _) = ui.allocate_exact_size(Vec2::new(MENU_W, 32.0), Sense::hover());
    ui.painter().text(Pos2::new(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, label, ui_font(13.0), FG2);
    let track = Rect::from_min_max(Pos2::new(r.left() + 150.0, r.center().y - 2.0), Pos2::new(r.right() - 50.0, r.center().y + 2.0));
    let hit = ui.interact(track.expand2(Vec2::new(6.0, 10.0)), ui.id().with(("menu-slider", label)), Sense::click_and_drag());
    let mut changed = false;
    if let Some(pos) = hit.interact_pointer_pos().filter(|_| hit.dragged() || hit.clicked()) {
        let k = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
        let nv = ((min + k * (max - min)) * 20.0).round() / 20.0;
        if (nv - *v).abs() > f32::EPSILON { *v = nv; changed = true; }
    }
    let k = ((*v - min) / (max - min)).clamp(0.0, 1.0);
    ui.painter().rect_filled(track, 2.0, Color32::from_rgb(0x30, 0x31, 0x37));
    ui.painter().rect_filled(Rect::from_min_max(track.min, Pos2::new(track.left() + track.width() * k, track.max.y)), 2.0, ACCENT);
    ui.painter().circle_filled(Pos2::new(track.left() + track.width() * k, track.center().y), if hit.hovered() || hit.dragged() { 6.0 } else { 5.0 }, Color32::WHITE);
    ui.painter().text(Pos2::new(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, format!("{:.0}%", *v * 100.0), mono(11.5), FG2);
    changed
}

/// Сегменти на всю ширину меню. Повертає індекс натиснутого (якщо він інший і дозволений).
fn menu_seg(ui: &mut egui::Ui, labels: &[&str], sel: usize, enabled: impl Fn(usize) -> bool) -> Option<usize> {
    let (r, _) = ui.allocate_exact_size(Vec2::new(MENU_W, 34.0), Sense::hover());
    let track = r.shrink2(Vec2::new(4.0, 2.0));
    ui.painter().rect(track, 7.0, Color32::from_rgb(0x0F, 0x10, 0x12), Stroke::new(1.0_f32, HAIR), egui::StrokeKind::Inside);
    let w = (track.width() - 4.0) / labels.len() as f32;
    let mut out = None;
    for (i, l) in labels.iter().enumerate() {
        let c = Rect::from_min_size(Pos2::new(track.left() + 2.0 + i as f32 * w, track.top() + 2.0), Vec2::new(w, track.height() - 4.0));
        let ok = enabled(i);
        let resp = ui.interact(c, ui.id().with(("menu-seg", labels.len(), labels[0], i)), if ok { Sense::click() } else { Sense::hover() });
        if i == sel {
            ui.painter().rect(c, 5.0, Color32::from_rgb(0x26, 0x27, 0x2D), Stroke::new(1.0_f32, HAIR), egui::StrokeKind::Inside);
        } else if resp.hovered() && ok {
            ui.painter().rect_filled(c, 5.0, ROW_HOVER);
        }
        let col = if i == sel { FG } else if ok { FG2 } else { FG2.gamma_multiply(0.45) };
        let mut job = egui::text::LayoutJob::simple_singleline(l.to_string(), if i == sel { semibold(12.0) } else { ui_font(12.0) }, col);
        job.wrap = egui::text::TextWrapping::truncate_at_width(w - 6.0);
        let g = ui.painter().layout_job(job);
        ui.painter().galley(Pos2::new(c.center().x - g.size().x / 2.0, c.center().y - g.size().y / 2.0), g, col);
        if resp.clicked() && i != sel { out = Some(i); }
    }
    out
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
    let before = (s.pill_enabled, s.pill_caption, s.spk_floating, s.pill_x, s.pill_y, s.spk_headphones, s.spk_vmic, s.pill_size.clone(), s.spk_translate, s.output_volume);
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
    // меню закривається, коли вікно пігулки втрачає фокус (клік деінде), але лише на самому переході:
    // вікно поверх усіх може й не отримати фокус після кліку, і тоді меню не зникало б одразу
    let focused = ctx.input(|i| i.viewport().focused);
    let was_key = egui::Id::new("pill-was-focused");
    let was: Option<bool> = ctx.data(|d| d.get_temp(was_key));
    if menu_open && was == Some(true) && focused == Some(false) {
        menu_open = false;
    }
    ctx.data_mut(|d| d.insert_temp(was_key, focused.unwrap_or(false)));
    let now = ctx.input(|i| i.time);
    // курсор щойно пішов: пігулка згортається не одразу, щоб не смикатися на краю
    let hover_now = ctx.input(|i| i.pointer.hover_pos().is_some());
    let hover_key = egui::Id::new("pill-hover-at");
    if hover_now { ctx.data_mut(|d| d.insert_temp(hover_key, now)); }
    let last_hover: f64 = ctx.data(|d| d.get_temp(hover_key)).unwrap_or(-10.0);
    let hovering = hover_now || now - last_hover < 0.5;
    let compose = s.spk_floating;
    let expanded = running || mode != Mode::Idle || hovering || menu_open || compose;
    // розгортання й згортання: вікно одразу стає потрібного розміру (воно прозоре), а форма пігулки
    // плавно росте чи стискається всередині; так немає ривків від зміни розміру вікна
    let ex = ctx.animate_bool_with_time_and_easing(egui::Id::new("pill-ex"), expanded, 0.24, egui::emath::easing::cubic_out);
    let p = Pal::new(true);
    let mut measured = Vec2::ZERO;
    let mut close_menu = false;
    let mut hint: Option<String> = None;
    let focus_once = egui::Id::new("spk-focus-once");
    // поява карток: коротке згасання-виникнення
    let menu_a = ctx.animate_bool_with_time_and_easing(egui::Id::new("pill-menu-a"), menu_open, 0.18, egui::emath::easing::cubic_out);
    let compose_a = ctx.animate_bool_with_time_and_easing(egui::Id::new("pill-compose-a"), compose, 0.18, egui::emath::easing::cubic_out);
    // картка підіймається на кілька пікселів, з'являючись, і опускається, зникаючи
    let rise = |a: f32| egui::emath::TSTransform::from_translation(Vec2::new(0.0, (1.0 - a) * 10.0));
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("pill-shapes"), Vec::<(Rect, f32)>::new()));
    egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(14, 12))).show(ctx, |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(0.0, G);
        let maxw = std::cell::Cell::new(0.0_f32);
        let r = ui.vertical(|ui| {
            let hint_id = egui::Id::new("pill-hint");
            // ---------- меню (над пігулкою, щоб вікно не виходило за низ екрана)
            if menu_open || menu_a > 0.01 { centered(ui, "menu", &maxw, |ui| ui.with_visual_transform(rise(menu_a), |ui| {
                ui.multiply_opacity(menu_a);
                if !menu_open { ui.disable(); }
                let fr = egui::Frame::new().fill(Color32::from_rgb(0x16, 0x17, 0x1A)).corner_radius(12)
                    .stroke(Stroke::new(1.0_f32, HAIR)).inner_margin(egui::Margin::same(6))
                    .shadow(egui::Shadow { offset: [0, 8], blur: 22, spread: 0, color: Color32::from_black_alpha(120) });
                let shown = fr.show(ui, |ui| ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(MENU_W);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    // ---- що запустити: чотири режими й одна кнопка старту
                    menu_label(ui, t("pill.m_mode"));
                    let job_key = sh.active_job();
                    let cur_mode = match job_key { "" => s.live_mode.clone(), "translate" if s.parallel_reverse => "duplex".into(), j => j.to_string() };
                    let modes = [("translate", t("mode.translate")), ("duplex", t("pill.m_duplex")), ("captions", t("mode.captions")), ("meeting", t("mode.meeting"))];
                    if let Some(i) = menu_seg(ui, &modes.iter().map(|m| m.1).collect::<Vec<_>>(), modes.iter().position(|m| m.0 == cur_mode).unwrap_or(0),
                                             |i| job_key.is_empty() || (job_key == "translate" && i <= 1)) {
                        sh.select_mode(modes[i].0);
                        s.live_mode = modes[i].0.to_string();
                        s.parallel_reverse = modes[i].0 == "duplex" || (s.parallel_reverse && modes[i].0 != "translate");
                    }
                    ui.add_space(4.0);
                    let start_label = if running { format!("{} · {}", t("btn.stop"), hms(elapsed)) }
                                      else { format!("{} · {}", t("btn.start"), modes.iter().find(|m| m.0 == cur_mode).map(|m| m.1).unwrap_or("")) };
                    if menu_item(ui, if running { Icon::Stop } else { Icon::Play }, &start_label, "F9", running) {
                        sh.toggle_selected(); close_menu = true;
                    }
                    if job != Job::Meeting && job != Job::Captions {
                        let dir = if s.parallel_reverse { format!("{} ⇄ {}", s.source_lang.to_uppercase(), s.target_lang.to_uppercase()) }
                                  else { format!("{} → {}", e.source_lang.to_uppercase(), e.target_lang.to_uppercase()) };
                        if menu_item(ui, Icon::Swap, &format!("{}: {dir}", t("pill.m_dir")), "F8", false) { sh.toggle_direction(); }
                    }
                    menu_sep(ui);
                    // ---- озвучення: голос перекладу і мої надруковані репліки
                    menu_label(ui, t("pill.m_voice"));
                    let mut voice = s.voice_enabled;
                    if menu_switch(ui, t("pill.m_voice_tr"), "F11", &mut voice) { sh.toggle_voice(); s.voice_enabled = voice; }
                    if s.voice_enabled {
                        menu_slider(ui, t("pill.m_volume"), &mut s.output_volume, 0.0, 1.5);
                    }
                    if menu_item(ui, Icon::Keyboard, t("nav.speak"), "Ctrl Shift Y", compose) {
                        s.spk_floating = !s.spk_floating;
                        if s.spk_floating { ctx.data_mut(|d| d.insert_temp(focus_once, true)); }
                        close_menu = true;
                    }
                    menu_switch(ui, t("pill.m_to_call"), "", &mut s.spk_vmic);
                    menu_switch(ui, t("pill.m_to_me"), "", &mut s.spk_headphones);
                    menu_switch(ui, t("pill.m_translate_mine"), "", &mut s.spk_translate);
                    menu_sep(ui);
                    // ---- вигляд віджета
                    menu_label(ui, t("pill.m_view"));
                    menu_switch(ui, t("pill.caption"), "", &mut s.pill_caption);
                    let sizes = [("full", t("pill.size_full")), ("compact", t("pill.size_compact")), ("mini", t("pill.size_mini"))];
                    if let Some(i) = menu_seg(ui, &sizes.iter().map(|x| x.1).collect::<Vec<_>>(), sizes.iter().position(|x| x.0 == s.pill_size).unwrap_or(0), |_| true) {
                        s.pill_size = sizes[i].0.into();
                    }
                    ui.add_space(4.0);
                    menu_sep(ui);
                    if menu_item(ui, Icon::External, t("panel.open_main"), "", false) { open_main(ctx); close_menu = true; }
                    if menu_item(ui, Icon::Clock, t("pill.hide_hour"), "", false) {
                        *HIDE_UNTIL.lock().unwrap() = Some(Instant::now() + Duration::from_secs(3600));
                        close_menu = true;
                    }
                    if menu_item(ui, Icon::Close, t("pill.off"), "", false) { s.pill_enabled = false; close_menu = true; }
                }));
                shape_add(ctx, shown.response.rect.union(shown.response.rect.translate(Vec2::new(0.0, 10.0 * (1.0 - menu_a)))), 12.0);
            })); }
            // ---------- «Написати й озвучити» прямо над пігулкою
            if compose || compose_a > 0.01 { centered(ui, "compose", &maxw, |ui| ui.with_visual_transform(rise(compose_a), |ui| {
                ui.multiply_opacity(compose_a);
                if !compose { ui.disable(); }
                let fr = egui::Frame::new().fill(Color32::from_rgb(0x16, 0x17, 0x1A)).stroke(Stroke::new(1.0_f32, HAIR)).corner_radius(12)
                    .inner_margin(egui::Margin::same(12))
                    .shadow(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(100) });
                let shown = fr.show(ui, |ui| ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| super::speak_widget::compose_compact(ui, ctx, &p, sh, &mut s)));
                shape_add(ctx, shown.response.rect.union(shown.response.rect.translate(Vec2::new(0.0, 10.0 * (1.0 - compose_a)))), 12.0);
            })); }
            // ---------- живий текст
            if s.pill_caption && running && !(caption.0.is_empty() && caption.1.is_empty()) {
                let fr = egui::Frame::new().fill(BG).corner_radius(16).stroke(Stroke::new(1.0_f32, HAIR))
                    .inner_margin(egui::Margin::symmetric(16, 12))
                    .shadow(egui::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(90) });
                let cap = centered(ui, "caption", &maxw, |ui| fr.show(ui, |ui| ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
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
                })));
                shape_add(ctx, cap.response.rect, 16.0);
            }
            // ---------- підпис кнопки під курсором: маленька мітка над пігулкою (спливні підказки обрізаються)
            let prev_hint: Option<String> = ui.data(|d| d.get_temp::<Option<String>>(hint_id)).flatten();
            // місце під підпис тримаємо завжди (поки пігулка розгорнута): інакше поява підпису зсувала б
            // пігулку вниз з-під курсора, і кнопки «тікали» б від миші
            if ex > 0.0 {
                let (slot, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
                // підпис з'являється й зникає плавно; поки згасає, показуємо останній текст
                let last_key = egui::Id::new("pill-hint-last");
                if let Some(h) = prev_hint.as_ref() { ui.data_mut(|d| d.insert_temp(last_key, h.clone())); }
                let ha = ctx.animate_bool_with_time(egui::Id::new("pill-hint-a"), prev_hint.is_some(), 0.12) * ex;
                let shown_hint: Option<String> = ui.data(|d| d.get_temp(last_key));
                if let (Some(h), true) = (shown_hint, ha > 0.01) {
                    let g = ui.painter().layout_no_wrap(h, ui_font(12.0), FG.gamma_multiply(ha));
                    let r = Rect::from_center_size(slot.center() + Vec2::new(0.0, (1.0 - ha) * 4.0), g.size() + Vec2::new(20.0, 10.0));
                    ui.painter().rect_filled(r, 7.0, Color32::from_rgb(0x2A, 0x2C, 0x31).gamma_multiply(ha));
                    shape_add(ctx, r, 7.0);
                    ui.painter().galley(r.min + Vec2::new(10.0, 5.0), g, FG.gamma_multiply(ha));
                }
            }
            // ---------- сама пігулка: стримано, як панелі запису в Loom і Fabric
            if ex <= 0.0 {
                let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), MINI.y), Sense::hover());
                let rect = Rect::from_center_size(row.center(), MINI);
                let resp = ui.interact(rect, egui::Id::new("pill-mini"), Sense::click_and_drag());
                maxw.set(maxw.get().max(MINI.x));
                let painter = ui.painter();
                painter.add(egui::Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_black_alpha(60) }.as_shape(rect, MINI.y / 2.0));
                painter.rect_filled(rect, MINI.y / 2.0, BG);
                shape_add(ctx, rect, MINI.y / 2.0);
                painter.rect_stroke(rect, MINI.y / 2.0, Stroke::new(1.0_f32, HAIR), egui::StrokeKind::Inside);
                let bar = if resp.hovered() { 180 } else { 110 };
                painter.rect_filled(Rect::from_center_size(rect.center(), Vec2::new(24.0, 3.0)), 1.5, Color32::from_white_alpha(bar));
                if resp.drag_started() { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
                if resp.secondary_clicked() || resp.clicked() { menu_open = !menu_open; }
                ui.data_mut(|d| d.insert_temp(hint_id, Option::<String>::None));
                return;
            }
            let edge = match problem_err { Some(true) => Stroke::new(1.0_f32, RED), Some(false) => Stroke::new(1.0_f32, AMBER),
                                           None => Stroke::new(1.0_f32, HAIR) };
            let size_mode = if hovering || menu_open || compose || !running { "full" } else { s.pill_size.as_str() };
            // тло малюється окремо (нижче вмісту), щоб його розмір можна було анімувати
            let fr = egui::Frame::NONE.inner_margin(egui::Margin { left: 12, right: 6, top: 6, bottom: 6 });
            let bg_idx = ui.painter().add(egui::Shape::Noop);
            let content_a = ((ex - 0.45) / 0.55).clamp(0.0, 1.0);
            // фон пігулки (перетягування, правий клік) реєструємо ДО кнопок: у egui зверху той віджет,
            // що доданий пізніше, тож інакше він перехоплював би натискання кнопок
            let body_rect_id = egui::Id::new("pill-body-rect");
            if let Some(br) = ui.data(|d| d.get_temp::<Rect>(body_rect_id)) {
                let body = ui.interact(br, egui::Id::new("pill-body"), Sense::click_and_drag());
                if body.drag_started() { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
                if body.secondary_clicked() { menu_open = !menu_open; if menu_open { s.spk_floating = false; } }
            }
            let shown = centered(ui, "pill", &maxw, |ui| fr.show(ui, |ui| {
                ui.multiply_opacity(content_a);
                if ex < 1.0 && !expanded { ui.disable(); }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if running || mode != Mode::Idle {
                        // крапка запису (червона, дихає) або стан озвучення (зелена)
                        let dot = match mode { Mode::Speaking => GREEN, Mode::Paused => AMBER, Mode::Preparing => BLUE, _ => RED };
                        let (dr, _) = ui.allocate_exact_size(Vec2::new(10.0, 28.0), Sense::hover());
                        // спокійна крапка з м'яким колом, що розходиться раз на півтори секунди (у паузі без кола)
                        if mode != Mode::Paused {
                            let ph = ((now / 1.6).fract()) as f32;
                            ui.painter().circle_filled(dr.center(), 3.5 + 5.0 * ph, dot.gamma_multiply(0.28 * (1.0 - ph) * (1.0 - ph)));
                        }
                        ui.painter().circle_filled(dr.center(), 3.5, if mode == Mode::Paused { dot.gamma_multiply(0.7) } else { dot });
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
                            // рівень згладжується, тож смужки рухаються за голосом, а не тремтять
                            let env_key = egui::Id::new("pill-env");
                            let prev: f32 = ctx.data(|d| d.get_temp(env_key)).unwrap_or(0.0);
                            let k = if lvl > prev { 0.35 } else { 0.12 };
                            let env = prev + (lvl - prev) * k;
                            ctx.data_mut(|d| d.insert_temp(env_key, env));
                            let (wr, _) = ui.allocate_exact_size(Vec2::new(34.0, 28.0), Sense::hover());
                            let col = if mode == Mode::Speaking { GREEN } else { Color32::from_white_alpha(190) };
                            const SHAPE: [f32; 7] = [0.45, 0.75, 1.0, 0.85, 1.0, 0.7, 0.4];
                            for (i, sh_k) in SHAPE.iter().enumerate() {
                                let wob = (now * 3.0 + i as f64 * 1.3).sin() as f32 * 0.5 + 0.5;
                                let h = (3.0 + 15.0 * env * sh_k * (0.75 + 0.25 * wob)).min(18.0);
                                let x = wr.left() + 2.5 + i as f32 * 4.8;
                                ui.painter().rect_filled(Rect::from_center_size(Pos2::new(x, wr.center().y), Vec2::new(2.4, h)), 1.2, col);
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
                        if bresp.hovered() { ui.painter().rect_filled(br, 6.0, Color32::from_rgb(0x20, 0x21, 0x25)); }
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
                            let bg = if on { Color32::from_rgb(0x2A, 0x2B, 0x31) } else if resp.hovered() { Color32::from_rgb(0x22, 0x23, 0x28) } else { Color32::TRANSPARENT };
                            ui.painter().rect_filled(r.shrink(1.0), 6.0, bg);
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
                            if resp.hovered() { ui.painter().rect_filled(r.shrink(1.0), 6.0, Color32::from_rgb(0x22, 0x23, 0x28)); }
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
                            if s.spk_floating { ctx.data_mut(|d| d.insert_temp(focus_once, true)); close_menu = true; }
                        }
                        let r = ghost(ui, Icon::More, menu_open);
                        if r.hovered() { hint = Some(t("pill.h_more").to_string()); }
                        // одна картка за раз: меню ховає композер, і навпаки
                        if r.clicked() { menu_open = !menu_open; if menu_open { s.spk_floating = false; } }
                    } else {
                        ui.add_space(6.0);
                    }
                });
            }));
            {
                let full = shown.response.rect;
                let mini = Rect::from_center_size(Pos2::new(full.center().x, full.bottom() - MINI.y / 2.0), MINI);
                let r = Rect::from_min_max(mini.min.lerp(full.min, ex), mini.max.lerp(full.max, ex));
                let radius = r.height() / 2.0;
                let shadow = egui::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha((60.0 + 30.0 * ex) as u8) }.as_shape(r, radius);
                let body = egui::epaint::RectShape::new(r, radius, BG, edge, egui::StrokeKind::Inside);
                ui.painter().set(bg_idx, egui::Shape::Vec(vec![shadow.into(), body.into()]));
                shape_add(ctx, r, radius);
            }
            ui.data_mut(|d| d.insert_temp(hint_id, hint.clone()));
            ui.data_mut(|d| d.insert_temp(body_rect_id, shown.response.rect));
        });
        // разом із прозорим полем навколо, де малюється тінь
        // ширина за найширшою карткою (а не за вікном, яке ще не встигло змінитись), висота за стосом
        measured = Vec2::new(maxw.get().max(40.0), r.response.rect.height()) + Vec2::new(28.0, 24.0);
    });
    if close_menu { menu_open = false; }
    ctx.data_mut(|d| d.insert_temp(menu_id, menu_open));
    // на Windows вікно бере форму намальованого, тож чорного прямокутника довкола не буває навіть без прозорості
    let shapes: Vec<(Rect, f32)> = ctx.data(|d| d.get_temp(egui::Id::new("pill-shapes"))).unwrap_or_default();
    super::winshape::apply("STRILA · pill", &shapes, ctx.pixels_per_point());
    if (menu_a > 0.0 && menu_a < 1.0) || (compose_a > 0.0 && compose_a < 1.0) || (ex > 0.0 && ex < 1.0) {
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
    if before != (s.pill_enabled, s.pill_caption, s.spk_floating, s.pill_x, s.pill_y, s.spk_headphones, s.spk_vmic, s.pill_size.clone(), s.spk_translate, s.output_volume) {
        let mut g = sh.settings.lock().unwrap();
        g.pill_enabled = s.pill_enabled;
        g.pill_caption = s.pill_caption;
        g.spk_floating = s.spk_floating;
        g.pill_x = s.pill_x;
        g.pill_y = s.pill_y;
        g.spk_headphones = s.spk_headphones;
        g.spk_vmic = s.spk_vmic;
        g.pill_size = s.pill_size.clone();
        g.spk_translate = s.spk_translate;
        if (g.output_volume - s.output_volume).abs() > f32::EPSILON {
            g.output_volume = s.output_volume;
            *sh.ctrl.volumes.lock().unwrap() = crate::controller::Volumes::from(&*g);
        }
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
