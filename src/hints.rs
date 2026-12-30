//! Розумні підказки: поки йде розмова, програма у фоні перечитує останні репліки, знаходить терміни,
//! абревіатури, назви моделей, організацій чи стандартів і пише до них короткі довідки. Факти
//! перевіряються через Google Search, а з файлів і тек, які дав користувач, беруться доречні уривки
//! (лише ті, що стосуються сказаного, і лише коли ця функція ввімкнена).
//!
//! Тут лише дані й робота з моделлю; потік, що стежить за розмовою, і вікна живуть в інтерфейсі.

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Скільки підказок тримати (закріплені не витісняються).
pub const KEEP: usize = 60;
/// Розмір уривка документа, символів.
const CHUNK: usize = 900;
/// Скільки уривків документів додавати до запиту.
pub const DOC_CHUNKS: usize = 4;
/// Типи файлів, з яких беремо текст.
pub const EXTS: &[&str] = &["txt", "md", "srt", "vtt", "csv", "tsv", "docx", "pptx", "xlsx", "odt", "odp", "pdf"];

#[derive(Clone, Debug, Default)]
pub struct Hint {
    pub id: u64,
    pub term: String,
    pub title: String,
    pub note: String,
    /// (назва, адреса) з пошуку
    pub sources: Vec<(String, String)>,
    /// файли користувача, на які спирається підказка
    pub files: Vec<String>,
    pub at: String,
    pub pinned: bool,
}

#[derive(Clone, Debug)]
pub struct Chunk {
    pub file: String,
    pub text: String,
    terms: HashMap<String, u32>,
}

#[derive(Default)]
pub struct State {
    pub items: Vec<Hint>,
    pub busy: bool,
    pub status: String,
    pub error: String,
    /// витрати за сесію, USD
    pub cost: f64,
    pub runs: u32,
    pub last_run: Option<std::time::Instant>,
    /// натиснули «Проаналізувати зараз»
    pub force: bool,
    pub index: Vec<Chunk>,
    pub index_sig: String,
    pub index_notes: Vec<String>,
    /// репліки, які вже бачила модель
    pub seen: HashSet<u64>,
    next_id: u64,
}

impl State {
    /// Додає нові підказки нагору, не повторюючи вже наявних термінів.
    pub fn add(&mut self, hs: Vec<Hint>) -> usize {
        let mut n = 0;
        for mut h in hs.into_iter().rev() {
            if self.items.iter().any(|x| same_term(&x.term, &h.term)) {
                continue;
            }
            self.next_id += 1;
            h.id = self.next_id;
            self.items.insert(0, h);
            n += 1;
        }
        while self.items.len() > KEEP {
            match self.items.iter().rposition(|x| !x.pinned) {
                Some(i) => { self.items.remove(i); }
                None => break,
            }
        }
        n
    }

    /// Терміни, про які вже є підказки (щоб модель їх не повторювала).
    pub fn covered(&self) -> Vec<String> {
        self.items.iter().take(40).map(|h| h.term.clone()).collect()
    }
}

pub fn state() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(Default::default)
}

fn same_term(a: &str, b: &str) -> bool {
    let n = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    !a.trim().is_empty() && n(a) == n(b)
}

pub fn line_hash(time: &str, text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    time.hash(&mut h);
    text.hash(&mut h);
    h.finish()
}

// ------------------------------------------------------------------ файли користувача

/// Слова для пошуку: малі літери, від трьох символів (кирилиця й латиниця), абревіатури з двох.
pub fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| { let n = w.chars().count(); n >= 3 || (n == 2 && w.chars().all(|c| c.is_uppercase())) })
        .map(|w| w.to_lowercase())
        .collect()
}

/// Файли з переліку (теки обходимо на два рівні вглиб).
pub fn expand(paths: &[String]) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth > 0 { walk(&p, depth - 1, out); }
            } else if supported(&p) {
                out.push(p);
            }
        }
    }
    let mut out = vec![];
    for s in paths {
        let p = PathBuf::from(s);
        if p.is_dir() { walk(&p, 2, &mut out); } else if p.is_file() { out.push(p); }
    }
    out.sort();
    out.dedup();
    out.truncate(400);
    out
}

