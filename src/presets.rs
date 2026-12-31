//! Загальний режим роботи: усе онлайн (якісно або дешевше) чи все офлайн (на відеокарті або процесорі).
//! Режим заповнює рушії й моделі всіх етапів у всіх режимах; окремий рядок можна змінити вручну,
//! тоді режим стає «власний».

use crate::config::Settings;

pub struct Mode {
    pub key: &'static str,
    pub online: bool,
}

pub const MODES: &[Mode] = &[
    Mode { key: "online_quality", online: true },
    Mode { key: "online_cheap", online: true },
    Mode { key: "offline_gpu", online: false },
    Mode { key: "offline_cpu", online: false },
];

pub fn is_offline(s: &Settings) -> bool {
    s.work_mode.starts_with("offline")
}

/// Локальні моделі, які ставить кожен офлайн-режим: (мовна модель для перекладу, для текстів, рушій озвучки, розпізнавання файлів).
fn offline_models(gpu: bool) -> (&'static str, &'static str, &'static str, &'static str) {
    if gpu {
        ("translategemma:12b", "gemma4:12b", "omnivoice", "parakeet")
    } else {
        ("translategemma:4b", "qwen3.5:4b", "piper", "tinyasr")
    }
}

/// Заповнює всі етапи під режим.
pub fn apply(s: &mut Settings, key: &str, deepl_key: bool) {
    s.work_mode = key.to_string();
    match key {
        "online_quality" | "online_cheap" => {
            let cheap = key == "online_cheap";
            crate::vtx::apply(s, if cheap { "economy" } else { "premium" });
            s.cap_engine = "gemini".into();
            s.meet_live = "gemini".into();
            s.ov_voice_engine = "gemini".into();
            let m = crate::catalog::preset(if cheap { "economy" } else { "standard" });
            if !m.translate.is_empty() { s.mt_gemini_model = m.translate.clone(); }
            if !m.proofread.is_empty() { s.trn_text_model = m.proofread.clone(); s.ov_model = m.proofread.clone(); }
            // DeepL дешевший і швидший для живих рядків, якщо є ключ; інакше Gemini
            s.mt_provider = if deepl_key && cheap { "deepl".into() } else { "gemini".into() };
            // підказки, рецензент субтитрів і агент браузера: швидкі моделі рівня
            let fast = if cheap { m.translate.clone() } else { crate::catalog::preset("standard").translate };
            if !fast.is_empty() {
                s.hints_model = fast.clone();
                s.rev_model = fast.clone();
                s.br_model = if cheap { fast } else { "gemini-3.8-flash".into() };
            }
            s.hints_search = !cheap;
            s.rev_search = !cheap;
        }
        _ => {
            let gpu = key == "offline_gpu";
            let (mt, text, tts, asr) = offline_models(gpu);
            crate::vtx::apply(s, "local");
            s.local_llm_model = mt.into();
            let routed = format!("local/{text}");
            s.trn_text_model = routed.clone();
            s.trn_proof_model = routed.clone();
            s.trn_gloss_model = routed.clone();
            s.trn_voice_model = routed.clone();
            s.ov_model = routed.clone();
            s.hints_model = routed.clone();
            s.rev_model = routed.clone();
            s.br_model = routed;
            s.hints_search = false;
            s.rev_search = false;
            s.trn_search = false;
            s.ov_search = false;
            s.trn_whisper_model = if gpu { crate::whisper::DEFAULT_MODEL.into() } else { "small".into() };
            s.trn_local_asr = asr.into();
            s.cap_engine = "tinyasr".into();
            s.meet_live = "tinyasr".into();
            s.mt_provider = "local".into();
            s.mt_local_model = mt.into();
            s.local_tts_engine = tts.into();
            s.local_tts_url = crate::localtts::url();
            s.local_tts_model = tts.into();
            s.local_tts_voice = crate::localtts::engine(tts).voice.into();
            s.ov_voice_engine = "local".into();
        }
    }
}

