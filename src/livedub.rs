//! Озвучення відео через Gemini Live Translate: звук відео подається в сесії живого перекладу частинами
//! (кілька паралельно), перекладене мовлення приходить голосом, схожим на голос мовця, і кладеться на
//! доріжку в тому ж місці, де звучав оригінал. Не потребує окремих запитів TTS, тож не впирається в
//! добовий ліміт моделей озвучки. Модель живого перекладу приймає лише звук (не відео і не текст), а
//! інструкцію з глосарієм бере в systemInstruction на старті сесії (якщо модель її відхиляє, працюємо без неї).

use crate::gemini::{audio_message, parse_server, setup_message, stream_end_message, Endpoint, Guidance};
use crate::tools::{self, Tool};
use crate::transcribe::Transcript;
use futures_util::{SinkExt, StreamExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message;

pub const IN_RATE: u32 = 16_000;
pub const OUT_RATE: u32 = 24_000;
/// Частина запису на одну сесію: коротша за межу аудіосесії Live API (~15 хв).
pub const WINDOW_S: f64 = 8.0 * 60.0;
/// Скільки сесій одночасно.
pub const PARALLEL: usize = 4;
/// Переклад починає звучати приблизно через стільки секунд після оригіналу; доріжку зсуваємо назад.
const LAG_COMP_S: f64 = 1.2;
/// Після кінця звуку чекаємо хвіст перекладу, доки він іде, але не довше.
const TAIL_IDLE_S: f64 = if cfg!(test) { 1.0 } else { 6.0 };
const TAIL_MAX_S: f64 = if cfg!(test) { 2.0 } else { 40.0 };

pub type EndpointFn = Arc<dyn Fn() -> Result<Endpoint, String> + Send + Sync>;

/// Налаштування для озвучення живим перекладом (адреса сесії будується щоразу: токен може спливати).
#[derive(Clone)]
pub struct LiveDubCfg {
    pub endpoint: EndpointFn,
    pub target: String,
    pub instruction: String,
    pub parallel: usize,
}

impl std::fmt::Debug for LiveDubCfg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "LiveDubCfg({}, ×{})", self.target, self.parallel)
    }
}

/// Межі частин: близько `window_s`, розрізаємо в найдовшій паузі між фразами поблизу цільової межі.
pub fn windows(tr: &Transcript, total_s: f64, window_s: f64) -> Vec<(f64, f64)> {
    let total = total_s.max(tr.segments.last().map(|s| s.end).unwrap_or(0.0));
    if total <= 0.0 {
        return vec![];
    }
    // кандидати на розріз: середина паузи між фразами й її довжина
    let gaps: Vec<(f64, f64)> = tr.segments.windows(2).map(|w| ((w[0].end + w[1].start) / 2.0, (w[1].start - w[0].end).max(0.0))).collect();
    let mut out = vec![];
    let mut a = 0.0;
    while total - a > window_s * 1.25 {
        let target = a + window_s;
        let lo = target - window_s * 0.25;
        let hi = target + window_s * 0.15;
        let cut = gaps.iter().filter(|(m, _)| *m > lo && *m < hi)
            .max_by(|x, y| x.1.partial_cmp(&y.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(m, _)| *m).unwrap_or(target);
        out.push((a, cut));
        a = cut;
    }
    out.push((a, total));
    out
}

/// Звук медіафайлу як 16 кГц моно PCM у файлі (s16le).
fn extract_pcm(media: &Path, out: &Path) -> Result<f64, String> {
    let ff = tools::find(Tool::Ffmpeg).ok_or("ffmpeg")?;
    let ok = tools::command(&ff).args(["-hide_banner", "-loglevel", "error", "-y", "-i"]).arg(media)
        .args(["-vn", "-ac", "1", "-ar", &IN_RATE.to_string(), "-f", "s16le"]).arg(out)
        .status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        return Err("ffmpeg: не вдалося дістати звук".into());
    }
    let bytes = std::fs::metadata(out).map_err(|e| e.to_string())?.len();
    Ok(bytes as f64 / 2.0 / IN_RATE as f64)
}