pub fn supported(p: &Path) -> bool {
    p.extension().map(|x| EXTS.contains(&x.to_string_lossy().to_lowercase().as_str())).unwrap_or(false)
}

/// Текст PDF: спершу `pdftotext`, якщо він є; інакше None (тоді PDF пропускається з поясненням).
pub fn pdf_text(p: &Path) -> Option<String> {
    let out = crate::tools::command(Path::new("pdftotext")).arg("-q").arg("-layout").arg(p).arg("-").output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned()).filter(|t| !t.trim().is_empty())
}

/// Ділить текст на уривки по абзацах, приблизно по `CHUNK` символів.
pub fn chunks_of(file: &str, text: &str) -> Vec<Chunk> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut push = |cur: &mut String| {
        let t = cur.trim();
        if t.chars().count() > 40 {
            let mut terms = HashMap::new();
            for w in tokens(t) { *terms.entry(w).or_insert(0) += 1; }
            out.push(Chunk { file: file.to_string(), text: t.to_string(), terms });
        }
        cur.clear();
    };
    for para in text.split("\n\n").flat_map(|p| p.split('\n')) {
        if cur.chars().count() + para.chars().count() > CHUNK && !cur.is_empty() {
            push(&mut cur);
        }
        if para.chars().count() > CHUNK {
            // дуже довгий абзац: ріжемо за символами
            let cs: Vec<char> = para.chars().collect();
            for piece in cs.chunks(CHUNK) {
                cur.push_str(&piece.iter().collect::<String>());
                push(&mut cur);
            }
        } else {
            cur.push_str(para);
            cur.push('\n');
        }
    }
    push(&mut cur);
    out
}

/// Будує покажчик уривків з файлів. Повертає уривки і пояснення про пропущені файли.
pub fn build_index(paths: &[String]) -> (Vec<Chunk>, Vec<String>) {
    let mut idx = vec![];
    let mut notes = vec![];
    for p in expand(paths) {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        let text = if ext == "pdf" {
            match pdf_text(&p) {
                Some(t) => Ok(t),
                None => Err(crate::i18n::t("hints.pdf_skip").to_string()),
            }
        } else {
            crate::glossary::extract_text(&p)
        };
        match text {
            Ok(t) => idx.extend(chunks_of(&name, &t)),
            Err(e) => notes.push(format!("{name}: {e}")),
        }
        if idx.len() > 20_000 { break; }
    }
    (idx, notes)
}

/// Найдоречніші до розмови уривки (TF-IDF за словами розмови).
pub fn retrieve<'a>(index: &'a [Chunk], query: &str, k: usize) -> Vec<&'a Chunk> {
    if index.is_empty() { return vec![]; }
    let q: HashSet<String> = tokens(query).into_iter().collect();
    let n = index.len() as f64;
    let mut df: HashMap<&str, usize> = HashMap::new();
    for c in index {
        for w in c.terms.keys() {
            if q.contains(w) { *df.entry(w.as_str()).or_insert(0) += 1; }
        }
    }
    let mut scored: Vec<(f64, &Chunk)> = index.iter().map(|c| {
        let s: f64 = q.iter().filter_map(|w| {
            let tf = *c.terms.get(w)? as f64;
            let d = *df.get(w.as_str()).unwrap_or(&1) as f64;
            Some((1.0 + tf.ln()) * (n / d).ln().max(0.1))
        }).sum();
        (s, c)
    }).filter(|(s, _)| *s > 1.5).collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(k).map(|x| x.1).collect()
}

// ------------------------------------------------------------------ модель

