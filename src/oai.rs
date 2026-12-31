//! Інші постачальники моделей для текстових етапів (вичитка, глосарій, переклад, підсумки, підказки):
//! * `local/<модель>`: локальний сервер. Ollama (рідний API: вимкнене «міркування», потрібне вікно
//!   контексту) або будь-який OpenAI-сумісний (llama.cpp, LM Studio, vLLM).
//! * `openrouter/<автор>/<модель>`: OpenRouter (сотні моделей за одним ключем, пошук у мережі).
//!
//! Назва моделі сама вирішує, куди йде запит, тож усі етапи працюють з будь-якою моделлю без змін.
//! Ключ Google сюди ніколи не передається.

use crate::genai::{ApiError, GenOut};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;

pub const LOCAL: &str = "local/";
pub const OPENROUTER: &str = "openrouter/";
pub const OPENROUTER_BASE: &str = "https://openrouter.ai/api/v1";
/// Адреса STRILA для рейтингів OpenRouter.
const APP_URL: &str = "https://github.com/yevheniikhan/strila";

#[derive(Clone, Debug, Default)]
pub struct Providers {
    /// OpenAI-сумісна адреса локального сервера (Ollama: http://localhost:11434/v1)
    pub local_url: String,
    pub openrouter_key: String,
}

fn providers() -> &'static RwLock<Providers> {
    static P: OnceLock<RwLock<Providers>> = OnceLock::new();
    P.get_or_init(Default::default)
}

pub fn set_local_url(url: &str) {
    providers().write().unwrap().local_url = url.trim().to_string();
}

pub fn set_openrouter_key(key: &str) {
    providers().write().unwrap().openrouter_key = key.trim().to_string();
}

pub fn local_url() -> String {
    let u = providers().read().unwrap().local_url.clone();
    if u.is_empty() { "http://localhost:11434/v1".into() } else { u }
}

pub fn openrouter_key() -> String {
    providers().read().unwrap().openrouter_key.clone()
}

pub fn is_routed(model: &str) -> bool {
    model.starts_with(LOCAL) || model.starts_with(OPENROUTER)
}

pub fn is_local(model: &str) -> bool {
    model.starts_with(LOCAL)
}

/// Корінь сервера без `/v1` (для рідного API Ollama).
pub fn root(url: &str) -> String {
    let u = url.trim().trim_end_matches('/');
    u.strip_suffix("/v1").unwrap_or(u).to_string()
}

fn v1(url: &str) -> String {
    format!("{}/v1", root(url))
}

fn agent(read_secs: u64) -> ureq::Agent {
    crate::net::agent_builder().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(read_secs)).build()
}

/// Локальний агент не йде через проксі (localhost).
fn local_agent(read_secs: u64) -> ureq::Agent {
    crate::net::agent_builder().try_proxy_from_env(false).timeout_connect(Duration::from_secs(5)).timeout_read(Duration::from_secs(read_secs)).build()
}

fn err(e: ureq::Error) -> ApiError {
    match e {
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            let msg = serde_json::from_str::<Value>(&body).ok()
                .and_then(|v| v["error"]["message"].as_str().or(v["error"].as_str()).map(String::from))
                .unwrap_or_else(|| body.chars().take(300).collect());
            ApiError { status: code, message: msg }
        }
        other => ApiError { status: 0, message: other.to_string() },
    }
}

/// Прибирає блоки міркувань, якщо сервер повернув їх у тексті.
pub fn strip_think(s: &str) -> String {
    let mut out = s.to_string();
    for (a, b) in [("<think>", "</think>"), ("<|channel>thought", "<channel|>")] {
        while let Some(i) = out.find(a) {
            match out[i..].find(b) {
                Some(j) => out.replace_range(i..i + j + b.len(), ""),
                None => { out.truncate(i); break; }
            }
        }
    }
    out.trim().to_string()
}

/// Скільки контексту попросити в Ollama: вистачає на запит і відповідь (типові 4 тис. обрізали б текст мовчки).
pub fn ctx_for(chars: usize) -> u32 {
    let need = (chars / 3) as u32 + 6000;
    need.clamp(8192, 65536).next_power_of_two().min(65536)
}