/// Чи збігаються налаштування з режимом за тим, куди йдуть дані: рушії кожного етапу (хмара чи цей комп'ютер).
/// Вибір конкретної хмарної чи локальної моделі в межах того самого рушія режим не порушує.
pub fn matches(s: &Settings, key: &str, deepl_key: bool) -> bool {
    let mut x = s.clone();
    apply(&mut x, key, deepl_key);
    let local = |m: &str| crate::oai::is_local(m);
    x.cap_engine == s.cap_engine && x.meet_live == s.meet_live && x.mt_provider == s.mt_provider
        && x.trn_engine == s.trn_engine && x.trn_translate_engine == s.trn_translate_engine
        && x.ov_voice_engine == s.ov_voice_engine
        && (x.trn_tts_engine == s.trn_tts_engine || (s.trn_tts_engine == "live" && x.trn_tts_engine == "gemini"))
        && local(&x.trn_text_model) == local(&s.trn_text_model)
        && local(&x.ov_model) == local(&s.ov_model)
        && local(&x.hints_model) == local(&s.hints_model)
}

/// Що треба встановити для офлайн-режиму: (що, підказка) — порожньо, якщо все є.
pub fn missing(s: &Settings) -> Vec<String> {
    if !is_offline(s) {
        return vec![];
    }
    let mut v = vec![];
    if crate::tinyasr::installed().is_empty() {
        v.push("TinyASR".to_string());
    }
    if s.trn_local_asr == "parakeet" && crate::parakeet::AVAILABLE && !crate::parakeet::installed() {
        v.push("Parakeet".to_string());
    }
    let have = crate::oai::installed_local();
    for m in [s.mt_local_model.clone(), s.trn_text_model.trim_start_matches("local/").to_string()] {
        if !m.is_empty() && !have.iter().any(|h| h == &m || h.trim_end_matches(":latest") == m) && !v.contains(&m) {
            v.push(m);
        }
    }
    if !crate::localtts::installed(&s.local_tts_engine) {
        v.push(crate::localtts::engine(&s.local_tts_engine).name.to_string());
    }
    v
}

/// Чи є відеокарта для локальних моделей (NVIDIA на Windows і Linux, Apple Silicon на Mac).
pub fn has_gpu() -> bool {
    use std::sync::OnceLock;
    static GPU: OnceLock<bool> = OnceLock::new();
    *GPU.get_or_init(|| {
        if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            return true;
        }
        let mut c = std::process::Command::new("nvidia-smi");
        c.arg("-L").stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        c.output().map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains("GPU")).unwrap_or(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_fill_every_stage() {
        let mut s = Settings::default();
        apply(&mut s, "offline_cpu", false);
        assert!(is_offline(&s) && s.cap_engine == "tinyasr" && s.mt_provider == "local" && s.trn_engine == "whisper");
        assert!(s.trn_text_model.starts_with("local/") && s.ov_voice_engine == "local" && s.local_tts_engine == "piper");
        assert!(matches(&s, "offline_cpu", false) && !matches(&s, "online_quality", false));
        let mut g = s.clone();
        apply(&mut g, "offline_gpu", false);
        assert!(g.mt_local_model != s.mt_local_model && g.local_tts_engine == "omnivoice");
        apply(&mut s, "online_cheap", true);
        assert_eq!(s.mt_provider, "deepl");
        assert!(!is_offline(&s) && s.cap_engine == "gemini" && s.trn_engine == "gemini");
        apply(&mut s, "online_quality", true);
        assert_eq!(s.mt_provider, "gemini");
        assert!(matches(&s, "online_quality", true));
        // інша хмарна модель режим не ламає, інший рушій ламає
        s.trn_text_model = "gemini-3.5-flash-lite".into();
        assert!(matches(&s, "online_quality", true));
        s.cap_engine = "whisper".into();
        assert!(!matches(&s, "online_quality", true));
    }
}
