//! Спільні рядки етапів для всіх режимів: режим роботи (онлайн чи офлайн), розпізнавання, переклад.
//! Однакові назви й однакові варіанти всюди, щоб той самий вибір не виглядав по-різному в різних місцях.
use super::widgets::*;
use super::{App, Page};
use crate::config::Settings;
use crate::i18n::{t, tf};
use egui::RichText;
use std::sync::Mutex;

#[derive(Default)]
struct DeeplSt {
    key: Option<String>,
    info: String,
    busy: bool,
}

fn deepl_st() -> &'static Mutex<DeeplSt> {
    static S: std::sync::OnceLock<Mutex<DeeplSt>> = std::sync::OnceLock::new();
    S.get_or_init(|| Mutex::new(DeeplSt::default()))
}

/// Варіанти живого розпізнавання: ті самі в субтитрах і нарадах.
pub fn live_asr_options(with_off: bool) -> Vec<(&'static str, String)> {
    let mut v = vec![
        ("gemini", "Gemini".to_string()),
        ("tinyasr", "TinyASR".to_string()),
        ("whisper", "Whisper".to_string()),
    ];
    if with_off { v.push(("off", t("pl.off").to_string())); }
    v
}

/// Підказка під вибором розпізнавання: де працює і чи все встановлено.
pub fn live_asr_hint(engine: &str) -> String {
    match engine {
        "gemini" => t("pl.asr_gemini").to_string(),
        "tinyasr" if crate::tinyasr::installed().is_empty() => t("ta.no_model").to_string(),
        "tinyasr" => t("pl.asr_tinyasr").to_string(),
        "whisper" if crate::whisper::installed().is_empty() => t("whisper.none_installed").to_string(),
        "whisper" => t("pl.asr_whisper").to_string(),
        _ => t("pl.asr_off").to_string(),
    }
}

/// Коротка назва режиму роботи.
pub fn mode_label(key: &str) -> &'static str {
    match key {
        "online_quality" => t("wm.online_quality"),
        "online_cheap" => t("wm.online_cheap"),
        "offline_gpu" => t("wm.offline_gpu"),
        "offline_cpu" => t("wm.offline_cpu"),
        _ => t("wm.custom"),
    }
}

impl App {
    fn has_deepl(&self) -> bool {
        !self.sh.secrets.get(crate::secrets::DEEPL_KEY).trim().is_empty()
    }

    /// Режим роботи: чотири варіанти, що заповнюють усі етапи. Позначає, якщо щось змінено вручну,
    /// і перелічує, чого бракує для офлайн-режиму.
    pub(super) fn work_mode_rows(&mut self, ui: &mut egui::Ui, p: &Pal, s: &mut Settings) {
        let deepl = self.has_deepl();
        let opts: Vec<(&str, String)> = crate::presets::MODES.iter().map(|m| (m.key, mode_label(m.key).to_string())).collect();
        let mut cur = s.work_mode.clone();
        row(ui, p, t("wm.h"), |ui| {
            if segmented(ui, p, &mut cur, &opts, None) {
                crate::presets::apply(s, &cur, deepl);
            }
        });
        let custom = !crate::presets::matches(s, &s.work_mode, deepl);
        let mut line = t(match s.work_mode.as_str() {
            "online_quality" => "wm.online_quality_tip",
            "online_cheap" => "wm.online_cheap_tip",
            "offline_gpu" => "wm.offline_gpu_tip",
            _ => "wm.offline_cpu_tip",
        }).to_string();
        if s.work_mode == "offline_gpu" && !crate::presets::has_gpu() {
            line.push(' ');
            line.push_str(t("wm.no_gpu"));
        }
        hint(ui, p, &line);
        if custom {
            row(ui, p, "", |ui| {
                ui.label(RichText::new(t("wm.custom_note")).font(ui_font(12.0)).color(p.warn));
                if ui.button(RichText::new(t("wm.reset_to")).font(ui_font(12.0))).clicked() {
                    let k = s.work_mode.clone();
                    crate::presets::apply(s, &k, deepl);
                }
            });
        }
        let missing = crate::presets::missing(s);
        if !missing.is_empty() {
            row(ui, p, "", |ui| {
                ui.label(RichText::new(tf("wm.missing", &[&missing.join(", ")])).font(ui_font(12.0)).color(p.warn));
                if ui.button(RichText::new(t("wm.install")).font(ui_font(12.0))).clicked() {
                    self.go(Some(Page::Models));
                }
            });
        }
    }

