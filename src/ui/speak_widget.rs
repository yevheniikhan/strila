//! «Написати й озвучити»: візуалізація того, що звучить, і плаваючий віджет поверх усіх вікон.
//! Віджет працює й тоді, коли головне вікно згорнуте: набрали текст, Enter, і голос іде в мікрофон.

use super::state::{Shared, SPEAK_ID};
use super::widgets::*;
use crate::config::{Settings, DEV_DEFAULT, DEV_NONE, DEV_SAME};
use crate::i18n::{t, tf};
use crate::speak::State;
use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, Key, Modifiers, Pos2, Rect, Sense, Stroke, Vec2, ViewportBuilder, ViewportCommand, ViewportId};
use std::sync::Arc;
use std::time::Duration;

/// Знімок налаштувань для черги: ключ, пристрої, голос, переклад. `listen_only`: лише в навушники.
pub fn speak_opts(sh: &Shared, s: &Settings, listen_only: bool) -> Result<crate::speak::Opts, String> {
    let key = sh.secrets.get(crate::secrets::GEMINI_KEY);
    // локальна озвучка (офлайн-режим або обраний локальний рушій) і локальна модель перекладу обходяться без ключа
    let local_voice = crate::presets::is_offline(s) || s.trn_tts_engine == "local";
    let local_tts = local_voice.then(|| {
        (s.local_tts_url.clone(), s.local_tts_model.clone(), s.local_tts_voice.clone())
    });
    let needs_key = !local_voice || (s.spk_translate && !crate::oai::is_routed(&s.trn_text_model));
    if key.trim().is_empty() && needs_key {
        return Err(t("spk.need_key").into());
    }
    let headphones = if s.output_device == DEV_NONE || s.output_device == DEV_SAME { DEV_DEFAULT.to_string() } else { s.output_device.clone() };
    let mut devices = vec![];
    if listen_only {
        devices.push(headphones);
    } else {
        if s.spk_vmic {
            let outs = crate::audio::list_output_devices();
            let dev = if s.vmic_device.trim().is_empty() { crate::audio::find_virtual_cable(&outs) } else { Some(s.vmic_device.clone()) };
            match dev {
                Some(d) => devices.push(d),
                None => return Err(t("vmic.no_cable").into()),
            }
        }
        if s.spk_headphones && !devices.contains(&headphones) {
            devices.push(headphones);
        }
    }
    if devices.is_empty() {
        return Err(t("spk.no_target").into());
    }
    let lang = if s.spk_lang.is_empty() { s.source_lang.clone() } else { s.spk_lang.clone() };
    Ok(crate::speak::Opts {
        key,
        tts_model: s.trn_tts_model.clone(),
        voice: if s.spk_voice.trim().is_empty() { "Kore".into() } else { s.spk_voice.clone() },
        style: s.spk_style.clone(),
        translate_to: s.spk_translate.then_some(lang),
        text_model: s.trn_text_model.clone(),
        devices,
        volume: s.spk_volume,
        listen_only,
        local_tts,
    })
}

/// Поставити текст у чергу й написати про це в рядку стану.
pub fn say(sh: &Shared, s: &Settings, text: &str, listen_only: bool) -> bool {
    match speak_opts(sh, s, listen_only) {
        Ok(o) => {
            let n = sh.speaker.say(text, o);
            sh.status(tf(if listen_only { "spk.queued_listen" } else { "spk.queued" }, &[&n]), crate::gemini::Level::Ok);
            true
        }
        Err(e) => {
            sh.status(e, crate::gemini::Level::Warn);
            false
        }
    }
}

