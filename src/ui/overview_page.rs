//! Сторінка «Огляди»: матеріали → сценарій за шаблоном → озвучення голосами ролей.

use super::widgets::*;
use super::App;
use crate::i18n::{t, tf};
use crate::overview::{self as ov, Script, Source};
use egui::{RichText, Stroke};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Default)]
struct St {
    busy: bool,
    stage: String,
    frac: f32,
    log: Vec<String>,
    error: String,
    sources: Vec<Source>,
    script: Option<Script>,
    dir: Option<PathBuf>,
    audio: Option<PathBuf>,
    cost: f64,
    cancel: Arc<AtomicBool>,
    new_item: String,
}

fn st() -> &'static Mutex<St> {
    static S: OnceLock<Mutex<St>> = OnceLock::new();
    S.get_or_init(Default::default)
}

fn set_stage(stage: &str, frac: f32) {
    let mut g = st().lock().unwrap();
    g.stage = stage.to_string();
    g.frac = frac;
}

impl App {
    pub(super) fn page_overview(&mut self, ui: &mut egui::Ui, p: &Pal) {
        let mut s = self.sh.settings.lock().unwrap().clone();
        let uk = crate::i18n::lang() != crate::i18n::Lang::En;
        hint(ui, p, t("ov.about"));
        ui.add_space(8.0);
        let busy = st().lock().unwrap().busy;

        // ---------- матеріали
        if section_header(ui, p, "ov-src", t("ov.sources"), true) {
            let mut rm = None;
            for (i, it) in s.ov_items.iter().enumerate() {
                ui.horizontal(|ui| {
                    let icon = if it.starts_with("http") { Icon::External } else { Icon::Document };
                    let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                    paint_icon(ui.painter(), r, icon, p.text2);
                    ui.label(RichText::new(it).font(ui_font(12.0)).color(p.text)).on_hover_text(it);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, p, Icon::Close, 22.0, false, t("ov.remove")).clicked() { rm = Some(i); }
                    });
                });
            }
            if let Some(i) = rm { s.ov_items.remove(i); }
            if s.ov_items.is_empty() { hint(ui, p, t("ov.empty")); }
            ui.horizontal(|ui| {
                let mut g = st().lock().unwrap();
                let r = ui.add(egui::TextEdit::singleline(&mut g.new_item).hint_text(t("ov.url_hint")).margin(egui::Margin::symmetric(8, 5))
                    .desired_width((ui.available_width() - 110.0).max(120.0)).font(ui_font(12.5)));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (button(ui, p, Some(Icon::Plus), t("ov.add"), 0, 0.0, 26.0).clicked() || enter) && !g.new_item.trim().is_empty() {
                    for part in g.new_item.split_whitespace() { s.ov_items.push(part.to_string()); }
                    g.new_item.clear();
                }
            });
            ui.horizontal(|ui| {
                if button(ui, p, Some(Icon::Document), t("ov.add_files"), 0, 0.0, 26.0).clicked() {
                    if let Some(fs) = rfd::FileDialog::new().add_filter("PDF, EPUB, DOCX, PPTX, TXT, MD, HTML", &["pdf", "epub", "docx", "pptx", "odt", "txt", "md", "html", "htm", "xlsx"]).pick_files() {
                        s.ov_items.extend(fs.into_iter().map(|f| f.display().to_string()));
                    }
                }
                if button(ui, p, Some(Icon::Folder), t("ov.add_folder"), 0, 0.0, 26.0).clicked() {
                    if let Some(d) = rfd::FileDialog::new().pick_folder() { s.ov_items.push(d.display().to_string()); }
                }
            });
            row(ui, p, t("ov.news_window"), |ui| slim(ui, egui::Slider::new(&mut s.ov_hours, 0..=168).suffix(" h")));
            row(ui, p, t("ov.per_feed"), |ui| slim(ui, egui::Slider::new(&mut s.ov_per_feed, 3..=30)));
            hint(ui, p, t("ov.feeds_hint"));
        }

        // ---------- формат
        if section_header(ui, p, "ov-fmt", t("ov.format"), true) {
            let avail = ui.available_width();
            let cols = ((avail + 8.0) / 230.0).floor().clamp(1.0, 3.0) as usize;
            let w = ((avail - 8.0 * (cols as f32 - 1.0)) / cols as f32 - 1.0).floor();
            for chunk in ov::TEMPLATES.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for tp in chunk {
                        let sel = s.ov_template == tp.id;
                        let fr = egui::Frame::new().fill(if sel { p.accent.gamma_multiply(0.18) } else { p.raised })
                            .stroke(Stroke::new(1.0_f32, if sel { p.accent } else { p.border })).corner_radius(8).inner_margin(10);
                        let r = fr.show(ui, |ui| ui.vertical(|ui| {
                            ui.set_width(w - 20.0);
                            ui.set_min_height(58.0);
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.label(RichText::new(if uk { tp.uk } else { tp.en }).font(semibold(13.0)).color(p.text));
                            ui.add(egui::Label::new(RichText::new(if uk { tp.about_uk } else { tp.about_en }).font(ui_font(11.5)).color(p.text2)).wrap());
                        }));
                        if r.response.interact(egui::Sense::click()).clicked() {
                            s.ov_template = tp.id.to_string();
                            s.ov_minutes = tp.minutes;
                        }
                    }
                });
                ui.add_space(8.0);
            }
            row(ui, p, t("ov.minutes"), |ui| slim(ui, egui::Slider::new(&mut s.ov_minutes, 2..=40).suffix(" min")));
            let tones: Vec<(&str, String)> = ov::TONES.iter().map(|(k, u, _)| (*k, if uk { u.to_string() } else { k.to_string() })).collect();
            row(ui, p, t("ov.tone"), |ui| segmented(ui, p, &mut s.ov_tone, &tones, None));
            row(ui, p, t("ov.audience"), |ui| ui.add(egui::TextEdit::singleline(&mut s.ov_audience).hint_text(t("ov.audience_hint")).margin(egui::Margin::symmetric(8, 5)).desired_width(ui.available_width())));
            row(ui, p, t("ov.focus"), |ui| ui.add(egui::TextEdit::singleline(&mut s.ov_focus).hint_text(t("ov.focus_hint")).margin(egui::Margin::symmetric(8, 5)).desired_width(ui.available_width())));
            row(ui, p, t("ov.lang"), |ui| super::lang_combo_opt(ui, "ov-lang", &mut s.ov_lang, Some(("", t("ov.lang_target")))));
        }

        // ---------- моделі й голоси
        if section_header(ui, p, "ov-voice", t("ov.models"), false) {
            row(ui, p, t("ov.text_model"), |ui| super::transcribe_page::model_combo(ui, p, "ov-model", &mut s.ov_model, "text"));
            row(ui, p, "", |ui| switch(ui, &mut s.ov_search, t("ov.search")));
            let eng = [("gemini", "Gemini TTS".to_string()), ("local", t("vt.local_server").to_string())];
            row(ui, p, t("ov.voice_engine"), |ui| segmented(ui, p, &mut s.ov_voice_engine, &eng, None));
            let tp = ov::template(&s.ov_template);
            if s.ov_voice_engine == "gemini" {
                row(ui, p, t("trn.tts_model"), |ui| super::transcribe_page::model_combo(ui, p, "ov-tts", &mut s.trn_tts_model, "tts"));
            }
            while s.ov_voices.len() < 3 { s.ov_voices.push(String::new()); }
            for (k, role) in tp.roles.iter().enumerate() {
                let cur = if s.ov_voices[k].is_empty() { role.voice.to_string() } else { s.ov_voices[k].clone() };
                row(ui, p, if uk { role.uk } else { role.en }, |ui| {
                    if s.ov_voice_engine == "gemini" {
                        egui::ComboBox::from_id_salt(("ov-v", k)).width(160.0).selected_text(cur.clone()).show_ui(ui, |ui| {
                            for v in crate::catalog::voices() { ui.selectable_value(&mut s.ov_voices[k], v.clone(), v); }
                        });
                    } else {
                        ui.add(egui::TextEdit::singleline(&mut s.ov_voices[k]).hint_text(s.local_tts_voice.clone()).margin(egui::Margin::symmetric(8, 5)).desired_width(200.0));
                    }
                });
            }
        }

        // ---------- запуск
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let can = !busy && !s.ov_items.is_empty();
            if ui.add_enabled(can, egui::Button::new(RichText::new(t("ov.make")).font(semibold(13.0))).min_size(egui::vec2(0.0, 30.0))).clicked() {
                self.ov_start(&s, true, ui.ctx().clone());
            }
            if ui.add_enabled(can, egui::Button::new(RichText::new(t("ov.script_only")).font(ui_font(12.5))).min_size(egui::vec2(0.0, 30.0))).clicked() {
                self.ov_start(&s, false, ui.ctx().clone());
            }
            let has_script = st().lock().unwrap().script.is_some();
            if ui.add_enabled(!busy && has_script, egui::Button::new(RichText::new(t("ov.revoice")).font(ui_font(12.5))).min_size(egui::vec2(0.0, 30.0))).clicked() {
                self.ov_revoice(&s, ui.ctx().clone());
            }
            if busy && button(ui, p, Some(Icon::Stop), t("models.cancel"), 0, 0.0, 28.0).clicked() {
                st().lock().unwrap().cancel.store(true, Ordering::Relaxed);
            }
        });
        {
            let g = st().lock().unwrap();
            if g.busy {
                ui.add(egui::ProgressBar::new(g.frac).text(RichText::new(&g.stage).font(ui_font(11.5))));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            }
            if !g.error.is_empty() { ui.label(RichText::new(&g.error).font(ui_font(12.0)).color(p.err)); }
            for l in g.log.iter().rev().take(4).rev() { ui.label(RichText::new(l).font(ui_font(11.5)).color(p.text2)); }
            if g.cost > 0.0 { ui.label(RichText::new(tf("ov.cost", &[&format!("{:.3}", g.cost)])).font(ui_font(11.5)).color(p.text2)); }
        }

        // ---------- результат
        let (script, dir, audio) = { let g = st().lock().unwrap(); (g.script.clone(), g.dir.clone(), g.audio.clone()) };
        if let Some(sc) = script {
            ui.add_space(10.0);
            egui::Frame::new().fill(p.raised).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(8).inner_margin(14).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(&sc.title).font(semibold(15.0)).color(p.text));
                ui.add(egui::Label::new(RichText::new(&sc.summary).font(ui_font(12.0)).color(p.text2)).wrap());
                ui.horizontal(|ui| {
                    if let Some(a) = &audio {
                        if button(ui, p, Some(Icon::Play), t("ov.listen"), 0, 0.0, 26.0).clicked() { let _ = open::that(a); }
                    }
                    if let Some(d) = &dir {
                        if button(ui, p, Some(Icon::Folder), t("ov.open_folder"), 0, 0.0, 26.0).clicked() { let _ = open::that(d); }
                    }
                });
                ui.add_space(6.0);
                let tp = ov::template(&s.ov_template);
                egui::ScrollArea::vertical().max_height(360.0).id_salt("ov-script").show(ui, |ui| {
                    let mut edited: Option<(usize, String)> = None;
                    for (i, l) in sc.lines.iter().enumerate() {
                        let name = tp.roles.iter().find(|r| r.key == l.speaker).map(|r| if uk { r.uk } else { r.en }).unwrap_or(&l.speaker);
                        ui.horizontal_top(|ui| {
                            ui.add_sized([110.0, 18.0], egui::Label::new(RichText::new(name).font(semibold(12.0)).color(p.accent)));
                            let mut txt = l.text.clone();
                            let r = ui.add(egui::TextEdit::multiline(&mut txt).frame(false).desired_rows(1).desired_width(ui.available_width()).font(ui_font(12.5)));
                            if r.changed() { edited = Some((i, txt)); }
                        });
                    }
                    if let Some((i, txt)) = edited {
                        if let Some(sc) = st().lock().unwrap().script.as_mut() { sc.lines[i].text = txt; }
                    }
                });
                hint(ui, p, t("ov.edit_hint"));
            });
        }
        *self.sh.settings.lock().unwrap() = s;
    }

    fn ov_plan(s: &crate::config::Settings) -> ov::Plan {
        let lang_code = if s.ov_lang.is_empty() { s.target_lang.clone() } else { s.ov_lang.clone() };
        let tone = ov::TONES.iter().find(|x| x.0 == s.ov_tone).map(|x| x.2).unwrap_or(ov::TONES[0].2).to_string();
        ov::Plan { template: s.ov_template.clone(), minutes: s.ov_minutes, lang: crate::langs::english(&lang_code).to_string(), tone,
                   audience: s.ov_audience.clone(), focus: s.ov_focus.clone(), model: s.ov_model.clone(), search: s.ov_search }
    }

    fn ov_voice_opts(s: &crate::config::Settings) -> ov::VoiceOpts {
        let tp = ov::template(&s.ov_template);
        let voices = tp.roles.iter().enumerate().map(|(k, r)| {
            let v = s.ov_voices.get(k).cloned().unwrap_or_default();
            let v = if v.is_empty() { if s.ov_voice_engine == "local" { s.local_tts_voice.clone() } else { r.voice.to_string() } } else { v };
            (r.key.to_string(), v)
        }).collect();
        ov::VoiceOpts { engine: s.ov_voice_engine.clone(), tts_model: s.trn_tts_model.clone(), local_url: s.local_tts_url.clone(),
                        local_model: s.local_tts_model.clone(), voices }
    }

    fn ov_client(&self, s: &crate::config::Settings) -> Result<crate::genai::Client, String> {
        let key = self.sh.secrets.get(crate::secrets::GEMINI_KEY);
        let needs = !crate::oai::is_routed(&s.ov_model) || s.ov_voice_engine == "gemini";
        if key.trim().is_empty() && needs { return Err(t("hints.no_key").into()); }
        Ok(crate::genai::Client::new(&key))
    }

    fn ov_start(&mut self, s: &crate::config::Settings, with_voice: bool, ctx: egui::Context) {
        let client = match self.ov_client(s) {
            Ok(c) => c,
            Err(e) => { st().lock().unwrap().error = e; return; }
        };
        let cancel = {
            let mut g = st().lock().unwrap();
            g.busy = true; g.error.clear(); g.log.clear(); g.script = None; g.audio = None; g.dir = None; g.cost = 0.0;
            g.cancel = Arc::new(AtomicBool::new(false));
            g.cancel.clone()
        };
        let (items, hours, per_feed) = (s.ov_items.clone(), s.ov_hours, s.ov_per_feed as usize);
        let plan = Self::ov_plan(s);
        let vo = Self::ov_voice_opts(s);
        let base = PathBuf::from(&s.output_dir).join(t("ov.folder"));
        let uk = crate::i18n::lang() != crate::i18n::Lang::En;
        std::thread::Builder::new().name("overview".into()).spawn(move || {
            let log = |m: String| { st().lock().unwrap().log.push(m); };
            set_stage(t("ov.st_gather"), 0.02);
            let sources = ov::gather(&items, hours, per_feed, &log, &cancel);
            let res = (|| -> Result<(), String> {
                if sources.is_empty() { return Err(t("ov.no_text").into()); }
                log(tf("ov.gathered", &[&sources.len(), &sources.iter().map(|x| x.text.chars().count()).sum::<usize>()]));
                st().lock().unwrap().sources = sources.clone();
                let script = ov::write_script(&client, &plan, &sources, &|stage, f| { set_stage(stage, f * if with_voice { 0.5 } else { 1.0 }); ctx.request_repaint(); }, &cancel)?;
                let tp = ov::template(&plan.template);
                let dir = ov::out_dir(&base, &script.title);
                ov::save(&dir, &script, &ov::to_markdown(&script, tp, &sources, uk), &sources)?;
                {
                    let mut g = st().lock().unwrap();
                    g.cost += script.cost;
                    g.script = Some(script.clone());
                    g.dir = Some(dir.clone());
                }
                if with_voice {
                    set_stage(t("ov.st_voice"), 0.5);
                    let a = ov::voice(&client, &vo, tp, &script, &dir, &|f| { set_stage(t("ov.st_voice"), 0.5 + 0.5 * f); ctx.request_repaint(); }, &cancel)?;
                    st().lock().unwrap().audio = Some(a);
                }
                Ok(())
            })();
            let mut g = st().lock().unwrap();
            if let Err(e) = res { g.error = e; }
            g.busy = false;
            ctx.request_repaint();
        }).ok();
    }

    fn ov_revoice(&mut self, s: &crate::config::Settings, ctx: egui::Context) {
        let client = match self.ov_client(s) { Ok(c) => c, Err(e) => { st().lock().unwrap().error = e; return; } };
        let (script, dir, sources) = { let g = st().lock().unwrap(); (g.script.clone(), g.dir.clone(), g.sources.clone()) };
        let (Some(script), Some(dir)) = (script, dir) else { return };
        let cancel = {
            let mut g = st().lock().unwrap();
            g.busy = true; g.error.clear();
            g.cancel = Arc::new(AtomicBool::new(false));
            g.cancel.clone()
        };
        let vo = Self::ov_voice_opts(s);
        let tpl = s.ov_template.clone();
        let uk = crate::i18n::lang() != crate::i18n::Lang::En;
        std::thread::spawn(move || {
            let tp = ov::template(&tpl);
            let _ = ov::save(&dir, &script, &ov::to_markdown(&script, tp, &sources, uk), &sources);
            set_stage(t("ov.st_voice"), 0.0);
            let r = ov::voice(&client, &vo, tp, &script, &dir, &|f| { set_stage(t("ov.st_voice"), f); ctx.request_repaint(); }, &cancel);
            let mut g = st().lock().unwrap();
            match r { Ok(a) => g.audio = Some(a), Err(e) => g.error = e }
            g.busy = false;
            ctx.request_repaint();
        });
    }
}
