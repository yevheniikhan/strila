//! «Глосарії»: усі глосарії в одному місці (основний для розмови, власна бібліотека, зібрані під час
//! розпізнавання відео), редагування пар, обмін з DeepL і створення глосарія з документів.
use super::widgets::*;
use super::App;
use crate::glossary::{self as gl, Entry, Kind};
use crate::i18n::{t, tf};
use egui::{Color32, RichText, Sense, Stroke, Vec2};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct GlState {
    /// вибраний глосарій: «main» або шлях до файлу
    sel: String,
    loaded: String,
    entries: Vec<Entry>,
    pair: String,
    comments: Vec<String>,
    dirty: bool,
    filter: String,
    msg: String,
    confirm_delete: bool,
    rename: String,
    // глосарій із документів
    files: Vec<std::path::PathBuf>,
    topic: String,
    src: String,
    tgt: String,
    max_terms: usize,
    build: Arc<Mutex<BuildState>>,
}

#[derive(Default)]
pub struct BuildState {
    running: bool,
    stage: String,
    done: Option<Result<std::path::PathBuf, String>>,
    cancel: Arc<std::sync::atomic::AtomicBool>,
}

impl App {
    fn gl_load(&mut self, key: &str) {
        let s = self.sh.settings.lock().unwrap().clone();
        let g = &mut self.gl;
        g.sel = key.to_string();
        g.loaded = key.to_string();
        g.dirty = false;
        g.confirm_delete = false;
        g.filter.clear();
        if key == "main" {
            g.entries = gl::parse(&s.glossary_text);
            g.pair = format!("{}-{}", s.source_lang, s.target_lang);
            g.comments.clear();
            g.rename = t("gl.main").to_string();
        } else {
            let text = std::fs::read_to_string(key).unwrap_or_default();
            g.entries = gl::parse(&text);
            g.pair = gl::pair_of(&text);
            g.comments = text.lines().take_while(|l| l.trim().is_empty() || l.starts_with('#'))
                .filter_map(|l| l.strip_prefix('#')).map(|l| l.trim().to_string())
                .filter(|l| !l.starts_with("STRILA glossary:") && !l.is_empty()).collect();
            g.rename = std::path::Path::new(key).file_stem().unwrap_or_default().to_string_lossy().replace('_', " ");
        }
    }

    fn gl_save(&mut self) {
        let g = &mut self.gl;
        g.entries.retain(|e| !e.src.trim().is_empty());
        if g.sel == "main" {
            let text = g.entries.iter().map(|e| if e.tgt.trim().is_empty() { e.src.clone() } else { format!("{} = {}", e.src, e.tgt) })
                .collect::<Vec<_>>().join("\n");
            self.sh.settings.lock().unwrap().glossary_text = text;
            self.sh.save_settings();
        } else {
            let text = gl::render(&g.rename, &g.pair, &g.entries, &g.comments);
            if let Err(e) = std::fs::write(&g.sel, text) { g.msg = e.to_string(); return; }
        }
        g.dirty = false;
        g.msg = t("gl.saved").to_string();
    }