/// Візуалізація: хвиля гучності блоку, що звучить (прозвучала частина яскравіша), і його текст,
/// підсвічений по мірі звучання. Коли тихо: стан черги.
pub fn speak_viz(ui: &mut egui::Ui, p: &Pal, sh: &Shared, height: f32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 12.0, p.surface);
    // угорі хвиля (праворуч мітка, куди йде звук), під нею до двох рядків тексту
    let wave = Rect::from_min_max(rect.min + Vec2::new(8.0, 6.0), Pos2::new(rect.max.x - 96.0, rect.min.y + 32.0));
    let text_pos = Pos2::new(rect.min.x + 8.0, rect.min.y + 38.0);
    let waiting = sh.speaker.waiting();
    match sh.speaker.now_playing() {
        Some((b, k)) => {
            // хвиля: стовпчики по обвідній, прозвучала частина кольором акценту
            let bars = ((wave.width() / 4.0) as usize).max(8);
            let env = &b.env;
            for i in 0..bars {
                let a = if env.is_empty() { 0.3 } else { env[(i * env.len() / bars).min(env.len() - 1)] };
                let x = wave.min.x + (i as f32 + 0.5) * wave.width() / bars as f32;
                let h = (a * wave.height()).max(2.0);
                let played = (i as f32 + 0.5) / bars as f32 <= k;
                let col = if played { if b.listen_only { p.warn } else { p.accent } } else { p.text3.gamma_multiply(0.6) };
                painter.line_segment([Pos2::new(x, wave.center().y - h / 2.0), Pos2::new(x, wave.center().y + h / 2.0)], Stroke::new(2.2_f32, col));
            }
            // текст: прозвучала частина яскрава (за часом, приблизно по знаках)
            let txt = if b.spoken.is_empty() { &b.text } else { &b.spoken };
            let n = txt.chars().count();
            let cut = ((k * n as f32).round() as usize).min(n);
            let byte = txt.char_indices().nth(cut).map(|(i, _)| i).unwrap_or(txt.len());
            let mut job = LayoutJob::default();
            job.wrap.max_width = rect.width() - 16.0;
            job.wrap.max_rows = 2;
            let font = ui_font(13.0);
            job.append(&txt[..byte], 0.0, TextFormat { font_id: font.clone(), color: p.text, ..Default::default() });
            job.append(&txt[byte..], 0.0, TextFormat { font_id: font, color: p.text3, ..Default::default() });
            // довгий блок: показуємо вікно навколо поточного місця
            let g = ui.fonts(|f| f.layout_job(job));
            painter.galley(text_pos, g, p.text);
            let tag = if b.listen_only { t("spk.viz_listen") } else { t("spk.viz_mic") };
            painter.text(Pos2::new(rect.max.x - 8.0, wave.center().y), Align2::RIGHT_CENTER,
                         if waiting > 0 { format!("{tag} · +{waiting}") } else { tag.to_string() }, mono(10.5),
                         if b.listen_only { p.warn } else { p.accent });
            ui.ctx().request_repaint_after(Duration::from_millis(40));
        }
        None => {
            painter.line_segment([Pos2::new(wave.min.x, wave.center().y), Pos2::new(wave.max.x, wave.center().y)], Stroke::new(1.0_f32, p.border));
            let busy = sh.speaker.busy();
            let msg = if busy {
                // що саме зараз готується
                let st = sh.speaker.blocks.lock().unwrap().iter().rev()
                    .find(|b| matches!(b.state, State::Translating | State::Synth)).map(|b| b.state.clone());
                match st {
                    Some(State::Translating) => t("spk.viz_translating").to_string(),
                    _ => t("spk.viz_synth").to_string(),
                }
            } else {
                t("spk.viz_idle").to_string()
            };
            painter.text(text_pos, Align2::LEFT_TOP, msg, ui_font(12.5), if busy { p.text2 } else { p.text3 });
            if busy {
                // бігунець, поки голос готується
                let ph = (ui.input(|i| i.time) * 1.6).fract() as f32;
                let x = wave.min.x + ph * wave.width();
                painter.circle_filled(Pos2::new(x, wave.center().y), 3.0, p.accent);
                ui.ctx().request_repaint_after(Duration::from_millis(40));
            }
        }
    }
}

// ================================================================== плаваючий віджет
pub fn show_speak_widget(ctx: &egui::Context, shared: Arc<Shared>) {
    let builder = ViewportBuilder::default()
        .with_title("STRILA · speak")
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_resizable(false)
        .with_inner_size([420.0, 220.0]);
    ctx.show_viewport_deferred(ViewportId::from_hash_of(SPEAK_ID), builder, move |ctx, _class| {
        widget_frame(ctx, &shared);
    });
}

