//! Розумні підказки в інтерфейсі: фоновий потік, що стежить за розмовою, сторінка з налаштуваннями
//! й стрічкою підказок і окреме вікно поверх усіх.

use super::state::Shared;
use super::widgets::*;
use super::App;
use crate::hints::{self, Hint};
use crate::i18n::{t, tf};
use egui::{Color32, Pos2, RichText, Sense, Stroke, Vec2, ViewportBuilder, ViewportCommand, ViewportId};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const WINDOW_ID: &str = "strila-hints";
/// Скільки нових символів розмови потрібно для наступного аналізу.
const MIN_NEW_CHARS: usize = 140;
/// Скільки останніх реплік показувати моделі.
const WINDOW_LINES: usize = 14;

/// Останні репліки (оригінал, переклад) і їхні відбитки.
fn recent(sh: &Shared) -> (Vec<(u64, String)>, Vec<String>) {
    let l = sh.live.lock().unwrap();
    let src: Vec<(u64, String)> = l.lines[0].iter().filter(|x| !x.event && !x.text.trim().is_empty())
        .rev().take(WINDOW_LINES).map(|x| (hints::line_hash(&x.time, &x.text), x.text.clone())).collect::<Vec<_>>().into_iter().rev().collect();
    let tr: Vec<String> = l.lines[1].iter().filter(|x| !x.event && !x.text.trim().is_empty())
        .rev().take(WINDOW_LINES).map(|x| x.text.clone()).collect::<Vec<_>>().into_iter().rev().collect();
    (src, tr)
}

/// Фоновий потік: коли підказки ввімкнені й у розмові з'явилося досить нового, аналізує її.
pub fn spawn(sh: Arc<Shared>) {
    if std::env::var("STRILA_DEMO").is_ok() {
        let uk = sh.settings.lock().unwrap().ui_lang != "en";
        hints::state().lock().unwrap().add(hints::demo(uk));
        return;
    }
    std::thread::Builder::new().name("hints".into()).spawn(move || loop {
        std::thread::sleep(Duration::from_millis(1200));
        let s = sh.settings.lock().unwrap().clone();
        if !s.hints_enabled {
            continue;
        }
        // покажчик файлів перебудовується, лише коли змінився їхній перелік
        let sig = s.hints_files.join("\n");
        if hints::state().lock().unwrap().index_sig != sig {
            hints::state().lock().unwrap().status = t("hints.indexing").into();
            let (idx, notes) = hints::build_index(&s.hints_files);
            let mut g = hints::state().lock().unwrap();
            g.status = tf("hints.indexed", &[&idx.len()]);
            g.index = idx;
            g.index_notes = notes;
            g.index_sig = sig;
        }
        let (src, tr) = recent(&sh);
        let (force, due, fresh) = {
            let g = hints::state().lock().unwrap();
            let fresh: usize = src.iter().filter(|(h, _)| !g.seen.contains(h)).map(|(_, t)| t.chars().count()).sum();
            let due = g.last_run.is_none_or(|t| t.elapsed() >= Duration::from_secs(s.hints_interval.max(15) as u64));
            (g.force, due, fresh)
        };
        if !(force && !src.is_empty()) && !(due && fresh >= MIN_NEW_CHARS) {
            continue;
        }
        let key = sh.secrets.get(crate::secrets::GEMINI_KEY);
        if key.trim().is_empty() && !crate::oai::is_routed(&s.hints_model) {
            let mut g = hints::state().lock().unwrap();
            g.error = t("hints.no_key").into();
            g.force = false;
            continue;
        }
        let excerpt: String = src.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join("\n");
        let translation = tr.join("\n");
        let (covered, docs): (Vec<String>, Vec<hints::Chunk>) = {
            let mut g = hints::state().lock().unwrap();
            g.busy = true;
            g.force = false;
            g.error.clear();
            g.status = t("hints.thinking").into();
            let docs = hints::retrieve(&g.index, &excerpt, hints::DOC_CHUNKS).into_iter().cloned().collect();
            (g.covered(), docs)
        };
        let lang = crate::langs::english(&s.effective().target_lang).to_string();
        let client = crate::genai::Client::new(&key);
        let doc_refs: Vec<&hints::Chunk> = docs.iter().collect();
        let r = hints::analyze(&client, &s.hints_model, s.hints_search, &lang, &excerpt, &translation, &covered, &doc_refs);
        let mut g = hints::state().lock().unwrap();
        g.busy = false;
        g.last_run = Some(Instant::now());
        g.runs += 1;
        for (h, _) in &src { g.seen.insert(*h); }
        match r {
            Ok((hs, cost)) => {
                g.cost += cost;
                let n = g.add(hs);
                g.status = if n > 0 { tf("hints.found", &[&n]) } else { t("hints.nothing").to_string() };
                log::debug!("hints: {n} new, USD {cost:.4}");
            }
            Err(e) => {
                log::warn!("hints: {e}");
                g.error = e.chars().take(200).collect();
                g.status.clear();
            }
        }
        drop(g);
        if let Some(c) = sh.ctx.get() {
            c.request_repaint();
            c.request_repaint_of(ViewportId::from_hash_of(WINDOW_ID));
        }
    }).expect("hints thread");
}