    /// Переклад тексту: постачальник і його модель. Однаковий блок для субтитрів, підказок і файлів.
    pub(super) fn mt_rows(&mut self, ui: &mut egui::Ui, p: &Pal, s: &mut Settings) {
        let provs: Vec<(&str, String)> = crate::mt::PROVIDERS.iter().map(|(k, n)| {
            (*k, if *k == "local" { t("pl.local_llm").to_string() } else { n.to_string() })
        }).collect();
        row(ui, p, t("pl.mt_provider"), |ui| segmented(ui, p, &mut s.mt_provider, &provs, None));
        match s.mt_provider.as_str() {
            "deepl" => {
                let key = self.sh.secrets.get(crate::secrets::DEEPL_KEY);
                let plan = if key.trim().is_empty() { t("mt.deepl_no_key") } else if crate::mt::is_free_key(&key) { t("pl.deepl_free") } else { t("pl.deepl_pro") };
                row(ui, p, t("pl.plan"), |ui| {
                    ui.label(RichText::new(plan).font(ui_font(12.5)).color(if key.trim().is_empty() { p.warn } else { p.text2 }));
                });
                self.deepl_key_rows(ui, p);
            }
            "gemini" => {
                row(ui, p, t("vt.model"), |ui| super::transcribe_page::model_combo(ui, p, "mt-gemini", &mut s.mt_gemini_model, "text"));
            }
            "local" => {
                let have = crate::oai::installed_local();
                let picks: Vec<String> = crate::catalog::local_models().picks.iter()
                    .filter(|x| x.tasks.iter().any(|t| t == "translate")).map(|x| x.id.clone()).collect();
                if s.mt_local_model.is_empty() { s.mt_local_model = s.local_llm_model.clone(); }
                row(ui, p, t("vt.model"), |ui| {
                    egui::ComboBox::from_id_salt("mt-local").width(ui.available_width().min(320.0)).selected_text(s.mt_local_model.clone()).show_ui(ui, |ui| {
                        let mut names: Vec<String> = have.clone();
                        for pk in &picks { if !names.contains(pk) { names.push(pk.clone()); } }
                        for n in names {
                            let mark = if have.contains(&n) { " ✓" } else { "" };
                            ui.selectable_value(&mut s.mt_local_model, n.clone(), format!("{n}{mark}"));
                        }
                    });
                });
                if !s.mt_local_model.is_empty() && !have.iter().any(|h| h == &s.mt_local_model) {
                    row(ui, p, "", |ui| {
                        ui.label(RichText::new(t("pl.not_installed")).font(ui_font(12.0)).color(p.warn));
                        if ui.button(RichText::new(t("wm.install")).font(ui_font(12.0))).clicked() { self.go(Some(Page::Models)); }
                    });
                }
            }
            _ => {
                let favs = s.openrouter_favs.clone();
                row(ui, p, t("vt.model"), |ui| {
                    egui::ComboBox::from_id_salt("mt-or").width(ui.available_width().min(320.0)).selected_text(s.mt_or_model.clone()).show_ui(ui, |ui| {
                        for f in &favs { ui.selectable_value(&mut s.mt_or_model, f.clone(), f); }
                    });
                });
                if favs.is_empty() { hint(ui, p, t("pl.or_favs")); }
            }
        }
    }