pub const SYSTEM: &str = "You are a discreet research assistant for a person who is listening to a live meeting, call or \
lecture while it is transcribed and translated. Your job is to spot what a listener may need context for and to give \
short, accurate background notes that appear next to the transcript.\n\n\
From the transcript excerpt, pick at most {N} items that deserve a note: specialist terms and acronyms, named technologies, \
models, satellites, datasets, standards, methods, organisations, programmes, laws, places, and figures or claims worth \
checking. Skip small talk, generic words, anything obvious to an educated listener and everything listed as already covered. \
If nothing deserves a note, return an empty list; an empty list is better than a weak note.\n\n\
For each item write the note in {LANG}: one or two plain sentences that say what it is and why it matters in this \
conversation, with a concrete figure, date or version when that helps. When excerpts from the user's documents are \
relevant, prefer them and list the file names you used. Verify facts with Google Search when it is available. Never \
invent figures, versions, quotes or sources; if you are not sure, leave the item out. Keep names, acronyms and model \
identifiers exactly as they are written.\n\n\
Answer only with JSON of this shape: {\"hints\":[{\"term\":\"as said in the conversation\",\"title\":\"short heading\",\
\"note\":\"the note\",\"files\":[\"file name\"]}]}";

pub fn system_prompt(max: usize, lang: &str) -> String {
    SYSTEM.replace("{N}", &max.to_string()).replace("{LANG}", lang)
}

pub fn user_prompt(excerpt: &str, translation: &str, covered: &[String], docs: &[&Chunk]) -> String {
    let mut u = String::new();
    if !covered.is_empty() {
        u.push_str(&format!("Already covered (do not repeat): {}\n\n", covered.join("; ")));
    }
    u.push_str("Transcript excerpt (oldest first):\n");
    u.push_str(excerpt.trim());
    if !translation.trim().is_empty() {
        u.push_str("\n\nTranslation of the same excerpt:\n");
        u.push_str(translation.trim());
    }
    if !docs.is_empty() {
        u.push_str("\n\nExcerpts from the user's documents (use only if relevant):\n");
        for c in docs {
            u.push_str(&format!("[{}]\n{}\n\n", c.file, c.text));
        }
    }
    u
}

/// Розбирає відповідь моделі.
pub fn parse(text: &str) -> Vec<Hint> {
    let Some(j) = crate::refine::extract_json(text) else { return vec![] };
    let Ok(v) = serde_json::from_str::<Value>(j) else { return vec![] };
    v["hints"].as_array().cloned().unwrap_or_default().iter().filter_map(|h| {
        let term = h["term"].as_str().unwrap_or("").trim().to_string();
        let note = h["note"].as_str().unwrap_or("").trim().to_string();
        if term.is_empty() || note.is_empty() { return None; }
        let title = h["title"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&term).to_string();
        let files = h["files"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).filter(|f| !f.is_empty()).collect()).unwrap_or_default();
        Some(Hint { term, title, note, files, ..Default::default() })
    }).collect()
}

/// Один прохід: репліки → підказки. Повертає підказки й вартість (USD).
pub fn analyze(client: &crate::genai::Client, model: &str, search: bool, lang: &str, excerpt: &str, translation: &str,
               covered: &[String], docs: &[&Chunk]) -> Result<(Vec<Hint>, f64), String> {
    let sys = system_prompt(3, lang);
    let user = user_prompt(excerpt, translation, covered, docs);
    let out = client.generate(model, &sys, &user, search, "low").map_err(|e| e.to_string())?;
    let (pi, po) = crate::vtx::price(model, false);
    let cost = out.tokens_in as f64 * pi / 1e6 + out.tokens_out as f64 * po / 1e6;
    let mut hs = parse(&out.text);
    let now = chrono::Local::now().format("%H:%M").to_string();
    for h in hs.iter_mut() {
        h.at = now.clone();
        // джерела пошуку: спершу ті, що згадують термін, далі решта (до трьох)
        let t = h.term.to_lowercase();
        let mut src: Vec<(String, String)> = out.sources.iter().filter(|(ti, _)| ti.to_lowercase().contains(&t)).cloned().collect();
        for s in &out.sources { if src.len() >= 3 { break; } if !src.contains(s) { src.push(s.clone()); } }
        src.truncate(3);
        h.sources = src;
    }
    Ok((hs, cost))
}

