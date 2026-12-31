//! Telegram TinyASR: розпізнавання 75 мов моделями по 30–38 МіБ (INT4 Zipformer), чистий Rust без залежностей.
//! Дві можливості: файли (повний контекст, розділові знаки, позначки часу слів) і живий потік із проміжним текстом,
//! який уточнюється на паузах. Мову визначає tinylid, якщо її не задано. Моделі (Apache 2.0) завантажуються
//! з Hugging Face (запасне джерело: GitHub) групами мов, наприклад en-ru-uk.

use crate::transcribe::Segment;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

pub const AVAILABLE: bool = cfg!(feature = "tinyasr");
const REV: &str = "c2e03f26442ab2e4b9e14c3919a85eede2f86d84";
/// Пакети мов: (назва = мови через дефіс, розмір .gz, sha256 .gz).
pub const PACKS: &[(&str, u64, &str)] = &[
    ("am", 36730123, "51a75b6df8bdc1b1d220015c5a9849499dfe63b8e1c59b7e9d4fa5777f6bb827"),
    ("ar", 31288207, "5fe1ead077de58c3ad899b9ca8f25bf64797872ca8f8a380d41a8ed927e8cbb4"),
    ("be", 36771925, "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744"),
    ("bg-sr-hr-bs-sl-mk", 36792926, "633afa5ce0d5f8395bf340c40d74135e8c688e9039d7a29b2f3793ceb1fe55a9"),
    ("bn", 35834382, "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791"),
    ("el", 35845004, "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361"),
    ("en-es-it-pt", 32201841, "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20"),
    ("en-fa", 30111631, "026ec5da9f9eede7619f2c18e1fe2766a389dd6368f998572d2edc7cb9e36411"),
    ("en-km", 30127841, "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590"),
    ("en-ru-uk", 33400935, "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53"),
    ("fa", 35815700, "aaec798b1752cac92070a21f76ade1eb5773d118990345006f92891978a81514"),
    ("fr-de", 32274593, "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226"),
    ("gu-bn-pa-si-or-as", 38290793, "5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d"),
    ("he", 37799563, "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365"),
    ("hi-mr-ur", 31845599, "5f537351717b1770462a9d5b5c073e02a8f861b7610afcf517f7b7127cff3840"),
    ("hu-fi-et", 37774766, "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353"),
    ("id-ms", 31307751, "6182c427226c7ac59e92690fb86cde8414eba8ecb41af1d048bfb19d0e552756"),
    ("ja", 38764152, "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7"),
    ("ka-hy", 36813389, "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b"),
    ("kk-ky", 37766871, "8cebf29c2f128fbbeed46a93681f47303dc80d0418a723671ba56fe2c2da1f06"),
    ("ko", 37771646, "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0"),
    ("ku", 36787172, "9036cad19914bbdef6e57e75632c397bfea8a38fa2c247ac07098deb73e4b04a"),
    ("lt-lv", 36807639, "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991"),
    ("mn", 36715471, "4ad0c074a4996f2e7de27a96504b5967fb53dc218b1c701c7c7b34d87f50f295"),
    ("my", 35838550, "d0deec7b8c745e5f66424c3b98e745d300b0c5f881372a040216dfcbdffda7ce"),
    ("nl-sv-no-da-is-af", 38278216, "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234"),
    ("pl-cs-sk", 31813790, "571550b959e5214de3d8426db75cf108eda63bb532795200c32f0838fbb91849"),
    ("ro-sq", 36809390, "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91"),
    ("ta-te-kn-ml", 38749394, "650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853"),
    ("tg", 36742404, "33eaf337b15c98673606e8865be06aa5847c329aed16fd623ac80cdf46592785"),
    ("th-lo", 36804890, "eb8454822468b5d6b84846cd51ad92b1714278d435cefb818f8b43de68916e5c"),
    ("tk", 36778359, "17c8a03f92f6a80f3d20536fea81b685b8fe801f7b2226c767cf0f27fb27c967"),
    ("tr-az", 31313514, "84120b4649fa4d0d44888ef149d03cac9e4cdfd895d3dd17739f07cc63c85f67"),
    ("tt-ba", 37754690, "ef115fb5378a2dfed47504c39383fb64a57561fdc417044e1732a2959b7feb7c"),
    ("uz", 34192850, "525696fb30a35ca5adb5615faec55553f451b9c2aa5401b33fa15bec2ae833b6"),
    ("vi", 36794081, "3181dd5e2382c447fb09e204b90dd43f5cf93d44dab32ee20bb2b162cee139bb"),
    ("yue", 39728127, "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e"),
    ("zh", 37248441, "5c381dab6ed388ac485c957835e3fe0d67edaebf00c98163b0666dabab478eea"),
];
/// Спільні файли: детектор голосу, визначення мови, абзаци.
const AUX: [(&str, u64, &str); 3] = [
    ("silero_vad.onnx", 1936861, "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13"),
    ("tinylid.bin", 3878012, "3c5a84e8ef21c8245f07a9fe1f3ea2c0bf1366b2a2db7ecc26668d491ecf8e79"),
    ("tinypar.tpar", 714848, "e8b35212b43fd673de7fd86ced813fe44a2b126132a52b1c394d227e04917f4c"),
];
pub const DEFAULT_PACK: &str = "en-ru-uk";

