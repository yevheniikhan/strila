//! Локальне розпізнавання NVIDIA Parakeet TDT 0.6B v3: 25 європейських мов (зокрема українська),
//! автоматичне визначення мови, розділові знаки й великі літери, позначки часу. Модель (ONNX, int8,
//! близько 670 МБ) завантажується з Hugging Face на першу вимогу й працює без інтернету.

use crate::transcribe::Segment;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

pub const AVAILABLE: bool = cfg!(feature = "parakeet");
pub const NAME: &str = "parakeet-tdt-0.6b-v3";

/// Варіант моделі: (ключ, назва, репозиторій HF, тека файлів у репозиторії, файли (назва, розмір, sha256)).
pub struct Variant {
    pub key: &'static str,
    pub name: &'static str,
    repo: &'static str,
    sub: &'static str,
    files: [(&'static str, u64, &'static str); 3],
}

pub const VARIANTS: [Variant; 2] = [
    // NVIDIA Parakeet TDT 0.6B v3 (ONNX int8 від istupakov для onnx-asr)
    Variant { key: "v3", name: "Parakeet TDT 0.6B v3 · NVIDIA", repo: "istupakov/parakeet-tdt-0.6b-v3-onnx", sub: "", files: [
        ("encoder-model.int8.onnx", 652_183_999, "6139d2fa7e1b086097b277c7149725edbab89cc7c7ae64b23c741be4055aff09"),
        ("decoder_joint-model.int8.onnx", 18_202_004, "eea7483ee3d1a30375daedc8ed83e3960c91b098812127a0d99d1c8977667a70"),
        ("vocab.txt", 93_939, ""),
    ] },
    // Moondream Parakeet Ultra: дотренована v3, та сама будова й словник, найменше помилок в українській серед відкритих
    Variant { key: "ultra", name: "Parakeet Ultra · Moondream", repo: "Olicorne/parakeet-tdt-0.6b-v3-ultra-onnx", sub: "int8/", files: [
        ("encoder-model.int8.onnx", 649_431_593, "714047d70be4b612dce02e0ab2f9e0d6552f78adc421f408d154070796bc2dcf"),
        ("decoder_joint-model.int8.onnx", 18_203_490, "667ffde2242a560923cba6bc7f69ef03d736f8a36ca9588f2e6f9fa818cf2fc1"),
        ("vocab.txt", 93_939, ""),
    ] },
];

pub fn variant(key: &str) -> &'static Variant {
    VARIANTS.iter().find(|v| v.key == key).unwrap_or(&VARIANTS[0])
}

static CURRENT: std::sync::Mutex<&'static str> = std::sync::Mutex::new("v3");

/// Який варіант використовувати (з налаштувань).
pub fn set_variant(key: &str) {
    *CURRENT.lock().unwrap() = variant(key).key;
}

fn current() -> &'static Variant {
    variant(&CURRENT.lock().unwrap())
}

/// Довжина шматка для розпізнавання: модель приймає до 24 хв, але коротші шматки менше навантажують пам'ять.
const CHUNK_SECS: usize = 120;

pub fn model_dir() -> PathBuf {
    let v = current();
    crate::config::data_dir().join("models").join(if v.key == "v3" { NAME.to_string() } else { format!("{NAME}-{}", v.key) })
}

pub fn total_size() -> u64 {
    current().files.iter().map(|f| f.1).sum()
}

pub fn installed() -> bool {
    current().files.iter().all(|(f, size, _)| std::fs::metadata(model_dir().join(f)).map(|m| m.len() == *size || *size == 0 || f.ends_with(".txt")).unwrap_or(false))
}

pub fn delete() -> Result<u64, String> {
    let d = model_dir();
    let size: u64 = std::fs::read_dir(&d).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum();
    if d.exists() {
        std::fs::remove_dir_all(&d).map_err(|e| e.to_string())?;
    }
    Ok(size)
}