fn read_window(pcm_file: &Path, a: f64, b: f64) -> Result<Vec<u8>, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(pcm_file).map_err(|e| e.to_string())?;
    let start = (a * IN_RATE as f64) as u64 * 2;
    let len = ((b - a).max(0.0) * IN_RATE as f64) as usize * 2;
    f.seek(SeekFrom::Start(start)).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; len];
    let mut got = 0;
    while got < len {
        let n = f.read(&mut buf[got..]).map_err(|e| e.to_string())?;
        if n == 0 { break; }
        got += n;
    }
    buf.truncate(got);
    Ok(buf)
}

/// Кладе шматок перекладу на доріжку частини: не раніше за місце, де звучав оригінал (з поправкою на
/// запізнення перекладу), і не поверх попереднього шматка.
pub fn place(track: &mut Vec<i16>, at_s: f64, pcm: &[i16]) {
    let want = ((at_s - LAG_COMP_S).max(0.0) * OUT_RATE as f64) as usize;
    let pos = want.max(track.len());
    track.resize(pos, 0);
    track.extend_from_slice(pcm);
}

fn to_i16(bytes: &[u8], rate: u32) -> Vec<i16> {
    let s: Vec<i16> = bytes.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    if rate == OUT_RATE || rate == 0 {
        return s;
    }
    // проста лінійна передискретизація до 24 кГц
    let ratio = rate as f64 / OUT_RATE as f64;
    let n = (s.len() as f64 / ratio) as usize;
    (0..n).map(|i| {
        let x = i as f64 * ratio;
        let j = x as usize;
        let fr = x - j as f64;
        let a = s.get(j).copied().unwrap_or(0) as f64;
        let b = s.get(j + 1).copied().unwrap_or(a as i16) as f64;
        (a + (b - a) * fr) as i16
    }).collect()
}

async fn connect(ep: &Endpoint, setup: String)
    -> Result<tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>, String> {
    let mut req = ep.url.as_str().into_client_request().map_err(|e| e.to_string())?;
    for (k, v) in &ep.headers {
        if let (Ok(name), Ok(val)) = (k.parse::<tokio_tungstenite::tungstenite::http::HeaderName>(), HeaderValue::from_str(v)) {
            req.headers_mut().insert(name, val);
        }
    }
    req.headers_mut().insert("user-agent", HeaderValue::from_static(concat!("strila/", env!("CARGO_PKG_VERSION"))));
    let (mut ws, _) = match tokio::time::timeout(Duration::from_secs(25), tokio_tungstenite::connect_async(req)).await {
        Err(_) => return Err("тайм-аут підключення (25 с)".into()),
        Ok(Err(tokio_tungstenite::tungstenite::Error::Http(resp))) => {
            let body = resp.body().as_ref().map(|b| String::from_utf8_lossy(b).to_string()).unwrap_or_default();
            return Err(format!("HTTP {}: {}", resp.status().as_u16(), body.chars().take(600).collect::<String>()));
        }
        Ok(Err(e)) => return Err(format!("WebSocket: {e}")),
        Ok(Ok(x)) => x,
    };
    ws.send(Message::Text(setup)).await.map_err(|e| e.to_string())?;
    let wait = async {
        while let Some(m) = ws.next().await {
            let raw: Vec<u8> = match m {
                Ok(Message::Text(s)) => s.into_bytes(),
                Ok(Message::Binary(b)) => b,
                Ok(Message::Close(f)) => return Err(match f { Some(f) => format!("close {}: {}", u16::from(f.code), f.reason), None => "close".into() }),
                Ok(_) => continue,
                Err(e) => return Err(e.to_string()),
            };
            if let Ok(p) = parse_server(&raw) {
                if p.setup_complete { return Ok(()); }
                if let Some(e) = p.error { return Err(e); }
            }
        }
        Err("з'єднання закрито до setupComplete".to_string())
    };
    match tokio::time::timeout(Duration::from_secs(20), wait).await {
        Err(_) => Err("тайм-аут setupComplete (20 с)".into()),
        Ok(Err(e)) => Err(e),
        Ok(Ok(())) => Ok(ws),
    }
}

/// Чи схоже, що сервер відхилив саме інструкцію (тоді пробуємо без неї).
fn rejects_instruction(e: &str) -> bool {
    let l = e.to_lowercase();
    l.contains("system_instruction") || l.contains("systeminstruction") || l.contains("instruction")
}