/// Картка підказки. Повертає (закріпити/відкріпити, прибрати).
fn card(ui: &mut egui::Ui, p: &Pal, h: &Hint, compact: bool) -> (bool, bool) {
    let (mut pin, mut drop) = (false, false);
    egui::Frame::new().fill(p.raised).stroke(Stroke::new(1.0_f32, if h.pinned { p.accent } else { p.border })).corner_radius(10)
        .inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(&h.title).font(semibold(13.5)).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !compact {
                    if icon_button(ui, p, Icon::Close, 22.0, false, t("hints.dismiss")).clicked() { drop = true; }
                    if icon_button(ui, p, Icon::Pill, 22.0, h.pinned, if h.pinned { t("hints.unpin") } else { t("hints.pin") }).clicked() { pin = true; }
                    if icon_button(ui, p, Icon::Document, 22.0, false, t("hints.copy")).clicked() {
                        ui.ctx().copy_text(format!("{}\n{}", h.title, h.note));
                    }
                }
                ui.label(RichText::new(&h.at).font(mono(10.5)).color(p.text3));
            });
        });
        ui.add_space(2.0);
        ui.add(egui::Label::new(RichText::new(&h.note).font(ui_font(if compact { 12.5 } else { 13.0 })).color(p.text)).wrap());
        if !h.sources.is_empty() || !h.files.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for f in &h.files {
                    ui.label(RichText::new(format!("▤ {f}")).font(ui_font(11.0)).color(p.text2));
                }
                for (title, url) in &h.sources {
                    let host = url.split("//").nth(1).unwrap_or(url).split('/').next().unwrap_or("").trim_start_matches("www.");
                    let label = if host.is_empty() || host.contains("vertexaisearch") { title.clone() } else { host.to_string() };
                    if ui.link(RichText::new(format!("↗ {label}")).font(ui_font(11.0)).color(p.accent)).on_hover_text(title).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                    }
                }
            });
        }
    });
    (pin, drop)
}

fn apply_actions(actions: Vec<(u64, bool, bool)>) {
    if actions.is_empty() { return; }
    let mut g = hints::state().lock().unwrap();
    for (id, pin, drop) in actions {
        if drop { g.items.retain(|x| x.id != id); }
        if pin { if let Some(x) = g.items.iter_mut().find(|x| x.id == id) { x.pinned = !x.pinned; } }
    }
}

