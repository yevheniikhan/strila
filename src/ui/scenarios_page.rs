//! «Сценарії»: що робить переклад відео, на полотні з вузлами (як у n8n). Кожен етап можна вимкнути,
//! додати ще одну вичитку, вибрати готовий сценарій. Під час роботи вузли показують хід завдання.
use super::widgets::*;
use super::App;
use crate::i18n::{t, tf};
use crate::vtx::StepState;
use egui::{Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};

const NODE_W: f32 = 168.0;
const NODE_H: f32 = 92.0;
const GAP: f32 = 46.0;
const CANVAS_H: f32 = 210.0;

#[derive(Clone)]
struct Node {
    id: &'static str,
    title: String,
    detail: String,
    icon: Icon,
    /// 0 джерело, 1 текст і ШІ, 2 голос, 3 результат
    kind: u8,
    on: bool,
    /// ключ перемикача в scenario::toggle (None: етап обов'язковий або залежить від інших)
    toggle: Option<&'static str>,
    /// етап воркфлоу, з якого береться стан під час роботи
    step: Option<&'static str>,
    /// додатковий прохід редактора: номер (для «×»)
    extra: Option<u32>,
}

fn kind_col(p: &Pal, k: u8) -> Color32 {
    match k {
        0 => p.ok,
        2 => p.reverse,
        3 => Color32::from_rgb(0x4C, 0x9A, 0xE0),
        _ => p.accent,
    }
}

/// Назва глосарія за шляхом.
fn gl_name(path: &str) -> String {
    std::path::Path::new(path).file_stem().map(|n| n.to_string_lossy().replace('_', " ")).unwrap_or_else(|| path.to_string())
}

/// Підпис вузла «Глосарій»: готовий файл і/або модель, що збирає новий.
fn gloss_detail(s: &crate::config::Settings, auto: bool) -> String {
    let file = s.trn_glossary_file.trim();
    match (file.is_empty(), auto) {
        (true, _) => s.trn_gloss_model.clone(),
        (false, false) => gl_name(file),
        (false, true) => format!("{} + {}", gl_name(file), s.trn_gloss_model),
    }
}

