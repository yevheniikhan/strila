//! Глосарії: бібліотека власних глосаріїв, глосарії, зібрані під час розпізнавання відео,
//! обмін парами з DeepL (CSV/TSV) і створення глосарія з документів (презентації, тексти, PDF)
//! з пошуком усталених відповідників в авторитетних джерелах.
//!
//! Формат файлу той самий, що й у профілі STRILA: рядки «термін = переклад», коментарі «#»,
//! розділи `[glossary en-uk]`. Один термін у рядку означає «не перекладати».
use crate::config::{parse_glossary_line, Settings};
use crate::genai::{ApiError, Client};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub src: String,
    /// порожньо: не перекладати
    pub tgt: String,
    pub note: String,
}

/// Звідки глосарій.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// поле глосарія в налаштуваннях (діє в розмові)
    Main,
    /// власний файл у бібліотеці
    Library,
    /// зібраний під час розпізнавання відео (у теці результатів)
    Auto,
}

#[derive(Clone, Debug)]
pub struct Info {
    pub kind: Kind,
    pub name: String,
    pub path: Option<PathBuf>,
    pub pair: String,
    pub count: usize,
    pub modified: f64,
}

pub fn library_dir() -> PathBuf {
    crate::config::app_dir().join("glossaries")
}

fn mtime(p: &Path) -> f64 {
    p.metadata().and_then(|m| m.modified()).ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Пари з тексту глосарія або профілю (розділи інструкцій пропускаються).
pub fn parse(text: &str) -> Vec<Entry> {
    let mut out = vec![];
    let mut skip = false;
    for l in text.lines() {
        let t = l.trim();
        if t.starts_with('[') && t.ends_with(']') {
            let low = t.to_lowercase();
            skip = low.contains("instruction") || low.contains("інструкц");
            continue;
        }
        if skip { continue; }
        // примітка після « # » в кінці рядка
        let (body, note) = match t.split_once(" # ") { Some((a, b)) => (a, b.trim().to_string()), None => (t, String::new()) };
        if let Some((a, b)) = parse_glossary_line(body) {
            out.push(Entry { src: a, tgt: b.unwrap_or_default(), note });
        }
    }
    out
}

/// Мовна пара з розділу `[glossary en-uk]` або заголовка (порожньо, якщо немає).
pub fn pair_of(text: &str) -> String {
    for l in text.lines() {
        let t = l.trim().to_lowercase();
        if let Some(inner) = t.strip_prefix("[glossary").and_then(|x| x.strip_suffix(']')) {
            return inner.trim().replace('>', "-");
        }
    }
    String::new()
}

/// Текст файлу глосарія з парами.
pub fn render(title: &str, pair: &str, entries: &[Entry], comments: &[String]) -> String {
    let mut f = format!("# STRILA glossary: {title}\n");
    for c in comments { let _ = writeln!(f, "# {c}"); }
    let _ = writeln!(f, "\n[glossary{}]", if pair.is_empty() { String::new() } else { format!(" {pair}") });
    for e in entries.iter().filter(|e| !e.src.trim().is_empty()) {
        let clean = |s: &str| s.replace(['=', '\t', '\n'], " ").trim().to_string();
        let (a, b) = (clean(&e.src), clean(&e.tgt));
        let mut line = if b.is_empty() || a == b { a } else { format!("{a} = {b}") };
        if !e.note.trim().is_empty() { line.push_str(&format!(" # {}", e.note.replace('\n', " ").trim())); }
        let _ = writeln!(f, "{line}");
    }
    f
}

/// Усі глосарії: основний, бібліотека, зібрані з відео й нарад (найновіші першими).
pub fn list(s: &Settings) -> Vec<Info> {
    let mut v = vec![Info { kind: Kind::Main, name: String::new(), path: None, pair: format!("{}-{}", s.source_lang, s.target_lang),
                            count: parse(&s.glossary_text).len(), modified: 0.0 }];
    let mut lib: Vec<Info> = std::fs::read_dir(library_dir()).into_iter().flatten().flatten()
        .map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap_or_default();
            Info { kind: Kind::Library, name: p.file_stem().unwrap_or_default().to_string_lossy().replace('_', " "), pair: pair_of(&text),
                   count: parse(&text).len(), modified: mtime(&p), path: Some(p) }
        }).collect();
    lib.sort_by(|a, b| b.modified.partial_cmp(&a.modified).unwrap_or(std::cmp::Ordering::Equal));
    v.extend(lib);
    let root = PathBuf::from(&s.output_dir);
    let mut auto = vec![];
    for sub in ["Transcripts", "Meetings"] {
        for e in std::fs::read_dir(root.join(sub)).into_iter().flatten().flatten() {
            for f in std::fs::read_dir(e.path()).into_iter().flatten().flatten() {
                let n = f.file_name().to_string_lossy().to_string();
                if n.starts_with("glossary_") && n.ends_with(".txt") && !n.contains("_draft") {
                    let text = std::fs::read_to_string(f.path()).unwrap_or_default();
                    let pair = n.trim_start_matches("glossary_").trim_end_matches(".txt").to_string();
                    auto.push(Info { kind: Kind::Auto, name: e.file_name().to_string_lossy().replace('_', " "), pair,
                                     count: parse(&text).len(), modified: mtime(&f.path()), path: Some(f.path()) });
                }
            }
        }
    }
    auto.sort_by(|a, b| b.modified.partial_cmp(&a.modified).unwrap_or(std::cmp::Ordering::Equal));
    v.extend(auto);
    v
}

