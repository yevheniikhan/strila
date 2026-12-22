//! Локальна озвучка «в один клік»: uv ставить Python і пакети моделі в окреме середовище,
//! STRILA запускає свій сервер `assets/tts_server.py` з OpenAI-сумісним `/v1/audio/speech`.
//! Рушії: OmniVoice (k2-fsa, 600+ мов, клонування голосу) і Piper (швидко, на процесорі).

use crate::tools::{self, command};
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const PORT: u16 = 18765;
const SERVER_PY: &str = include_str!("../assets/tts_server.py");
const UV_BASE: &str = "https://github.com/astral-sh/uv/releases/latest/download";

pub struct Engine {
    pub id: &'static str,
    pub name: &'static str,
    /// пакети Python (крім fastapi, uvicorn, soundfile, numpy)
    pub packages: &'static [&'static str],
    /// потрібен PyTorch (ставиться під відеокарту, якщо вона є)
    pub torch: bool,
    /// голос за замовчуванням
    pub voice: &'static str,
}

pub const ENGINES: &[Engine] = &[
    Engine { id: "omnivoice", name: "OmniVoice (k2-fsa)", packages: &["omnivoice"], torch: true, voice: "Olena" },
    Engine { id: "piper", name: "Piper · uk_UA", packages: &["piper-tts"], torch: false, voice: "tetiana" },
];

pub fn engine(id: &str) -> &'static Engine {
    ENGINES.iter().find(|e| e.id == id).unwrap_or(&ENGINES[0])
}

pub fn root() -> PathBuf {
    crate::config::data_dir().join("localtts")
}

fn env_dir(id: &str) -> PathBuf {
    root().join(id).join("venv")
}

pub fn voices_dir(id: &str) -> PathBuf {
    root().join(id).join("voices")
}

fn python(id: &str) -> PathBuf {
    let d = env_dir(id);
    if cfg!(windows) { d.join("Scripts").join("python.exe") } else { d.join("bin").join("python") }
}

fn marker(id: &str) -> PathBuf {
    root().join(id).join("installed")
}

pub fn installed(id: &str) -> bool {
    marker(id).is_file() && python(id).is_file()
}

/// Адреса власного сервера для налаштувань (`…/v1`).
pub fn url() -> String {
    format!("http://127.0.0.1:{PORT}/v1")
}

pub fn is_managed(url_: &str) -> bool {
    url_.trim().trim_end_matches('/') == url()
}

fn uv_exe() -> PathBuf {
    tools::tools_dir().join(if cfg!(windows) { "uv.exe" } else { "uv" })
}

/// Назва архіву uv для цієї системи.
fn uv_asset() -> &'static str {
    if cfg!(windows) {
        "uv-x86_64-pc-windows-msvc.zip"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "uv-aarch64-apple-darwin.tar.gz"
    } else if cfg!(target_os = "macos") {
        "uv-x86_64-apple-darwin.tar.gz"
    } else {
        "uv-x86_64-unknown-linux-gnu.tar.gz"
    }
}

/// Завантажує uv (менеджер Python від Astral) з офіційного релізу й перевіряє SHA-256.
fn ensure_uv(log: &dyn Fn(String)) -> Result<PathBuf, String> {
    let exe = uv_exe();
    if exe.is_file() {
        return Ok(exe);
    }
    let asset = uv_asset();
    log(format!("uv: {asset}"));
    let bytes = tools::get_bytes(&format!("{UV_BASE}/{asset}"), &|_, _| {})?;
    let sums = String::from_utf8_lossy(&tools::get_bytes(&format!("{UV_BASE}/{asset}.sha256"), &|_, _| {})?).to_string();
    let want = sums.split_whitespace().next().unwrap_or("").to_lowercase();
    if want.len() != 64 || tools::sha256_hex(&bytes) != want {
        return Err(format!("SHA-256 mismatch for {asset}"));
    }
    let dir = tools::tools_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if asset.ends_with(".zip") {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(|e| e.to_string())?;
            let name = f.name().map_err(|e| e.to_string())?.replace('\\', "/");
            let file = name.rsplit('/').next().unwrap_or("").to_string();
            if file == "uv.exe" {
                let mut out = std::fs::File::create(&exe).map_err(|e| e.to_string())?;
                std::io::copy(&mut f, &mut out).map_err(|e| e.to_string())?;
            }
        }
    } else {
        // tar.gz: системний tar є і на macOS, і на Linux
        let tmp = dir.join(asset);
        std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
        let ok = std::process::Command::new("tar").arg("-xzf").arg(&tmp).arg("-C").arg(&dir).status().map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&tmp);
        if !ok.success() {
            return Err("tar failed".into());
        }
        let inner = dir.join(asset.trim_end_matches(".tar.gz")).join("uv");
        std::fs::rename(&inner, &exe).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755));
        }
    }
    if exe.is_file() { Ok(exe) } else { Err("uv not found in the archive".into()) }
}