fn widget_frame(ctx: &egui::Context, sh: &Arc<Shared>) {
    let mut s = sh.settings.lock().unwrap().clone();
    let before = s.clone();
    {
        let c = ctx.clone();
        sh.speaker.set_on_change(Box::new(move || { c.request_repaint(); c.request_repaint_of(ViewportId::ROOT); }));
    }
    let p = Pal::new(s.dark_theme);
    let mut measured = Vec2::ZERO;
    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
        let frame = egui::Frame::new().fill(p.panel).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(16)
            .inner_margin(egui::Margin::same(14));
        let r = frame.show(ui, |ui| {
            ui.set_width(412.0);
            compose_body(ui, ctx, &p, sh, &mut s, false);
        });
        measured = r.response.rect.size();
    });
    let info = ctx.input(|i| i.viewport().clone());
    if info.inner_rect.is_some() && measured.x > 10.0 {
        let key = egui::Id::new("strila-speak-size");
        let last: Option<Vec2> = ctx.data(|d| d.get_temp(key));
        if last.map_or(true, |l| (l - measured).length() > 1.0) {
            ctx.data_mut(|d| d.insert_temp(key, measured));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(measured));
        }
    }
    if let Some(outer) = info.outer_rect {
        let monitor = info.monitor_size.unwrap_or(Vec2::new(1920.0, 1080.0));
        if s.spk_float_x < 0.0 || s.spk_float_y < 0.0 {
            s.spk_float_x = (monitor.x - measured.x - 30.0).max(0.0);
            s.spk_float_y = (monitor.y - measured.y - 90.0).max(0.0);
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(s.spk_float_x, s.spk_float_y)));
        } else if ctx.input(|i| i.pointer.any_released()) {
            s.spk_float_x = outer.min.x;
            s.spk_float_y = outer.min.y;
        } else if !ctx.input(|i| i.pointer.primary_down()) && (outer.min - Pos2::new(s.spk_float_x, s.spk_float_y)).length() > 2.0
            && ctx.cumulative_pass_nr() < 3 {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(s.spk_float_x, s.spk_float_y)));
        }
    }
    // зміни з віджета: лише ті поля, які він міняє (головне вікно могло змінити інші)
    if s.spk_floating != before.spk_floating || s.spk_headphones != before.spk_headphones || s.spk_vmic != before.spk_vmic
        || s.spk_float_x != before.spk_float_x || s.spk_float_y != before.spk_float_y {
        let mut g = sh.settings.lock().unwrap();
        g.spk_floating = s.spk_floating;
        g.spk_headphones = s.spk_headphones;
        g.spk_vmic = s.spk_vmic;
        g.spk_float_x = s.spk_float_x;
        g.spk_float_y = s.spk_float_y;
        drop(g);
        ctx.request_repaint_of(ViewportId::ROOT);
    }
}

