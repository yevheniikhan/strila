//! Сторінка «Браузер»: завдання в окремому профілі Chrome (Colab, Gemini Notebook, AI Studio, своє).

use super::widgets::*;
use super::App;
use crate::browser::{self as br, Event};
use crate::i18n::{t, tf};
use egui::{RichText, Stroke};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

#[derive(Default)]
struct St {
    busy: bool,
    log: Vec<(String, String)>,
    result: String,
    error: String,
    cost: f64,
    /// що треба підтвердити (дія агента чи прохання до людини)
    pending: Option<String>,
    tunnel: Option<String>,
    cancel: Arc<AtomicBool>,
}

/// Рішення людини: 0 чекаємо, 1 так, 2 ні.
static DECISION: AtomicU8 = AtomicU8::new(0);

fn st() -> &'static Mutex<St> {
    static S: OnceLock<Mutex<St>> = OnceLock::new();
    S.get_or_init(Default::default)
}

const NB_FORMATS: [&str; 4] = ["Deep Dive", "Brief", "Critique", "Debate"];

impl App {
    pub(super) fn page_browser(&mut self, ui: &mut egui::Ui, p: &Pal) {
        let mut s = self.sh.settings.lock().unwrap().clone();
        hint(ui, p, t("br.about"));
        ui.add_space(6.0);
        let busy = st().lock().unwrap().busy;

        // ---------- Chrome
        egui::Frame::new().fill(p.raised).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(8).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Chrome").font(semibold(14.0)).color(p.text));
                let (chrome, running) = br::status();
                match chrome {
                    Some(path) => {
                        led(ui, if running { p.ok } else { p.text2 }, 8.0);
                        ui.label(RichText::new(if running { t("br.running") } else { t("br.ready") }).font(ui_font(12.0)).color(p.text2)).on_hover_text(path.display().to_string());
                    }
                    None => { led(ui, p.err, 8.0); ui.label(RichText::new(t("br.no_chrome")).font(ui_font(12.0)).color(p.err)); }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(ui, p, Some(Icon::External), t("br.open"), 0, 0.0, 26.0).on_hover_text(t("br.open_tip")).clicked() {
                        // запуск у фоні: Chrome стартує кілька секунд, інтерфейс не чекає
                        std::thread::spawn(|| if let Err(e) = br::launch("https://accounts.google.com/") { st().lock().unwrap().error = e; });
                    }
                });
            });
            hint(ui, p, t("br.profile_hint"));
        });
        ui.add_space(8.0);

        // ---------- завдання
        let kinds = [("colab", t("br.k_colab").to_string()), ("notebook", t("br.k_notebook").to_string()),
                     ("studio", t("br.k_studio").to_string()), ("custom", t("br.k_custom").to_string())];
        row(ui, p, t("br.task"), |ui| segmented(ui, p, &mut s.br_kind, &kinds, None));
        match s.br_kind.as_str() {
            "colab" => {
                hint(ui, p, t("br.colab_hint"));
                row(ui, p, t("br.model"), |ui| {
                    egui::ComboBox::from_id_salt("br-colab-model").width(260.0).selected_text(s.br_colab_model.clone()).show_ui(ui, |ui| {
                        for pk in crate::catalog::local_models().picks {
                            ui.selectable_value(&mut s.br_colab_model, pk.id.clone(), &pk.id);
                        }
                    });
                    ui.add(egui::TextEdit::singleline(&mut s.br_colab_model).margin(egui::Margin::symmetric(8, 5)).desired_width(ui.available_width()).font(mono(12.0)));
                });
                let tunnel = st().lock().unwrap().tunnel.clone();
                if let Some(u) = tunnel {
                    ui.horizontal(|ui| {
                        led(ui, p.ok, 8.0);
                        ui.label(RichText::new(&u).font(mono(12.0)).color(p.text));
                        if button(ui, p, Some(Icon::Plug), t("br.use_server"), 0, 0.0, 26.0).clicked() {
                            s.local_llm_url = format!("{u}/v1");
                            crate::oai::set_local_url(&s.local_llm_url);
                            super::models_page::refresh(s.local_llm_url.clone());
                            st().lock().unwrap().result = t("br.server_set").into();
                        }
                    });
                }
            }
            "notebook" => {
                hint(ui, p, t("br.nb_hint"));
                row(ui, p, t("br.sources"), |ui| ui.add(egui::TextEdit::multiline(&mut s.br_nb_sources).hint_text(t("br.sources_hint")).desired_rows(3).desired_width(ui.available_width())));
                if !s.ov_items.is_empty() && ui.small_button(t("br.from_overview")).clicked() {
                    s.br_nb_sources = s.ov_items.iter().filter(|x| x.starts_with("http")).cloned().collect::<Vec<_>>().join("\n");
                }
                let fmts: Vec<(&str, String)> = NB_FORMATS.iter().map(|f| (*f, f.to_string())).collect();
                row(ui, p, t("br.nb_format"), |ui| segmented(ui, p, &mut s.br_nb_format, &fmts, None));
                row(ui, p, t("br.nb_instr"), |ui| ui.add(egui::TextEdit::singleline(&mut s.br_nb_instructions).hint_text(t("br.nb_instr_hint")).margin(egui::Margin::symmetric(8, 5)).desired_width(ui.available_width())));
            }
            "studio" => {
                hint(ui, p, t("br.studio_hint"));
                row(ui, p, t("br.model"), |ui| ui.add(egui::TextEdit::singleline(&mut s.br_studio_model).margin(egui::Margin::symmetric(8, 5)).desired_width(ui.available_width()).font(mono(12.0))));
                row(ui, p, t("br.prompt"), |ui| ui.add(egui::TextEdit::multiline(&mut s.br_prompt).desired_rows(4).desired_width(ui.available_width())));
            }
            _ => {
                row(ui, p, t("br.start_url"), |ui| ui.add(egui::TextEdit::singleline(&mut s.br_url).hint_text("https://…").margin(egui::Margin::symmetric(8, 5)).desired_width(ui.available_width())));
                row(ui, p, t("br.goal"), |ui| ui.add(egui::TextEdit::multiline(&mut s.br_goal).hint_text(t("br.goal_hint")).desired_rows(3).desired_width(ui.available_width())));
            }
        }
        if section_header(ui, p, "br-agent", t("br.agent"), false) {
            row(ui, p, t("br.agent_model"), |ui| super::transcribe_page::model_combo(ui, p, "br-model", &mut s.br_model, "text"));
            hint(ui, p, t("br.agent_model_hint"));
            row(ui, p, t("br.steps"), |ui| slim(ui, egui::Slider::new(&mut s.br_steps, 10..=120)));
        }

        // ---------- запуск
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy && br::status().0.is_some(), egui::Button::new(RichText::new(t("br.run")).font(semibold(13.0))).min_size(egui::vec2(0.0, 30.0))).clicked() {
                self.br_start(&s, ui.ctx().clone());
            }
            if busy && button(ui, p, Some(Icon::Stop), t("models.cancel"), 0, 0.0, 28.0).clicked() {
                st().lock().unwrap().cancel.store(true, Ordering::Relaxed);
                DECISION.store(2, Ordering::Relaxed);
            }
            if busy { ui.spinner(); }
        });

        // ---------- підтвердження
        let pending = st().lock().unwrap().pending.clone();
        if let Some(q) = pending {
            egui::Frame::new().fill(p.raised).stroke(Stroke::new(1.0_f32, p.warn)).corner_radius(8).inner_margin(12).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(t("br.confirm")).font(semibold(13.0)).color(p.warn));
                ui.add(egui::Label::new(RichText::new(&q).font(ui_font(12.5)).color(p.text)).wrap());
                ui.horizontal(|ui| {
                    if button(ui, p, None, t("br.allow"), 1, 0.0, 26.0).clicked() { DECISION.store(1, Ordering::Relaxed); }
                    if button(ui, p, None, t("br.deny"), 0, 0.0, 26.0).clicked() { DECISION.store(2, Ordering::Relaxed); }
                });
            });
        }

        // ---------- журнал і результат
        let (log, result, error, cost) = { let g = st().lock().unwrap(); (g.log.clone(), g.result.clone(), g.error.clone(), g.cost) };
        if !error.is_empty() { ui.label(RichText::new(error).font(ui_font(12.0)).color(p.err)); }
        if !result.is_empty() {
            egui::Frame::new().fill(p.raised).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(8).inner_margin(12).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("br.result")).font(semibold(13.0)).color(p.text));
                    if ui.small_button(t("hints.copy")).clicked() { ui.ctx().copy_text(result.clone()); }
                });
                egui::ScrollArea::vertical().max_height(260.0).id_salt("br-res").show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&result).font(ui_font(12.5)).color(p.text)).wrap());
                });
            });
        }
        if cost > 0.0 { ui.label(RichText::new(tf("ov.cost", &[&format!("{cost:.3}")])).font(ui_font(11.5)).color(p.text2)); }
        for (a, th) in log.iter().rev().take(30) {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(a).font(mono(11.5)).color(p.text));
                if !th.is_empty() { ui.label(RichText::new(th).font(ui_font(11.5)).color(p.text2)); }
            });
        }
        if busy { ui.ctx().request_repaint_after(Duration::from_millis(300)); }
        *self.sh.settings.lock().unwrap() = s;
    }

    fn br_start(&mut self, s: &crate::config::Settings, ctx: egui::Context) {
        let key = self.sh.secrets.get(crate::secrets::GEMINI_KEY);
        if key.trim().is_empty() && !crate::oai::is_routed(&s.br_model) {
            st().lock().unwrap().error = t("hints.no_key").into();
            return;
        }
        let client = crate::genai::Client::new(&key);
        let (url, goal) = match s.br_kind.as_str() {
            "colab" => (br::COLAB_NOTEBOOK.to_string(), br::colab_goal(&s.br_colab_model)),
            "notebook" => ("https://notebooklm.google.com/".to_string(),
                           br::notebook_goal(&s.br_nb_sources.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("; "), &s.br_nb_format,
                                             crate::langs::english(&s.target_lang), &s.br_nb_instructions)),
            "studio" => ("https://aistudio.google.com/prompts/new_chat".to_string(), br::ai_studio_goal(&s.br_studio_model, &s.br_prompt)),
            _ => (if s.br_url.trim().is_empty() { "about:blank".into() } else { s.br_url.trim().to_string() }, s.br_goal.clone()),
        };
        if goal.trim().is_empty() { return; }
        let cancel = {
            let mut g = st().lock().unwrap();
            g.busy = true; g.log.clear(); g.result.clear(); g.error.clear(); g.cost = 0.0; g.pending = None;
            if s.br_kind == "colab" { g.tunnel = None; }
            g.cancel = Arc::new(AtomicBool::new(false));
            g.cancel.clone()
        };
        let (model, steps, kind) = (s.br_model.clone(), s.br_steps as usize, s.br_kind.clone());
        std::thread::Builder::new().name("browser-agent".into()).spawn(move || {
            let res = (|| -> Result<(String, f64), String> {
                let ws = br::launch("about:blank")?;
                let mut cdp = br::Cdp::connect(&ws)?;
                cdp.open(&url)?;
                cdp.downloads_to(&br::downloads_dir());
                cdp.wait_ready(Duration::from_secs(25));
                let on = |e: Event| {
                    let mut g = st().lock().unwrap();
                    match e {
                        Event::Step { n, thought, action } => g.log.push((format!("{n}. {action}"), thought)),
                        Event::NeedUser(t) | Event::Info(t) => g.log.push((format!("· {t}"), String::new())),
                        _ => {}
                    }
                    ctx.request_repaint();
                };
                let confirm = |q: &str| -> bool {
                    DECISION.store(0, Ordering::Relaxed);
                    st().lock().unwrap().pending = Some(q.to_string());
                    ctx.request_repaint();
                    let ok = loop {
                        match DECISION.load(Ordering::Relaxed) { 1 => break true, 2 => break false, _ => {} }
                        if cancel.load(Ordering::Relaxed) { break false; }
                        std::thread::sleep(Duration::from_millis(150));
                    };
                    st().lock().unwrap().pending = None;
                    ok
                };
                // Colab: щойно у виводі з'явиться адреса тунелю, завдання виконано
                let watch = |c: &mut br::Cdp| br::find_tunnel(&c.frames_text());
                let w: Option<&dyn Fn(&mut br::Cdp) -> Option<String>> = if kind == "colab" { Some(&watch) } else { None };
                let r = br::run_agent(&mut cdp, &client, &model, &goal, steps, &on, &confirm, &cancel, w);
                // агент сказав «готово», а адреса з'явилась трохи пізніше: ще хвилину дивимось у вивід
                if kind == "colab" {
                    if let Ok((ref text, cost)) = r {
                        if br::find_tunnel(text).is_none() {
                            for _ in 0..40 {
                                if cancel.load(Ordering::Relaxed) { break; }
                                if let Some(u) = br::find_tunnel(&cdp.frames_text()) { return Ok((u, cost)); }
                                std::thread::sleep(Duration::from_secs(3));
                            }
                        }
                    }
                }
                r
            })();
            let mut g = st().lock().unwrap();
            match res {
                Ok((text, cost)) => {
                    g.cost = cost;
                    if kind == "colab" { g.tunnel = br::find_tunnel(&format!("STRILA_URL={text}")).or_else(|| br::find_tunnel(&text)); }
                    g.result = text;
                }
                Err(e) => g.error = e,
            }
            g.busy = false;
            g.pending = None;
            ctx.request_repaint();
        }).ok();
    }
}
