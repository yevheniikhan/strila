//! Машинний переклад рядків і абзаців: DeepL API (Free і Pro), Gemini, локальна LLM (Ollama) або OpenRouter.
//!
//! DeepL: ключ Free закінчується на `:fx` і йде на api-free.deepl.com, інший на api.deepl.com.
//! Контекст (попередні рядки й терміни глосарія) передається в параметрі `context`: DeepL його не перекладає
//! й не рахує в оплату. Для живих субтитрів просимо модель з найменшою затримкою.
//! LLM отримують коротку інструкцію перекладача з термінами й контекстом і повертають лише переклад.

use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

/// Постачальники перекладу: (ключ, назва для інтерфейсу).
pub const PROVIDERS: &[(&str, &str)] = &[
    ("gemini", "Gemini"),
    ("deepl", "DeepL"),
    ("local", "Ollama"),
    ("openrouter", "OpenRouter"),
];

/// Ціна DeepL API Pro за мільйон символів (без щомісячної плати), USD.
pub const DEEPL_PRO_PER_M: f64 = 25.0;

#[derive(Clone, Default)]
pub struct Mt {
    /// «gemini», «deepl», «local», «openrouter»
    pub provider: String,
    /// модель для LLM: назва Gemini або `local/…`, `openrouter/…` (для «local» і «openrouter» можна без префікса)
    pub model: String,
    /// мова перекладу (код: uk, en, de…)
    pub target: String,
    /// мова оригіналу, якщо відома (інакше визначається сама)
    pub source: String,
    /// терміни «оригінал = переклад», по одному на рядок
    pub glossary: String,
    /// найменша затримка (живі субтитри) замість найвищої якості
    pub fast: bool,
    pub deepl_key: String,
    pub gemini_key: String,
}

pub fn is_free_key(key: &str) -> bool {
    key.trim().ends_with(":fx")
}

pub fn deepl_base(key: &str) -> &'static str {
    if is_free_key(key) { "https://api-free.deepl.com" } else { "https://api.deepl.com" }
}

/// Код мови перекладу для DeepL: англійська британська, португальська європейська, китайська спрощена.
pub fn deepl_target(code: &str) -> String {
    let base = code.split(['-', '_']).next().unwrap_or("").to_lowercase();
    match base.as_str() {
        "en" => "EN-GB".into(),
        "pt" => "PT-PT".into(),
        "zh" => "ZH-HANS".into(),
        "" => "EN-GB".into(),
        b => b.to_uppercase(),
    }
}

/// Код мови оригіналу для DeepL (без варіанта); порожньо або «auto» = визначити самому.
pub fn deepl_source(code: &str) -> Option<String> {
    let base = code.split(['-', '_']).next().unwrap_or("").to_lowercase();
    if base.is_empty() || base == "auto" { None } else { Some(base.to_uppercase()) }
}

fn agent(secs: u64) -> ureq::Agent {
    crate::net::agent_builder().timeout_connect(Duration::from_secs(8)).timeout_read(Duration::from_secs(secs)).build()
}

fn deepl_err(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(403, _) => crate::i18n::t("mt.deepl_403").into(),
        ureq::Error::Status(456, _) => crate::i18n::t("mt.deepl_456").into(),
        ureq::Error::Status(429, _) => crate::i18n::t("mt.deepl_429").into(),
        ureq::Error::Status(code, r) => {
            let body = r.into_string().unwrap_or_default();
            let msg = serde_json::from_str::<Value>(&body).ok()
                .and_then(|v| v["message"].as_str().map(str::to_string))
                .unwrap_or(body);
            format!("DeepL {code}: {}", msg.chars().take(200).collect::<String>())
        }
        ureq::Error::Transport(t) => format!("DeepL: {t}"),
    }
}

/// Тіло запиту DeepL `/v2/translate`.
pub fn deepl_body(texts: &[&str], target: &str, source: &str, context: &str, fast: bool) -> Value {
    let mut b = json!({ "text": texts, "target_lang": deepl_target(target) });
    if let Some(s) = deepl_source(source) { b["source_lang"] = json!(s); }
    if !context.trim().is_empty() { b["context"] = json!(context); }
    b["model_type"] = json!(if fast { "latency_optimized" } else { "prefer_quality_optimized" });
    b
}