/// Запит у потоці, який скасування перериває одразу.
fn run_cancellable<T: Send + 'static>(cancel: &Arc<AtomicBool>, f: impl FnOnce() -> Result<T, ApiError> + Send + 'static) -> Result<T, ApiError> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("oai-req".into()).spawn(move || { let _ = tx.send(f()); })
        .map_err(|e| ApiError { status: 0, message: e.to_string() })?;
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(r) => return r,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if cancel.load(Ordering::Relaxed) {
                    return Err(ApiError { status: 0, message: crate::i18n::t("trn.cancelled").into() });
                }
            }
            Err(_) => return Err(ApiError { status: 0, message: "request thread ended".into() }),
        }
    }
}

/// Генерація тексту моделлю `local/…` чи `openrouter/…`.
pub fn generate(model: &str, system: &str, user: &str, search: bool, cancel: &Arc<AtomicBool>) -> Result<GenOut, ApiError> {
    let p = providers().read().unwrap().clone();
    if let Some(name) = model.strip_prefix(LOCAL) {
        let url = if p.local_url.is_empty() { "http://localhost:11434/v1".to_string() } else { p.local_url.clone() };
        let (name, system, user) = (name.to_string(), system.to_string(), user.to_string());
        let started = std::time::Instant::now();
        let r = run_cancellable(cancel, move || local_chat(&url, &name, &system, &user));
        log::debug!("local {model}: {} ms, {}", started.elapsed().as_millis(), if r.is_ok() { "OK" } else { "error" });
        return r;
    }
    if let Some(name) = model.strip_prefix(OPENROUTER) {
        if p.openrouter_key.is_empty() {
            return Err(ApiError { status: 401, message: crate::i18n::t("or.no_key").into() });
        }
        let (name, system, user, key) = (name.to_string(), system.to_string(), user.to_string(), p.openrouter_key.clone());
        let mut delay = 2;
        let mut last = ApiError { status: 0, message: "no attempt".into() };
        for _ in 0..3 {
            let (n, s, u, k) = (name.clone(), system.clone(), user.clone(), key.clone());
            match run_cancellable(cancel, move || openrouter_chat(&k, &n, &s, &u, search)) {
                Ok(v) => return Ok(v),
                Err(e) if e.retryable() => { last = e; std::thread::sleep(Duration::from_secs(delay)); delay *= 3; }
                Err(e) => return Err(e),
            }
        }
        return Err(last);
    }
    Err(ApiError { status: 0, message: format!("unknown provider for {model}") })
}

fn messages(system: &str, user: &str) -> Value {
    let mut m = vec![];
    if !system.is_empty() { m.push(json!({"role": "system", "content": system})); }
    m.push(json!({"role": "user", "content": user}));
    Value::Array(m)
}

/// Локальний сервер: спершу рідний API Ollama (без «міркувань», із потрібним контекстом), інакше OpenAI-сумісний.
pub fn local_chat(url: &str, model: &str, system: &str, user: &str) -> Result<GenOut, ApiError> {
    let a = local_agent(60 * 30);
    let body = json!({
        "model": model, "messages": messages(system, user), "stream": false, "think": false,
        "options": {"temperature": 0.2, "num_ctx": ctx_for(system.len() + user.len())}
    });
    match a.post(&format!("{}/api/chat", root(url))).send_json(body) {
        Ok(r) => {
            let v: Value = r.into_json().map_err(|e| ApiError { status: 0, message: e.to_string() })?;
            return Ok(GenOut {
                text: strip_think(v["message"]["content"].as_str().unwrap_or("")),
                tokens_in: v["prompt_eval_count"].as_u64().unwrap_or(0),
                tokens_out: v["eval_count"].as_u64().unwrap_or(0),
                ..Default::default()
            });
        }
        // не Ollama (404) або модель не знає параметра think: пробуємо OpenAI-сумісний шлях
        Err(ureq::Error::Status(code, _)) if code == 404 || code == 400 => {}
        Err(e) => return Err(err(e)),
    }
    let body = json!({"model": model, "messages": messages(system, user), "temperature": 0.2, "stream": false});
    let v: Value = a.post(&format!("{}/chat/completions", v1(url))).send_json(body).map_err(err)?
        .into_json().map_err(|e| ApiError { status: 0, message: e.to_string() })?;
    Ok(GenOut {
        text: strip_think(v["choices"][0]["message"]["content"].as_str().unwrap_or("")),
        tokens_in: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
        tokens_out: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        ..Default::default()
    })
}