impl App {
    fn sc_nodes(&self, s: &crate::config::Settings) -> Vec<Node> {
        let sh = crate::scenario::read(s);
        let local = s.trn_engine == "whisper" && s.trn_translate_engine == "local";
        let src = match s.trn_source.as_str() {
            "url" if !s.trn_url.trim().is_empty() => s.trn_url.trim().trim_start_matches("https://").trim_start_matches("www.").chars().take(28).collect(),
            "file" if !s.trn_file.trim().is_empty() => std::path::Path::new(s.trn_file.trim()).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            "dialogue" => t("sc.src_dialogue").to_string(),
            _ => t("sc.src_any").to_string(),
        };
        let n = |id, title: &str, detail: String, icon, kind, on, toggle, step| Node {
            id, title: title.to_string(), detail, icon, kind, on, toggle, step, extra: None };
        let mut v = vec![
            n("source", t("sc.n_source"), src, Icon::Folder, 0, true, None, Some("download")),
            n("asr", t("wf.asr"), if s.trn_engine == "whisper" && s.trn_local_asr == "parakeet" { "Parakeet TDT v3 · NVIDIA".to_string() }
                                  else if s.trn_engine == "whisper" && s.trn_local_asr == "tinyasr" { format!("TinyASR · {}", crate::tinyasr::installed().join(", ")) }
                                  else if s.trn_engine == "whisper" { format!("Whisper {}{}", s.trn_whisper_model, if s.trn_whisper_translate { " → EN" } else { "" }) }
                                  else if sh.diarization { format!("{} · {}", s.trn_asr_model, t("wf.speakers")) } else { s.trn_asr_model.clone() },
              Icon::Mic, 1, true, None, Some("asr")),
            n("glossary", t("wf.glossary"), gloss_detail(s, sh.glossary), Icon::List, 1,
              (sh.glossary && (!local || crate::oai::is_routed(&s.trn_gloss_model))) || !s.trn_glossary_file.trim().is_empty(), Some("glossary"), Some("glossary")),
            n("gloss_check", t("wf.review"), if s.trn_auto_mode { t("wf.auto").to_string() } else { t("wf.you").to_string() },
              Icon::Search, 1, sh.gloss_check && sh.glossary && !local, Some("gloss_check"), Some("review")),
            n("proofread", t("wf.proofread"), s.trn_proof_model.clone(), Icon::Document, 1, sh.proofread && (!local || crate::oai::is_routed(&s.trn_proof_model)), Some("proofread"), Some("proofread")),
            n("translate", t("wf.translate"), format!("{} → {}", if s.trn_translate_engine == "local" { s.local_llm_model.clone() } else { s.trn_translate_model.clone() },
                                                     s.trn_target_lang.to_uppercase()),
              Icon::Swap, 1, sh.translate, Some("translate"), Some("translate")),
        ];
        if sh.review && !local {
            for k in 0..=sh.review_extra {
                v.push(Node { id: "review", title: if k == 0 { t("sc.n_editor").to_string() } else { tf("sc.n_editor_n", &[&(k + 1)]) },
                              detail: s.trn_translate_model.clone(), icon: Icon::Document, kind: 1, on: true, toggle: None,
                              step: Some("translate"), extra: Some(k) });
            }
        }
        let tts_detail = match s.trn_tts_engine.as_str() {
            "local" => s.local_tts_model.clone(),
            "live" => format!("Live Translate · ×{}", crate::livedub::PARALLEL),
            _ => s.trn_tts_model.clone(),
        };
        v.extend([
            n("voices", t("wf.voices"), s.trn_voice_model.clone(), Icon::Headphones, 2,
              sh.voices && s.trn_tts_engine == "gemini" && !local, Some("voices"), Some("voices")),
            n("tts", t("wf.tts"), tts_detail, Icon::Speaker, 2, sh.dub, Some("tts"), Some("tts")),
            n("background", t("wf.background"), if crate::stems::AVAILABLE { "HT-Demucs".into() } else { t("wf.ducked").to_string() },
              Icon::Tone, 2, sh.dub && sh.background, Some("background"), Some("background")),
            n("mux", t("wf.mux"), "ffmpeg".into(), Icon::Export, 3, sh.dub, None, Some("mux")),
            n("summary", t("wf.summary"), s.trn_text_model.clone(), Icon::List, 3, sh.summary && !local, Some("summary"), Some("summary")),
        ]);
        let outs: Vec<String> = crate::scenario::outputs(&sh).iter().map(|k| t(k).to_string()).collect();
        v.push(n("output", t("sc.n_output"), outs.join(" · "), Icon::External, 3, true, None, None));
        v
    }

