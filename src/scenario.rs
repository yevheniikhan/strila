//! Сценарії перекладу відео: що робити (етапи), на відміну від рівня якості в [`crate::vtx`] (якими моделями).
//! Кожен сценарій вмикає й вимикає етапи; після ручної зміни етапу сценарій стає «власним».
use crate::config::Settings;

/// Готові сценарії в порядку показу.
pub const SCENARIOS: &[&str] = &["subs", "subs_tr", "dub", "dub_pro", "notes"];

/// Найбільше додаткових проходів редактора.
pub const MAX_EXTRA_REVIEW: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub diarization: bool,
    pub glossary: bool,
    pub gloss_check: bool,
    pub proofread: bool,
    pub translate: bool,
    pub review: bool,
    pub review_extra: u32,
    pub voices: bool,
    pub dub: bool,
    pub background: bool,
    pub summary: bool,
}

pub fn shape(id: &str) -> Shape {
    let bg = crate::stems::AVAILABLE;
    let base = Shape { diarization: false, glossary: false, gloss_check: false, proofread: true, translate: false, review: false,
                       review_extra: 0, voices: false, dub: false, background: false, summary: false };
    match id {
        // лише текст мовою оригіналу: транскрипт і субтитри
        "subs" => base,
        // субтитри мовою перекладу з глосарієм термінів
        "subs_tr" => Shape { glossary: true, translate: true, ..base },
        // повний дубляж
        "dub" => Shape { diarization: true, glossary: true, translate: true, dub: true, background: bg, ..base },
        // дубляж для публікації: перевірка глосарія, редактор двічі, голоси за мовцями
        "dub_pro" => Shape { diarization: true, glossary: true, gloss_check: true, translate: true, review: true, review_extra: 1,
                             voices: true, dub: true, background: bg, ..base },
        // конспект і підсумки без перекладу
        "notes" => Shape { diarization: true, summary: true, ..base },
        _ => shape("dub"),
    }
}

/// Етапи з налаштувань.
pub fn read(s: &Settings) -> Shape {
    Shape {
        diarization: s.trn_diarization,
        glossary: s.trn_auto_glossary,
        gloss_check: s.trn_gloss_pause,
        proofread: s.trn_proofread,
        translate: s.trn_translate || s.trn_dub,
        review: s.trn_review,
        review_extra: if s.trn_review { s.trn_review_extra.min(MAX_EXTRA_REVIEW) } else { 0 },
        voices: s.trn_voice_design,
        dub: s.trn_dub,
        background: s.trn_bg_separate,
        summary: s.trn_summary_short || s.trn_summary_detailed,
    }
}

/// Записує етапи в налаштування, тримаючи залежності: озвучка потребує перекладу, перевірка глосарія
/// потребує глосарія, голоси за мовцями потребують мовців і озвучки.
pub fn write(s: &mut Settings, mut sh: Shape) {
    if !sh.translate { sh.review = false; sh.dub = false; }
    if !sh.review { sh.review_extra = 0; }
    if !sh.glossary { sh.gloss_check = false; }
    if !sh.dub { sh.voices = false; sh.background = false; }
    if sh.voices { sh.diarization = true; }
    s.trn_diarization = sh.diarization;
    s.trn_auto_glossary = sh.glossary;
    s.trn_gloss_pause = sh.gloss_check;
    s.trn_proofread = sh.proofread;
    s.trn_translate = sh.translate;
    s.trn_review = sh.review;
    s.trn_review_extra = sh.review_extra.min(MAX_EXTRA_REVIEW);
    s.trn_voice_design = sh.voices;
    s.trn_dub = sh.dub;
    s.trn_bg_separate = sh.background && crate::stems::AVAILABLE;
    if sh.summary != (s.trn_summary_short || s.trn_summary_detailed) {
        s.trn_summary_short = sh.summary;
        s.trn_summary_detailed = sh.summary;
    }
    s.trn_scenario = current(s).unwrap_or("").to_string();
}

pub fn apply(s: &mut Settings, id: &str) {
    write(s, shape(id));
    s.trn_scenario = id.to_string();
}

/// Вмикає чи вимикає етап з урахуванням залежностей (увімкнена озвучка вмикає переклад тощо).
pub fn toggle(s: &mut Settings, node: &str, on: bool) {
    let mut sh = read(s);
    match node {
        "asr_speakers" => sh.diarization = on,
        "glossary" => sh.glossary = on,
        "gloss_check" => { sh.gloss_check = on; if on { sh.glossary = true; } }
        "proofread" => sh.proofread = on,
        "translate" => sh.translate = on,
        "review" => { sh.review = on; if on { sh.translate = true; } }
        "voices" => { sh.voices = on; if on { sh.dub = true; sh.translate = true; } }
        "tts" => { sh.dub = on; if on { sh.translate = true; } }
        "background" => { sh.background = on; if on { sh.dub = true; sh.translate = true; } }
        "summary" => sh.summary = on,
        _ => {}
    }
    write(s, sh);
}

/// Ще один прохід редактора (або перший, якщо редактора не було); `false`: прибрати останній.
pub fn add_review(s: &mut Settings, more: bool) {
    let mut sh = read(s);
    if more {
        if !sh.review { sh.review = true; sh.translate = true; } else { sh.review_extra = (sh.review_extra + 1).min(MAX_EXTRA_REVIEW); }
    } else if sh.review_extra > 0 { sh.review_extra -= 1; } else { sh.review = false; }
    write(s, sh);
}

/// Який готовий сценарій відповідає етапам у налаштуваннях (None: змінено вручну).
pub fn current(s: &Settings) -> Option<&'static str> {
    let now = read(s);
    SCENARIOS.iter().copied().find(|id| {
        let mut want = shape(id);
        want.background = want.background && crate::stems::AVAILABLE;
        want == now
    })
}

/// Що отримаєте на виході (ключі i18n), для підказки на полотні.
pub fn outputs(sh: &Shape) -> Vec<&'static str> {
    let mut v = vec!["sc.out_transcript"];
    if sh.translate { v.push("sc.out_translated"); }
    if sh.dub { v.push("sc.out_video"); }
    if sh.summary { v.push("sc.out_summary"); }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenarios_round_trip_and_dependencies() {
        let mut s = Settings::default();
        for id in SCENARIOS {
            apply(&mut s, id);
            assert_eq!(current(&s), Some(*id), "{id}");
            assert_eq!(s.trn_scenario, *id);
        }
        // лише субтитри: без перекладу й озвучки
        apply(&mut s, "subs");
        assert!(!s.trn_translate && !s.trn_dub && !s.trn_auto_glossary);
        // ще одна вичитка: сценарій стає власним
        apply(&mut s, "dub");
        let mut sh = read(&s);
        sh.review = true;
        sh.review_extra = 2;
        write(&mut s, sh);
        assert_eq!(current(&s), None);
        assert_eq!(s.trn_scenario, "");
        assert_eq!(s.trn_review_extra, 2);
        // озвучка без перекладу неможлива, вимкнений переклад вимикає й озвучку
        let mut sh = read(&s);
        sh.translate = false;
        write(&mut s, sh);
        assert!(!s.trn_dub && !s.trn_review && s.trn_review_extra == 0 && !s.trn_voice_design);
        toggle(&mut s, "tts", true);
        assert!(s.trn_translate && s.trn_dub);
        add_review(&mut s, true);
        add_review(&mut s, true);
        assert!(s.trn_review && s.trn_review_extra == 1);
        add_review(&mut s, false);
        add_review(&mut s, false);
        assert!(!s.trn_review);
    }
}