/// Ім'я файлу в бібліотеці, якого ще немає.
pub fn new_library_path(name: &str) -> PathBuf {
    let base: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect::<String>()
        .trim_matches('_').chars().take(60).collect();
    let base = if base.is_empty() { "glossary".to_string() } else { base };
    let dir = library_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut p = dir.join(format!("{base}.txt"));
    let mut k = 2;
    while p.exists() { p = dir.join(format!("{base}_{k}.txt")); k += 1; }
    p
}

/// Імпорт файлу (TXT у форматі STRILA, CSV/TSV з DeepL чи таблиці) у бібліотеку: шлях нового глосарія й кількість термінів.
pub fn import_file(f: &Path, default_pair: &str, note: &str) -> Result<(PathBuf, usize), String> {
    let text = String::from_utf8_lossy(&std::fs::read(f).map_err(|e| e.to_string())?).into_owned();
    let is_csv = f.extension().is_some_and(|x| !x.eq_ignore_ascii_case("txt"));
    let (entries, pair) = if is_csv { from_deepl(&text) } else { (parse(&text), pair_of(&text)) };
    if entries.is_empty() {
        return Err(crate::i18n::t("gl.import_empty").into());
    }
    let name = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let path = new_library_path(&name);
    let pair = if pair.is_empty() { default_pair.to_string() } else { pair };
    std::fs::write(&path, render(&name, &pair, &entries, &[note.to_string()])).map_err(|e| e.to_string())?;
    Ok((path, entries.len()))
}

/// Додає нові терміни (без урахування регістру) до наявних; повертає, скільки додано.
pub fn merge(into: &mut Vec<Entry>, from: &[Entry]) -> usize {
    let mut seen: std::collections::HashSet<String> = into.iter().map(|e| e.src.to_lowercase()).collect();
    let mut n = 0;
    for e in from {
        if seen.insert(e.src.to_lowercase()) { into.push(e.clone()); n += 1; }
    }
    n
}

// ------------------------------------------------------------------ DeepL

/// CSV для DeepL: «джерело,переклад,SRC,TGT» (мітки мов, як у файлах, які DeepL експортує сам).
/// Терміни «не перекладати» йдуть з тим самим текстом в обох колонках.
pub fn to_deepl_csv(entries: &[Entry], src: &str, tgt: &str) -> String {
    let q = |s: &str| if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let mut out = String::new();
    for e in entries.iter().filter(|e| !e.src.trim().is_empty()) {
        let tgt_term = if e.tgt.trim().is_empty() { e.src.trim() } else { e.tgt.trim() };
        let _ = write!(out, "{},{}", q(e.src.trim()), q(tgt_term));
        if !src.is_empty() && !tgt.is_empty() { let _ = write!(out, ",{},{}", src.to_uppercase(), tgt.to_uppercase()); }
        out.push('\n');
    }
    out
}