/// Одна частина: звук → сесія → перекладене мовлення на доріжці частини (від її початку).
pub(crate) async fn run_window(cfg: &LiveDubCfg, pcm: Vec<u8>, use_instr: &AtomicBool, streamed_ms: &AtomicU64,
                    cancel: &AtomicBool) -> Result<(Vec<i16>, String), String> {
    let ep = (cfg.endpoint)()?;
    let mk = |with: bool| setup_message(&ep.model_path, &cfg.target, false, false, 0, false, None,
        Guidance { instruction: if with { Some(cfg.instruction.as_str()) } else { None }, voice: None });
    let with = use_instr.load(Ordering::Relaxed) && !cfg.instruction.trim().is_empty();
    let ws = match connect(&ep, mk(with)).await {
        Ok(ws) => ws,
        Err(e) if with && rejects_instruction(&e) => {
            log::warn!("Живий переклад відхилив інструкцію, далі без неї: {e}");
            use_instr.store(false, Ordering::Relaxed);
            connect(&ep, mk(false)).await?
        }
        Err(e) => return Err(e),
    };
    let (mut tx, mut rx) = ws.split();
    let track: Arc<Mutex<Vec<i16>>> = Arc::new(Mutex::new(vec![]));
    let text: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let t0 = Instant::now();
    let last_audio: Arc<Mutex<Instant>> = Arc::new(Mutex::new(Instant::now()));
    let err: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let closed = Arc::new(AtomicBool::new(false));
    // читач: розкладає аудіо перекладу на доріжку за часом надходження
    let reader = {
        let (track, text, last_audio, err, closed) = (track.clone(), text.clone(), last_audio.clone(), err.clone(), closed.clone());
        tokio::spawn(async move {
            while let Some(m) = rx.next().await {
                let raw: Vec<u8> = match m {
                    Ok(Message::Text(s)) => s.into_bytes(),
                    Ok(Message::Binary(b)) => b,
                    Ok(Message::Close(f)) => {
                        if let Some(f) = f {
                            if u16::from(f.code) != 1000 {
                                *err.lock().unwrap() = Some(format!("close {}: {}", u16::from(f.code), f.reason));
                            }
                        }
                        break;
                    }
                    Ok(_) => continue,
                    Err(e) => { *err.lock().unwrap() = Some(e.to_string()); break; }
                };
                let Ok(p) = parse_server(&raw) else { continue };
                if let Some(e) = p.error { *err.lock().unwrap() = Some(e); break; }
                let at = t0.elapsed().as_secs_f64();
                for (bytes, rate) in p.audio {
                    let s = to_i16(&bytes, rate);
                    place(&mut track.lock().unwrap(), at, &s);
                    *last_audio.lock().unwrap() = Instant::now();
                }
                if let Some(tx_) = p.tgt_text { text.lock().unwrap().push_str(&tx_); }
                if p.go_away.is_some() {
                    log::info!("Живий переклад: сервер попередив про закриття сесії");
                }
            }
            closed.store(true, Ordering::Relaxed);
        })
    };
    // відправник: звук частинами по 100 мс у реальному темпі
    let chunk = (IN_RATE as usize / 10) * 2;
    for (i, c) in pcm.chunks(chunk).enumerate() {
        if cancel.load(Ordering::Relaxed) { break; }
        if closed.load(Ordering::Relaxed) { break; }
        let due = t0 + Duration::from_millis(100 * i as u64);
        let now = Instant::now();
        if due > now { tokio::time::sleep(due - now).await; }
        if let Err(e) = tx.send(Message::Text(audio_message(c))).await {
            *err.lock().unwrap() = Some(e.to_string());
            break;
        }
        streamed_ms.fetch_add(100, Ordering::Relaxed);
    }
    let _ = tx.send(Message::Text(stream_end_message())).await;
    // хвіст: поки перекладене мовлення ще йде
    let end_sent = Instant::now();
    *last_audio.lock().unwrap() = Instant::now();
    while !closed.load(Ordering::Relaxed) && !cancel.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let idle = last_audio.lock().unwrap().elapsed().as_secs_f64();
        if idle > TAIL_IDLE_S || end_sent.elapsed().as_secs_f64() > TAIL_MAX_S { break; }
    }
    let _ = tx.send(Message::Close(None)).await;
    reader.abort();
    if cancel.load(Ordering::Relaxed) {
        return Err("скасовано".into());
    }
    let e = err.lock().unwrap().clone();
    let tr = std::mem::take(&mut *track.lock().unwrap());
    // обрив посеред частини: якщо перекладено замало, частину повторимо
    if let Some(e) = e {
        let got_s = tr.len() as f64 / OUT_RATE as f64;
        let want_s = pcm.len() as f64 / 2.0 / IN_RATE as f64;
        if got_s < want_s * 0.5 {
            return Err(e);
        }
        log::warn!("Живий переклад: сесію закрито з помилкою, але переклад майже повний: {e}");
    }
    let txt = text.lock().unwrap().clone();
    Ok((tr, txt))
}