/// Вміст картки «Написати й озвучити»: окреме вікно або частина пігулки (`embedded`).
pub fn compose_body(ui: &mut egui::Ui, ctx: &egui::Context, p: &Pal, sh: &Arc<Shared>, s: &mut Settings, embedded: bool) {
    // ---------- заголовок: ручка, назва, навушники, головне вікно, закрити
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if !embedded {
            let (hr, h) = ui.allocate_exact_size(Vec2::new(16.0, 26.0), Sense::click_and_drag());
            paint_icon(ui.painter(), Rect::from_center_size(hr.center(), Vec2::splat(16.0)), Icon::Grip, if h.hovered() { p.text } else { p.text3 });
            if h.drag_started() { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
        }
        let (tr, tresp) = ui.allocate_exact_size(Vec2::new(200.0, 26.0), Sense::click_and_drag());
        let tw = ui.painter().text(tr.left_center(), Align2::LEFT_CENTER, t("nav.speak"), semibold(14.0), p.text).width();
        ui.painter().text(Pos2::new(tr.left() + tw + 8.0, tr.center().y), Align2::LEFT_CENTER, "Ctrl Shift Y", mono(10.5), p.text3);
        if tresp.drag_started() { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, &p, Icon::Close, 26.0, false, t("spk.float_close")).clicked() {
                s.spk_floating = false;
            }
            if icon_button(ui, &p, Icon::External, 26.0, false, t("panel.open_main")).clicked() {
                ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
            }
            if icon_button(ui, &p, Icon::Headphones, 26.0, s.spk_headphones, t("spk.hear_tip")).clicked() {
                s.spk_headphones = !s.spk_headphones;
            }
            if icon_button(ui, &p, if s.spk_vmic { Icon::Mic } else { Icon::MicOff }, 26.0, s.spk_vmic, t("spk.vmic")).clicked() {
                s.spk_vmic = !s.spk_vmic;
            }
        });
    });
    ui.add_space(8.0);
    speak_viz(ui, &p, sh, 76.0);
    ui.add_space(10.0);
    // ---------- текст: Enter озвучує, Shift+Enter новий рядок
    let id = egui::Id::new("spk-float-text");
    let mut text: String = ui.data_mut(|d| d.get_temp(id).unwrap_or_default());
    let focused = ui.memory(|m| m.has_focus(id));
    let enter = focused && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    let listen_key = focused && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Enter));
    let r = ui.add(egui::TextEdit::multiline(&mut text).margin(egui::Margin::symmetric(8, 6)).id(id).hint_text(t("spk.float_ph")).desired_rows(2)
        .desired_width(f32::INFINITY).font(egui::FontId::proportional(15.0)));
    let focus_key = egui::Id::new("spk-focus-once");
    if ctx.cumulative_pass_nr() < 2 || ctx.data_mut(|d| d.remove_temp::<bool>(focus_key)).unwrap_or(false) { r.request_focus(); }
    let mut go: Option<(String, bool)> = None;
    if enter { go = Some((text.trim().to_string(), false)); }
    if listen_key { go = Some((text.trim().to_string(), true)); }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if button(ui, &p, Some(Icon::Speaker), t("spk.say"), 1, 140.0, 36.0).on_hover_text("Enter").clicked() {
            go = Some((text.trim().to_string(), false));
        }
        if button(ui, &p, Some(Icon::Headphones), t("spk.listen"), 0, 0.0, 36.0).on_hover_text(t("spk.listen_tip")).clicked() {
            go = Some((text.trim().to_string(), true));
        }
        if button(ui, &p, Some(Icon::Stop), t("spk.stop"), 0, 0.0, 36.0).clicked() {
            sh.speaker.stop();
        }
        // повтор останнього, що прозвучало
        let last = sh.speaker.blocks.lock().unwrap().iter().rev().find(|b| b.pcm.is_some() && b.state == State::Done).map(|b| b.id);
        if let Some(id) = last {
            if icon_button(ui, &p, Icon::Refresh, 36.0, false, t("spk.replay_tip")).clicked() {
                if let Ok(o) = speak_opts(sh, &s, false) { sh.speaker.replay(id, o); }
            }
        }
    });
    // ---------- швидкі фрази
    if !s.spk_quick.is_empty() {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
            for q in s.spk_quick.iter().take(10) {
                let short: String = if q.chars().count() > 28 { format!("{}…", q.chars().take(27).collect::<String>()) } else { q.clone() };
                let r = ui.add(egui::Button::new(egui::RichText::new(short).font(ui_font(12.0))).small()).on_hover_text(q);
                if r.clicked() { go = Some((q.clone(), false)); }
                if r.secondary_clicked() { go = Some((q.clone(), true)); }
            }
        });
    }
    // ---------- нещодавні: повтор без нового запиту
    let recent: Vec<(u64, String)> = {
        let b = sh.speaker.blocks.lock().unwrap();
        let mut seen = std::collections::HashSet::new();
        b.iter().rev().filter(|x| x.pcm.is_some() && x.state == State::Done && !x.listen_only)
            .filter(|x| seen.insert(x.text.clone())).take(3).map(|x| (x.id, x.text.clone())).collect()
    };
    if !recent.is_empty() {
        ui.add_space(8.0);
        hrule(ui, &p);
        ui.add_space(4.0);
        ui.label(egui::RichText::new(t("spk.recent")).font(semibold(11.5)).color(p.text3));
        for (id, txt) in recent {
            ui.horizontal(|ui| {
                let w = ui.available_width() - 40.0;
                ui.scope(|ui| {
                    ui.set_width(w);
                    ui.add(egui::Label::new(egui::RichText::new(&txt).font(ui_font(12.5)).color(p.text2)).truncate());
                });
                if icon_button(ui, &p, Icon::Refresh, 30.0, false, t("spk.replay_tip")).clicked() {
                    if let Ok(o) = speak_opts(sh, &s, false) { sh.speaker.replay(id, o); }
                }
            });
        }
    }
    if let Some((txt, listen)) = go.filter(|(x, _)| !x.is_empty()) {
        if say(sh, &s, &txt, listen) && txt == text.trim() { text.clear(); }
        r.request_focus();
    }
    ui.data_mut(|d| d.insert_temp(id, text));
}