/// Розбір рядка CSV з лапками.
fn csv_fields(line: &str, sep: char) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut q = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if q && chars.peek() == Some(&'"') => { cur.push('"'); chars.next(); }
            '"' => q = !q,
            c if c == sep && !q => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out.into_iter().map(|x| x.trim().to_string()).collect()
}

/// Пари з CSV чи TSV (DeepL, таблиці): перші дві колонки; рядок «Source,Target» на початку пропускається.
/// Повертає також мовну пару, якщо в рядках є мітки мов.
pub fn from_deepl(text: &str) -> (Vec<Entry>, String) {
    let text = text.trim_start_matches('\u{feff}');
    let sep = if text.lines().take(5).any(|l| l.contains('\t')) { '\t' } else if text.lines().take(5).all(|l| !l.contains(',') && l.contains(';')) { ';' } else { ',' };
    let mut out = vec![];
    let mut pair = String::new();
    for (i, l) in text.lines().enumerate() {
        if l.trim().is_empty() { continue; }
        let f = csv_fields(l, sep);
        if f.len() < 2 || f[0].is_empty() { continue; }
        if i == 0 && f[0].eq_ignore_ascii_case("source") && f[1].eq_ignore_ascii_case("target") { continue; }
        if f.len() >= 4 && pair.is_empty() && f[2].len() <= 5 && f[3].len() <= 5 {
            pair = format!("{}-{}", f[2].to_lowercase(), f[3].to_lowercase());
        }
        let tgt = if f[1] == f[0] { String::new() } else { f[1].clone() };
        out.push(Entry { src: f[0].clone(), tgt, note: String::new() });
    }
    (out, pair)
}

// ------------------------------------------------------------------ глосарій із документів

/// Текст документа: .txt/.md/.srt/.csv як є, .pptx/.docx/.xlsx/.odp/.odt з XML усередині архіву.
/// PDF і зображення текстом не читаються (їх модель читає сама, див. [`build_from_files`]).
pub fn extract_text(path: &Path) -> Result<String, String> {
    let ext = path.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "txt" | "md" | "srt" | "vtt" | "csv" | "tsv" => std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| e.to_string()),
        "pptx" | "docx" | "xlsx" | "odp" | "odt" | "ods" => {
            let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
            let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
            let mut names: Vec<String> = (0..z.len()).filter_map(|i| z.by_index(i).ok().and_then(|f| f.name().ok().map(|n| n.to_string())))
                .filter(|n| n.ends_with(".xml") && (n.starts_with("ppt/slides/slide") || n.starts_with("ppt/notesSlides/")
                    || n == "word/document.xml" || n.starts_with("word/footnotes") || n == "xl/sharedStrings.xml" || n == "content.xml"))
                .collect();
            // слайди за номером, а не за абеткою (slide10 після slide9)
            names.sort_by_key(|n| (n.chars().filter(|c| !c.is_ascii_digit()).collect::<String>(),
                                   n.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse::<u32>().unwrap_or(0)));
            let mut out = String::new();
            for n in names {
                let mut xml = String::new();
                if let Ok(mut f) = z.by_name(&n) { use std::io::Read; let _ = f.read_to_string(&mut xml); }
                out.push_str(&xml_text(&xml));
                out.push('\n');
            }
            Ok(out)
        }
        _ => Err(format!("{}: {}", crate::i18n::t("gl.unsupported"), ext)),
    }
}