/// Запускає команду й передає кожен рядок виводу в журнал.
fn run_logged(mut cmd: std::process::Command, log: &dyn Fn(String), cancel: &AtomicBool) -> Result<(), String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let err = child.stderr.take();
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let tx2 = tx.clone();
    let h1 = child.stdout.take().map(|o| std::thread::spawn(move || {
        for l in BufReader::new(o).lines().map_while(Result::ok) { let _ = tx.send(l); }
    }));
    let h2 = err.map(|o| std::thread::spawn(move || {
        for l in BufReader::new(o).lines().map_while(Result::ok) { let _ = tx2.send(l); }
    }));
    let mut tail = String::new();
    loop {
        while let Ok(l) = rx.try_recv() {
            let l = l.trim().to_string();
            if !l.is_empty() {
                tail = l.clone();
                log(l);
            }
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            return Err(crate::i18n::t("trn.cancelled").into());
        }
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            for h in [h1, h2].into_iter().flatten() { let _ = h.join(); }
            while let Ok(l) = rx.try_recv() { if !l.trim().is_empty() { tail = l.trim().to_string(); log(tail.clone()); } }
            return if st.success() { Ok(()) } else { Err(tail) };
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// Встановлення рушія: uv, Python 3.12, PyTorch (під відеокарту, якщо є) і пакети моделі.
/// Сама модель завантажується під час першого запуску сервера.
pub fn install(id: &str, log: &dyn Fn(String), cancel: &AtomicBool) -> Result<(), String> {
    let e = engine(id);
    let uv = ensure_uv(log)?;
    let env = env_dir(e.id);
    std::fs::create_dir_all(root().join(e.id)).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(marker(e.id));
    log(crate::i18n::t("ltts.step_python").into());
    let mut c = command(&uv);
    c.args(["venv", "--allow-existing", "--python", "3.12"]).arg(&env);
    run_logged(c, log, cancel)?;
    log(crate::i18n::t("ltts.step_packages").into());
    let mut c = command(&uv);
    c.args(["pip", "install", "--python"]).arg(python(e.id));
    if e.torch {
        // PyTorch під наявну відеокарту (CUDA) або звичайний для процесора й Mac
        c.args(["--torch-backend", "auto", "torch", "torchaudio"]);
    }
    c.args(e.packages).args(["fastapi", "uvicorn", "soundfile", "numpy"]);
    run_logged(c, log, cancel)?;
    std::fs::write(root().join("tts_server.py"), SERVER_PY).map_err(|e| e.to_string())?;
    std::fs::write(marker(e.id), "ok").map_err(|e| e.to_string())?;
    Ok(())
}

static SERVER: Mutex<Option<(String, Child)>> = Mutex::new(None);

/// Рушій, що зараз працює (якщо процес живий).
pub fn running() -> Option<String> {
    let mut g = SERVER.lock().unwrap();
    if let Some((id, ch)) = g.as_mut() {
        if matches!(ch.try_wait(), Ok(None)) {
            return Some(id.clone());
        }
    }
    *g = None;
    None
}

/// Запускає сервер рушія (зупиняє інший, якщо працює). Модель вантажиться у фоні: дивіться `health`.
pub fn start(id: &str) -> Result<(), String> {
    if !installed(id) {
        return Err(crate::i18n::t("ltts.not_installed").into());
    }
    if running().as_deref() == Some(id) {
        return Ok(());
    }
    stop();
    // свіжа копія скрипта сервера (оновлюється з програмою)
    std::fs::write(root().join("tts_server.py"), SERVER_PY).map_err(|e| e.to_string())?;
    let data = root().join(id);
    let log = std::fs::File::create(data.join("server.log")).map_err(|e| e.to_string())?;
    let log2 = log.try_clone().map_err(|e| e.to_string())?;
    let mut c = command(&python(id));
    c.arg(root().join("tts_server.py")).args(["--engine", id, "--port", &PORT.to_string(), "--data"]).arg(&data)
        .env("HF_HUB_DISABLE_TELEMETRY", "1").stdout(log).stderr(log2);
    let ch = c.spawn().map_err(|e| e.to_string())?;
    *SERVER.lock().unwrap() = Some((id.to_string(), ch));
    Ok(())
}

pub fn stop() {
    if let Some((_, mut ch)) = SERVER.lock().unwrap().take() {
        let _ = ch.kill();
        let _ = ch.wait();
    }
}

/// Стан сервера: Ok(true) готовий, Ok(false) вантажить модель, Err(причина).
pub fn health() -> Result<(bool, String), String> {
    let r = crate::net::agent_builder().try_proxy_from_env(false).timeout_connect(Duration::from_secs(2))
        .timeout_read(Duration::from_secs(5)).build()
        .get(&format!("http://127.0.0.1:{PORT}/health")).call().map_err(|e| e.to_string())?;
    let v: serde_json::Value = r.into_json().map_err(|e| e.to_string())?;
    let err = v["error"].as_str().unwrap_or("").to_string();
    if !err.is_empty() {
        return Err(err);
    }
    Ok((v["ready"].as_bool().unwrap_or(false), v["device"].as_str().unwrap_or("").to_string()))
}

/// Останні рядки журналу сервера (для повідомлення про помилку).
pub fn log_tail(id: &str) -> String {
    let mut s = String::new();
    if let Ok(mut f) = std::fs::File::open(root().join(id).join("server.log")) {
        let _ = f.read_to_string(&mut s);
    }
    let lines: Vec<&str> = s.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(3)..].join("\n")
}