/// Завантажує всі файли моделі з перевіркою sha256. `progress(завантажено, усього)`.
pub fn download(progress: &dyn Fn(u64, u64), cancel: &AtomicBool) -> Result<PathBuf, String> {
    let dir = model_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let total = total_size();
    let mut base = 0u64;
    let v = current();
    for (file, size, sha) in v.files {
        let dst = dir.join(file);
        if std::fs::metadata(&dst).map(|m| m.len() == size).unwrap_or(false) {
            base += size;
            progress(base, total);
            continue;
        }
        // словник лежить у корені репозиторію, моделі можуть бути в підтеці
        let path = if file.ends_with(".txt") { file.to_string() } else { format!("{}{file}", v.sub) };
        let url = format!("https://huggingface.co/{}/resolve/main/{path}", v.repo);
        let r = crate::net::agent_builder()
            .timeout_connect(std::time::Duration::from_secs(20))
            .timeout_read(std::time::Duration::from_secs(120))
            .build()
            .get(&url).call().map_err(|e| format!("{url}: {e}"))?;
        let part = dir.join(format!("{file}.part"));
        let mut out = std::io::BufWriter::new(std::fs::File::create(&part).map_err(|e| e.to_string())?);
        let mut rd = r.into_reader();
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 1 << 20];
        let mut got = 0u64;
        let res = (|| {
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(crate::i18n::t("trn.cancelled").to_string());
                }
                let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 { break; }
                hasher.update(&buf[..n]);
                out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                got += n as u64;
                progress(base + got, total);
            }
            out.flush().map_err(|e| e.to_string())
        })();
        drop(out);
        if let Err(e) = res {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        let got_sha: String = hasher.finalize().iter().map(|x| format!("{x:02x}")).collect();
        if !sha.is_empty() && got_sha != sha {
            let _ = std::fs::remove_file(&part);
            return Err(format!("SHA-256 mismatch for {file}"));
        }
        std::fs::rename(&part, &dst).map_err(|e| e.to_string())?;
        base += size;
    }
    let _ = std::fs::write(dir.join(".files"), files_stamp());
    Ok(dir)
}

/// Відбиток переліку файлів варіанта (назви й sha256): змінюється, коли STRILA переходить на нову версію моделі.
fn files_stamp() -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for (f, size, sha) in current().files {
        h.update(format!("{f}:{size}:{sha};").as_bytes());
    }
    h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Встановлена модель не збігається з тією, на яку розраховує ця версія STRILA.
pub fn outdated() -> bool {
    installed() && std::fs::read_to_string(model_dir().join(".files")).map(|r| r.trim() != files_stamp()).unwrap_or(false)
}

/// Видаляє й завантажує модель заново.
pub fn update(progress: &dyn Fn(u64, u64), cancel: &AtomicBool) -> Result<PathBuf, String> {
    delete()?;
    download(progress, cancel)
}

/// Межі шматків: (початок, кінець) у відліках 16 кГц.
pub fn chunks(len: usize) -> Vec<(usize, usize)> {
    let step = CHUNK_SECS * 16_000;
    let mut v = vec![];
    let mut a = 0;
    while a < len {
        let b = (a + step).min(len);
        // короткий хвіст приєднуємо до попереднього шматка
        if len - b <= 16_000 * 5 && b != len {
            v.push((a, len));
            break;
        }
        v.push((a, b));
        a = b;
    }
    v
}

/// Розпізнає 16 кГц моно. Повертає репліки (речення) з позначками часу.
#[cfg(feature = "parakeet")]
pub fn transcribe(pcm: &[f32], progress: &(dyn Fn(f32) + Sync), cancel: &AtomicBool) -> Result<Vec<Segment>, String> {
    use parakeet_rs::{ParakeetTDT, TimestampMode, Transcriber};
    if !installed() {
        return Err(crate::i18n::t("pk.no_model").into());
    }
    let mut m = ParakeetTDT::from_pretrained(model_dir(), None).map_err(|e| format!("Parakeet: {e}"))?;
    let parts = chunks(pcm.len());
    let mut out = vec![];
    for (i, (a, b)) in parts.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(crate::i18n::t("trn.cancelled").into());
        }
        let off = *a as f64 / 16_000.0;
        let r = m.transcribe_samples(pcm[*a..*b].to_vec(), 16_000, 1, Some(TimestampMode::Sentences)).map_err(|e| format!("Parakeet: {e}"))?;
        if r.tokens.is_empty() && !r.text.trim().is_empty() {
            out.push(Segment { start: off, end: *b as f64 / 16_000.0, speaker: String::new(), text: r.text.trim().to_string() });
        }
        for t in r.tokens {
            let text = t.text.trim();
            if text.is_empty() { continue; }
            out.push(Segment { start: off + t.start as f64, end: off + t.end as f64, speaker: String::new(), text: text.to_string() });
        }
        progress((i + 1) as f32 / parts.len() as f32);
    }
    Ok(out)
}

#[cfg(not(feature = "parakeet"))]
pub fn transcribe(_: &[f32], _: &(dyn Fn(f32) + Sync), _: &AtomicBool) -> Result<Vec<Segment>, String> {
    Err(crate::i18n::t("pk.unavailable").into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn chunks_cover_everything_without_tiny_tail() {
        let c = super::chunks(16_000 * 245);
        assert_eq!(c.first().unwrap().0, 0);
        assert_eq!(c.last().unwrap().1, 16_000 * 245);
        assert_eq!(c.len(), 2, "{c:?}");
        assert!(c.windows(2).all(|w| w[0].1 == w[1].0));
        assert_eq!(super::chunks(16_000).len(), 1);
        assert!(super::chunks(0).is_empty());
    }
}