/// Перемикач-«чіп» з іконкою й підписом (у картці «Написати й озвучити» в пігулці).
fn chip(ui: &mut egui::Ui, p: &Pal, icon: Icon, label: &str, on: bool) -> egui::Response {
    let g = ui.painter().layout_no_wrap(label.to_string(), semibold(12.0), p.text);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 32.0, 26.0), Sense::click());
    let painter = ui.painter();
    // вибраний чіп: світліший сірий з рамкою, як вкладки Linear; невибраний лише текстом
    let bg = if on { if p.dark { egui::Color32::from_rgb(0x24, 0x25, 0x2A) } else { egui::Color32::WHITE } } else if resp.hovered() { p.hover } else { egui::Color32::TRANSPARENT };
    painter.rect_filled(rect, 6.0, bg);
    if on { painter.rect_stroke(rect, 6.0, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside); }
    let fg = if on { p.text } else { p.text2 };
    paint_icon(painter, Rect::from_center_size(Pos2::new(rect.left() + 15.0, rect.center().y), Vec2::splat(13.0)), icon, fg);
    painter.galley_with_override_text_color(Pos2::new(rect.left() + 26.0, rect.center().y - g.size().y / 2.0), g, fg);
    resp
}

/// Компактна картка «Написати й озвучити» для пігулки: поле з кнопкою надсилання, куди звучить,
/// хід відтворення з хвилею, швидкі фрази й нещодавні.
pub fn compose_compact(ui: &mut egui::Ui, ctx: &egui::Context, p: &Pal, sh: &Arc<Shared>, s: &mut Settings) {
    let w = 440.0;
    ui.set_width(w);
    ui.spacing_mut().item_spacing = Vec2::new(6.0, 8.0);
    // ---------- заголовок
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(t("nav.speak")).font(semibold(13.0)).color(p.text));
        ui.label(egui::RichText::new("Ctrl Shift Y").font(mono(10.5)).color(p.text3));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, p, Icon::Close, 26.0, false, &format!("{} · Esc", t("spk.float_close"))).clicked() {
                s.spk_floating = false;
            }
        });
    });
    // ---------- поле, як у сучасних чатах: текст угорі, дії рядком унизу
    let id = egui::Id::new("spk-float-text");
    let mut text: String = ui.data_mut(|d| d.get_temp(id).unwrap_or_default());
    let focused = ui.memory(|m| m.has_focus(id));
    let enter = focused && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    let listen_key = focused && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Enter));
    let mut go: Option<(String, bool)> = None;
    if enter { go = Some((text.trim().to_string(), false)); }
    if listen_key { go = Some((text.trim().to_string(), true)); }
    let box_fr = egui::Frame::new().fill(if p.dark { egui::Color32::from_rgb(0x0E, 0x0F, 0x11) } else { p.surface }).corner_radius(8)
        .stroke(Stroke::new(1.0_f32, if focused { p.text3 } else { p.border }))
        .inner_margin(egui::Margin { left: 12, right: 8, top: 10, bottom: 8 });
    let mut edit_resp = None;
    box_fr.show(ui, |ui| {
        ui.set_width(w - 20.0);
        let r = ui.add_sized([w - 20.0, 44.0], egui::TextEdit::multiline(&mut text).margin(egui::Margin::symmetric(8, 6)).id(id).frame(false)
            .hint_text(t("spk.compact_ph")).desired_rows(2).font(egui::FontId::proportional(15.0)));
        let focus_key = egui::Id::new("spk-focus-once");
        if ctx.data_mut(|d| d.remove_temp::<bool>(focus_key)).unwrap_or(false) { r.request_focus(); }
        edit_resp = Some(r);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if chip(ui, p, if s.spk_vmic { Icon::Mic } else { Icon::MicOff }, t("spk.chip_call"), s.spk_vmic)
                .on_hover_text(t("spk.vmic")).clicked() {
                s.spk_vmic = !s.spk_vmic;
            }
            if chip(ui, p, Icon::Headphones, t("spk.chip_me"), s.spk_headphones).on_hover_text(t("spk.hear_tip")).clicked() {
                s.spk_headphones = !s.spk_headphones;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                // озвучити (головна дія)
                let empty = text.trim().is_empty();
                let (sr, sresp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
                let col = if empty { p.raised } else if sresp.hovered() { p.accent.gamma_multiply(0.85) } else { p.accent };
                ui.painter().circle_filled(sr.center(), 17.0, col);
                paint_icon(ui.painter(), Rect::from_center_size(sr.center(), Vec2::splat(15.0)), Icon::Speaker,
                           if empty { p.text3 } else { egui::Color32::WHITE });
                if sresp.on_hover_text(format!("{} · Enter", t("spk.say"))).clicked() { go = Some((text.trim().to_string(), false)); }
                // прослухати самому
                let (lr, lresp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
                if lresp.hovered() { ui.painter().circle_filled(lr.center(), 17.0, p.hover); }
                paint_icon(ui.painter(), Rect::from_center_size(lr.center(), Vec2::splat(15.0)), Icon::Headphones, p.text2);
                if lresp.on_hover_text(format!("{} · Ctrl+Enter", t("spk.listen"))).clicked() { go = Some((text.trim().to_string(), true)); }
            });
        });
    });
    // ---------- хід: хвиля відтворення або підказка
    let playing = sh.speaker.now_playing();
    let waiting = sh.speaker.waiting();
    let active = playing.is_some() || waiting > 0 || sh.speaker.busy();
    let (sr, _) = ui.allocate_exact_size(Vec2::new(w, if active { 34.0 } else { 0.0 }), Sense::hover());
    let painter = ui.painter();
    if active { match &playing {
        Some((b, k)) => {
            let wave = Rect::from_min_max(sr.min + Vec2::new(0.0, 4.0), Pos2::new(sr.max.x - 120.0, sr.max.y - 4.0));
            let bars = ((wave.width() / 4.0) as usize).max(8);
            for i in 0..bars {
                let a = if b.env.is_empty() { 0.3 } else { b.env[(i * b.env.len() / bars).min(b.env.len() - 1)] };
                let x = wave.min.x + (i as f32 + 0.5) * wave.width() / bars as f32;
                let h = (a * wave.height()).max(2.0);
                let played = (i as f32 + 0.5) / bars as f32 <= *k;
                let col = if played { if b.listen_only { p.warn } else { p.accent } } else { p.text3.gamma_multiply(0.5) };
                painter.line_segment([Pos2::new(x, wave.center().y - h / 2.0), Pos2::new(x, wave.center().y + h / 2.0)], Stroke::new(2.2_f32, col));
            }
            let fmt = |x: f32| format!("{}:{:02}", (x as u32) / 60, (x as u32) % 60);
            let where_ = if b.listen_only { t("spk.to_me") } else { t("spk.to_call") };
            painter.text(Pos2::new(sr.max.x - 112.0, sr.center().y - 8.0), Align2::LEFT_CENTER, where_, semibold(11.0),
                         if b.listen_only { p.warn } else { p.accent });
            painter.text(Pos2::new(sr.max.x - 112.0, sr.center().y + 8.0), Align2::LEFT_CENTER,
                         format!("{} / {}", fmt(k * b.dur_s), fmt(b.dur_s)), mono(11.0), p.text2);
            ctx.request_repaint_after(Duration::from_millis(40));
        }
        None if waiting > 0 || sh.speaker.busy() => {
            let tt = ui.input(|i| i.time);
            for i in 0..3 {
                let a = ((tt * 4.0 - i as f64 * 0.6).sin() * 0.5 + 0.5) as f32;
                painter.circle_filled(Pos2::new(sr.left() + 8.0 + i as f32 * 12.0, sr.center().y), 3.5, p.accent.gamma_multiply(0.3 + 0.7 * a));
            }
            painter.text(Pos2::new(sr.left() + 44.0, sr.center().y), Align2::LEFT_CENTER, t("spk.preparing"), ui_font(12.5), p.text2);
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        None => {}
    } }
    if playing.is_some() || waiting > 0 {
        // зупинка поверх рядка стану, праворуч
        let r = Rect::from_center_size(Pos2::new(sr.right() - 14.0, sr.center().y), Vec2::splat(28.0));
        let resp = ui.interact(r, egui::Id::new("spk-compact-stop"), Sense::click());
        ui.painter().circle_filled(r.center(), 14.0, if resp.hovered() { p.err.gamma_multiply(0.85) } else { p.err });
        paint_icon(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(11.0)), Icon::Stop, egui::Color32::WHITE);
        if resp.on_hover_text(t("spk.stop")).clicked() { sh.speaker.stop(); }
    }
    // ---------- швидкі відповіді та нещодавні: дві вкладки, рядки списку
    let recent: Vec<(u64, String)> = {
        let b = sh.speaker.blocks.lock().unwrap();
        let mut seen = std::collections::HashSet::new();
        b.iter().rev().filter(|x| x.pcm.is_some() && x.state == State::Done && !x.listen_only)
            .filter(|x| seen.insert(x.text.clone())).take(6).map(|x| (x.id, x.text.clone())).collect()
    };
    let tab_id = egui::Id::new("spk-compact-tab");
    let mut tab: u8 = ui.data(|d| d.get_temp(tab_id)).unwrap_or(0);
    if tab == 1 && recent.is_empty() { tab = 0; }
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        for (k, label) in [(0u8, t("spk.quick_tab")), (1u8, t("spk.recent"))] {
            if k == 1 && recent.is_empty() { continue; }
            let sel = tab == k;
            let g = ui.painter().layout_no_wrap(label.to_string(), if sel { semibold(12.0) } else { ui_font(12.0) }, p.text);
            let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x, 22.0), Sense::click());
            ui.painter().galley(Pos2::new(r.left(), r.center().y - g.size().y / 2.0), g, if sel { p.text } else if resp.hovered() { p.text2 } else { p.text3 });
            if sel { ui.painter().rect_filled(Rect::from_min_size(Pos2::new(r.left(), r.bottom() + 1.0), Vec2::new(r.width(), 2.0)), 1.0, p.text); }
            if resp.clicked() { tab = k; }
        }
        let more_id = egui::Id::new("spk-compact-more");
        let more: bool = ui.data(|d| d.get_temp(more_id)).unwrap_or(false);
        if tab == 0 && s.spk_quick.len() > 4 {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if more { t("spk.fewer") } else { t("spk.all") };
                if ui.add(egui::Label::new(egui::RichText::new(label).font(ui_font(11.5)).color(p.text3)).sense(Sense::click())).clicked() {
                    ui.data_mut(|d| d.insert_temp(more_id, !more));
                }
            });
        }
    });
    ui.data_mut(|d| d.insert_temp(tab_id, tab));
    let more: bool = ui.data(|d| d.get_temp(egui::Id::new("spk-compact-more"))).unwrap_or(false);
    let rows: Vec<(Option<u64>, String)> = if tab == 0 {
        s.spk_quick.iter().take(if more { 12 } else { 4 }).map(|q| (None, q.clone())).collect()
    } else {
        recent.iter().map(|(i, x)| (Some(*i), x.clone())).collect()
    };
    for (rid, txt) in rows {
        let (rr, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
        if resp.hovered() { ui.painter().rect_filled(rr, 8.0, p.hover); }
        let icon = if rid.is_some() { Icon::Refresh } else { Icon::Speaker };
        paint_icon(ui.painter(), Rect::from_center_size(Pos2::new(rr.left() + 14.0, rr.center().y), Vec2::splat(13.0)), icon,
                   if resp.hovered() { p.text } else { p.text3 });
        let mut job = egui::text::LayoutJob::simple_singleline(txt.clone(), ui_font(12.5), p.text2);
        job.wrap = egui::text::TextWrapping::truncate_at_width(w - 44.0);
        let g = ui.painter().layout_job(job);
        ui.painter().galley(Pos2::new(rr.left() + 32.0, rr.center().y - g.size().y / 2.0), g, if resp.hovered() { p.text } else { p.text2 });
        let resp = resp.on_hover_text(format!("{txt}\n{}", t("spk.row_tip")));
        if resp.clicked() {
            match rid {
                Some(id) => { if let Ok(o) = speak_opts(sh, s, false) { sh.speaker.replay(id, o); } }
                None => go = Some((txt.clone(), false)),
            }
        }
        if resp.secondary_clicked() && rid.is_none() { go = Some((txt.clone(), true)); }
    }
    if let Some((txt, listen)) = go.filter(|(x, _)| !x.is_empty()) {
        if say(sh, s, &txt, listen) && txt == text.trim() { text.clear(); }
        if let Some(r) = edit_resp { r.request_focus(); }
    }
    ui.data_mut(|d| d.insert_temp(id, text));
}