impl App {
    pub(super) fn page_hints(&mut self, ui: &mut egui::Ui, p: &Pal) {
        let mut s = self.sh.settings.lock().unwrap().clone();
        let before = (s.hints_enabled, s.hints_window, s.hints_model.clone(), s.hints_interval, s.hints_search, s.hints_files.clone());
        hint(ui, p, t("hints.about"));
        ui.add_space(8.0);
        egui::Frame::new().fill(p.raised).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(8).inner_margin(14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                switch(ui, &mut s.hints_enabled, RichText::new(t("hints.enable")).font(semibold(13.5)));
                ui.add_space(16.0);
                switch(ui, &mut s.hints_window, t("hints.window"));
            });
            ui.add_space(6.0);
            row(ui, p, t("hints.model"), |ui| super::transcribe_page::model_combo(ui, p, "hints-model", &mut s.hints_model, "text"));
            row(ui, p, t("hints.interval"), |ui| slim(ui, egui::Slider::new(&mut s.hints_interval, 15..=180).suffix(" s")));
            row(ui, p, t("hints.search"), |ui| switch(ui, &mut s.hints_search, t("hints.search_on")));
            ui.add_space(8.0);
            ui.label(RichText::new(t("hints.files")).font(semibold(13.0)).color(p.text));
            hint(ui, p, t("hints.files_about"));
            ui.horizontal_wrapped(|ui| {
                if button(ui, p, Some(Icon::Document), t("hints.add_files"), 0, 0.0, 28.0).clicked() {
                    if let Some(fs) = rfd::FileDialog::new().add_filter(t("gl.b_filter"), hints::EXTS).pick_files() {
                        for f in fs { let f = f.to_string_lossy().to_string(); if !s.hints_files.contains(&f) { s.hints_files.push(f); } }
                    }
                }
                if button(ui, p, Some(Icon::Folder), t("hints.add_folder"), 0, 0.0, 28.0).clicked() {
                    if let Some(d) = rfd::FileDialog::new().pick_folder() {
                        let d = d.to_string_lossy().to_string();
                        if !s.hints_files.contains(&d) { s.hints_files.push(d); }
                    }
                }
                let mut rm = None;
                for (i, f) in s.hints_files.iter().enumerate() {
                    let name = std::path::Path::new(f).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| f.clone());
                    if ui.add(egui::Button::new(RichText::new(format!("{name}  ×")).font(ui_font(12.0))).corner_radius(6)).on_hover_text(f).clicked() { rm = Some(i); }
                }
                if let Some(i) = rm { s.hints_files.remove(i); }
            });
            let g = hints::state().lock().unwrap();
            if !s.hints_files.is_empty() {
                ui.label(RichText::new(tf("hints.indexed", &[&g.index.len()])).font(ui_font(11.5)).color(p.text2));
                for n in g.index_notes.iter().take(4) {
                    ui.label(RichText::new(n).font(ui_font(11.5)).color(p.warn));
                }
            }
        });
        ui.add_space(10.0);
        // стан і кнопка «зараз»
        let (busy, status, error, cost, runs) = {
            let g = hints::state().lock().unwrap();
            (g.busy, g.status.clone(), g.error.clone(), g.cost, g.runs)
        };
        ui.horizontal(|ui| {
            if busy { ui.spinner(); }
            let line = if !error.is_empty() { RichText::new(&error).color(p.err) } else { RichText::new(&status).color(p.text2) };
            ui.label(line.font(ui_font(12.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if button(ui, p, Some(Icon::Search), t("hints.now"), 1, 0.0, 28.0).on_hover_text(t("hints.now_tip")).clicked() {
                    let mut g = hints::state().lock().unwrap();
                    g.force = true;
                    if !s.hints_enabled { s.hints_enabled = true; }
                }
                if runs > 0 {
                    ui.label(RichText::new(tf("hints.cost", &[&format!("{cost:.3}"), &runs])).font(mono(11.0)).color(p.text3));
                }
            });
        });
        ui.add_space(8.0);
        let items = hints::state().lock().unwrap().items.clone();
        if items.is_empty() {
            hint(ui, p, t("hints.empty"));
        }
        let mut actions = vec![];
        for h in &items {
            let (pin, drop) = card(ui, p, h, false);
            if pin || drop { actions.push((h.id, pin, drop)); }
            ui.add_space(6.0);
        }
        apply_actions(actions);
        if busy { ui.ctx().request_repaint_after(Duration::from_millis(400)); }
        else if s.hints_enabled { ui.ctx().request_repaint_after(Duration::from_secs(2)); }
        if before != (s.hints_enabled, s.hints_window, s.hints_model.clone(), s.hints_interval, s.hints_search, s.hints_files.clone()) {
            let mut g = self.sh.settings.lock().unwrap();
            g.hints_enabled = s.hints_enabled;
            g.hints_window = s.hints_window;
            g.hints_model = s.hints_model;
            g.hints_interval = s.hints_interval;
            g.hints_search = s.hints_search;
            g.hints_files = s.hints_files;
            drop(g);
            self.sh.save_settings();
        }
    }
}