pub fn dir() -> PathBuf {
    if let Ok(d) = std::env::var("STRILA_TINYASR_DIR") {
        return d.into();
    }
    crate::config::data_dir().join("models").join("tinyasr")
}

/// Мови пакета з його назви.
pub fn pack_langs(pack: &str) -> Vec<&str> {
    pack.split('-').collect()
}

pub fn pack_path(pack: &str) -> PathBuf {
    dir().join(format!("{pack}.tzf"))
}

fn aux_ready() -> bool {
    AUX.iter().all(|(f, _, _)| dir().join(f).is_file())
}

static CACHE: std::sync::Mutex<Option<(std::time::Instant, Vec<String>)>> = std::sync::Mutex::new(None);

/// Встановлені пакети (інтерфейс питає щокадру, тож перевірка файлів не частіше ніж раз на 2 с).
pub fn installed() -> Vec<String> {
    let mut g = CACHE.lock().unwrap();
    if let Some((t, v)) = g.as_ref() {
        if t.elapsed() < std::time::Duration::from_secs(2) { return v.clone(); }
    }
    let v: Vec<String> = if !aux_ready() { vec![] } else {
        PACKS.iter().filter(|(p, _, _)| pack_path(p).is_file()).map(|(p, _, _)| p.to_string()).collect()
    };
    *g = Some((std::time::Instant::now(), v.clone()));
    v
}

fn invalidate() {
    *CACHE.lock().unwrap() = None;
}

pub fn pack_size(pack: &str) -> u64 {
    PACKS.iter().find(|x| x.0 == pack).map(|x| x.1).unwrap_or(0) + AUX.iter().map(|a| a.1).sum::<u64>()
}

/// Пакет для мови: встановлений, де вона є, інакше будь-який із нею (en: en-ru-uk).
pub fn pack_for(lang: &str) -> Option<String> {
    let base = lang.split(['-', '_']).next().unwrap_or("").to_lowercase();
    if base.is_empty() {
        return None;
    }
    let inst = installed();
    let has = |p: &str| pack_langs(p).iter().any(|l| *l == base);
    if let Some(p) = inst.iter().find(|p| has(p)) {
        return Some(p.clone());
    }
    if base == "en" { return Some(DEFAULT_PACK.into()); }
    PACKS.iter().map(|x| x.0).find(|p| has(p)).map(String::from)
}

fn fetch(url: &str, dst: &std::path::Path, sha: &str, base: u64, total: u64, progress: &dyn Fn(u64, u64), cancel: &AtomicBool) -> Result<(), String> {
    let r = crate::net::agent_builder()
        .timeout_connect(std::time::Duration::from_secs(20))
        .timeout_read(std::time::Duration::from_secs(120))
        .build()
        .get(url).call().map_err(|e| format!("{url}: {e}"))?;
    let mut rd = r.into_reader();
    let mut buf = vec![0u8; 1 << 20];
    let mut gz = Vec::new();
    let mut hasher = Sha256::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(crate::i18n::t("trn.cancelled").into());
        }
        let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 { break; }
        hasher.update(&buf[..n]);
        gz.extend_from_slice(&buf[..n]);
        progress(base + gz.len() as u64, total);
    }
    let got: String = hasher.finalize().iter().map(|x| format!("{x:02x}")).collect();
    if got != sha {
        return Err(format!("SHA-256 mismatch: {url}"));
    }
    // розпаковуємо одразу: бібліотека читає .tzf потоком, без копії в пам'яті
    let part = dst.with_extension("part");
    {
        let mut out = std::io::BufWriter::new(std::fs::File::create(&part).map_err(|e| e.to_string())?);
        let mut d = flate2::read::GzDecoder::new(&gz[..]);
        std::io::copy(&mut d, &mut out).map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
    }
    std::fs::rename(&part, dst).map_err(|e| e.to_string())
}

