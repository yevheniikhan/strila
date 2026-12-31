//! Сторінка «Моделі»: локальні моделі Ollama (встановлення, оновлення, видалення, призначення етапам),
//! OpenRouter (ключ, каталог, обрані моделі), а також моделі Whisper, локальні голоси й HT-Demucs.

use super::widgets::*;
use super::App;
use crate::catalog::LocalPick;
use crate::config::Settings;
use crate::i18n::{t, tf};
use crate::oai::{self, LocalModel, OrModel};
use egui::{RichText, Stroke};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

#[derive(Default)]
struct St {
    /// версія Ollama або помилка
    server: Option<Result<String, String>>,
    tags: Vec<LocalModel>,
    checked: Option<Instant>,
    checking: bool,
    /// (модель, стан, завантажено, усього)
    pull: Option<(String, String, u64, u64)>,
    cancel: Arc<AtomicBool>,
    msg: String,
    custom: String,
    task: String,
    confirm: Option<String>,
    or_key: Option<String>,
    or_info: String,
    or_busy: bool,
    or_filter: String,
    /// перевірка оновлень: моделі Ollama з новішою версією в реєстрі, застарілі пакети локальних голосів
    ollama_updates: Vec<String>,
    tts_updates: Vec<(String, Vec<String>)>,
    upd_busy: bool,
    upd_msg: String,
}

fn st() -> &'static Mutex<St> {
    static S: OnceLock<Mutex<St>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(St { task: "all".into(), ..Default::default() }))
}

/// Застарілі пакети локального голосу після перевірки оновлень.
pub(super) fn tts_updates(id: &str) -> Option<Vec<String>> {
    st().lock().unwrap().tts_updates.iter().find(|x| x.0 == id).map(|x| x.1.clone())
}

pub(super) fn clear_tts_updates(id: &str) {
    st().lock().unwrap().tts_updates.retain(|x| x.0 != id);
}

pub fn gb(bytes: u64) -> String {
    if bytes >= 1_000_000_000 { format!("{:.1} GB", bytes as f64 / 1e9) } else { format!("{:.0} MB", bytes as f64 / 1e6) }
}

/// Перевірка сервера й перелік моделей у фоні.
pub fn refresh(url: String) {
    {
        let mut g = st().lock().unwrap();
        if g.checking { return; }
        g.checking = true;
    }
    std::thread::spawn(move || {
        let ver = oai::ollama_version(&url);
        let tags = if ver.is_ok() { oai::ollama_tags(&url).unwrap_or_default() } else { vec![] };
        let mut g = st().lock().unwrap();
        g.server = Some(ver);
        g.tags = tags;
        g.checked = Some(Instant::now());
        g.checking = false;
    });
}

fn pull(url: String, name: String) {
    let cancel = {
        let mut g = st().lock().unwrap();
        if g.pull.is_some() { return; }
        g.cancel = Arc::new(AtomicBool::new(false));
        g.pull = Some((name.clone(), t("models.starting").into(), 0, 0));
        g.msg.clear();
        g.cancel.clone()
    };
    std::thread::spawn(move || {
        let n2 = name.clone();
        let r = oai::ollama_pull(&url, &name, &move |status, done, total| {
            if let Some(p) = st().lock().unwrap().pull.as_mut() {
                *p = (n2.clone(), status.to_string(), done, total);
            }
        }, &cancel);
        let msg = match r { Ok(()) => tf("models.pulled", &[&name]), Err(e) => tf("models.pull_err", &[&name, &e]) };
        { let mut g = st().lock().unwrap(); g.pull = None; g.msg = msg; }
        refresh(url);
    });
}

/// Чи встановлена рекомендована модель (Ollama додає `:latest`, коли тегу немає).
fn has(tags: &[LocalModel], id: &str) -> bool {
    let id = id.to_lowercase();
    tags.iter().any(|m| { let n = m.name.to_lowercase(); n == id || n == format!("{id}:latest") || n.strip_suffix(":latest") == Some(&id) })
}

/// Призначити модель етапам. Повертає підпис для повідомлення.
fn assign(s: &mut Settings, task: &str, name: &str) {
    let full = format!("{}{}", oai::LOCAL, name);
    match task {
        "translate" => { s.trn_translate_engine = "local".into(); s.local_llm_model = name.to_string(); }
        "edit" => s.trn_proof_model = full,
        "glossary" => s.trn_gloss_model = full,
        "summary" => s.trn_text_model = full,
        "voices" => s.trn_voice_model = full,
        "hints" => s.hints_model = full,
        _ => {}
    }
}

const TASKS: [&str; 6] = ["translate", "edit", "glossary", "summary", "voices", "hints"];