/// Дочекатися готовності власного сервера (перший запуск: модель завантажується, може тривати хвилини).
pub fn wait_ready(id: &str, timeout: Duration, cancel: &AtomicBool, on_wait: &dyn Fn(u64)) -> Result<(), String> {
    start(id)?;
    let t0 = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(crate::i18n::t("trn.cancelled").into());
        }
        match health() {
            Ok((true, _)) => return Ok(()),
            Err(e) if !e.contains("onnect") && !e.contains("refused") && !e.contains("timed out") => return Err(e),
            _ => {}
        }
        if running().is_none() {
            return Err(format!("{}\n{}", crate::i18n::t("ltts.exited"), log_tail(id)));
        }
        if t0.elapsed() > timeout {
            return Err(crate::i18n::t("ltts.timeout").into());
        }
        on_wait(t0.elapsed().as_secs());
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Тека з голосами користувача (WAV + TXT): відкрити в провіднику.
pub fn ensure_voices_dir(id: &str) -> PathBuf {
    let d = voices_dir(id);
    let _ = std::fs::create_dir_all(&d);
    d
}

#[cfg(test)]
mod tests {
    #[test]
    fn engines_and_urls() {
        assert_eq!(super::engine("piper").id, "piper");
        assert_eq!(super::engine("unknown").id, "omnivoice");
        assert!(super::is_managed(&format!("{}/", super::url())));
        assert!(!super::is_managed("http://127.0.0.1:1919/v1"));
        assert!(super::SERVER_PY.contains("/v1/audio/speech"));
    }
}