/// Завантажує пакет мов і спільні файли (що вже є, пропускає). `progress(завантажено, усього)`.
pub fn download(pack: &str, progress: &dyn Fn(u64, u64), cancel: &AtomicBool) -> Result<(), String> {
    let Some(&(name, size, sha)) = PACKS.iter().find(|x| x.0 == pack) else {
        return Err(format!("unknown TinyASR pack {pack}"));
    };
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let mut items: Vec<(String, PathBuf, u64, &str)> = AUX.iter().map(|(f, s, h)| (format!("{f}.gz"), dir().join(f), *s, *h)).collect();
    items.push((format!("{name}.tzf.gz"), pack_path(name), size, sha));
    items.retain(|i| !i.1.is_file());
    let total: u64 = items.iter().map(|i| i.2).sum();
    let mut base = 0;
    for (file, dst, size, sha) in items {
        // спершу GitHub на закріпленій ревізії: файли там точно відповідають версії бібліотеки (на Hugging Face
        // tinylid і tinypar вже інші); пакети мов однакові, тож Hugging Face лишається запасним джерелом
        let urls = [
            format!("https://raw.githubusercontent.com/dkaraush/tinyasr/{REV}/models/{file}"),
            format!("https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/{file}"),
        ];
        let mut last = String::new();
        let mut ok = false;
        for u in &urls {
            match fetch(u, &dst, sha, base, total, progress, cancel) {
                Ok(()) => { ok = true; break; }
                Err(e) if cancel.load(Ordering::Relaxed) => return Err(e),
                Err(e) => { log::warn!("tinyasr: {e}"); last = e; }
            }
        }
        if !ok { return Err(last); }
        base += size;
    }
    let _ = std::fs::write(rev_path(name), REV);
    invalidate();
    Ok(())
}

fn rev_path(pack: &str) -> PathBuf {
    dir().join(format!("{pack}.rev"))
}

/// Пакет завантажено для іншої ревізії бібліотеки (після оновлення STRILA): варто завантажити заново.
/// Без позначки (старі встановлення) вважаємо пакет поточним.
pub fn outdated(pack: &str) -> bool {
    std::fs::read_to_string(rev_path(pack)).map(|r| r.trim() != REV).unwrap_or(false)
}

/// Завантажує пакет і допоміжні файли заново під поточну ревізію.
pub fn update(pack: &str, progress: &dyn Fn(u64, u64), cancel: &AtomicBool) -> Result<(), String> {
    let _ = std::fs::remove_file(pack_path(pack));
    for (f, _, _) in AUX { let _ = std::fs::remove_file(dir().join(f)); }
    invalidate();
    download(pack, progress, cancel)
}

pub fn delete(pack: &str) -> Result<u64, String> {
    let p = pack_path(pack);
    let n = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
    if p.exists() {
        std::fs::remove_file(&p).map_err(|e| e.to_string())?;
    }
    let _ = std::fs::remove_file(rev_path(pack));
    invalidate();
    if installed().is_empty() {
        for (f, _, _) in AUX { let _ = std::fs::remove_file(dir().join(f)); }
        invalidate();
    }
    Ok(n)
}

/// Слова в репліки: межа на кінці речення або на паузі понад 1,2 с, не довше 30 с.
pub fn sentences(words: &[(String, f32, f32, bool)]) -> Vec<Segment> {
    let mut out: Vec<Segment> = vec![];
    let mut cur = String::new();
    let mut a = 0f32;
    for (i, (w, s, e, join)) in words.iter().enumerate() {
        if cur.is_empty() { a = *s; } else if !join { cur.push(' '); }
        cur.push_str(w);
        let b = *e;
        let end_mark = w.ends_with(['.', '?', '!', '…', '。', '？', '！']);
        let gap = words.get(i + 1).map(|n| n.1 - e > 1.2).unwrap_or(true);
        if end_mark || gap || b - a > 30.0 {
            out.push(Segment { start: a as f64, end: b as f64, speaker: String::new(), text: std::mem::take(&mut cur) });
        }
    }
    out
}

fn threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8)
}

#[cfg(feature = "tinyasr")]
pub use real::*;

#[cfg(feature = "tinyasr")]
mod real {
    use super::*;
    /// Жива сесія бібліотеки (для livetx).
    pub type SessionT<'m> = tinyasr::Session<'m>;

    pub fn load(pack: &str) -> Result<tinyasr::Models, String> {
        let mut m = tinyasr::Models::load_file(pack_path(pack), dir().join("silero_vad.onnx")).map_err(|e| format!("TinyASR: {e}"))?;
        let _ = m.set_para_file(Some(&dir().join("tinypar.tpar")));
        m.set_threads(threads());
        Ok(m)
    }