    pub(super) fn page_scenarios(&mut self, ui: &mut egui::Ui, p: &Pal) {
        let mut s = self.sh.settings.lock().unwrap().clone();
        let before = s.clone();
        let running = self.trn_job.state.lock().unwrap().running;
        hint(ui, p, t("sc.about"));
        ui.add_space(12.0);

        // ---------- готові сценарії
        let cur = crate::scenario::current(&s);
        let ids = crate::scenario::SCENARIOS;
        let gap = 10.0;
        // скільки карток уміщується в рядок (не вужчих за 190 px); висота однакова для всіх і рахується
        // за найдовшим текстом, тож нічого не вилазить за межі картки
        let avail = ui.available_width();
        let cols = (((avail + gap) / (190.0 + gap)).floor() as usize).clamp(1, ids.len());
        let w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32 - 1.0).floor();
        let icons = [Icon::Subtitles, Icon::Swap, Icon::Speaker, Icon::Headphones, Icon::Document];
        let title_w = w - 12.0 - 24.0 - 10.0 - 12.0;
        let text_w = w - 24.0;
        let galleys: Vec<_> = ids.iter().map(|id| {
            let tg = ui.painter().layout(t(&format!("sc.p_{id}")).to_string(), semibold(13.0), p.text, title_w);
            let dg = ui.painter().layout(t(&format!("sc.d_{id}")).to_string(), ui_font(11.5), p.text3, text_w);
            (tg, dg)
        }).collect();
        let card_h = galleys.iter().map(|(tg, dg)| 12.0 + tg.size().y.max(24.0) + 8.0 + dg.size().y + 12.0).fold(96.0_f32, f32::max).ceil();
        ui.add_enabled_ui(!running, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
            for row_ids in ids.chunks(cols).enumerate().map(|(r, c)| (r * cols, c)) {
                let (start, chunk) = row_ids;
                ui.horizontal(|ui| {
                    for (off, id) in chunk.iter().enumerate() {
                        let k = start + off;
                        let sel = cur == Some(*id);
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(w, card_h), Sense::click());
                        let painter = ui.painter();
                        let fill = if sel { p.accent_dim } else if resp.hovered() { p.hover } else { p.raised };
                        painter.rect(r, 8.0, fill, Stroke::new(1.0_f32, if sel { p.accent } else { p.border }), egui::StrokeKind::Inside);
                        let (tg, dg) = (galleys[k].0.clone(), galleys[k].1.clone());
                        let th = tg.size().y.max(24.0);
                        let ic = Rect::from_min_size(r.min + Vec2::new(12.0, 12.0 + (th - 24.0) / 2.0), Vec2::splat(24.0));
                        painter.rect_filled(ic, 6.0, if sel { p.accent.gamma_multiply(0.25) } else { p.hover });
                        paint_icon(painter, ic.shrink(5.0), icons[k], if sel { p.text } else { p.text2 });
                        painter.galley(Pos2::new(ic.right() + 10.0, r.top() + 12.0 + (th - tg.size().y) / 2.0), tg, p.text);
                        painter.galley(Pos2::new(r.left() + 12.0, r.top() + 12.0 + th + 8.0), dg, p.text3);
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            crate::scenario::apply(&mut s, id);
                        }
                    }
                });
            }
        });
        ui.add_space(6.0);
        let label = match cur { Some(id) => t(&format!("sc.p_{id}")).to_string(), None => t("sc.custom").to_string() };
        let (now, _) = crate::vtx::estimate(&s);
        let price = if now == 0.0 { t("vt.free").to_string() } else { format!("≈ USD {:.3}/{}", now, t("sc.min")) };
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}: {label}", t("sc.current"))).font(semibold(12.5)).color(p.text2));
            ui.label(RichText::new(price).font(mono(12.0)).color(p.text3));
            ui.add_space(12.0);
            // рівень якості (моделі) окремо від сценарію (етапів)
            ui.label(RichText::new(t("sc.quality")).font(ui_font(12.5)).color(p.text3));
            let mut q = crate::vtx::current(&s).unwrap_or("").to_string();
            let opts: Vec<(&str, String)> = crate::vtx::PRESETS.iter().map(|id| (*id, t(&format!("vt.p_{id}")).to_string())).collect();
            ui.add_enabled_ui(!running, |ui| {
                if segmented(ui, p, &mut q, &opts, None) {
                    crate::vtx::apply(&mut s, &q);
                }
            });
        });
        ui.add_space(12.0);

        // ---------- полотно
        let nodes = self.sc_nodes(&s);
        let st = self.trn_job.state.lock().unwrap().clone();
        let live = !st.steps.is_empty() && (running || st.progress > 0.0 || st.error.is_some());
        let state_of = |step: Option<&str>| -> Option<(StepState, f32)> {
            if !live { return None; }
            st.steps.iter().find(|x| Some(x.id) == step).map(|x| (x.state, x.progress))
        };
        let sel_id = egui::Id::new("sc-sel");
        let mut sel: String = ui.data(|d| d.get_temp(sel_id)).unwrap_or_else(|| "translate".to_string());
        let mut toggles: Vec<(&'static str, bool)> = vec![];
        let mut review_delta: Option<bool> = None;
        let total_w = nodes.len() as f32 * (NODE_W + GAP) + 80.0;
        let frame_rect_id = egui::Id::new("sc-canvas");
        egui::Frame::new().fill(if p.dark { Color32::from_rgb(0x0D, 0x0E, 0x10) } else { Color32::from_rgb(0xF6, 0xF6, 0xF7) })
            .stroke(Stroke::new(1.0_f32, p.border)).corner_radius(10).show(ui, |ui| {
            egui::ScrollArea::horizontal().id_salt(frame_rect_id).auto_shrink([false, true]).show(ui, |ui| {
                let (area, _) = ui.allocate_exact_size(Vec2::new(total_w.max(ui.available_width()), CANVAS_H), Sense::hover());
                let painter = ui.painter_at(area);
                // крапкова сітка
                let dot = if p.dark { Color32::from_rgb(0x1F, 0x21, 0x25) } else { Color32::from_rgb(0xDD, 0xDE, 0xE2) };
                let mut y = area.top() + 12.0;
                while y < area.bottom() {
                    let mut x = area.left() + 12.0;
                    while x < area.right() { painter.circle_filled(Pos2::new(x, y), 1.0, dot); x += 20.0; }
                    y += 20.0;
                }
                let top = area.top() + (CANVAS_H - NODE_H) / 2.0 - 8.0;
                let rects: Vec<Rect> = (0..nodes.len()).map(|i| Rect::from_min_size(Pos2::new(area.left() + 40.0 + i as f32 * (NODE_W + GAP), top), Vec2::new(NODE_W, NODE_H))).collect();
                // з'єднання: від виходу попереднього ввімкненого вузла до входу наступного; вимкнені обходимо пунктиром
                let mut prev_on: Option<usize> = None;
                for (i, nd) in nodes.iter().enumerate() {
                    if i > 0 {
                        let a = rects[i - 1].right_center();
                        let b = rects[i].left_center();
                        let both = nodes[i - 1].on && nd.on;
                        let col = if both { p.text3 } else { p.text3.gamma_multiply(0.35) };
                        let c1 = a + Vec2::new(GAP * 0.5, 0.0);
                        let c2 = b - Vec2::new(GAP * 0.5, 0.0);
                        let pts: Vec<Pos2> = (0..=16).map(|k| {
                            let tt = k as f32 / 16.0;
                            let u = 1.0 - tt;
                            Pos2::new(u*u*u*a.x + 3.0*u*u*tt*c1.x + 3.0*u*tt*tt*c2.x + tt*tt*tt*b.x,
                                      u*u*u*a.y + 3.0*u*u*tt*c1.y + 3.0*u*tt*tt*c2.y + tt*tt*tt*b.y)
                        }).collect();
                        if both {
                            painter.add(Shape::line(pts, Stroke::new(1.5_f32, col)));
                            painter.add(Shape::convex_polygon(vec![b + Vec2::new(-6.0, -4.0), b, b + Vec2::new(-6.0, 4.0)], col, Stroke::NONE));
                        } else {
                            painter.add(Shape::dashed_line(&pts, Stroke::new(1.2_f32, col), 4.0, 4.0));
                        }
                    }
                    if nd.on { prev_on = Some(i); }
                }
                let _ = prev_on;
                // обхідна лінія під вимкненими вузлами: щоб було видно, що потік іде далі
                for (i, nd) in nodes.iter().enumerate() {
                    if !nd.on {
                        let r = rects[i];
                        let y = r.bottom() + 14.0;
                        painter.add(Shape::dashed_line(&[Pos2::new(r.left() - GAP * 0.5, r.center().y), Pos2::new(r.left() - GAP * 0.25, y),
                                                          Pos2::new(r.right() + GAP * 0.25, y), Pos2::new(r.right() + GAP * 0.5, r.center().y)],
                                                        Stroke::new(1.0_f32, p.text3.gamma_multiply(0.5)), 3.0, 3.0));
                    }
                }
                // вузли
                for (i, nd) in nodes.iter().enumerate() {
                    let r = rects[i];
                    let resp = ui.interact(r, egui::Id::new(("sc-node", i)), Sense::click());
                    let selected = sel == nd.id && (nd.extra.is_none() || nd.extra == Some(0));
                    let live_state = state_of(nd.step);
                    let alpha = if nd.on { 1.0 } else { 0.45 };
                    let fill = if p.dark { Color32::from_rgb(0x17, 0x18, 0x1B) } else { Color32::WHITE };
                    let mut stroke_col = if selected { p.accent } else if resp.hovered() { p.text3 } else { p.border };
                    if let Some((stt, _)) = live_state {
                        stroke_col = match stt {
                            StepState::Running => p.accent,
                            StepState::Done => p.ok,
                            StepState::Failed => p.err,
                            StepState::Waiting => p.warn,
                            _ => stroke_col,
                        };
                    }
                    // тінь і картка
                    painter.add(egui::epaint::RectShape::filled(r.translate(Vec2::new(0.0, 3.0)).expand(1.0), 10.0, Color32::from_black_alpha(if p.dark { 60 } else { 14 })));
                    if nd.on {
                        painter.rect(r, 10.0, fill, Stroke::new(if selected { 1.5_f32 } else { 1.0_f32 }, stroke_col), egui::StrokeKind::Inside);
                    } else {
                        painter.rect_filled(r, 10.0, fill.gamma_multiply(0.6));
                        let c = [r.left_top() + Vec2::new(10.0, 0.0), r.right_top() - Vec2::new(10.0, 0.0)];
                        let _ = c;
                        let pts = vec![r.left_top() + Vec2::new(4.0, 4.0), r.right_top() + Vec2::new(-4.0, 4.0), r.right_bottom() - Vec2::new(4.0, 4.0),
                                       r.left_bottom() + Vec2::new(4.0, -4.0), r.left_top() + Vec2::new(4.0, 4.0)];
                        painter.add(Shape::dashed_line(&pts, Stroke::new(1.0_f32, p.text3.gamma_multiply(0.6)), 4.0, 3.0));
                    }
                    // ручки входу й виходу
                    if nd.kind != 0 { painter.circle(r.left_center(), 4.0, fill, Stroke::new(1.0_f32, stroke_col.gamma_multiply(alpha))); }
                    if nd.id != "output" { painter.circle(r.right_center(), 4.0, fill, Stroke::new(1.0_f32, stroke_col.gamma_multiply(alpha))); }
                    // значок типу
                    let kc = kind_col(p, nd.kind).gamma_multiply(alpha);
                    let ic = Rect::from_min_size(r.min + Vec2::new(12.0, 12.0), Vec2::splat(26.0));
                    painter.rect_filled(ic, 7.0, kc.gamma_multiply(0.18));
                    paint_icon(&painter, ic.shrink(6.0), nd.icon, kc);
                    // назва й модель
                    let tcol = if nd.on { p.text } else { p.text3 };
                    let mut job = egui::text::LayoutJob::simple_singleline(nd.title.clone(), semibold(12.5), tcol);
                    job.wrap = egui::text::TextWrapping::truncate_at_width(NODE_W - 56.0);
                    painter.galley(Pos2::new(ic.right() + 8.0, ic.center().y - 8.0), painter.layout_job(job), tcol);
                    let mut job = egui::text::LayoutJob::simple_singleline(nd.detail.clone(), mono(10.5), p.text3);
                    job.wrap = egui::text::TextWrapping::truncate_at_width(NODE_W - 24.0);
                    painter.galley(Pos2::new(r.left() + 12.0, ic.bottom() + 10.0), painter.layout_job(job), p.text3);
                    // стан під час роботи або перемикач
                    let bottom = Pos2::new(r.left() + 12.0, r.bottom() - 16.0);
                    if let Some((stt, prog)) = live_state.filter(|_| nd.on) {
                        let (txt, col) = match stt {
                            StepState::Running => (format!("{:.0}%", prog * 100.0), p.accent),
                            StepState::Done => (t("sc.st_done").to_string(), p.ok),
                            StepState::Failed => (t("sc.st_failed").to_string(), p.err),
                            StepState::Waiting => (t("sc.st_wait").to_string(), p.warn),
                            StepState::Skipped => (t("sc.st_skip").to_string(), p.text3),
                            StepState::Pending => (t("sc.st_pending").to_string(), p.text3),
                        };
                        painter.text(bottom, egui::Align2::LEFT_CENTER, txt, ui_font(11.0), col);
                        if stt == StepState::Running {
                            let bar = Rect::from_min_size(Pos2::new(r.left() + 1.0, r.bottom() - 3.0), Vec2::new((NODE_W - 2.0) * prog.clamp(0.0, 1.0), 2.0));
                            painter.rect_filled(bar, 1.0, p.accent);
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
                        }
                    } else if !nd.on {
                        painter.text(bottom, egui::Align2::LEFT_CENTER, t("sc.off"), ui_font(11.0), p.text3);
                    }
                    // перемикач етапу в правому нижньому куті
                    if let Some(key) = nd.toggle.filter(|_| !running) {
                        let tr = Rect::from_center_size(Pos2::new(r.right() - 22.0, r.bottom() - 16.0), Vec2::new(24.0, 14.0));
                        let tresp = ui.interact(tr.expand(4.0), egui::Id::new(("sc-tog", i)), Sense::click());
                        painter.rect_filled(tr, 7.0, if nd.on { p.accent } else if p.dark { Color32::from_rgb(0x2A, 0x2B, 0x31) } else { Color32::from_rgb(0xD6, 0xD7, 0xDB) });
                        painter.circle_filled(Pos2::new(if nd.on { tr.right() - 7.0 } else { tr.left() + 7.0 }, tr.center().y), 5.0, Color32::WHITE);
                        if tresp.on_hover_text(if nd.on { t("sc.turn_off") } else { t("sc.turn_on") }).clicked() {
                            toggles.push((key, !nd.on));
                        }
                    }
                    // прибрати додатковий прохід редактора
                    if let Some(k) = nd.extra.filter(|k| *k > 0 && !running) {
                        let xr = Rect::from_center_size(Pos2::new(r.right() - 14.0, r.top() + 14.0), Vec2::splat(18.0));
                        let xresp = ui.interact(xr, egui::Id::new(("sc-x", k)), Sense::click());
                        if xresp.hovered() { painter.rect_filled(xr, 4.0, p.hover); }
                        paint_icon(&painter, xr.shrink(4.0), Icon::Close, p.text3);
                        if xresp.on_hover_text(t("sc.remove_pass")).clicked() { review_delta = Some(false); }
                    }
                    if resp.clicked() { sel = nd.id.to_string(); }
                    // «+ вичитка» після останнього вузла редактора (або перекладу)
                    let last_editor = nodes.get(i + 1).map(|n2| n2.id != "review").unwrap_or(true);
                    if !running && ((nd.id == "review" && last_editor && crate::scenario::read(&s).review_extra < crate::scenario::MAX_EXTRA_REVIEW)
                                    || (nd.id == "translate" && nd.on && !crate::scenario::read(&s).review)) {
                        let pr = Rect::from_center_size(Pos2::new(r.right() + GAP / 2.0, r.top() - 14.0), Vec2::new(30.0, 20.0));
                        let presp = ui.interact(pr, egui::Id::new(("sc-plus", i)), Sense::click());
                        painter.rect(pr, 10.0, if presp.hovered() { p.hover } else { fill }, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
                        paint_icon(&painter, pr.shrink2(Vec2::new(9.0, 4.0)), Icon::Plus, if presp.hovered() { p.text } else { p.text2 });
                        if presp.on_hover_text(t("sc.add_pass")).clicked() { review_delta = Some(true); }
                    }
                }
            });
        });
        ui.data_mut(|d| d.insert_temp(sel_id, sel.clone()));
        for (k, on) in toggles { crate::scenario::toggle(&mut s, k, on); }
        if let Some(more) = review_delta { crate::scenario::add_review(&mut s, more); }

        // ---------- властивості вибраного вузла
        ui.add_space(14.0);
        if let Some(nd) = nodes.iter().find(|n| n.id == sel) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&nd.title).font(strong(15.0)).color(p.text));
                if let Some(key) = nd.toggle {
                    ui.add_space(8.0);
                    let mut on = nd.on;
                    ui.add_enabled_ui(!running, |ui| {
                        if switch(ui, &mut on, if nd.on { t("sc.enabled") } else { t("sc.disabled") }).changed() {
                            crate::scenario::toggle(&mut s, key, on);
                        }
                    });
                }
            });
            hint(ui, p, t(&format!("sc.h_{}", nd.id)));
            ui.add_space(6.0);
            ui.add_enabled_ui(!running, |ui| self.sc_node_props(ui, p, &mut s, nd.id));
            // журнал етапу (повний, з кожним запитом), якщо завдання вже йшло
            if let Some(step) = nd.step {
                if let Some(x) = st.steps.iter().find(|x| x.id == step).filter(|x| !x.log.is_empty() || !x.detail_log.is_empty()) {
                    ui.add_space(6.0);
                    if button(ui, p, Some(Icon::List), &tf("sc.log_n", &[&(x.log.len() + x.detail_log.len())]), 0, 0.0, 28.0).clicked() {
                        self.trn_log_step = Some(step.to_string());
                    }
                }
            }
        }
        if live {
            self.trn_step_log_window(ui.ctx(), p, &st);
        }
        ui.add_space(10.0);
        if button(ui, p, Some(Icon::Tone), t("sc.go_run"), 1, 0.0, 30.0).on_hover_text(t("sc.go_run_tip")).clicked() {
            self.go(Some(super::Page::Transcribe));
        }
        if serde_json::to_string(&s).ok() != serde_json::to_string(&before).ok() {
            *self.sh.settings.lock().unwrap() = s;
        }
    }

    /// Основні параметри етапу просто під полотном; решта на сторінці «Транскрипція».
    fn sc_node_props(&mut self, ui: &mut egui::Ui, p: &Pal, s: &mut crate::config::Settings, id: &str) {
        match id {
            "source" => {
                let opts = [("file", t("trn.src_file").to_string()), ("url", t("trn.src_url").to_string()), ("dialogue", t("trn.src_dialogue").to_string())];
                row(ui, p, t("sc.n_source"), |ui| segmented(ui, p, &mut s.trn_source, &opts, None));
                match s.trn_source.as_str() {
                    "url" => { row(ui, p, "URL", |ui| ui.add(egui::TextEdit::singleline(&mut s.trn_url).margin(egui::Margin::symmetric(8, 5)).desired_width(f32::INFINITY))); }
                    "file" => { row(ui, p, t("trn.src_file"), |ui| ui.add(egui::TextEdit::singleline(&mut s.trn_file).margin(egui::Margin::symmetric(8, 5)).desired_width(f32::INFINITY))); }
                    _ => {}
                }
            }
            "asr" => {
                let opts = [("gemini", "Gemini".to_string()), ("whisper", t("whisper.engine").to_string())];
                row(ui, p, t("sc.engine"), |ui| segmented(ui, p, &mut s.trn_engine, &opts, None));
                if s.trn_engine == "whisper" {
                    self.local_asr_picker(ui, p, s);
                }
                if s.trn_engine == "whisper" && s.trn_local_asr != "parakeet" {
                    let inst = crate::whisper::installed();
                    if !inst.is_empty() {
                        row(ui, p, t("whisper.model"), |ui| {
                            egui::ComboBox::from_id_salt("sc-wh-model").selected_text(s.trn_whisper_model.clone()).show_ui(ui, |ui| {
                                for m in &inst { ui.selectable_value(&mut s.trn_whisper_model, m.name.clone(), &m.name); }
                            });
                        });
                    } else {
                        hint(ui, p, t("whisper.none_installed"));
                    }
                    super::transcribe_page::whisper_translate_opt(ui, p, s);
                }
                if s.trn_engine != "whisper" {
                    row(ui, p, t("sc.model"), |ui| super::transcribe_page::model_combo(ui, p, "sc-m-asr", &mut s.trn_asr_model, "transcribe"));
                    let mut on = s.trn_diarization;
                    if row(ui, p, "", |ui| switch(ui, &mut on, t("sc.speakers"))).changed() { crate::scenario::toggle(s, "asr_speakers", on); }
                }
            }
            "glossary" => {
                // готовий глосарій з бібліотеки чи файлу
                let list: Vec<crate::glossary::Info> = crate::glossary::list(s).into_iter().filter(|g| g.path.is_some()).collect();
                let cur = s.trn_glossary_file.trim().to_string();
                let shown = if cur.is_empty() { t("sc.gl_none").to_string() } else { gl_name(&cur) };
                row(ui, p, t("sc.gl_ready"), |ui| {
                    egui::ComboBox::from_id_salt("sc-gl-ready").width(230.0).selected_text(shown).show_ui(ui, |ui| {
                        ui.set_min_width(320.0);
                        ui.selectable_value(&mut s.trn_glossary_file, String::new(), t("sc.gl_none"));
                        for g in &list {
                            let path = g.path.as_ref().unwrap().display().to_string();
                            let kind = if g.kind == crate::glossary::Kind::Auto { t("sc.gl_auto_kind") } else { t("sc.gl_lib_kind") };
                            let label = format!("{} · {} · {}", g.name, g.pair, tf("sc.gl_terms", &[&g.count]));
                            ui.selectable_value(&mut s.trn_glossary_file, path.clone(), label).on_hover_text(format!("{kind}\n{path}"));
                        }
                    });
                    if button(ui, p, Some(Icon::Import), t("sc.gl_import"), 0, 0.0, 26.0).on_hover_text(t("sc.gl_import_tip")).clicked() {
                        if let Some(f) = rfd::FileDialog::new().add_filter("CSV / TSV / TXT", &["csv", "tsv", "txt"]).pick_file() {
                            let pair = format!("{}-{}", s.source_lang, s.trn_target_lang);
                            match crate::glossary::import_file(&f, &pair, &tf("gl.imported_from", &[&f.display()])) {
                                Ok((path, n)) => {
                                    s.trn_glossary_file = path.display().to_string();
                                    self.gl.msg = tf("gl.imported", &[&n]);
                                }
                                Err(e) => self.gl.msg = e,
                            }
                        }
                    }
                });
                if !self.gl.msg.is_empty() { hint(ui, p, &self.gl.msg); }
                hint(ui, p, t("sc.gl_ready_hint"));
                if s.trn_auto_glossary {
                    row(ui, p, t("sc.model"), |ui| super::transcribe_page::model_combo(ui, p, "sc-m-gloss", &mut s.trn_gloss_model, "text"));
                    row(ui, p, "", |ui| switch(ui, &mut s.trn_gloss_search, t("sc.google")));
                }
            }
            "gloss_check" => {
                row(ui, p, "", |ui| switch(ui, &mut s.trn_auto_mode, t("vt.auto_mode")));
            }
            "proofread" => {
                row(ui, p, t("sc.model"), |ui| super::transcribe_page::model_combo(ui, p, "sc-m-proof", &mut s.trn_proof_model, "text"));
                row(ui, p, "", |ui| switch(ui, &mut s.trn_search, t("sc.google")));
            }
            "translate" | "review" => {
                row(ui, p, t("sc.target"), |ui| ui.add(egui::TextEdit::singleline(&mut s.trn_target_lang).margin(egui::Margin::symmetric(8, 5)).desired_width(60.0)));
                if s.trn_translate_engine != "local" {
                    row(ui, p, t("sc.model"), |ui| super::transcribe_page::model_combo(ui, p, "sc-m-tr", &mut s.trn_translate_model, "text"));
                }
                hint(ui, p, &tf("sc.passes", &[&(if s.trn_review { 1 + s.trn_review_extra } else { 0 })]));
            }
            "voices" => {
                row(ui, p, t("sc.model"), |ui| super::transcribe_page::model_combo(ui, p, "sc-m-voice", &mut s.trn_voice_model, "text"));
            }
            "tts" => {
                let opts = [("gemini", "Gemini TTS".to_string()), ("live", "Live Translate".to_string()), ("local", t("sc.local").to_string())];
                row(ui, p, t("sc.engine"), |ui| segmented(ui, p, &mut s.trn_tts_engine, &opts, None));
                if s.trn_tts_engine == "gemini" {
                    row(ui, p, t("sc.model"), |ui| super::transcribe_page::model_combo(ui, p, "sc-m-tts", &mut s.trn_tts_model, "tts"));
                    let u = crate::dub::tts_usage();
                    let (_, reset) = crate::dub::quota_day();
                    let used: u32 = u.used.values().sum();
                    hint(ui, p, &tf("sc.tts_today", &[&used, &reset.format("%H:%M").to_string()]));
                }
            }
            "summary" => {
                row(ui, p, t("sc.model"), |ui| super::transcribe_page::model_combo(ui, p, "sc-m-sum", &mut s.trn_text_model, "text"));
                row(ui, p, "", |ui| switch(ui, &mut s.trn_summary_short, t("sc.sum_short")));
                row(ui, p, "", |ui| switch(ui, &mut s.trn_summary_detailed, t("sc.sum_long")));
            }
            _ => {}
        }
    }
}