fn use_menu(ui: &mut egui::Ui, p: &Pal, s: &mut Settings, name: &str, routed: &str) {
    ui.menu_button(RichText::new(t("models.use")).font(ui_font(12.0)).color(p.accent), |ui| {
        for task in TASKS {
            // переклад іде через окремий локальний сервер, тож для OpenRouter його немає
            if task == "translate" && routed.starts_with(oai::OPENROUTER) { continue; }
            if ui.button(t(&format!("models.task.{task}"))).clicked() {
                if routed.starts_with(oai::OPENROUTER) {
                    match task {
                        "edit" => s.trn_proof_model = routed.into(),
                        "glossary" => s.trn_gloss_model = routed.into(),
                        "summary" => s.trn_text_model = routed.into(),
                        "voices" => s.trn_voice_model = routed.into(),
                        "hints" => s.hints_model = routed.into(),
                        _ => {}
                    }
                } else {
                    assign(s, task, name);
                }
                st().lock().unwrap().msg = tf("models.assigned", &[&name, &t(&format!("models.task.{task}"))]);
                ui.close_menu();
            }
        }
    });
}

fn card(ui: &mut egui::Ui, p: &Pal, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().fill(p.raised).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(8).inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

/// Які етапи зараз беруть цю модель (підпис під назвою).
fn used_by(s: &Settings, name: &str) -> Vec<String> {
    let full = format!("{}{}", oai::LOCAL, name);
    let mut v = vec![];
    if s.trn_translate_engine == "local" && s.local_llm_model == name { v.push(t("models.task.translate").to_string()); }
    for (m, k) in [(&s.trn_proof_model, "edit"), (&s.trn_gloss_model, "glossary"), (&s.trn_text_model, "summary"), (&s.trn_voice_model, "voices"), (&s.hints_model, "hints")] {
        if *m == full || *m == name { v.push(t(&format!("models.task.{k}")).to_string()); }
    }
    v
}

impl App {
    pub(super) fn page_models(&mut self, ui: &mut egui::Ui, p: &Pal) {
        let mut s = self.sh.settings.lock().unwrap().clone();
        hint(ui, p, t("models.about"));
        ui.add_space(8.0);
        if section_header(ui, p, "models-mode", t("wm.h"), true) {
            self.work_mode_rows(ui, p, &mut s);
            ui.add_space(8.0);
        }
        self.models_update_check(ui, p, &s);
        ui.add_space(8.0);
        self.models_ollama(ui, p, &mut s);
        ui.add_space(10.0);
        self.models_openrouter(ui, p, &mut s);
        ui.add_space(10.0);
        card(ui, p, |ui| {
            ui.label(RichText::new("DeepL").font(semibold(14.5)).color(p.text));
            hint(ui, p, t("pl.deepl_about"));
            self.deepl_key_rows(ui, p);
        });
        ui.add_space(10.0);
        if section_header(ui, p, "models-whisper", t("models.asr_h"), true) {
            hint(ui, p, t("models.asr_about"));
        }
        self.trn_whisper(ui, p, &mut s);
        if section_header(ui, p, "models-tinyasr", "Telegram TinyASR", true) {
            self.tinyasr_manager(ui, p, &mut s);
            ui.add_space(8.0);
        }
        if section_header(ui, p, "models-parakeet", "NVIDIA Parakeet", true) {
            let vars: Vec<(&str, String)> = crate::parakeet::VARIANTS.iter().map(|v| (v.key, v.name.to_string())).collect();
            row(ui, p, t("pk.variant"), |ui| segmented(ui, p, &mut s.parakeet_variant, &vars, None));
            crate::parakeet::set_variant(&s.parakeet_variant);
            self.parakeet_manager(ui, p);
            ui.add_space(8.0);
        }
        if section_header(ui, p, "models-voices", t("models.voices_h"), false) {
            self.local_tts_installer(ui, p, &mut s);
        }
        self.trn_tools(ui, p);
        *self.sh.settings.lock().unwrap() = s;
    }

    /// Одна кнопка перевіряє оновлення всіх встановлених моделей: Ollama, Whisper, локальних голосів.
    fn models_update_check(&mut self, ui: &mut egui::Ui, p: &Pal, s: &Settings) {
        let busy = st().lock().unwrap().upd_busy;
        row(ui, p, "", |ui| {
            if ui.add_enabled(!busy, egui::Button::new(RichText::new(t("models.check_all")).font(ui_font(12.5)))).clicked() {
                st().lock().unwrap().upd_busy = true;
                let url = s.local_llm_url.clone();
                let wh = self.wh_catalog.clone();
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let mut found = 0usize;
                    let tags = oai::ollama_tags(&url).unwrap_or_default();
                    let mut ollama = vec![];
                    for m in &tags {
                        if let Ok(d) = oai::ollama_remote_digest(&m.name) {
                            if !m.digest.is_empty() && d != m.digest { ollama.push(m.name.clone()); }
                        }
                    }
                    found += ollama.len();
                    let cat = crate::whisper::catalog();
                    if let Ok(remote) = &cat {
                        for l in crate::whisper::installed() {
                            if remote.iter().any(|r| r.name == l.name && crate::whisper::has_update(&l, r)) { found += 1; }
                        }
                    }
                    *wh.lock().unwrap() = Some(cat);
                    let mut tts = vec![];
                    for e in crate::localtts::ENGINES {
                        if let Ok(v) = crate::localtts::outdated(e.id) {
                            if !v.is_empty() { found += 1; tts.push((e.id.to_string(), v)); }
                        }
                    }
                    found += crate::tinyasr::installed().iter().filter(|p| crate::tinyasr::outdated(p)).count();
                    if crate::parakeet::outdated() { found += 1; }
                    let mut g = st().lock().unwrap();
                    g.ollama_updates = ollama;
                    g.tts_updates = tts;
                    g.upd_msg = if found == 0 { t("models.all_fresh").to_string() } else { tf("models.found_updates", &[&found]) };
                    g.upd_busy = false;
                    ctx.request_repaint();
                });
            }
            if busy { ui.spinner(); }
            let msg = st().lock().unwrap().upd_msg.clone();
            if !msg.is_empty() { ui.label(RichText::new(msg).font(ui_font(12.0)).color(p.text2)); }
        });
    }

    fn models_ollama(&mut self, ui: &mut egui::Ui, p: &Pal, s: &mut Settings) {
        let url = if s.local_llm_url.trim().is_empty() { "http://localhost:11434/v1".to_string() } else { s.local_llm_url.trim().to_string() };
        {
            let g = st().lock().unwrap();
            let stale = g.checked.map(|c| c.elapsed().as_secs() > 30).unwrap_or(true);
            drop(g);
            if stale { refresh(url.clone()); }
        }
        let uk = crate::i18n::lang() != crate::i18n::Lang::En;
        card(ui, p, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Ollama").font(semibold(14.5)).color(p.text));
                let g = st().lock().unwrap();
                match &g.server {
                    Some(Ok(v)) => { led(ui, p.ok, 8.0); ui.label(RichText::new(tf("models.running", &[v])).font(ui_font(12.0)).color(p.text2)); }
                    Some(Err(_)) => { led(ui, p.err, 8.0); ui.label(RichText::new(t("models.not_running")).font(ui_font(12.0)).color(p.err)); }
                    None => { ui.spinner(); }
                }
                drop(g);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, p, Icon::Refresh, 26.0, false, t("models.refresh")).clicked() {
                        st().lock().unwrap().checked = None;
                    }
                });
            });
            row(ui, p, t("vt.server"), |ui| ui.add(egui::TextEdit::singleline(&mut s.local_llm_url).margin(egui::Margin::symmetric(8, 5)).desired_width(ui.available_width()).font(mono(12.0))));
            if matches!(st().lock().unwrap().server, Some(Err(_))) {
                hint(ui, p, t("models.install_ollama"));
                ui.hyperlink_to(RichText::new("ollama.com/download").font(ui_font(12.0)), "https://ollama.com/download");
            }
            // хід завантаження
            let pull_state = st().lock().unwrap().pull.clone();
            if let Some((name, status, done, total)) = pull_state {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    let frac = if total > 0 { done as f32 / total as f32 } else { 0.0 };
                    let txt = if total > 0 { format!("{name}: {status} · {} / {}", gb(done), gb(total)) } else { format!("{name}: {status}") };
                    ui.add(egui::ProgressBar::new(frac).desired_width((ui.available_width() - 110.0).max(80.0)).text(RichText::new(txt).font(ui_font(11.5))));
                    if button(ui, p, Some(Icon::Stop), t("models.cancel"), 0, 0.0, 24.0).clicked() {
                        st().lock().unwrap().cancel.store(true, Ordering::Relaxed);
                    }
                });
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            }
            let msg = st().lock().unwrap().msg.clone();
            if !msg.is_empty() { ui.label(RichText::new(msg).font(ui_font(12.0)).color(p.text2)); }

            // встановлені
            let tags = st().lock().unwrap().tags.clone();
            ui.add_space(8.0);
            ui.label(caps(&tf("models.installed", &[&tags.len()]), p));
            if tags.is_empty() {
                ui.label(RichText::new(t("models.none")).font(ui_font(12.0)).color(p.text2));
            }
            let busy = st().lock().unwrap().pull.is_some();
            for m in &tags {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&m.name).font(mono(12.5)).color(p.text));
                        let meta = [m.params.as_str(), m.quant.as_str(), &gb(m.size), m.modified.as_str()].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
                        let used = used_by(s, &m.name);
                        let line = if used.is_empty() { meta } else { format!("{meta} · {}", tf("models.used_by", &[&used.join(", ")])) };
                        ui.label(RichText::new(line).font(ui_font(11.0)).color(p.text2));
                        if st().lock().unwrap().ollama_updates.contains(&m.name) {
                            ui.label(RichText::new(t("models.has_update")).font(ui_font(11.0)).color(p.ok));
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let confirm = st().lock().unwrap().confirm.clone();
                        if confirm.as_deref() == Some(m.name.as_str()) {
                            if button(ui, p, None, t("models.delete_yes"), 2, 0.0, 24.0).clicked() {
                                let (u, n) = (url.clone(), m.name.clone());
                                st().lock().unwrap().confirm = None;
                                std::thread::spawn(move || {
                                    let r = oai::ollama_delete(&u, &n);
                                    st().lock().unwrap().msg = match r { Ok(()) => tf("models.deleted", &[&n]), Err(e) => e };
                                    refresh(u);
                                });
                            }
                            if button(ui, p, None, t("models.keep"), 0, 0.0, 24.0).clicked() { st().lock().unwrap().confirm = None; }
                        } else {
                            if icon_button(ui, p, Icon::Close, 24.0, false, t("models.delete")).clicked() {
                                st().lock().unwrap().confirm = Some(m.name.clone());
                            }
                            if ui.add_enabled(!busy, egui::Button::new(RichText::new(t("models.update")).font(ui_font(12.0)))).on_hover_text(t("models.update_tip")).clicked() {
                                pull(url.clone(), m.name.clone());
                            }
                            use_menu(ui, p, s, &m.name, &m.name);
                        }
                    });
                });
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let mut g = st().lock().unwrap();
                ui.add(egui::TextEdit::singleline(&mut g.custom).hint_text(t("models.custom_hint")).margin(egui::Margin::symmetric(8, 5)).desired_width((ui.available_width() - 130.0).max(120.0)).font(mono(12.0)));
                let name = g.custom.trim().to_string();
                drop(g);
                if ui.add_enabled(!busy && !name.is_empty(), egui::Button::new(RichText::new(t("models.pull")).font(ui_font(12.0)))).clicked() {
                    pull(url.clone(), name);
                }
            });

            // рекомендовані
            ui.add_space(12.0);
            ui.label(caps(t("models.recommended"), p));
            let mut task = st().lock().unwrap().task.clone();
            let opts: Vec<(&str, String)> = std::iter::once(("all", t("models.task.all").to_string()))
                .chain(["translate", "edit", "glossary", "summary", "hints"].iter().map(|k| (*k, t(&format!("models.task.{k}")).to_string()))).collect();
            if segmented(ui, p, &mut task, &opts, None) { st().lock().unwrap().task = task.clone(); }
            let picks: Vec<LocalPick> = crate::catalog::local_models().picks;
            for pk in picks.iter().filter(|x| task == "all" || x.tasks.iter().any(|t| *t == task)) {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&pk.id).font(mono(12.5)).color(p.text));
                            if !pk.vendor.is_empty() { ui.label(RichText::new(&pk.vendor).font(ui_font(11.0)).color(p.text2)); }
                            if pk.size_gb > 0.0 { ui.label(RichText::new(format!("{:.1} GB", pk.size_gb)).font(ui_font(11.0)).color(p.text2)); }
                        });
                        let note = if uk { &pk.note_uk } else { &pk.note_en };
                        ui.add(egui::Label::new(RichText::new(note).font(ui_font(11.5)).color(p.text2)).wrap());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if has(&tags, &pk.id) {
                            ui.label(RichText::new(t("models.have")).font(ui_font(12.0)).color(p.ok));
                        } else if ui.add_enabled(!busy, egui::Button::new(RichText::new(t("models.install")).font(ui_font(12.0)))).clicked() {
                            pull(url.clone(), pk.id.clone());
                        }
                    });
                });
            }
        });
    }

    fn models_openrouter(&mut self, ui: &mut egui::Ui, p: &Pal, s: &mut Settings) {
        {
            let mut g = st().lock().unwrap();
            if g.or_key.is_none() { g.or_key = Some(self.sh.secrets.get(crate::secrets::OPENROUTER_KEY)); }
        }
        card(ui, p, |ui| {
            ui.label(RichText::new("OpenRouter").font(semibold(14.5)).color(p.text));
            hint(ui, p, t("or.about"));
            row(ui, p, t("or.key"), |ui| {
                let mut g = st().lock().unwrap();
                let key = g.or_key.get_or_insert_with(String::new);
                ui.add(egui::TextEdit::singleline(key).password(true).hint_text("sk-or-…").margin(egui::Margin::symmetric(8, 5)).desired_width(ui.available_width()).font(mono(12.0)));
            });
            ui.horizontal(|ui| {
                let busy = st().lock().unwrap().or_busy;
                if ui.add_enabled(!busy, egui::Button::new(RichText::new(t("or.save_check")).font(ui_font(12.0)))).clicked() {
                    let key = st().lock().unwrap().or_key.clone().unwrap_or_default();
                    self.sh.secrets.set(crate::secrets::OPENROUTER_KEY, &key);
                    oai::set_openrouter_key(&key);
                    st().lock().unwrap().or_busy = true;
                    std::thread::spawn(move || {
                        let info = if key.trim().is_empty() { t("or.no_key").to_string() } else {
                            match oai::openrouter_key_info(&key) {
                                Ok((Some(left), used)) => tf("or.key_ok", &[&format!("{left:.2}"), &format!("{used:.2}")]),
                                Ok((None, used)) => tf("or.key_ok_nolimit", &[&format!("{used:.2}")]),
                                Err(e) => tf("or.key_bad", &[&e]),
                            }
                        };
                        let mut g = st().lock().unwrap();
                        g.or_info = info;
                        g.or_busy = false;
                    });
                }
                if ui.add_enabled(!busy, egui::Button::new(RichText::new(t("or.load")).font(ui_font(12.0)))).clicked() {
                    st().lock().unwrap().or_busy = true;
                    std::thread::spawn(move || {
                        let r = oai::refresh_openrouter_models();
                        let mut g = st().lock().unwrap();
                        g.or_info = match r { Ok(n) => tf("or.loaded", &[&n]), Err(e) => e };
                        g.or_busy = false;
                    });
                }
                if busy { ui.spinner(); }
                ui.hyperlink_to(RichText::new(t("or.get_key")).font(ui_font(12.0)), "https://openrouter.ai/keys");
            });
            let info = st().lock().unwrap().or_info.clone();
            if !info.is_empty() { ui.label(RichText::new(info).font(ui_font(12.0)).color(p.text2)); }

            // обрані
            ui.add_space(6.0);
            ui.label(caps(t("or.favs"), p));
            let mut rm = None;
            for (i, id) in s.openrouter_favs.clone().iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(id).font(mono(12.0)).color(p.text));
                    if let Some((a, b)) = oai::openrouter_price(id) {
                        ui.label(RichText::new(format!("USD {a:.2}/{b:.2}")).font(ui_font(11.0)).color(p.text2));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, p, Icon::Close, 22.0, false, t("or.unfav")).clicked() { rm = Some(i); }
                        use_menu(ui, p, s, id, &format!("{}{}", oai::OPENROUTER, id));
                    });
                });
            }
            if let Some(i) = rm { s.openrouter_favs.remove(i); }
            // пошук у каталозі
            let models: Vec<OrModel> = oai::openrouter_models();
            if !models.is_empty() {
                ui.add_space(6.0);
                let filter = {
                    let mut g = st().lock().unwrap();
                    ui.add(egui::TextEdit::singleline(&mut g.or_filter).hint_text(t("or.search")).margin(egui::Margin::symmetric(8, 5)).desired_width(ui.available_width()).font(ui_font(12.5)));
                    g.or_filter.trim().to_lowercase()
                };
                if !filter.is_empty() {
                    for m in models.iter().filter(|m| m.id.to_lowercase().contains(&filter) || m.name.to_lowercase().contains(&filter)).take(25) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&m.id).font(mono(11.5)).color(p.text)).on_hover_text(&m.name);
                            let price = if m.price == (0.0, 0.0) { t("or.free").to_string() } else { format!("USD {:.2}/{:.2}", m.price.0, m.price.1) };
                            ui.label(RichText::new(format!("{price} · {}k", m.context / 1000)).font(ui_font(11.0)).color(p.text2));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let fav = s.openrouter_favs.contains(&m.id);
                                if !fav && ui.button(RichText::new(t("or.fav")).font(ui_font(11.5))).clicked() {
                                    s.openrouter_favs.push(m.id.clone());
                                }
                            });
                        });
                    }
                }
            }
        });
    }
}