    /// Мова за першими 30 с мовлення серед мов встановлених пакетів.
    pub fn detect(pcm: &[f32], candidates: &[&str]) -> Option<String> {
        let mut lid = tinyasr::lid::Model::from_file(dir().join("tinylid.bin")).ok()?;
        let vad = std::fs::read(dir().join("silero_vad.onnx")).ok()?;
        lid.set_vad(&vad).ok()?;
        lid.set_threads(threads());
        lid.detect(&pcm[..pcm.len().min(16_000 * 60)], candidates).map(|(l, _)| l)
    }

    /// Розпізнає запис (16 кГц моно). `lang`: мова або None (визначить tinylid). Повертає репліки й мову.
    pub fn transcribe(pcm: &[f32], lang: Option<&str>, hotwords: &[String], progress: &(dyn Fn(f32) + Sync), cancel: &AtomicBool)
                      -> Result<(Vec<Segment>, String), String> {
        let inst = installed();
        if inst.is_empty() {
            return Err(crate::i18n::t("ta.no_model").into());
        }
        let lang = match lang.filter(|l| !l.is_empty()) {
            Some(l) => l.split(['-', '_']).next().unwrap_or(l).to_lowercase(),
            None => {
                let all: Vec<&str> = inst.iter().flat_map(|p| pack_langs(p)).collect();
                detect(pcm, &all).ok_or_else(|| crate::i18n::t("ta.no_speech").to_string())?
            }
        };
        let pack = inst.iter().find(|p| pack_langs(p).iter().any(|l| *l == lang)).cloned()
            .ok_or_else(|| crate::i18n::tf("ta.no_pack", &[&lang]))?;
        let models = load(&pack)?;
        let mut tr = tinyasr::Transcription::new(&models, &lang, 4)?;
        if !hotwords.is_empty() {
            let h: Vec<&str> = hotwords.iter().map(|s| s.as_str()).take(200).collect();
            tr.set_context_phrases(&h, 0.0);
        }
        let mut words = vec![];
        let step = 16_000 * 20;
        for (i, chunk) in pcm.chunks(step).enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err(crate::i18n::t("trn.cancelled").into());
            }
            tr.push(chunk);
            for piece in tr.by_ref() {
                words.extend(piece.into_iter().map(|w| (w.text, w.start, w.end, w.join)));
            }
            progress(((i + 1) * step).min(pcm.len()) as f32 / pcm.len().max(1) as f32);
        }
        tr.finish();
        for piece in tr.by_ref() {
            if cancel.load(Ordering::Relaxed) {
                return Err(crate::i18n::t("trn.cancelled").into());
            }
            words.extend(piece.into_iter().map(|w| (w.text, w.start, w.end, w.join)));
        }
        Ok((sentences(&words), lang))
    }
}

#[cfg(not(feature = "tinyasr"))]
pub fn transcribe(_: &[f32], _: Option<&str>, _: &[String], _: &(dyn Fn(f32) + Sync), _: &AtomicBool) -> Result<(Vec<Segment>, String), String> {
    Err(crate::i18n::t("ta.unavailable").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_and_sentences() {
        assert_eq!(PACKS.len(), 38);
        assert!(PACKS.iter().any(|p| p.0 == DEFAULT_PACK));
        assert_eq!(pack_langs("en-ru-uk"), vec!["en", "ru", "uk"]);
        assert!(pack_for("uk-UA").unwrap().contains("uk"));
        assert_eq!(pack_for("pl").as_deref(), Some("pl-cs-sk"));
        let w = |t: &str, s: f32, e: f32| (t.to_string(), s, e, false);
        let segs = sentences(&[w("Добрий", 0.0, 0.4), w("день.", 0.4, 0.8), w("Як", 1.0, 1.2), w("справи", 1.2, 1.6), w("далі", 4.0, 4.4)]);
        assert_eq!(segs.len(), 3);
        assert_eq!(segs[0].text, "Добрий день.");
        assert_eq!(segs[1].text, "Як справи");
    }

    /// Справжня модель: STRILA_TINYASR_DIR=<тека з en-ru-uk.tzf і спільними файлами>, STRILA_TEST_TINYASR=1, WAV 16 кГц у STRILA_TEST_WAV.
    #[cfg(feature = "tinyasr")]
    #[test]
    fn real_model_if_present() {
        let (Ok(_), Ok(wav)) = (std::env::var("STRILA_TEST_TINYASR"), std::env::var("STRILA_TEST_WAV")) else { return };
        let bytes = std::fs::read(wav).unwrap();
        let pcm: Vec<f32> = bytes[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
        let t = std::time::Instant::now();
        let (segs, lang) = transcribe(&pcm, None, &[], &|_| {}, &AtomicBool::new(false)).unwrap();
        eprintln!("{lang} {:.2}s for {:.1}s audio: {segs:?}", t.elapsed().as_secs_f32(), pcm.len() as f32 / 16000.0);
        assert!(!segs.is_empty());
    }
}