/// Вигадані підказки для демонстрації інтерфейсу (STRILA_DEMO).
pub fn demo(uk: bool) -> Vec<Hint> {
    let mk = |term: &str, title: &str, note: &str, src: &[(&str, &str)], files: &[&str], at: &str| Hint {
        term: term.into(), title: title.into(), note: note.into(), at: at.into(),
        sources: src.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
        files: files.iter().map(|f| f.to_string()).collect(), ..Default::default()
    };
    if uk {
        vec![
            mk("Sentinel-2", "Sentinel-2", "Пара супутників програми Copernicus (ЄКА) з мультиспектральною камерою на 13 каналів і роздільністю до 10 м; разом вони знімають ту саму ділянку приблизно раз на п'ять днів, тому їх зручно порівнювати з іншими моделями.",
               &[("Sentinel-2 – ESA", "https://www.esa.int/Applications/Observing_the_Earth/Copernicus/Sentinel-2")], &[], "10:14"),
            mk("NDVI", "NDVI, вегетаційний індекс", "Нормалізований різницевий вегетаційний індекс: (NIR − Red) / (NIR + Red). Значення ближчі до 1 означають густішу зелену рослинність; саме його згадують, коли порівнюють моделі за станом посівів.",
               &[], &["Огляд_методів_ДЗЗ.docx"], "10:12"),
            mk("ДЗЗ", "Дистанційне зондування Землі", "Отримання даних про поверхню Землі із супутників, літаків і дронів без контакту з об'єктом. У розмові йдеться про оптичні знімки, тож хмарність і частота повторних знімків важать більше, ніж роздільність.",
               &[], &["Огляд_методів_ДЗЗ.docx"], "10:11"),
        ]
    } else {
        vec![
            mk("Sentinel-2", "Sentinel-2", "A pair of Copernicus satellites (ESA) with a 13-band multispectral camera at up to 10 m resolution; together they image the same place about every five days, which makes them a common baseline when models are compared.",
               &[("Sentinel-2 – ESA", "https://www.esa.int/Applications/Observing_the_Earth/Copernicus/Sentinel-2")], &[], "10:14"),
            mk("NDVI", "NDVI, vegetation index", "Normalised Difference Vegetation Index: (NIR − Red) / (NIR + Red). Values closer to 1 mean denser green vegetation; it is the measure people usually mean when they compare models on crop condition.",
               &[], &["Remote_sensing_methods.docx"], "10:12"),
            mk("remote sensing", "Remote sensing", "Collecting data about the Earth's surface from satellites, aircraft or drones without touching it. The speakers are talking about optical imagery, so cloud cover and revisit time matter more here than resolution.",
               &[], &["Remote_sensing_methods.docx"], "10:11"),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_chunk_and_retrieve() {
        let hs = parse("```json\n{\"hints\":[{\"term\":\"NDVI\",\"title\":\"NDVI\",\"note\":\"Vegetation index.\",\"files\":[\"a.docx\"]},{\"term\":\"\",\"note\":\"x\"}]}\n```");
        assert_eq!(hs.len(), 1);
        assert_eq!(hs[0].files, vec!["a.docx".to_string()]);

        let text = "Sentinel-2 carries a multispectral instrument with thirteen bands.\n\nThe tram depot opens in spring.\n\n".repeat(3);
        let idx = chunks_of("notes.txt", &text);
        assert!(!idx.is_empty());
        let got = retrieve(&idx, "they compared Sentinel-2 multispectral bands", 2);
        assert!(got.iter().all(|c| c.text.contains("Sentinel")));

        let mut st = State::default();
        assert_eq!(st.add(demo(false)), 3);
        assert_eq!(st.add(vec![Hint { term: "ndvi".into(), note: "dup".into(), ..Default::default() }]), 0);
        assert!(tokens("ДЗЗ і моделі Prithvi").contains(&"дзз".to_string()));
    }
}