/// Текст з XML Office/ODF: вміст текстових вузлів, абзаци з нового рядка.
fn xml_text(xml: &str) -> String {
    let mut out = String::new();
    let mut i = 0;
    let b = xml.as_bytes();
    while i < b.len() {
        if b[i] == b'<' {
            let end = xml[i..].find('>').map(|e| i + e).unwrap_or(b.len() - 1);
            let tag = &xml[i + 1..end];
            if tag.starts_with("/a:p") || tag.starts_with("/w:p") || tag.starts_with("/text:p") || tag.starts_with("/si") || tag.starts_with("a:br") || tag.starts_with("w:br") {
                out.push('\n');
            } else if tag.starts_with("w:tab") || tag.starts_with("/text:span") {
                out.push(' ');
            }
            i = end + 1;
        } else {
            let end = xml[i..].find('<').map(|e| i + e).unwrap_or(b.len());
            out.push_str(&xml[i..end].replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'"));
            i = end;
        }
    }
    out.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Крок 1: терміни, що трапляються в документах (лише мовою оригіналу).
const EXTRACT_SYSTEM: &str = "You are a senior terminologist. You extract terminology from source documents for professional \
translators and interpreters. You never invent terms that are not in the documents.";

/// Крок 2: відповідники з авторитетних джерел (Google Search).
const EQUIV_SYSTEM: &str = "You are a senior terminologist and translator. For each source term you find the established, \
officially used equivalent in the target language by searching authoritative sources with Google Search. Authoritative sources, \
in order of preference: (1) official terminology databases (IATE, UNTERM, national standards bodies, ISO/IEC vocabularies); \
(2) legislation and official journals of the relevant country or the EU (EUR-Lex), government and ministry websites; \
(3) the official bilingual websites and publications of the organisation the term belongs to; (4) international organisations \
(UN, FAO, WHO, OECD, World Bank) in the target language; (5) peer-reviewed literature and recognised professional bodies. \
Never rely on machine translation sites, forums, marketplaces or AI-generated pages. If no authoritative equivalent exists, \
give the best professional translation and mark it as \"proposed\". Keep acronyms, product and brand names as they are unless \
an official localised form exists.";

#[derive(serde::Deserialize, Default)]
struct Terms { #[serde(default)] terms: Vec<TermIn> }
#[derive(serde::Deserialize, Default)]
struct TermIn {
    #[serde(default)] src: String,
    #[serde(default)] tgt: String,
    #[serde(default)] note: String,
    #[serde(default)] source: String,
    #[serde(default)] status: String,
}

fn json_block(t: &str) -> &str {
    let a = t.find('{').unwrap_or(0);
    let b = t.rfind('}').map(|x| x + 1).unwrap_or(t.len());
    &t[a..b.max(a)]
}

/// Будує глосарій з документів: модель виписує терміни з тексту (і з PDF сама), потім для кожної
/// порції термінів шукає усталені відповідники в авторитетних джерелах.
/// Повертає записи, джерела пошуку й використані токени.
pub fn build_from_files(client: &Client, model: &str, files: &[PathBuf], src: &str, tgt: &str, topic: &str, max_terms: usize,
                        progress: &dyn Fn(String), cancel: &std::sync::atomic::AtomicBool)
                        -> Result<(Vec<Entry>, Vec<(String, String)>, (u64, u64)), String> {
    use std::sync::atomic::Ordering;
    let ln = |c: &str| crate::dub::lang_name(c);
    let mut used = (0u64, 0u64);
    let mut src_terms: Vec<TermIn> = vec![];
    let ask = format!("Extract the terminology a translator into {} would need for these documents.\n\
Topic or context (may be empty): {}\n\nRules:\n\
- Source language: {}. Take terms ONLY from the documents, in the exact form used there (singular, base form for nouns).\n\
- Include: domain-specific terms and multi-word expressions, names of organisations, programmes, laws, regulations, standards, \
job titles, units, and acronyms (add the expansion in \"note\").\n\
- Exclude: general vocabulary, people's names unless they are hard to spell, and duplicates.\n\
- Up to {max_terms} terms, most important first.\n\
- Return ONLY JSON: {{\"terms\": [{{\"src\": \"term as in the document\", \"note\": \"expansion of an acronym or short context, optional\"}}]}}",
        ln(tgt), topic.trim(), ln(src));
    let mut texts = String::new();
    for f in files {
        if cancel.load(Ordering::Relaxed) { return Err(crate::i18n::t("trn.cancelled").into()); }
        let name = f.file_name().unwrap_or_default().to_string_lossy().to_string();
        let ext = f.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ext == "pdf" && crate::oai::is_routed(model) {
            // локальна модель чи OpenRouter не читають файли: текст PDF витягуємо самі
            progress(crate::i18n::tf("gl.st_reading", &[&name]));
            let t = crate::hints::pdf_text(f).ok_or_else(|| format!("{name}: no text layer"))?;
            let _ = writeln!(texts, "<document name=\"{name}\">\n{}\n</document>", t.chars().take(300_000).collect::<String>());
        } else if ext == "pdf" {
            // PDF модель читає сама: вантажимо файл і просимо терміни окремо
            progress(crate::i18n::tf("gl.st_reading", &[&name]));
            let up = client.upload(f, "application/pdf").map_err(|e| e.to_string())?;
            let r = client.generate_with_file(model, EXTRACT_SYSTEM, &ask, &up).map_err(|e| e.to_string())?;
            used.0 += r.tokens_in; used.1 += r.tokens_out;
            let parsed: Terms = serde_json::from_str(json_block(&r.text)).unwrap_or_default();
            src_terms.extend(parsed.terms);
        } else {
            progress(crate::i18n::tf("gl.st_reading", &[&name]));
            let t = extract_text(f)?;
            let _ = writeln!(texts, "<document name=\"{name}\">\n{}\n</document>", t.chars().take(300_000).collect::<String>());
        }
    }
    if !texts.trim().is_empty() {
        progress(crate::i18n::t("gl.st_terms").to_string());
        let user = format!("{ask}\n\n{}", texts.chars().take(900_000).collect::<String>());
        let r = client.generate(model, EXTRACT_SYSTEM, &user, false, "low").map_err(|e| e.to_string())?;
        used.0 += r.tokens_in; used.1 += r.tokens_out;
        let parsed: Terms = serde_json::from_str(json_block(&r.text)).unwrap_or_default();
        src_terms.extend(parsed.terms);
    }
    // без повторів
    let mut seen = std::collections::HashSet::new();
    src_terms.retain(|t| !t.src.trim().is_empty() && seen.insert(t.src.trim().to_lowercase()));
    src_terms.truncate(max_terms);
    if src_terms.is_empty() { return Err(crate::i18n::t("gl.no_terms").into()); }

    // відповідники порціями по 40 термінів, кожна з пошуком Google
    let mut out = vec![];
    let mut sources: Vec<(String, String)> = vec![];
    let total = src_terms.len();
    for (k, chunk) in src_terms.chunks(40).enumerate() {
        if cancel.load(Ordering::Relaxed) { return Err(crate::i18n::t("trn.cancelled").into()); }
        progress(crate::i18n::tf("gl.st_equiv", &[&(k * 40).min(total), &total]));
        let mut user = format!("Source language: {}. Target language: {}.\nTopic or context: {}\n\n\
For every term below, search Google for the established equivalent in {} used by authoritative sources, as defined in your \
instructions. Verify each equivalent; prefer the form used in official documents of the relevant country or organisation.\n\n\
Return ONLY JSON: {{\"terms\": [{{\"src\": \"source term exactly as given\", \"tgt\": \"target term\", \
\"source\": \"name of the authoritative source you used (e.g. IATE, EUR-Lex, ministry website)\", \
\"status\": \"verified\" or \"proposed\", \"note\": \"optional short note (acronym expansion, usage)\"}}]}}\n\nTerms:\n",
            ln(src), ln(tgt), topic.trim(), ln(tgt));
        for t in chunk {
            let _ = writeln!(user, "- {}{}", t.src.trim(), if t.note.trim().is_empty() { String::new() } else { format!(" ({})", t.note.trim()) });
        }
        let r = client.generate(model, EQUIV_SYSTEM, &user, true, "medium").map_err(|e| e.to_string())?;
        used.0 += r.tokens_in; used.1 += r.tokens_out;
        for s in r.sources { if !sources.iter().any(|x| x.1 == s.1) { sources.push(s); } }
        let parsed: Terms = serde_json::from_str(json_block(&r.text)).unwrap_or_default();
        for t in chunk {
            let found = parsed.terms.iter().find(|x| x.src.trim().eq_ignore_ascii_case(t.src.trim()));
            let (tgt_t, note) = match found {
                Some(x) => {
                    let mut note = vec![];
                    if x.status.eq_ignore_ascii_case("proposed") { note.push(crate::i18n::t("gl.proposed").to_string()); }
                    if !x.source.trim().is_empty() { note.push(x.source.trim().to_string()); }
                    if !x.note.trim().is_empty() { note.push(x.note.trim().to_string()); } else if !t.note.trim().is_empty() { note.push(t.note.trim().to_string()); }
                    (x.tgt.trim().to_string(), note.join("; "))
                }
                None => (String::new(), crate::i18n::t("gl.not_found").to_string()),
            };
            out.push(Entry { src: t.src.trim().to_string(), tgt: tgt_t, note });
        }
    }
    Ok((out, sources, used))
}

/// Зручна обгортка для помилок API у повідомлення.
pub fn api_err(e: ApiError) -> String { e.to_string() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_render_and_deepl_round_trip() {
        let text = "# c\n[instructions all]\nbe formal\n[glossary en-uk]\nsolar panel = сонячна панель # IATE\nACME\nwork package → робочий пакет\n";
        let e = parse(text);
        assert_eq!(e.len(), 3);
        assert_eq!(e[0], Entry { src: "solar panel".into(), tgt: "сонячна панель".into(), note: "IATE".into() });
        assert_eq!(e[1].tgt, "");
        assert_eq!(pair_of(text), "en-uk");
        let r = render("t", "en-uk", &e, &[]);
        assert_eq!(parse(&r), e);
        let csv = to_deepl_csv(&e, "en", "uk");
        assert!(csv.starts_with("solar panel,сонячна панель,EN,UK\nACME,ACME,EN,UK\n"), "{csv}");
        let (back, pair) = from_deepl(&csv);
        assert_eq!(pair, "en-uk");
        assert_eq!(back.iter().map(|x| (&x.src, &x.tgt)).collect::<Vec<_>>(),
                   e.iter().map(|x| (&x.src, &x.tgt)).collect::<Vec<_>>());
        // заголовок, лапки, TSV
        let (b, _) = from_deepl("Source,Target\n\"a, b\",\"c \"\"d\"\"\"\n");
        assert_eq!(b, vec![Entry { src: "a, b".into(), tgt: "c \"d\"".into(), note: String::new() }]);
        let (b, _) = from_deepl("Hello\tGuten Tag\n");
        assert_eq!(b[0].tgt, "Guten Tag");
        let mut into = e.clone();
        assert_eq!(merge(&mut into, &[Entry { src: "SOLAR PANEL".into(), ..Default::default() }, Entry { src: "new".into(), ..Default::default() }]), 1);
    }

    #[test]
    fn office_text_extraction() {
        let dir = std::env::temp_dir().join(format!("strila-gl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("deck.pptx");
        {
            let f = std::fs::File::create(&p).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let o: zip::write::SimpleFileOptions = Default::default();
            use std::io::Write;
            z.start_file("ppt/slides/slide10.xml", o).unwrap();
            z.write_all(b"<p:sld><a:p><a:r><a:t>Ten</a:t></a:r></a:p></p:sld>").unwrap();
            z.start_file("ppt/slides/slide2.xml", o).unwrap();
            z.write_all(b"<p:sld><a:p><a:r><a:t>Rolling stock &amp; signalling</a:t></a:r></a:p><a:p><a:r><a:t>Two</a:t></a:r></a:p></p:sld>").unwrap();
            z.finish().unwrap();
        }
        let t = extract_text(&p).unwrap();
        assert_eq!(t, "Rolling stock & signalling\nTwo\nTen\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
