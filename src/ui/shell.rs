//! Оболонка головного вікна 0.9: бічна панель з розділами, сторінки в центрі, пошук команд (Ctrl+K).
use super::widgets::*;
use super::{App, Page};
use crate::i18n::{self, set_lang, t, tf};
use egui::{Color32, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};

/// Сторінки, що відкриваються в центрі замість транскрипту; решта (налаштування) висувається праворуч.
pub(super) const MAIN_PAGES: [(Page, Icon, &str); 9] = [
    (Page::Transcribe, Icon::Tone, "nav.transcribe"),
    (Page::Overview, Icon::Wave, "nav.overview"),
    (Page::Browser, Icon::External, "nav.browser"),
    (Page::Scenarios, Icon::Flow, "nav.scenarios"),
    (Page::Glossaries, Icon::Book, "nav.glossaries"),
    (Page::Hints, Icon::Search, "nav.hints"),
    (Page::Duplex, Icon::Duplex, "nav.duplex"),
    (Page::Speak, Icon::Keyboard, "nav.speak"),
    (Page::Dialogue, Icon::Document, "nav.dialogue"),
];
pub(super) const SETTINGS_PAGES: [(Page, Icon, &str); 6] = [
    (Page::Connection, Icon::Key, "nav.connection"),
    (Page::Models, Icon::Plug, "nav.models"),
    (Page::Audio, Icon::Mic, "nav.audio"),
    (Page::Subtitles, Icon::Subtitles, "nav.subtitles"),
    (Page::Session, Icon::Clock, "nav.sessions"),
    (Page::Log, Icon::List, "nav.log"),
];

pub(super) fn is_main(page: Page) -> bool {
    MAIN_PAGES.iter().any(|(p, _, _)| *p == page)
}