/// OpenRouter: Chat Completions; пошук у мережі як серверний інструмент `openrouter:web_search`.
fn openrouter_chat(key: &str, model: &str, system: &str, user: &str, search: bool) -> Result<GenOut, ApiError> {
    let mut body = json!({"model": model, "messages": messages(system, user), "temperature": 0.2});
    if search {
        body["tools"] = json!([{"type": "openrouter:web_search", "parameters": {"max_results": 5}}]);
    }
    let r = agent(60 * 15).post(&format!("{OPENROUTER_BASE}/chat/completions"))
        .set("Authorization", &format!("Bearer {key}"))
        .set("HTTP-Referer", APP_URL)
        .set("X-OpenRouter-Title", "STRILA")
        .send_json(body.clone());
    let v: Value = match r {
        Ok(r) => r.into_json().map_err(|e| ApiError { status: 0, message: e.to_string() })?,
        // модель не вміє інструментів: без пошуку
        Err(ureq::Error::Status(400, _)) if search => return openrouter_chat(key, model, system, user, false),
        Err(e) => return Err(err(e)),
    };
    if let Some(e) = v.get("error") {
        return Err(ApiError { status: e["code"].as_u64().unwrap_or(0) as u16, message: e["message"].as_str().unwrap_or("error").to_string() });
    }
    let msg = &v["choices"][0]["message"];
    let sources = msg["annotations"].as_array().map(|a| a.iter().filter_map(|x| {
        let c = &x["url_citation"];
        let url = c["url"].as_str().or(x["url"].as_str())?;
        Some((c["title"].as_str().or(x["title"].as_str()).unwrap_or(url).to_string(), url.to_string()))
    }).collect()).unwrap_or_default();
    Ok(GenOut {
        text: strip_think(msg["content"].as_str().unwrap_or("")),
        sources,
        tokens_in: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
        tokens_out: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        ..Default::default()
    })
}

// ------------------------------------------------------------------ OpenRouter: ключ і моделі

#[derive(Clone, Debug, Default)]
pub struct OrModel {
    pub id: String,
    pub name: String,
    /// USD за 1 млн токенів (вхід, вихід)
    pub price: (f64, f64),
    pub context: u64,
}

pub fn parse_or_models(v: &Value) -> Vec<OrModel> {
    v["data"].as_array().cloned().unwrap_or_default().iter().filter_map(|m| {
        let id = m["id"].as_str()?.to_string();
        let p = |k: &str| m["pricing"][k].as_str().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0).max(0.0) * 1e6;
        Some(OrModel { name: m["name"].as_str().unwrap_or(&id).to_string(), price: (p("prompt"), p("completion")),
                       context: m["context_length"].as_u64().unwrap_or(0), id })
    }).collect()
}

fn or_cache() -> &'static RwLock<Vec<OrModel>> {
    static C: OnceLock<RwLock<Vec<OrModel>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// Текстові моделі OpenRouter (каталог відкритий, ключ не потрібен).
pub fn refresh_openrouter_models() -> Result<usize, String> {
    let v: Value = agent(60).get(&format!("{OPENROUTER_BASE}/models")).call().map_err(|e| e.to_string())?.into_json().map_err(|e| e.to_string())?;
    let list = parse_or_models(&v);
    let n = list.len();
    *or_cache().write().unwrap() = list;
    Ok(n)
}

pub fn openrouter_models() -> Vec<OrModel> {
    or_cache().read().unwrap().clone()
}

/// Ціна моделі OpenRouter з кешу каталогу.
pub fn openrouter_price(id: &str) -> Option<(f64, f64)> {
    let id = id.strip_prefix(OPENROUTER).unwrap_or(id);
    or_cache().read().unwrap().iter().find(|m| m.id == id).map(|m| m.price)
}