/// Окреме вікно з підказками поверх усіх: заголовок (перетягування), стан і кілька останніх карток.
pub fn show_window(ctx: &egui::Context, sh: Arc<Shared>, dark: bool) {
    let builder = ViewportBuilder::default()
        .with_title("STRILA · hints")
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_resizable(false)
        .with_inner_size([380.0, 520.0]);
    ctx.show_viewport_deferred(ViewportId::from_hash_of(WINDOW_ID), builder, move |ctx, _class| {
        window_frame(ctx, &sh, dark);
    });
}

fn window_frame(ctx: &egui::Context, sh: &Arc<Shared>, dark: bool) {
    let p = Pal::new(dark);
    let mut close = false;
    let (busy, status, error, items) = {
        let g = hints::state().lock().unwrap();
        (g.busy, g.status.clone(), g.error.clone(), g.items.iter().take(5).cloned().collect::<Vec<_>>())
    };
    let mut actions = vec![];
    egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(10)).show(ctx, |ui| {
        let card = egui::Frame::new().fill(p.panel).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(14).inner_margin(12)
            .shadow(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(90) }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // заголовок: перетягування вікна
            let head = ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                paint_icon(ui.painter(), r, Icon::Search, p.accent);
                ui.label(RichText::new(t("hints.title")).font(semibold(13.5)).color(p.text));
                if busy { ui.spinner(); }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, &p, Icon::Close, 22.0, false, t("hints.hide")).clicked() { close = true; }
                    if icon_button(ui, &p, Icon::External, 22.0, false, t("panel.open_main")).clicked() {
                        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
                    }
                });
            }).response;
            let drag = ui.interact(head.rect, egui::Id::new("hints-drag"), Sense::drag());
            if drag.drag_started() { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
            let line = if !error.is_empty() { RichText::new(error).color(p.err) } else { RichText::new(status).color(p.text2) };
            ui.label(line.font(ui_font(11.5)));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(420.0).auto_shrink([false, true]).show(ui, |ui| {
                if items.is_empty() {
                    hint(ui, &p, t("hints.empty"));
                }
                for (i, h) in items.iter().enumerate() {
                    // нова картка з'являється плавно
                    let a = ctx.animate_bool_with_time(egui::Id::new(("hint-in", h.id)), true, 0.35);
                    ui.scope(|ui| {
                        ui.multiply_opacity(a);
                        let (pin, drop) = card(ui, &p, h, i > 0);
                        if pin || drop { actions.push((h.id, pin, drop)); }
                    });
                    if a < 1.0 { ctx.request_repaint(); }
                    ui.add_space(6.0);
                }
            });
        });
        super::winshape::apply("STRILA · hints", &[(card.response.rect, 14.0)], ctx.pixels_per_point());
    });
    apply_actions(actions);
    // позиція: праворуч угорі за замовчуванням, далі там, куди перетягнули
    let info = ctx.input(|i| i.viewport().clone());
    let mut s = sh.settings.lock().unwrap();
    if let Some(outer) = info.outer_rect {
        let monitor = info.monitor_size.unwrap_or(Vec2::new(1920.0, 1080.0));
        if s.hints_x < 0.0 || s.hints_y < 0.0 {
            s.hints_x = monitor.x - 400.0;
            s.hints_y = 80.0;
        }
        if ctx.cumulative_pass_nr() < 3 {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(s.hints_x, s.hints_y)));
        } else if (outer.min - Pos2::new(s.hints_x, s.hints_y)).length() > 2.0 {
            s.hints_x = outer.min.x;
            s.hints_y = outer.min.y;
        }
    }
    if close { s.hints_window = false; }
    drop(s);
    ctx.request_repaint_after(Duration::from_millis(if busy { 300 } else { 1500 }));
}