    pub(super) fn page_glossaries(&mut self, ui: &mut egui::Ui, p: &Pal) {
        let s = self.sh.settings.lock().unwrap().clone();
        if self.gl.src.is_empty() { self.gl.src = s.source_lang.clone(); self.gl.tgt = s.target_lang.clone(); self.gl.max_terms = 150; }
        if self.gl.loaded.is_empty() { self.gl_load("main"); }
        // готовий глосарій із документів: відкриваємо
        let finished = self.gl.build.lock().unwrap().done.take();
        match finished {
            Some(Ok(path)) => { let k = path.display().to_string(); self.gl_load(&k); self.gl.msg = t("gl.built").to_string(); self.gl.files.clear(); }
            Some(Err(e)) => self.gl.msg = e,
            None => {}
        }
        hint(ui, p, t("gl.about"));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if button(ui, p, Some(Icon::Plus), t("gl.new"), 0, 0.0, 30.0).clicked() {
                let path = gl::new_library_path(&format!("{} {}", t("gl.new_name"), chrono::Local::now().format("%Y-%m-%d")));
                let _ = std::fs::write(&path, gl::render(&t("gl.new_name"), &format!("{}-{}", s.source_lang, s.target_lang), &[], &[]));
                let k = path.display().to_string();
                self.gl_load(&k);
            }
            if button(ui, p, Some(Icon::Import), t("gl.import"), 0, 0.0, 30.0).on_hover_text(t("gl.import_tip")).clicked() {
                if let Some(f) = rfd::FileDialog::new().add_filter("CSV / TSV / TXT", &["csv", "tsv", "txt"]).pick_file() {
                    let text = String::from_utf8_lossy(&std::fs::read(&f).unwrap_or_default()).into_owned();
                    let is_csv = f.extension().is_some_and(|x| x != "txt");
                    let (entries, pair) = if is_csv { gl::from_deepl(&text) } else { (gl::parse(&text), gl::pair_of(&text)) };
                    let name = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
                    let path = gl::new_library_path(&name);
                    let pair = if pair.is_empty() { format!("{}-{}", s.source_lang, s.target_lang) } else { pair };
                    let _ = std::fs::write(&path, gl::render(&name, &pair, &entries, &[tf("gl.imported_from", &[&f.display()])]));
                    let k = path.display().to_string();
                    self.gl_load(&k);
                    self.gl.msg = tf("gl.imported", &[&entries.len()]);
                }
            }
            if !self.gl.msg.is_empty() {
                ui.add_space(8.0);
                ui.label(RichText::new(&self.gl.msg).font(ui_font(12.0)).color(p.text2));
            }
        });
        ui.add_space(12.0);

        let list = gl::list(&s);
        let avail = ui.available_width();
        let left_w = 290.0_f32.min(avail * 0.35);
        ui.horizontal_top(|ui| {
            // ---------- список
            ui.vertical(|ui| {
                ui.set_width(left_w);
                let mut last_kind: Option<Kind> = None;
                for info in &list {
                    if last_kind != Some(info.kind) {
                        last_kind = Some(info.kind);
                        ui.add_space(if info.kind == Kind::Main { 0.0 } else { 10.0 });
                        let head = match info.kind { Kind::Main => t("gl.g_main"), Kind::Library => t("gl.g_library"), Kind::Auto => t("gl.g_auto") };
                        ui.label(RichText::new(head).font(semibold(11.5)).color(p.text3));
                        ui.add_space(2.0);
                    }
                    let key = info.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "main".into());
                    let sel = self.gl.sel == key;
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(left_w, 40.0), Sense::click());
                    let painter = ui.painter();
                    if sel { painter.rect_filled(r, 6.0, p.hover); } else if resp.hovered() { painter.rect_filled(r, 6.0, p.raised); }
                    let name = if info.kind == Kind::Main { t("gl.main").to_string() } else { info.name.clone() };
                    let mut job = egui::text::LayoutJob::simple_singleline(name, semibold(12.5), p.text);
                    job.wrap = egui::text::TextWrapping::truncate_at_width(left_w - 70.0);
                    painter.galley(r.min + Vec2::new(10.0, 5.0), painter.layout_job(job), p.text);
                    painter.text(r.left_bottom() + Vec2::new(10.0, -6.0), egui::Align2::LEFT_BOTTOM, info.pair.to_uppercase(), mono(10.5), p.text3);
                    painter.text(r.right_center() - Vec2::new(10.0, 0.0), egui::Align2::RIGHT_CENTER, info.count.to_string(), mono(11.5), p.text2);
                    if resp.clicked() && !sel {
                        if self.gl.dirty { self.gl_save(); }
                        self.gl_load(&key);
                    }
                }
                if list.iter().all(|i| i.kind != Kind::Auto) {
                    ui.add_space(10.0);
                    hint(ui, p, t("gl.no_auto"));
                }
            });
            ui.add_space(18.0);
            // ---------- редактор
            ui.vertical(|ui| {
                ui.set_width((avail - left_w - 18.0).max(300.0));
                self.gl_editor(ui, p, &s);
                ui.add_space(18.0);
                self.gl_builder(ui, p, &s);
            });
        });
    }

    fn gl_editor(&mut self, ui: &mut egui::Ui, p: &Pal, s: &crate::config::Settings) {
        let kind = if self.gl.sel == "main" { Kind::Main } else if self.gl.sel.starts_with(&gl::library_dir().display().to_string()) { Kind::Library } else { Kind::Auto };
        ui.horizontal(|ui| {
            if kind == Kind::Library {
                if ui.add(egui::TextEdit::singleline(&mut self.gl.rename).margin(egui::Margin::symmetric(8, 5)).font(strong(15.0)).desired_width(260.0)).changed() {
                    self.gl.dirty = true;
                }
            } else {
                ui.label(RichText::new(&self.gl.rename).font(strong(15.0)).color(p.text));
            }
            ui.label(RichText::new(tf("gl.count", &[&self.gl.entries.len()])).font(ui_font(12.0)).color(p.text3));
        });
        hint(ui, p, match kind { Kind::Main => t("gl.h_main"), Kind::Library => t("gl.h_library"), Kind::Auto => t("gl.h_auto") });
        ui.add_space(6.0);
        // дії
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            if self.gl.dirty && button(ui, p, None, t("gl.save"), 1, 0.0, 28.0).clicked() { self.gl_save(); }
            if button(ui, p, Some(Icon::Export), t("gl.export_deepl"), 0, 0.0, 28.0).on_hover_text(t("gl.export_tip")).clicked() {
                let (a, b) = self.gl.pair.split_once('-').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or_default();
                if let Some(f) = rfd::FileDialog::new().set_file_name(format!("{}.csv", self.gl.rename.replace(' ', "_"))).add_filter("CSV", &["csv"]).save_file() {
                    match std::fs::write(&f, gl::to_deepl_csv(&self.gl.entries, &a, &b)) {
                        Ok(_) => self.gl.msg = tf("gl.exported", &[&self.gl.entries.len(), &f.display()]),
                        Err(e) => self.gl.msg = e.to_string(),
                    }
                }
            }
            if kind != Kind::Main && button(ui, p, Some(Icon::Plus), t("gl.to_main"), 0, 0.0, 28.0).on_hover_text(t("gl.to_main_tip")).clicked() {
                let mut main = gl::parse(&s.glossary_text);
                let n = gl::merge(&mut main, &self.gl.entries);
                let text = main.iter().map(|e| if e.tgt.trim().is_empty() { e.src.clone() } else { format!("{} = {}", e.src, e.tgt) }).collect::<Vec<_>>().join("\n");
                self.sh.settings.lock().unwrap().glossary_text = text;
                self.sh.save_settings();
                self.gl.msg = tf("gl.merged", &[&n]);
            }
            if kind != Kind::Main {
                let active = s.trn_glossary_file.trim() == self.gl.sel;
                if button(ui, p, Some(Icon::Tone), if active { t("gl.video_on") } else { t("gl.use_video") }, 0, 0.0, 28.0).on_hover_text(t("gl.use_video_tip")).clicked() {
                    let mut g = self.sh.settings.lock().unwrap();
                    g.trn_glossary_file = if active { String::new() } else { self.gl.sel.clone() };
                }
            }
            if kind == Kind::Auto && button(ui, p, Some(Icon::Folder), t("gl.keep"), 0, 0.0, 28.0).on_hover_text(t("gl.keep_tip")).clicked() {
                let path = gl::new_library_path(&self.gl.rename);
                let text = gl::render(&self.gl.rename, &self.gl.pair, &self.gl.entries, &self.gl.comments);
                if std::fs::write(&path, text).is_ok() { let k = path.display().to_string(); self.gl_load(&k); self.gl.msg = t("gl.kept").into(); }
            }
            if kind == Kind::Library {
                let label = if self.gl.confirm_delete { t("gl.delete_sure") } else { t("gl.delete") };
                if button(ui, p, Some(Icon::Close), label, 2, 0.0, 28.0).clicked() {
                    if self.gl.confirm_delete {
                        let _ = std::fs::remove_file(&self.gl.sel);
                        self.gl_load("main");
                        self.gl.msg = t("gl.deleted").into();
                    } else { self.gl.confirm_delete = true; }
                }
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.gl.filter).margin(egui::Margin::symmetric(8, 5)).hint_text(t("gl.filter")).desired_width(240.0));
            if kind != Kind::Main {
                ui.label(RichText::new(t("gl.pair")).font(ui_font(12.0)).color(p.text3));
                if ui.add(egui::TextEdit::singleline(&mut self.gl.pair).margin(egui::Margin::symmetric(8, 5)).font(mono(12.0)).desired_width(70.0)).changed() { self.gl.dirty = true; }
            }
        });
        ui.add_space(6.0);
        // таблиця пар
        let f = self.gl.filter.to_lowercase();
        let mut remove: Option<usize> = None;
        let w = ui.available_width();
        let col = ((w - 40.0) * 0.36).max(120.0);
        let (a_lbl, b_lbl) = self.gl.pair.split_once('-').map(|(a, b)| (a.to_uppercase(), b.to_uppercase())).unwrap_or(("SRC".into(), "TGT".into()));
        ui.horizontal(|ui| {
            ui.add_sized([col, 18.0], egui::Label::new(RichText::new(a_lbl).font(semibold(11.5)).color(p.text3)));
            ui.add_sized([col, 18.0], egui::Label::new(RichText::new(b_lbl).font(semibold(11.5)).color(p.text3)));
            ui.label(RichText::new(t("gl.note")).font(semibold(11.5)).color(p.text3));
        });
        let shown = self.gl.entries.iter().filter(|e| f.is_empty() || e.src.to_lowercase().contains(&f) || e.tgt.to_lowercase().contains(&f)).count();
        // у горизонтальному компонуванні прокрутка інакше стискається до двох рядків
        let h = (shown as f32 * 36.0).clamp(36.0, 440.0);
        egui::ScrollArea::vertical().id_salt("gl-table").max_height(440.0).min_scrolled_height(h).auto_shrink([false, true]).show(ui, |ui| {
            for (i, e) in self.gl.entries.iter_mut().enumerate() {
                if !f.is_empty() && !e.src.to_lowercase().contains(&f) && !e.tgt.to_lowercase().contains(&f) { continue; }
                ui.horizontal(|ui| {
                    if ui.add(egui::TextEdit::singleline(&mut e.src).margin(egui::Margin::symmetric(8, 4)).desired_width(col)).changed() { self.gl.dirty = true; }
                    if ui.add(egui::TextEdit::singleline(&mut e.tgt).margin(egui::Margin::symmetric(8, 4)).hint_text(t("gl.keep_as_is")).desired_width(col)).changed() { self.gl.dirty = true; }
                    let mut job = egui::text::LayoutJob::simple_singleline(e.note.clone(), ui_font(11.0), p.text3);
                    job.wrap = egui::text::TextWrapping::truncate_at_width((w - 2.0 * col - 60.0).max(40.0));
                    let note_col = if e.note.contains(t("gl.proposed")) || e.note.contains(t("gl.not_found")) { p.warn } else { p.text3 };
                    ui.add(egui::Label::new(ui.painter().layout_job(job)).sense(Sense::hover())).on_hover_text(&e.note);
                    let _ = note_col;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, p, Icon::Close, 24.0, false, t("gl.remove_row")).clicked() { remove = Some(i); }
                    });
                });
            }
        });
        if let Some(i) = remove { self.gl.entries.remove(i); self.gl.dirty = true; }
        if button(ui, p, Some(Icon::Plus), t("gl.add_row"), 0, 0.0, 28.0).clicked() {
            self.gl.entries.push(Entry::default());
            self.gl.dirty = true;
        }
    }

    /// Глосарій із документів: презентації, тексти, PDF → терміни → відповідники з авторитетних джерел.
    fn gl_builder(&mut self, ui: &mut egui::Ui, p: &Pal, s: &crate::config::Settings) {
        egui::Frame::new().fill(p.raised).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(8).inner_margin(14).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(t("gl.b_title")).font(strong(14.0)).color(p.text));
            hint(ui, p, t("gl.b_about"));
            ui.add_space(6.0);
            let building = self.gl.build.lock().unwrap().running;
            ui.add_enabled_ui(!building, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if button(ui, p, Some(Icon::Folder), t("gl.b_files"), 0, 0.0, 28.0).clicked() {
                        if let Some(fs) = rfd::FileDialog::new().add_filter(t("gl.b_filter"), &["pptx", "docx", "xlsx", "pdf", "txt", "md", "odp", "odt", "srt"]).pick_files() {
                            for f in fs { if !self.gl.files.contains(&f) { self.gl.files.push(f); } }
                        }
                    }
                    let mut drop: Option<usize> = None;
                    for (i, f) in self.gl.files.iter().enumerate() {
                        let name = f.file_name().unwrap_or_default().to_string_lossy().to_string();
                        if ui.add(egui::Button::new(RichText::new(format!("{name}  ×")).font(ui_font(12.0))).corner_radius(6)).on_hover_text(t("gl.b_remove")).clicked() { drop = Some(i); }
                    }
                    if let Some(i) = drop { self.gl.files.remove(i); }
                });
                // перетягнуті у вікно файли теж ідуть сюди
                let dropped: Vec<std::path::PathBuf> = ui.ctx().input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
                for f in dropped { if !self.gl.files.contains(&f) { self.gl.files.push(f); } }
                row(ui, p, t("gl.b_langs"), |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.gl.src).margin(egui::Margin::symmetric(8, 5)).font(mono(12.0)).desired_width(50.0));
                    ui.label("→");
                    ui.add(egui::TextEdit::singleline(&mut self.gl.tgt).margin(egui::Margin::symmetric(8, 5)).font(mono(12.0)).desired_width(50.0));
                });
                row(ui, p, t("gl.b_topic"), |ui| ui.add(egui::TextEdit::singleline(&mut self.gl.topic).margin(egui::Margin::symmetric(8, 5))
                    .hint_text(t("gl.b_topic_hint")).desired_width(f32::INFINITY)));
                row(ui, p, t("gl.b_max"), |ui| slim(ui, egui::Slider::new(&mut self.gl.max_terms, 20..=400)));
            });
            ui.add_space(6.0);
            let st = self.gl.build.lock().unwrap();
            let (running, stage) = (st.running, st.stage.clone());
            let cancel = st.cancel.clone();
            drop(st);
            ui.horizontal(|ui| {
                if running {
                    ui.spinner();
                    ui.label(RichText::new(stage).font(ui_font(12.0)).color(p.text2));
                    if button(ui, p, Some(Icon::Stop), t("trn.cancel"), 0, 0.0, 28.0).clicked() { cancel.store(true, std::sync::atomic::Ordering::Relaxed); }
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
                } else if button(ui, p, Some(Icon::Search), t("gl.b_run"), 1, 0.0, 30.0).on_hover_text(t("gl.b_run_tip")).clicked() {
                    let key = self.sh.secrets.get(crate::secrets::GEMINI_KEY);
                    if key.trim().is_empty() { self.gl.msg = t("trn.no_key").into(); }
                    else if self.gl.files.is_empty() { self.gl.msg = t("gl.b_need_files").into(); }
                    else {
                        let (files, src, tgt, topic, max) = (self.gl.files.clone(), self.gl.src.trim().to_lowercase(), self.gl.tgt.trim().to_lowercase(),
                                                             self.gl.topic.clone(), self.gl.max_terms);
                        let model = s.trn_gloss_model.clone();
                        let state = self.gl.build.clone();
                        {
                            let mut g = state.lock().unwrap();
                            g.running = true;
                            g.stage = t("gl.st_start").into();
                            g.cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
                        }
                        let ctx = ui.ctx().clone();
                        std::thread::spawn(move || {
                            let cancel = state.lock().unwrap().cancel.clone();
                            let client = crate::genai::Client::new(&key);
                            let st2 = state.clone();
                            let c2 = ctx.clone();
                            let r = gl::build_from_files(&client, &model, &files, &src, &tgt, &topic, max,
                                &move |m| { st2.lock().unwrap().stage = m; c2.request_repaint(); }, &cancel);
                            let out = r.and_then(|(entries, sources, _)| {
                                let names: Vec<String> = files.iter().map(|f| f.file_name().unwrap_or_default().to_string_lossy().to_string()).collect();
                                let title = format!("{} {}", names.first().cloned().unwrap_or_default(), chrono::Local::now().format("%Y-%m-%d"));
                                let mut comments = vec![tf("gl.c_from", &[&names.join(", ")]), format!("{} · {}", chrono::Local::now().format("%d.%m.%Y"), model)];
                                for (t_, u) in sources.iter().take(25) { comments.push(format!("{}: {u}", if t_.is_empty() { "source" } else { t_ })); }
                                let path = gl::new_library_path(&title);
                                std::fs::write(&path, gl::render(&title, &format!("{src}-{tgt}"), &entries, &comments)).map_err(|e| e.to_string())?;
                                Ok(path)
                            });
                            let mut g = state.lock().unwrap();
                            g.running = false;
                            g.done = Some(out);
                            ctx.request_repaint();
                        });
                    }
                }
            });
        });
    }
}

#[allow(dead_code)]
fn _unused(_: Color32) {}