/// Перевірка ключа: залишок кредитів (USD) або None, якщо ліміту немає.
pub fn openrouter_key_info(key: &str) -> Result<(Option<f64>, f64), String> {
    let v: Value = agent(30).get(&format!("{OPENROUTER_BASE}/key")).set("Authorization", &format!("Bearer {}", key.trim()))
        .call().map_err(|e| err(e).to_string())?.into_json().map_err(|e| e.to_string())?;
    let d = &v["data"];
    Ok((d["limit_remaining"].as_f64(), d["usage"].as_f64().unwrap_or(0.0)))
}

// ------------------------------------------------------------------ Ollama: встановлені моделі

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalModel {
    pub name: String,
    pub size: u64,
    pub modified: String,
    pub params: String,
    pub quant: String,
    pub family: String,
    /// sha256 маніфесту (для перевірки оновлень у реєстрі Ollama)
    pub digest: String,
}

pub fn parse_tags(v: &Value) -> Vec<LocalModel> {
    v["models"].as_array().cloned().unwrap_or_default().iter().filter_map(|m| {
        Some(LocalModel {
            name: m["name"].as_str().or(m["model"].as_str())?.to_string(),
            size: m["size"].as_u64().unwrap_or(0),
            modified: m["modified_at"].as_str().unwrap_or("").chars().take(10).collect(),
            params: m["details"]["parameter_size"].as_str().unwrap_or("").to_string(),
            quant: m["details"]["quantization_level"].as_str().unwrap_or("").to_string(),
            family: m["details"]["family"].as_str().unwrap_or("").to_string(),
            digest: m["digest"].as_str().unwrap_or("").trim_start_matches("sha256:").to_string(),
        })
    }).collect()
}

fn tags_cache() -> &'static RwLock<Vec<LocalModel>> {
    static C: OnceLock<RwLock<Vec<LocalModel>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// Адреса маніфесту моделі в реєстрі Ollama (None для моделей з Hugging Face та інших реєстрів).
pub fn registry_manifest_url(name: &str) -> Option<String> {
    if name.starts_with("hf.co/") || name.contains('.') && name.split('/').next().is_some_and(|h| h.contains('.')) {
        return None;
    }
    let (repo, tag) = name.rsplit_once(':').unwrap_or((name, "latest"));
    let repo = if repo.contains('/') { repo.to_string() } else { format!("library/{repo}") };
    Some(format!("https://registry.ollama.ai/v2/{repo}/manifests/{tag}"))
}

/// sha256 маніфесту моделі в реєстрі Ollama: якщо відрізняється від локального, є новіша версія.
pub fn ollama_remote_digest(name: &str) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let url = registry_manifest_url(name).ok_or_else(|| "not in the Ollama registry".to_string())?;
    let r = agent(20).get(&url).set("Accept", "application/vnd.docker.distribution.manifest.v2+json")
        .call().map_err(|e| e.to_string())?;
    let mut body = Vec::new();
    std::io::Read::read_to_end(&mut r.into_reader(), &mut body).map_err(|e| e.to_string())?;
    Ok(Sha256::digest(&body).iter().map(|b| format!("{b:02x}")).collect())
}

/// Версія Ollama, якщо сервер відповідає.
pub fn ollama_version(url: &str) -> Result<String, String> {
    let v: Value = local_agent(5).get(&format!("{}/api/version", root(url))).call().map_err(|e| e.to_string())?.into_json().map_err(|e| e.to_string())?;
    Ok(v["version"].as_str().unwrap_or("?").to_string())
}

/// Встановлені моделі (і кеш для вибору моделей у сценаріях).
pub fn ollama_tags(url: &str) -> Result<Vec<LocalModel>, String> {
    let v: Value = local_agent(10).get(&format!("{}/api/tags", root(url))).call().map_err(|e| e.to_string())?.into_json().map_err(|e| e.to_string())?;
    let list = parse_tags(&v);
    *tags_cache().write().unwrap() = list.clone();
    Ok(list)
}

/// Назви встановлених локальних моделей з останньої перевірки.
pub fn installed_local() -> Vec<String> {
    tags_cache().read().unwrap().iter().map(|m| m.name.clone()).collect()
}