/// Стан вікна пошуку команд.
#[derive(Default)]
pub(super) struct Palette {
    pub open: bool,
    pub query: String,
    pub sel: usize,
    pub focus: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Cmd {
    Run, Swap, Pause, Voice, MicReply, Captions, Meeting, Overlay, Panel, SpeakWidget, Pill, PillCaption, Theme, Live,
    Open(Page), NewDialogue, OpenFolder, Section(Page, &'static str),
}

/// Розділи налаштувань для пошуку (Ctrl+K): сторінка, id розділу, ключ назви.
const SECTIONS: &[(Page, &str, &str)] = &[
    (Page::Connection, "conn-method", "conn.method"), (Page::Connection, "conn-key", "conn.gemini_key"),
    (Page::Connection, "conn-model", "conn.model"), (Page::Connection, "conn-instr", "instr.title"),
    (Page::Connection, "conn-mcp", "mcp.title"),
    (Page::Audio, "aud-src", "aud.source"), (Page::Audio, "aud-pass", "pass.title"), (Page::Audio, "aud-out", "aud.voice"),
    (Page::Audio, "aud-rev", "aud.reverse"), (Page::Audio, "aud-vmic", "vmic.title"), (Page::Audio, "aud-eco", "aud.economy"),
    (Page::Subtitles, "sub-mode", "sm.h"), (Page::Subtitles, "sub-style", "sub.style"), (Page::Subtitles, "sub-text", "sub.text"),
    (Page::Subtitles, "sub-fx", "sub.effects"), (Page::Subtitles, "sub-src", "sub.source"), (Page::Subtitles, "sub-win", "sub.window"),
    (Page::Subtitles, "sub-mqtt", "mq.title"), (Page::Subtitles, "sub-mqtt2", "mq.title2"),
    (Page::Session, "ses-long", "ses.long"), (Page::Session, "ses-timer", "tmr.title"), (Page::Session, "ses-price", "ses.prices"),
    (Page::Transcribe, "trn-src", "trn.h_source"), (Page::Transcribe, "trn-asr", "trn.h_asr"), (Page::Transcribe, "trn-dub", "trn.h_dub"),
    (Page::Transcribe, "trn-gloss", "trn.h_glossary"), (Page::Transcribe, "trn-meet", "meet.h"), (Page::Transcribe, "trn-cap", "cap.h"),
    (Page::Transcribe, "trn-whisper", "whisper.h"), (Page::Transcribe, "vt-models", "cat.h"), (Page::Transcribe, "trn-maint", "upd.h"),
    (Page::Speak, "spk-opts", "spk.opts"),
];

impl App {
    /// Перехід до сторінки: робочі відкриваються в центрі, налаштування висуваються праворуч.
    pub(super) fn go(&mut self, page: Option<Page>) {
        match page {
            None => { self.main_page = None; }
            Some(pg) if is_main(pg) => { self.main_page = Some(pg); }
            Some(pg) => { self.insp = if self.insp == Some(pg) { None } else { Some(pg) }; }
        }
    }

    // ================================================================ бічна панель
    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui, p: &Pal) {
        let running = !self.sh.active_job().is_empty();
        let s = self.sh.settings.lock().unwrap().clone();
        ui.spacing_mut().item_spacing.y = 2.0;
        // верхній рядок: логотип і назва; за порожнє місце вікно перетягується
        let head = Rect::from_min_size(ui.max_rect().min, Vec2::new(ui.max_rect().width(), 46.0));
        let frameless = !self.native_titlebar;
        if frameless {
            let drag = ui.interact(head, egui::Id::new("win-drag-side"), Sense::click_and_drag());
            if drag.drag_started() { ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag); }
            if drag.double_clicked() { toggle_maximized(ui.ctx()); }
        }
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            // на macOS тут рідні кнопки вікна; на Windows і Linux кнопки праворуч угорі (див. caption_buttons)
            if frameless && cfg!(target_os = "macos") {
                ui.add_space(62.0);
            }
            let (r, _) = ui.allocate_exact_size(Vec2::new(16.0, 16.0), Sense::hover());
            paint_logo(ui.painter(), r, p.text);
            ui.label(RichText::new(crate::config::APP_NAME).font(strong(13.5)).color(p.text)).on_hover_text(crate::config::APP_FULL_NAME);
            ui.label(RichText::new(crate::config::version_label()).font(ui_font(11.5)).color(p.text3));
        });
        ui.add_space(14.0);
        // пошук і команди: рядок як пункт меню, без рамки
        if nav_item(ui, p, Icon::Search, t("nav.search"), "Ctrl K", false).clicked() { self.open_palette(); }
        ui.add_space(6.0);
        // старт / стоп вибраного режиму: сіра кнопка з рамкою, колір лише в крапці запису
        {
            let job = self.sh.active_job();
            let mode_key = match job { "" => s.live_mode.clone(), "translate" if s.parallel_reverse => "duplex".into(), j => j.to_string() };
            let label = if running { t("nav.stop_live").to_string() } else { format!("{} · {}", t("btn.start"), t(&format!("mode.{mode_key}"))) };
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
            let painter = ui.painter();
            painter.rect(rect, R, if resp.hovered() { p.hover } else { p.raised }, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
            let dot = Pos2::new(rect.left() + 15.0, rect.center().y);
            if running {
                painter.rect_filled(Rect::from_center_size(dot, Vec2::splat(8.0)), 2.0, p.err);
            } else {
                painter.circle_filled(dot, 4.0, p.err);
            }
            let mut job_l = egui::text::LayoutJob::simple_singleline(label, semibold(13.0), p.text);
            job_l.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 60.0);
            let g = painter.layout_job(job_l);
            painter.galley(Pos2::new(rect.left() + 30.0, rect.center().y - g.size().y / 2.0), g, p.text);
            painter.text(Pos2::new(rect.right() - 10.0, rect.center().y), egui::Align2::RIGHT_CENTER, "F9", ui_font(11.5), p.text3);
            if resp.on_hover_text(t(&format!("mode.{mode_key}_tip"))).clicked() {
                self.save();
                self.sh.toggle_selected();
            }
        }
        ui.add_space(10.0);
        let live_active = self.main_page.is_none();
        let live_hint = "";
        if nav_item(ui, p, Icon::Wave, t("nav.live"), live_hint, live_active).clicked() { self.go(None); }
        for (pg, icon, key) in MAIN_PAGES {
            if nav_item(ui, p, icon, t(key), "", self.main_page == Some(pg)).clicked() { self.go(Some(pg)); }
        }
        nav_group(ui, p, t("nav.group_settings"));
        for (pg, icon, key) in SETTINGS_PAGES {
            if nav_item(ui, p, icon, t(key), "", self.insp == Some(pg)).clicked() { self.go(Some(pg)); }
        }
        // низ: картка локального голосу, перемикачі вигляду
        let bottom_h = 116.0;
        let free = ui.available_height() - bottom_h;
        if free > 0.0 { ui.add_space(free); }
        {
            let engine = s.local_tts_engine.clone();
            let (state, col) = match crate::localtts::running() {
                Some(id) => (tf("nav.lv_running", &[&id]), p.ok),
                None if crate::localtts::installed(&engine) => (tf("nav.lv_installed", &[&engine]), p.text2),
                None => (t("nav.lv_off").to_string(), p.text3),
            };
            // стан локального голосу: тихий рядок з крапкою, без картки
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
            let painter = ui.painter();
            if resp.hovered() { painter.rect_filled(rect, R, p.hover); }
            painter.text(Pos2::new(rect.left() + 8.0, rect.top() + 14.0), egui::Align2::LEFT_CENTER, t("nav.local_voice"), semibold(12.5), p.text2);
            painter.circle_filled(Pos2::new(rect.left() + 11.0, rect.bottom() - 13.0), 3.0, col);
            let mut job = egui::text::LayoutJob::simple_singleline(state, ui_font(11.5), p.text3);
            job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 30.0);
            let g = painter.layout_job(job);
            painter.galley(Pos2::new(rect.left() + 20.0, rect.bottom() - 13.0 - g.size().y / 2.0), g, p.text3);
            if resp.on_hover_text(t("nav.local_voice_tip")).clicked() { self.go(Some(Page::Transcribe)); }
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if icon_button(ui, p, Icon::Contrast, 32.0, false, t("theme.dark")).clicked() {
                let mut g = self.sh.settings.lock().unwrap();
                g.dark_theme = !g.dark_theme;
            }
            if icon_button(ui, p, Icon::Pill, 32.0, s.pill_enabled, t("nav.pill")).clicked() {
                let mut g = self.sh.settings.lock().unwrap();
                g.pill_enabled = !g.pill_enabled;
            }
            if icon_button(ui, p, Icon::Panel, 32.0, s.spk_floating, &format!("{} · Ctrl+Shift+Y", t("spk.float_toggle"))).clicked() {
                let mut g = self.sh.settings.lock().unwrap();
                g.spk_floating = !g.spk_floating;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(6.0);
                for (code, lbl) in [("uk", "UA"), ("en", "EN")] {
                    let on = i18n::lang() == i18n::lang_from_code(code);
                    let r = ui.add(egui::Label::new(RichText::new(lbl).font(semibold(11.0)).color(if on { p.text } else { p.text3 }))
                        .sense(Sense::click())).on_hover_text(t("ui.lang"));
                    if r.clicked() {
                        set_lang(i18n::lang_from_code(code));
                        self.sh.settings.lock().unwrap().ui_lang = code.into();
                    }
                    ui.add_space(6.0);
                }
            });
        });
        ui.add_space(10.0);
    }

    /// Робоча сторінка в центрі: заголовок і вміст по центру обмеженої ширини.
    pub(super) fn main_page_view(&mut self, ui: &mut egui::Ui, p: &Pal, page: Page) {
        let title = MAIN_PAGES.iter().find(|(pg, _, _)| *pg == page).map(|(_, _, k)| t(k)).unwrap_or("");
        egui::ScrollArea::vertical().id_salt(("main", page as u8)).auto_shrink([false, false]).show(ui, |ui| {
            let w = ui.available_width();
            // полотно сценаріїв і таблиця глосаріїв займають усю ширину
            let wide = matches!(page, Page::Scenarios | Page::Glossaries);
            let col = if wide { w } else { w.clamp(320.0, 860.0) };
            let side = ((w - col) / 2.0).max(0.0);
            ui.horizontal(|ui| {
                ui.add_space(side + 28.0);
                ui.vertical(|ui| {
                    ui.set_width((col - 56.0).max(280.0));
                    ui.add_space(22.0);
                    ui.label(RichText::new(title).font(strong(20.0)).color(p.text));
                    ui.add_space(6.0);
                    match page {
                        Page::Transcribe => self.page_transcribe(ui, p),
                        Page::Duplex => self.page_duplex(ui, p),
                        Page::Speak => self.page_speak(ui, p),
                        Page::Dialogue => self.page_dialogue(ui, p),
                        Page::Scenarios => self.page_scenarios(ui, p),
                        Page::Glossaries => self.page_glossaries(ui, p),
                        Page::Hints => self.page_hints(ui, p),
                        Page::Overview => self.page_overview(ui, p),
                        Page::Browser => self.page_browser(ui, p),
                        _ => {}
                    }
                    if detail_footer(ui, p) {
                        let mut g = self.sh.settings.lock().unwrap();
                        g.ui_simple = !g.ui_simple;
                    }
                    ui.add_space(28.0);
                });
            });
        });
    }

    // ================================================================ пошук команд
    pub(super) fn open_palette(&mut self) {
        self.palette = Palette { open: true, focus: true, ..Default::default() };
    }

    fn commands(&self) -> Vec<(&'static str, String, &'static str, Cmd)> {
        let s = self.sh.settings.lock().unwrap().clone();
        let running = self.sh.is_running();
        let on_off = |b: bool| if b { t("cmd.hide") } else { t("cmd.show") };
        let mut v: Vec<(&'static str, String, &'static str, Cmd)> = vec![
            ("cmd.k_action", if running { t("nav.stop_live").to_string() } else { t("nav.start_live").to_string() }, "F9", Cmd::Run),
            ("cmd.k_action", t("cmd.swap").to_string(), "F8", Cmd::Swap),
            ("cmd.k_action", t("tog.pause").to_string(), "F10", Cmd::Pause),
            ("cmd.k_action", t("tog.voice").to_string(), "F11", Cmd::Voice),
            ("cmd.k_action", t("tog.mic").to_string(), "F7", Cmd::MicReply),
            ("cmd.k_action", t("tog.captions").to_string(), "Ctrl Shift C", Cmd::Captions),
            ("cmd.k_action", t("tog.meeting").to_string(), "Ctrl Shift R", Cmd::Meeting),
            ("cmd.k_action", t("dlg.new").to_string(), "", Cmd::NewDialogue),
            ("cmd.k_action", t("dlg.folder").to_string(), "", Cmd::OpenFolder),
            ("cmd.k_view", format!("{}: {}", t("tog.subtitles"), on_off(s.overlay_enabled)), "Ctrl L", Cmd::Overlay),
            ("cmd.k_view", format!("{}: {}", t("tog.panel"), on_off(s.floating_enabled)), "", Cmd::Panel),
            ("cmd.k_view", format!("{}: {}", t("nav.speak"), on_off(s.spk_floating)), "Ctrl Shift Y", Cmd::SpeakWidget),
            ("cmd.k_view", format!("{}: {}", t("nav.pill"), on_off(s.pill_enabled)), "", Cmd::Pill),
            ("cmd.k_view", format!("{}: {}", t("pill.caption"), on_off(s.pill_caption)), "", Cmd::PillCaption),
            ("cmd.k_view", t("theme.dark").to_string(), "", Cmd::Theme),
            ("cmd.k_page", t("nav.live").to_string(), "", Cmd::Live),
        ];
        for (pg, _, key) in MAIN_PAGES.iter().chain(SETTINGS_PAGES.iter()) {
            v.push(("cmd.k_page", t(key).to_string(), "", Cmd::Open(*pg)));
        }
        v.push(("cmd.k_page", t("nav.local_voice").to_string(), "", Cmd::Open(Page::Transcribe)));
        for (pg, id, key) in SECTIONS {
            let page_name = MAIN_PAGES.iter().chain(SETTINGS_PAGES.iter()).find(|x| x.0 == *pg).map(|x| t(x.2)).unwrap_or("");
            v.push(("cmd.k_setting", format!("{page_name} › {}", t(key)), "", Cmd::Section(*pg, id)));
        }
        v
    }

    fn run_cmd(&mut self, ctx: &egui::Context, c: Cmd) {
        match c {
            Cmd::Section(pg, id) => {
                // розкрити розділ (і показати розширений вигляд, якщо розділ із тонких налаштувань)
                if ADVANCED.contains(&id) { self.sh.settings.lock().unwrap().ui_simple = false; }
                ctx.data_mut(|d| d.insert_persisted(egui::Id::new(("sec", id)), true));
                if is_main(pg) { self.go(Some(pg)); } else { self.insp = Some(pg); }
            }
            Cmd::Run => { self.save(); self.sh.toggle_selected(); }
            Cmd::Swap => self.sh.toggle_direction(),
            Cmd::Pause => self.sh.toggle_pause(),
            Cmd::Voice => self.sh.toggle_voice(),
            Cmd::MicReply => self.sh.toggle_mic_reply(),
            Cmd::Captions => { self.save(); self.sh.toggle_captions(); }
            Cmd::Meeting => { self.save(); self.sh.toggle_meeting(); }
            Cmd::NewDialogue => self.new_dialogue(),
            Cmd::OpenFolder => {
                let path = self.sh.dialogue.lock().unwrap().folder.clone()
                    .unwrap_or_else(|| self.sh.settings.lock().unwrap().output_dir.clone().into());
                let _ = std::fs::create_dir_all(&path);
                let _ = open::that(path);
            }
            Cmd::Overlay | Cmd::Panel | Cmd::SpeakWidget | Cmd::Pill | Cmd::PillCaption | Cmd::Theme => {
                let mut g = self.sh.settings.lock().unwrap();
                let f = match c {
                    Cmd::Overlay => &mut g.overlay_enabled,
                    Cmd::Panel => &mut g.floating_enabled,
                    Cmd::SpeakWidget => &mut g.spk_floating,
                    Cmd::Pill => &mut g.pill_enabled,
                    Cmd::PillCaption => &mut g.pill_caption,
                    _ => &mut g.dark_theme,
                };
                *f = !*f;
            }
            Cmd::Live => self.go(None),
            Cmd::Open(pg) => {
                if is_main(pg) { self.go(Some(pg)); } else { self.insp = Some(pg); }
            }
        }
    }

    pub(super) fn palette_ui(&mut self, ctx: &egui::Context, p: &Pal) {
        if !self.palette.open {
            return;
        }
        let q = self.palette.query.to_lowercase();
        let all = self.commands();
        let list: Vec<_> = all.into_iter().filter(|(k, name, _, _)| {
            q.trim().is_empty() || q.split_whitespace().all(|w| name.to_lowercase().contains(w) || t(k).to_lowercase().contains(w))
        }).collect();
        if self.palette.sel >= list.len() { self.palette.sel = list.len().saturating_sub(1); }
        let (up, down, enter) = ctx.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::Enter)));
        if down && !list.is_empty() { self.palette.sel = (self.palette.sel + 1) % list.len(); }
        if up && !list.is_empty() { self.palette.sel = (self.palette.sel + list.len() - 1) % list.len(); }
        let mut run: Option<Cmd> = if enter { list.get(self.palette.sel).map(|x| x.3) } else { None };
        let screen = ctx.screen_rect();
        let width = 600.0_f32.min(screen.width() - 40.0);
        let modal = egui::Modal::new(egui::Id::new("cmd_palette"))
            .backdrop_color(Color32::from_black_alpha(if p.dark { 110 } else { 40 }))
            .frame(egui::Frame::new().fill(if p.dark { Color32::from_rgb(0x16, 0x17, 0x1A) } else { p.panel }).corner_radius(10).stroke(Stroke::new(1.0_f32, p.border))
                .inner_margin(Margin::same(6)).shadow(egui::Shadow { offset: [0, 16], blur: 40, spread: 0, color: Color32::from_black_alpha(if p.dark { 150 } else { 40 }) }))
            .area(egui::Modal::default_area(egui::Id::new("cmd_palette_area"))
                .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, (screen.height() * 0.14).max(40.0))))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(30.0, 36.0), Sense::hover());
                    paint_icon(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(16.0)), Icon::Search, p.text3);
                    let te = egui::TextEdit::singleline(&mut self.palette.query).margin(egui::Margin::symmetric(8, 5)).frame(false).hint_text(t("cmd.hint"))
                        .font(ui_font(15.0)).desired_width(f32::INFINITY);
                    let r = ui.add(te);
                    if self.palette.focus { r.request_focus(); self.palette.focus = false; }
                    if r.changed() { self.palette.sel = 0; }
                });
                hrule(ui, p);
                ui.add_space(4.0);
                egui::ScrollArea::vertical().max_height((screen.height() * 0.55).clamp(160.0, 420.0)).auto_shrink([false, true]).show(ui, |ui| {
                    if list.is_empty() {
                        ui.add_space(10.0);
                        ui.label(RichText::new(t("cmd.none")).color(p.text3));
                        ui.add_space(10.0);
                    }
                    let mut last_kind = "";
                    for (i, (k, name, key, c)) in list.iter().enumerate() {
                        // групи, як у меню команд Linear: підпис групи над першим рядком
                        if *k != last_kind {
                            last_kind = k;
                            ui.add_space(if i == 0 { 2.0 } else { 6.0 });
                            ui.horizontal(|ui| { ui.add_space(10.0); ui.label(RichText::new(t(k)).font(semibold(11.5)).color(p.text3)); });
                        }
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
                        let sel = i == self.palette.sel;
                        if resp.hovered() && ui.input(|inp| inp.pointer.delta().length_sq() > 0.0) { self.palette.sel = i; }
                        let painter = ui.painter();
                        if sel { painter.rect_filled(rect, R, p.hover); }
                        painter.text(Pos2::new(rect.left() + 10.0, rect.center().y), egui::Align2::LEFT_CENTER, name, ui_font(13.5), if sel { p.text } else { p.text2 });
                        if !key.is_empty() {
                            // клавіші окремими «кнопками»
                            let mut x = rect.right() - 8.0;
                            for part in key.split([' ', '+']).filter(|x| !x.is_empty()).rev() {
                                let g = painter.layout_no_wrap(part.to_string(), ui_font(11.0), p.text2);
                                let w = (g.size().x + 10.0).max(20.0);
                                let kr = Rect::from_min_size(Pos2::new(x - w, rect.center().y - 10.0), Vec2::new(w, 20.0));
                                painter.rect(kr, 4.0, p.raised, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
                                painter.galley(Pos2::new(kr.center().x - g.size().x / 2.0, kr.center().y - g.size().y / 2.0), g, p.text2);
                                x -= w + 4.0;
                            }
                        }
                        if sel && (up || down) { resp.scroll_to_me(None); }
                        if resp.clicked() { run = Some(*c); }
                    }
                });
            });
        if modal.should_close() {
            self.palette.open = false;
        }
        if let Some(c) = run {
            self.palette.open = false;
            self.run_cmd(ctx, c);
        }
    }
}