/// Озвучує весь запис: повертає (тривалість доріжки, скільки частин не вдалося, головна причина).
pub fn dub(cfg: &LiveDubCfg, media: &Path, tr: &Transcript, out_wav: &Path, tmp: &Path,
           progress: &dyn Fn(f64, f64, usize), cancel: &AtomicBool) -> Result<(f64, usize, String), String> {
    std::fs::create_dir_all(tmp).map_err(|e| e.to_string())?;
    let pcm_file = tmp.join("live_in.pcm");
    let total = extract_pcm(media, &pcm_file)?;
    let wins = windows(tr, total, WINDOW_S);
    let n = wins.len();
    log::info!("Озвучення живим перекладом: {:.0} с, частин {n}, паралельно {}", total, cfg.parallel.max(1));
    let parts_dir = tmp.join("live_parts");
    std::fs::create_dir_all(&parts_dir).map_err(|e| e.to_string())?;
    let part_file = |i: usize| -> PathBuf { parts_dir.join(format!("w{i:03}.pcm")) };
    let streamed_ms = AtomicU64::new(0);
    let failed = AtomicUsize::new(0);
    let reason: Mutex<String> = Mutex::new(String::new());
    let use_instr = AtomicBool::new(true);
    let next = AtomicUsize::new(0);
    let fatal: Mutex<Option<String>> = Mutex::new(None);
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(|e| e.to_string())?;
    std::thread::scope(|sc| {
        let workers: Vec<_> = (0..cfg.parallel.clamp(1, 8)).map(|_| sc.spawn(|| {
            loop {
                if cancel.load(Ordering::Relaxed) || fatal.lock().unwrap().is_some() { break; }
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n { break; }
                let (a, b) = wins[i];
                // частина, готова з попереднього запуску
                if std::fs::metadata(part_file(i)).map(|m| m.len() > 0).unwrap_or(false) {
                    streamed_ms.fetch_add(((b - a) * 1000.0) as u64, Ordering::Relaxed);
                    continue;
                }
                let audio = match read_window(&pcm_file, a, b) { Ok(x) => x, Err(e) => { *fatal.lock().unwrap() = Some(e); break; } };
                let mut last_err = String::new();
                let before = streamed_ms.load(Ordering::Relaxed);
                let mut ok = false;
                for attempt in 0..3 {
                    if attempt > 0 {
                        // повтор: не рахуємо двічі вже показаний хід
                        streamed_ms.store(before, Ordering::Relaxed);
                        std::thread::sleep(Duration::from_secs(5 * attempt as u64));
                    }
                    match rt.block_on(run_window(cfg, audio.clone(), &use_instr, &streamed_ms, cancel)) {
                        Ok((pcm, text)) => {
                            let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
                            let _ = std::fs::write(part_file(i), bytes);
                            let _ = std::fs::write(parts_dir.join(format!("w{i:03}.txt")), text);
                            ok = true;
                            break;
                        }
                        Err(e) => {
                            log::warn!("Живий переклад, частина {} ({:.0}–{:.0} с), спроба {}: {e}", i + 1, a, b, attempt + 1);
                            let fatal_auth = e.contains("HTTP 401") || e.contains("HTTP 403") || e.contains("API key");
                            last_err = e;
                            if fatal_auth || cancel.load(Ordering::Relaxed) { break; }
                        }
                    }
                }
                if !ok {
                    if last_err.contains("HTTP 401") || last_err.contains("HTTP 403") || last_err.contains("API key") {
                        *fatal.lock().unwrap() = Some(last_err.clone());
                    }
                    failed.fetch_add(1, Ordering::Relaxed);
                    streamed_ms.store(before + ((b - a) * 1000.0) as u64, Ordering::Relaxed);
                    let mut r = reason.lock().unwrap();
                    if r.is_empty() { *r = last_err.chars().take(200).collect(); }
                }
            }
        })).collect();
        // хід роботи щосекунди (з цього потоку: зворотний виклик не мусить бути Sync)
        while !workers.iter().all(|w| w.is_finished()) {
            progress((streamed_ms.load(Ordering::Relaxed) as f64 / 1000.0).min(total), total, failed.load(Ordering::Relaxed));
            std::thread::sleep(Duration::from_millis(500));
        }
        for w in workers { let _ = w.join(); }
        progress(total, total, failed.load(Ordering::Relaxed));
    });
    if cancel.load(Ordering::Relaxed) {
        return Err("скасовано".into());
    }
    if let Some(e) = fatal.into_inner().unwrap() {
        return Err(e);
    }
    // складання доріжки: кожна частина від свого початку; хвіст, що заходить на наступну, зсуває її
    let spec = hound::WavSpec { channels: 1, sample_rate: OUT_RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(out_wav, spec).map_err(|e| e.to_string())?;
    let mut cursor: usize = 0;
    for (i, (a, _)) in wins.iter().enumerate() {
        let start = (*a * OUT_RATE as f64) as usize;
        while cursor < start { w.write_sample(0i16).map_err(|e| e.to_string())?; cursor += 1; }
        if let Ok(b) = std::fs::read(part_file(i)) {
            for c in b.chunks_exact(2) {
                w.write_sample(i16::from_le_bytes([c[0], c[1]])).map_err(|e| e.to_string())?;
                cursor += 1;
            }
        }
    }
    let end = (total * OUT_RATE as f64) as usize;
    while cursor < end { w.write_sample(0i16).map_err(|e| e.to_string())?; cursor += 1; }
    w.finalize().map_err(|e| e.to_string())?;
    let minutes = total / 60.0;
    crate::costs::add(minutes * crate::costs::live_per_min(&(cfg.endpoint)().map(|e| e.model_path).unwrap_or_default()
        .rsplit('/').next().unwrap_or("").to_string()));
    let _ = std::fs::remove_file(&pcm_file);
    Ok((cursor as f64 / OUT_RATE as f64, failed.into_inner(), reason.into_inner().unwrap()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcribe::Segment;

    fn tr(segs: &[(f64, f64)]) -> Transcript {
        Transcript {
            title: String::new(), source: String::new(), language: "en".into(), duration_s: 0.0, timed: true,
            segments: segs.iter().map(|(a, b)| Segment { start: *a, end: *b, ..Default::default() }).collect(),
        }
    }

    #[test]
    fn windows_cut_in_long_pauses() {
        // фрази по 4 с з паузою 1 с, а біля 470 с довга пауза
        let mut segs = vec![];
        let mut t: f64 = 0.0;
        while t < 1200.0 {
            let gap = if (t - 465.0).abs() < 3.0 { 6.0 } else { 1.0 };
            segs.push((t, t + 4.0));
            t += 4.0 + gap;
        }
        let w = windows(&tr(&segs), 1200.0, 480.0);
        assert_eq!(w.first().unwrap().0, 0.0);
        assert_eq!(w.last().unwrap().1, 1200.0);
        assert!(w.windows(2).all(|p| (p[0].1 - p[1].0).abs() < 1e-9));
        assert!(w.iter().all(|(a, b)| b - a <= 480.0 * 1.3));
        // перший розріз у довгій паузі (між 469 і 475 с)
        assert!(w[0].1 > 469.0 && w[0].1 < 475.0, "{:?}", w);
        assert_eq!(windows(&tr(&[(0.0, 5.0)]), 30.0, 480.0), vec![(0.0, 30.0)]);
    }

    #[test]
    fn placement_keeps_order_and_timing() {
        let mut t = vec![];
        place(&mut t, 3.2, &[1; 2400]);
        assert_eq!(t.len(), (2.0 * OUT_RATE as f64) as usize + 2400);
        // шматок, що прийшов «раніше» кінця попереднього, іде одразу після нього
        place(&mut t, 2.5, &[2; 10]);
        assert_eq!(t[t.len() - 11], 1);
        assert_eq!(t[t.len() - 1], 2);
        assert_eq!(to_i16(&[0, 0, 255, 127], 24000), vec![0, 32767]);
        assert_eq!(to_i16(&vec![0u8; 3200], 16000).len(), 2400);
    }
}