/// Переклад кількох рядків одним запитом DeepL.
pub fn deepl_translate(key: &str, texts: &[&str], target: &str, source: &str, context: &str, fast: bool) -> Result<Vec<String>, String> {
    if key.trim().is_empty() {
        return Err(crate::i18n::t("mt.deepl_no_key").into());
    }
    let url = format!("{}/v2/translate", deepl_base(key));
    let body = deepl_body(texts, target, source, context, fast);
    let r = agent(if fast { 10 } else { 60 }).post(&url)
        .set("Authorization", &format!("DeepL-Auth-Key {}", key.trim()))
        .send_json(body).map_err(deepl_err)?;
    let v: Value = r.into_json().map_err(|e| e.to_string())?;
    let out: Vec<String> = v["translations"].as_array().map(|a| a.iter()
        .map(|x| x["text"].as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
    if out.len() != texts.len() {
        return Err("DeepL: unexpected response".into());
    }
    if !is_free_key(key) {
        let chars: usize = texts.iter().map(|t| t.chars().count()).sum();
        crate::costs::add(chars as f64 * DEEPL_PRO_PER_M / 1e6);
    }
    Ok(out)
}

/// Використано й ліміт символів у поточному періоді DeepL.
pub fn deepl_usage(key: &str) -> Result<(u64, u64), String> {
    if key.trim().is_empty() {
        return Err(crate::i18n::t("mt.deepl_no_key").into());
    }
    let url = format!("{}/v2/usage", deepl_base(key));
    let r = agent(15).get(&url).set("Authorization", &format!("DeepL-Auth-Key {}", key.trim())).call().map_err(deepl_err)?;
    let v: Value = r.into_json().map_err(|e| e.to_string())?;
    Ok((v["character_count"].as_u64().unwrap_or(0), v["character_limit"].as_u64().unwrap_or(0)))
}

/// Інструкція й запит для перекладу мовною моделлю.
pub fn llm_prompts(text: &str, target: &str, source: &str, context: &str, glossary: &str) -> (String, String) {
    let tname = crate::dub::lang_name(target);
    let mut sys = format!(
        "You are a professional interpreter. Translate the user's text into {tname}. \
         Keep the meaning, names, numbers and the speaker's register; do not add, explain or summarise. \
         If the text is a fragment of live speech, translate it as a fragment. \
         Reply with the translation only, no quotes, no notes."
    );
    if !source.is_empty() && source != "auto" {
        sys.push_str(&format!(" The source language is {}.", crate::dub::lang_name(source)));
    }
    if !glossary.trim().is_empty() {
        sys.push_str("\nUse these term translations exactly:\n");
        sys.push_str(glossary.trim());
    }
    let user = if context.trim().is_empty() {
        text.to_string()
    } else {
        format!("[Previous lines, for context only, do not translate]\n{}\n[Translate this]\n{text}", context.trim())
    };
    (sys, user)
}

/// Прибирає з відповіді моделі лапки, «міркування» й підписи на кшталт «Translation:».
pub fn clean(out: &str) -> String {
    let s = crate::oai::strip_think(out);
    let mut s = s.trim();
    for pre in ["Translation:", "Переклад:", "Translated text:"] {
        if let Some(r) = s.strip_prefix(pre) { s = r.trim(); }
    }
    let pairs = [('"', '"'), ('«', '»'), ('“', '”')];
    for (a, b) in pairs {
        if s.len() > 2 && s.starts_with(a) && s.ends_with(b) && s.matches(a).count() <= 1 + (a == b) as usize {
            s = s[a.len_utf8()..s.len() - b.len_utf8()].trim();
        }
    }
    s.to_string()
}

impl Mt {
    /// Повна назва моделі для LLM (з префіксом маршруту для Ollama й OpenRouter).
    pub fn llm_model(&self) -> String {
        let m = self.model.trim();
        match self.provider.as_str() {
            "local" if !m.starts_with("local/") => format!("local/{m}"),
            "openrouter" if !m.starts_with("openrouter/") => format!("openrouter/{m}"),
            _ => m.to_string(),
        }
    }

    /// Чи вистачає налаштувань (ключа, моделі) для роботи.
    pub fn ready(&self) -> Result<(), String> {
        match self.provider.as_str() {
            "deepl" if self.deepl_key.trim().is_empty() => Err(crate::i18n::t("mt.deepl_no_key").into()),
            "gemini" if self.gemini_key.trim().is_empty() => Err(crate::i18n::t("conn.need_key").into()),
            "local" | "openrouter" | "gemini" if self.model.trim().is_empty() => Err(crate::i18n::t("mt.no_model").into()),
            _ => Ok(()),
        }
    }

    /// Перекладає один фрагмент; `context` — попередні рядки (не перекладаються).
    pub fn translate(&self, text: &str, context: &str) -> Result<String, String> {
        if text.trim().is_empty() {
            return Ok(String::new());
        }
        self.ready()?;
        if self.provider == "deepl" {
            let ctx = if self.glossary.trim().is_empty() { context.to_string() } else { format!("{}\nTerms:\n{}", context, self.glossary.trim()) };
            return deepl_translate(&self.deepl_key, &[text], &self.target, &self.source, &ctx, self.fast)
                .map(|mut v| v.remove(0));
        }
        let (sys, user) = llm_prompts(text, &self.target, &self.source, context, &self.glossary);
        let model = self.llm_model();
        let out = if crate::oai::is_routed(&model) {
            let cancel = Arc::new(AtomicBool::new(false));
            crate::oai::generate(&model, &sys, &user, false, &cancel).map_err(|e| e.message)?
        } else {
            let c = crate::genai::Client::new(&self.gemini_key);
            let o = c.generate(&model, &sys, &user, false, if self.fast { "minimal" } else { "" }).map_err(|e| e.message)?;
            crate::costs::add(crate::costs::tokens(&model, o.tokens_in, o.tokens_out));
            o
        };
        Ok(clean(&out.text))
    }
}

/// Перекладач живих рядків у власному потоці: рядки йдуть по черзі, переклад повертається через `on`.
/// Тримає кілька попередніх рядків як контекст; якщо черга росте (повільна модель), зливає рядки докупи.
pub struct LiveMt {
    tx: std::sync::mpsc::Sender<Piece>,
}

/// Рядок для перекладу: канал, текст, початок і кінець (с від старту запису).
type Piece = (usize, String, f64, f64);

/// Готовий переклад: канал, оригінал, початок, кінець, переклад або помилка.
pub type OnMt = Arc<dyn Fn(usize, String, f64, f64, Result<String, String>) + Send + Sync>;

impl LiveMt {
    pub fn start(mt: Mt, on: OnMt) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<Piece>();
        std::thread::Builder::new().name("live-mt".into()).spawn(move || {
            let mut ctx: [std::collections::VecDeque<String>; 2] = Default::default();
            while let Ok(first) = rx.recv() {
                // що накопичилося в черзі, перекладаємо разом (по каналах), щоб не відставати від мовця
                let mut batch = vec![first];
                while let Ok(x) = rx.try_recv() { batch.push(x); }
                for chan in 0..2 {
                    let parts: Vec<&Piece> = batch.iter().filter(|p| p.0 == chan).collect();
                    let (Some(a), Some(b)) = (parts.first(), parts.last()) else { continue };
                    let text = parts.iter().map(|p| p.1.as_str()).collect::<Vec<_>>().join(" ");
                    let (start, end) = (a.2, b.3);
                    let context: Vec<String> = ctx[chan].iter().cloned().collect();
                    let r = mt.translate(&text, &context.join("\n"));
                    ctx[chan].push_back(text.clone());
                    while ctx[chan].len() > 3 { ctx[chan].pop_front(); }
                    on(chan, text, start, end, r);
                }
            }
        }).ok();
        LiveMt { tx }
    }

    pub fn push(&self, ch: usize, text: &str, start: f64, end: f64) {
        if !text.trim().is_empty() {
            let _ = self.tx.send((ch.min(1), text.to_string(), start, end));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deepl_codes_body_and_clean() {
        assert_eq!(deepl_base("abc:fx"), "https://api-free.deepl.com");
        assert_eq!(deepl_base("abc"), "https://api.deepl.com");
        assert_eq!(deepl_target("en"), "EN-GB");
        assert_eq!(deepl_target("uk"), "UK");
        assert_eq!(deepl_target("pt-BR"), "PT-PT");
        assert_eq!(deepl_source("auto"), None);
        assert_eq!(deepl_source("en-US").as_deref(), Some("EN"));
        let b = deepl_body(&["Hello"], "uk", "en", "ctx", true);
        assert_eq!(b["target_lang"], "UK");
        assert_eq!(b["source_lang"], "EN");
        assert_eq!(b["context"], "ctx");
        assert_eq!(b["model_type"], "latency_optimized");
        let b = deepl_body(&["Hi"], "de", "", "", false);
        assert!(b.get("source_lang").is_none() && b.get("context").is_none());
        assert_eq!(clean("Translation: «Привіт, світе»"), "Привіт, світе");
        assert_eq!(clean("<think>x</think>\n\"Добрий день\""), "Добрий день");
        assert_eq!(clean("«Ліс» і «поле»"), "«Ліс» і «поле»");
        let (s, u) = llm_prompts("Hello", "uk", "en", "Earlier line", "oak = дуб");
        assert!(s.contains("oak = дуб") && u.contains("Earlier line") && u.ends_with("Hello"));
        let m = Mt { provider: "local".into(), model: "gemma4:12b".into(), ..Default::default() };
        assert_eq!(m.llm_model(), "local/gemma4:12b");
    }
}