    /// Ключ DeepL (Free закінчується на «:fx») з перевіркою використаних символів.
    pub(super) fn deepl_key_rows(&mut self, ui: &mut egui::Ui, p: &Pal) {
        {
            let mut g = deepl_st().lock().unwrap();
            if g.key.is_none() { g.key = Some(self.sh.secrets.get(crate::secrets::DEEPL_KEY)); }
        }
        row(ui, p, t("pl.deepl_key"), |ui| {
            let mut g = deepl_st().lock().unwrap();
            let key = g.key.get_or_insert_with(String::new);
            ui.add(egui::TextEdit::singleline(key).password(true).hint_text("…:fx").margin(egui::Margin::symmetric(8, 5))
                .desired_width(ui.available_width()).font(mono(12.0)));
        });
        row(ui, p, "", |ui| {
            let busy = deepl_st().lock().unwrap().busy;
            if ui.add_enabled(!busy, egui::Button::new(RichText::new(t("or.save_check")).font(ui_font(12.0)))).clicked() {
                let key = deepl_st().lock().unwrap().key.clone().unwrap_or_default();
                self.sh.secrets.set(crate::secrets::DEEPL_KEY, key.trim());
                deepl_st().lock().unwrap().busy = true;
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let info = match crate::mt::deepl_usage(&key) {
                        Ok((used, 0)) => tf("pl.deepl_usage_nolimit", &[&used]),
                        Ok((used, limit)) => tf("pl.deepl_usage", &[&used, &limit]),
                        Err(e) => e,
                    };
                    let mut g = deepl_st().lock().unwrap();
                    g.info = info;
                    g.busy = false;
                    ctx.request_repaint();
                });
            }
            if busy { ui.spinner(); }
            ui.hyperlink_to(RichText::new(t("pl.deepl_get")).font(ui_font(12.0)), "https://www.deepl.com/pro-api");
        });
        let info = deepl_st().lock().unwrap().info.clone();
        if !info.is_empty() { hint(ui, p, &info); }
    }

    /// Субтитри: розпізнавання, мова мовлення, переклад. Один блок для сторінки режиму й меню у верхній панелі.
    pub(super) fn caption_pipeline(&mut self, ui: &mut egui::Ui, p: &Pal, s: &mut Settings) {
        row(ui, p, t("pl.asr"), |ui| segmented(ui, p, &mut s.cap_engine, &live_asr_options(false), None));
        hint(ui, p, &live_asr_hint(&s.cap_engine));
        row(ui, p, t("pl.speech_lang"), |ui| super::lang_combo_opt(ui, "pl-cap-lang", &mut s.cap_lang, Some(("auto", t("cap.auto")))));
        // вичитка необов'язкова: без неї рядки з'являються одразу
        let mut proof = s.overlay_mode == "reviewed";
        row(ui, p, t("pl.proofread"), |ui| switch(ui, &mut proof, t("pl.proofread_on")));
        if proof != (s.overlay_mode == "reviewed") {
            s.overlay_mode = if proof { "reviewed".into() } else { "live".into() };
        }
        if proof {
            row(ui, p, t("vt.model"), |ui| super::transcribe_page::model_combo(ui, p, "pl-rev-model", &mut s.rev_model, "text"));
            hint(ui, p, t("pl.proofread_hint"));
        }
        row(ui, p, t("pl.translate"), |ui| switch(ui, &mut s.cap_translate, t("pl.translate_on")));
        if s.cap_translate {
            row(ui, p, t("pl.target"), |ui| super::lang_combo(ui, "pl-cap-target", &mut s.cap_target));
            self.mt_rows(ui, p, s);
            row(ui, p, "", |ui| switch(ui, &mut s.cap_show_original, t("pl.show_original")));
        }
    }

    /// Коротко про рушії вибраного режиму для кнопки у верхній панелі.
    pub(super) fn engine_chip_label(s: &Settings, mode: &str) -> String {
        let asr = |e: &str| match e { "tinyasr" => "TinyASR", "whisper" => "Whisper", "off" => "—", _ => "Gemini" };
        match mode {
            "captions" => {
                let src = if s.cap_lang == "auto" { "auto".to_string() } else { s.cap_lang.to_uppercase() };
                if s.cap_translate {
                    let prov = crate::mt::PROVIDERS.iter().find(|x| x.0 == s.mt_provider).map(|x| x.1).unwrap_or("");
                    format!("{} · {src} → {} · {prov}", asr(&s.cap_engine), s.cap_target.to_uppercase())
                } else {
                    format!("{} · {src}", asr(&s.cap_engine))
                }
            }
            "meeting" => asr(&s.meet_live).to_string(),
            _ => "Gemini Live".to_string(),
        }
    }

    /// Вміст меню рушіїв у верхній панелі: режим роботи і етапи вибраного режиму.
    pub(super) fn engine_menu(&mut self, ui: &mut egui::Ui, p: &Pal, mode: &str) {
        let mut s = self.sh.settings.lock().unwrap().clone();
        ui.set_min_width(460.0);
        self.work_mode_rows(ui, p, &mut s);
        ui.separator();
        match mode {
            "captions" => self.caption_pipeline(ui, p, &mut s),
            "meeting" => {
                row(ui, p, t("pl.asr"), |ui| segmented(ui, p, &mut s.meet_live, &live_asr_options(true), None));
                hint(ui, p, &live_asr_hint(&s.meet_live));
            }
            _ => {
                hint(ui, p, t(if crate::presets::is_offline(&s) { "pl.live_online_only_off" } else { "pl.live_online_only" }));
            }
        }
        *self.sh.settings.lock().unwrap() = s;
    }
}