/// Розгорнути вікно на весь екран або повернути розмір.
pub(super) fn toggle_maximized(ctx: &egui::Context) {
    let max = ctx.input(|i| i.viewport().maximized).unwrap_or(false);
    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
}

/// Ширина однієї кнопки вікна та їхня висота (як у Windows 11).
pub(super) const CAPTION_W: f32 = 46.0;
pub(super) const CAPTION_H: f32 = 40.0;

/// Кнопки вікна в стилі Windows праворуч угорі панелі вмісту: згорнути, розгорнути або відновити, закрити.
/// Під курсором тло плавно проявляється (у «Закрити» червоне), а значок рухається: риска подовжується,
/// квадрат трохи збільшується, хрестик повертається на чверть оберту.
pub(super) fn caption_buttons(ctx: &egui::Context, p: &Pal, content: Rect) {
    let total = Vec2::new(CAPTION_W * 3.0, CAPTION_H);
    let origin = Pos2::new(content.right() - total.x, content.top());
    let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
    let maximized = ctx.input(|i| i.viewport().maximized).unwrap_or(false);
    egui::Area::new(egui::Id::new("caption-buttons")).order(egui::Order::Foreground).fixed_pos(origin).show(ctx, |ui| {
        let tips = [t("win.minimize"), if maximized { t("win.restore") } else { t("win.maximize") }, t("win.close")];
        for k in 0..3 {
            let r = Rect::from_min_size(origin + Vec2::new(k as f32 * CAPTION_W, 0.0), Vec2::new(CAPTION_W, CAPTION_H));
            let resp = ui.interact(r, egui::Id::new(("caption", k)), Sense::click()).on_hover_text(tips[k]);
            let a = ctx.animate_bool_with_time_and_easing(egui::Id::new(("caption-a", k)), resp.hovered(), 0.14, egui::emath::easing::cubic_out);
            let down = resp.is_pointer_button_down_on();
            let painter = ui.painter();
            // тло: у «Закрити» червоне, в інших напівпрозоре; верхній правий кут повторює заокруглення панелі
            let corner = if k == 2 { egui::CornerRadius { nw: 0, ne: 10, sw: 0, se: 0 } } else { egui::CornerRadius::ZERO };
            if a > 0.0 {
                // непрозорі кольори, змішані з тлом панелі: так перехід однаковий на будь-якому вікні
                let target = if k == 2 {
                    if down { Color32::from_rgb(0xA8, 0x24, 0x18) } else { Color32::from_rgb(0xC4, 0x2B, 0x1C) }
                } else if p.dark {
                    if down { Color32::from_rgb(0x2E, 0x2F, 0x34) } else { Color32::from_rgb(0x26, 0x27, 0x2C) }
                } else if down { Color32::from_rgb(0xDD, 0xDD, 0xE0) } else { Color32::from_rgb(0xE8, 0xE8, 0xEB) };
                painter.rect_filled(r, corner, lerp_col(p.panel, target, a));
            }
            let base = if focused { p.text } else { p.text3 };
            let col = if k == 2 { lerp_col(base, Color32::WHITE, a) } else { base };
            let st = Stroke::new(1.0_f32, col);
            let c = r.center();
            match k {
                0 => {
                    let w = 5.0 + 1.0 * a;
                    painter.line_segment([c + Vec2::new(-w, 0.5), c + Vec2::new(w, 0.5)], st);
                }
                1 => {
                    let h = 5.0 + 0.8 * a;
                    if maximized {
                        // «відновити»: два квадрати, задній зсунутий угору-праворуч
                        let front = Rect::from_center_size(c + Vec2::new(-1.0, 1.0), Vec2::splat(h * 1.6));
                        painter.rect_stroke(front, 1.5, st, egui::StrokeKind::Middle);
                        let o = 2.5;
                        painter.line_segment([Pos2::new(front.left() + o, front.top() - o), Pos2::new(front.right() + o, front.top() - o)], st);
                        painter.line_segment([Pos2::new(front.right() + o, front.top() - o), Pos2::new(front.right() + o, front.bottom() - o)], st);
                    } else {
                        painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(h * 2.0)), 1.5, st, egui::StrokeKind::Middle);
                    }
                }
                _ => {
                    let ang = a * std::f32::consts::FRAC_PI_2;
                    let rot = |v: Vec2| Vec2::new(v.x * ang.cos() - v.y * ang.sin(), v.x * ang.sin() + v.y * ang.cos());
                    let d = 5.0;
                    painter.line_segment([c + rot(Vec2::new(-d, -d)), c + rot(Vec2::new(d, d))], st);
                    painter.line_segment([c + rot(Vec2::new(d, -d)), c + rot(Vec2::new(-d, d))], st);
                }
            }
            if a > 0.0 && a < 1.0 { ctx.request_repaint(); }
            if resp.clicked() {
                match k {
                    0 => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                    1 => toggle_maximized(ctx),
                    _ => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                }
            }
        }
    });
}

fn lerp_col(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}