/// Завантаження чи оновлення моделі (те саме: Ollama докачує лише змінені шари).
/// `progress(стан, завантажено, усього)`.
pub fn ollama_pull(url: &str, name: &str, progress: &dyn Fn(&str, u64, u64), cancel: &AtomicBool) -> Result<(), String> {
    let r = local_agent(60 * 60).post(&format!("{}/api/pull", root(url))).send_json(json!({"model": name, "stream": true}))
        .map_err(|e| err(e).to_string())?;
    let reader = BufReader::new(r.into_reader());
    for line in reader.lines() {
        if cancel.load(Ordering::Relaxed) {
            return Err(crate::i18n::t("trn.cancelled").into());
        }
        let line = line.map_err(|e| e.to_string())?;
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        if let Some(e) = v["error"].as_str() {
            return Err(e.to_string());
        }
        progress(v["status"].as_str().unwrap_or(""), v["completed"].as_u64().unwrap_or(0), v["total"].as_u64().unwrap_or(0));
        if v["status"].as_str() == Some("success") {
            return Ok(());
        }
    }
    Ok(())
}

pub fn ollama_delete(url: &str, name: &str) -> Result<(), String> {
    local_agent(30).delete(&format!("{}/api/delete", root(url))).send_json(json!({"model": name})).map_err(|e| err(e).to_string())?;
    tags_cache().write().unwrap().retain(|m| m.name != name);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routing_parsing_and_helpers() {
        assert_eq!(registry_manifest_url("gemma4:12b").as_deref(), Some("https://registry.ollama.ai/v2/library/gemma4/manifests/12b"));
        assert_eq!(registry_manifest_url("user/model").as_deref(), Some("https://registry.ollama.ai/v2/user/model/manifests/latest"));
        assert!(registry_manifest_url("hf.co/org/m:Q4").is_none());
        assert!(is_routed("local/qwen3.5:9b") && is_routed("openrouter/qwen/qwen3.5-27b") && !is_routed("gemini-4-carbon"));
        assert_eq!(root("http://localhost:11434/v1/"), "http://localhost:11434");
        assert_eq!(strip_think("<think>hmm</think>\nВідповідь"), "Відповідь");
        assert!(ctx_for(100) >= 8192 && ctx_for(10_000_000) == 65536);
        let tags = parse_tags(&json!({"models": [{"name": "qwen3.5:9b", "size": 6600000000u64, "modified_at": "2026-12-01T10:00:00Z",
            "details": {"parameter_size": "9B", "quantization_level": "Q4_K_M", "family": "qwen35"}}]}));
        assert_eq!(tags[0].params, "9B");
        let or = parse_or_models(&json!({"data": [{"id": "qwen/qwen3.5-27b", "name": "Qwen3.5 27B", "context_length": 262144,
            "pricing": {"prompt": "0.0000003", "completion": "0.0000012"}}]}));
        assert!((or[0].price.0 - 0.3).abs() < 1e-9 && (or[0].price.1 - 1.2).abs() < 1e-9);
    }

    /// Проти справжнього чи імітованого Ollama: STRILA_TEST_OLLAMA=http://localhost:11434/v1
    #[test]
    fn against_local_server() {
        let Ok(url) = std::env::var("STRILA_TEST_OLLAMA") else { return };
        assert!(!ollama_version(&url).unwrap().is_empty());
        let tags = ollama_tags(&url).unwrap();
        assert!(!tags.is_empty() && installed_local().len() == tags.len());
        let out = local_chat(&url, &tags[0].name, "Be brief.", "Say hi").unwrap();
        assert!(!out.text.contains("<think>") && !out.text.is_empty(), "{}", out.text);
        set_local_url(&url);
        let r = generate(&format!("local/{}", tags[0].name), "s", "u", false, &Arc::new(AtomicBool::new(false))).unwrap();
        assert_eq!(r.text, out.text);
        let steps = std::sync::Mutex::new(0);
        ollama_pull(&url, "qwen3.5:4b", &|_, _, _| *steps.lock().unwrap() += 1, &AtomicBool::new(false)).unwrap();
        assert!(*steps.lock().unwrap() > 3);
        ollama_delete(&url, "qwen3.5:4b").unwrap();
    }
}
