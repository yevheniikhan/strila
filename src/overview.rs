//! Огляди: розмова чи колонка за матеріалами (книги, документи, посилання, стрічки новин) з озвученням.
//!
//! Сценарій пишеться у три кроки, щоб текст тримався джерел і звучав як люди, а не як «ШІ-подкаст»:
//! 1. план: що саме варто розповісти, кожна теза з номером джерела;
//! 2. сценарій за шаблоном (ролі, будова, темп, тон) і правилами мовлення;
//! 3. перевірка на штампи (детерміновано, без моделі) і одна правка, якщо їх знайдено.
//! Далі репліки озвучуються голосами ролей (Gemini TTS або локальний сервер) і склеюються з паузами.

use crate::genai::{Client, TTS_RATE};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Source {
    pub id: usize,
    pub title: String,
    /// шлях чи адреса
    pub origin: String,
    pub date: String,
    pub text: String,
}

// ------------------------------------------------------------------ шаблони

#[derive(Clone, Debug)]
pub struct Role {
    pub key: &'static str,
    pub uk: &'static str,
    pub en: &'static str,
    /// хто це і як говорить (для моделі)
    pub persona: &'static str,
    /// манера для озвучення
    pub style: &'static str,
    pub voice: &'static str,
}

#[derive(Clone, Debug)]
pub struct Template {
    pub id: &'static str,
    pub uk: &'static str,
    pub en: &'static str,
    pub about_uk: &'static str,
    pub about_en: &'static str,
    pub roles: &'static [Role],
    /// будова випуску (для моделі)
    pub shape: &'static str,
    pub minutes: u32,
}

const HOST: Role = Role { key: "A", uk: "Ведуча", en: "Host", voice: "Kore",
    persona: "a curious, well-read host who asks precise questions, admits when something is unclear and keeps the thread",
    style: "warm, natural conversational pace, light smile in the voice, no announcer tone" };
const EXPERT: Role = Role { key: "B", uk: "Співрозмовник", en: "Guest", voice: "Charon",
    persona: "a guest who has read the material closely, explains with concrete details from it and is not afraid to say 'the source does not say'",
    style: "calm, thoughtful, measured, slightly lower energy than the host" };
const NARRATOR: Role = Role { key: "A", uk: "Оповідач", en: "Narrator", voice: "Charon",
    persona: "an essayist with a clear point of view who narrates in the first person, like a good radio column",
    style: "unhurried, intimate, clear, like a radio essay" };
const ANCHOR: Role = Role { key: "A", uk: "Ведучий новин", en: "Anchor", voice: "Puck",
    persona: "a news anchor who is precise and neutral, says where each item comes from and when it happened",
    style: "clear, brisk, neutral news delivery, no drama" };
const PRO: Role = Role { key: "B", uk: "За", en: "For", voice: "Fenrir",
    persona: "argues for the position, only with arguments that the sources support",
    style: "confident, energetic, but polite" };
const CONTRA: Role = Role { key: "C", uk: "Проти", en: "Against", voice: "Aoede",
    persona: "argues against the position, only with arguments that the sources support",
    style: "sharp, composed, precise" };

pub const TEMPLATES: &[Template] = &[
    Template { id: "conversation", uk: "Розмова двох", en: "Two-person talk", minutes: 10,
        about_uk: "Ведуча й співрозмовник розбирають матеріал: питання, приклади, сумніви.",
        about_en: "A host and a guest work through the material: questions, examples, doubts.",
        roles: &[HOST, EXPERT],
        shape: "Open with the single most surprising concrete fact or question from the material (no greeting formula). Then 3-5 blocks, each built around one idea: the host asks, the guest explains with a specific example, number or quote from the sources, the host pushes back or connects it to something earlier. Let the host occasionally summarise in one sentence in her own words. End with what is still open or debatable and one practical takeaway; a short goodbye of at most one line." },
    Template { id: "column", uk: "Авторська колонка", en: "Personal column", minutes: 7,
        about_uk: "Один голос, своя думка: есей, що веде слухача від прикладу до висновку.",
        about_en: "One voice with a view: an essay that leads from an example to a conclusion.",
        roles: &[NARRATOR],
        shape: "Start with a scene, case or detail from the material. Develop one argument in 3-4 movements, each anchored in the sources; show a counter-argument fairly before answering it. Close with a thought the listener can carry, not a summary of what was said." },
    Template { id: "news", uk: "Випуск новин", en: "News bulletin", minutes: 6,
        about_uk: "Добірка з кількох джерел: що сталося, де, коли й чому це важливо.",
        about_en: "Items from several sources: what happened, where, when and why it matters.",
        roles: &[ANCHOR],
        shape: "A one-sentence headline overview of the 3 most important items. Then items in order of importance; for each: what happened, when, who said it (name the outlet or source), and one line of context. Group related items. No opinions. End with one line on what to watch next." },
    Template { id: "book", uk: "Огляд книжки", en: "Book review", minutes: 12,
        about_uk: "Про що книжка, головні ідеї з прикладами, сильні й слабкі місця, кому читати.",
        about_en: "What the book is about, main ideas with examples, strengths and weak spots, who should read it.",
        roles: &[HOST, EXPERT],
        shape: "Begin with the book's central question in plain words and why it matters now. Walk through the 3-5 key ideas, each with the author's own example or argument (short quotes only, under 15 words, attributed). Discuss where the argument is strong and where it is thin or dated. Finish with who will get the most out of it and which chapter to start with." },
    Template { id: "debate", uk: "Дебати", en: "Debate", minutes: 10,
        about_uk: "Ведуча й дві сторони: аргументи за і проти, кожен з опорою на джерела.",
        about_en: "A moderator and two sides: arguments for and against, each grounded in the sources.",
        roles: &[HOST, PRO, CONTRA],
        shape: "The moderator states the question neutrally in one or two sentences. Opening positions, then 3 rounds where each side answers the other's strongest point, not a weaker version. The moderator asks for evidence when a claim is vague. End with each side naming what would change their mind; the moderator does not pick a winner." },
    Template { id: "brief", uk: "Брифінг на 5 хвилин", en: "Five-minute brief", minutes: 5,
        about_uk: "Для зайнятих: суть, цифри, ризики, що робити далі.",
        about_en: "For busy people: the point, the numbers, the risks, what to do next.",
        roles: &[NARRATOR],
        shape: "First sentence: the bottom line. Then: the 3-4 facts that support it (with numbers and sources), the main risk or uncertainty, and the decision or next step it points to. Plain, direct sentences." },
];

pub fn template(id: &str) -> &'static Template {
    TEMPLATES.iter().find(|t| t.id == id).unwrap_or(&TEMPLATES[0])
}

pub const TONES: &[(&str, &str, &str)] = &[
    ("natural", "Природний", "relaxed, natural, like two colleagues over coffee"),
    ("lively", "Жвавий", "lively and quick, with humour that comes from the material itself"),
    ("academic", "Академічний", "precise and rigorous, careful with terms, still spoken language"),
    ("calm", "Спокійний", "calm, slow, reflective"),
    ("plain", "Простими словами", "simple words for a non-specialist, every term explained once"),
];

// ------------------------------------------------------------------ штампи

/// Звороти, що видають «ШІ-подкаст». Перевірка без урахування регістру.
pub const SLOP_EN: &[&str] = &[
    "let's dive", "dive into", "deep dive", "dive deep", "buckle up", "game changer", "game-changer", "fascinating",
    "absolutely", "that's a great point", "great question", "great point", "mind-blowing", "mind blowing", "incredible",
    "unpack this", "let's unpack", "at the end of the day", "it's not just", "isn't just", "not just a", "tapestry",
    "delve", "in today's episode", "welcome back to", "stay tuned", "the takeaway here is", "wow", "exactly!", "right?!",
    "so, basically", "it's worth noting", "needless to say", "revolutionary", "in a world where", "a testament to",
];
pub const SLOP_UK: &[&str] = &[
    "давайте зануримося", "зануримося", "пірнемо", "заглибимося", "зануримось", "неймовірн*", "захоплююч*", "вражаюч*",
    "чудове питання", "гарне питання", "слушне зауваження", "абсолютно так", "саме так!", "ого", "вау", "це не просто",
    "не просто ", "змінює правила гри", "варто зазначити", "важливо зазначити", "у сучасному світі", "підсумовуючи",
    "в епоху", "ключову роль", "невід'ємною частиною", "у цьому випуску", "залишайтеся з нами", "до нових зустрічей",
    "революційн*", "справжній прорив", "наприкінці дня",
];

/// Зворот у тексті як окремі слова: межа слова на початку завжди, у кінці теж, якщо це не основа (з `*`).
fn has_phrase(t: &str, p: &str) -> bool {
    let stem = p.ends_with('*');
    let p = p.trim_end_matches('*');
    let mut from = 0;
    while let Some(k) = t[from..].find(p) {
        let a = from + k;
        let b = a + p.len();
        let before = t[..a].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let after = stem || p.ends_with(' ') || t[b..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        if before && after { return true; }
        from = a + p.chars().next().map(|c| c.len_utf8()).unwrap_or(1);
    }
    false
}

/// Знайдені штампи: (номер репліки, зворот).
pub fn lint(lines: &[Line]) -> Vec<(usize, String)> {
    let mut out = vec![];
    for (i, l) in lines.iter().enumerate() {
        let t = l.text.to_lowercase();
        for p in SLOP_EN.iter().chain(SLOP_UK) {
            if has_phrase(&t, p) {
                out.push((i, p.trim().trim_end_matches('*').to_string()));
            }
        }
        // луна: репліка починається з повтору останніх слів попередньої
        if i > 0 {
            let prev: Vec<&str> = lines[i - 1].text.split_whitespace().rev().take(2).collect();
            let first: Vec<&str> = l.text.split_whitespace().take(2).collect();
            let w = |x: &str| x.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
            if prev.len() == 2 && first.len() == 2 && w(prev[1]) == w(first[0]) && w(prev[0]) == w(first[1]) {
                out.push((i, "echo".into()));
            }
        }
    }
    out
}

// ------------------------------------------------------------------ збір матеріалів

const PER_SOURCE: usize = 120_000;

fn strip_tags(html: &str) -> String {
    use std::sync::OnceLock;
    static RE: OnceLock<(Vec<regex::Regex>, regex::Regex, regex::Regex)> = OnceLock::new();
    let (drop, block, tag) = RE.get_or_init(|| (
        ["script", "style", "noscript", "svg", "nav", "footer", "header", "aside", "form"].iter()
            .map(|t| regex::Regex::new(&format!(r"(?is)<{t}\b[^>]*>.*?</\s*{t}\s*>")).unwrap()).collect(),
        regex::Regex::new(r"(?i)</?(p|div|br|li|h[1-6]|section|article|tr|blockquote)\b[^>]*>").unwrap(),
        regex::Regex::new(r"(?s)<[^>]+>").unwrap()));
    let mut s = html.to_string();
    for re in drop { s = re.replace_all(&s, " ").into_owned(); }
    let s = block.replace_all(&s, "\n");
    let s = tag.replace_all(&s, " ");
    let s = decode_entities(&s);
    let mut out = String::new();
    for line in s.lines() {
        let l = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if l.chars().count() > 2 { out.push_str(&l); out.push('\n'); }
    }
    out
}

fn decode_entities(s: &str) -> String {
    let mut s = s.replace("&nbsp;", " ").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
        .replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'").replace("&mdash;", "—").replace("&ndash;", "–")
        .replace("&laquo;", "«").replace("&raquo;", "»").replace("&hellip;", "…");
    let re = regex::Regex::new(r"&#(x?)([0-9a-fA-F]+);").unwrap();
    s = re.replace_all(&s, |c: &regex::Captures| {
        let n = if &c[1] == "x" { u32::from_str_radix(&c[2], 16).ok() } else { c[2].parse().ok() };
        n.and_then(char::from_u32).map(String::from).unwrap_or_default()
    }).into_owned();
    s
}

/// Основний текст сторінки: <article>/<main>, якщо є, інакше абзаци сторінки.
pub fn page_text(html: &str) -> (String, String) {
    let title = regex::Regex::new(r"(?is)<title[^>]*>(.*?)</title>").unwrap().captures(html)
        .map(|c| decode_entities(c[1].trim())).unwrap_or_default();
    let body = ["article", "main"].iter().find_map(|t| {
        regex::Regex::new(&format!(r"(?is)<{t}[^>]*>(.*)</{t}>")).unwrap().captures(html).map(|c| c[1].to_string())
    }).unwrap_or_else(|| html.to_string());
    (title.split_whitespace().collect::<Vec<_>>().join(" "), strip_tags(&body))
}

/// Записи стрічки RSS чи Atom: (заголовок, посилання, дата, опис).
pub fn parse_feed(xml: &str) -> Vec<(String, String, String, String)> {
    let item = regex::Regex::new(r"(?is)<(item|entry)\b.*?</(item|entry)>").unwrap();
    let field = |b: &str, tag: &str| -> String {
        regex::Regex::new(&format!(r"(?is)<{tag}\b[^>]*>(.*?)</{tag}>")).unwrap().captures(b)
            .map(|c| c[1].replace("<![CDATA[", "").replace("]]>", "")).map(|s| strip_tags(&s).trim().to_string()).unwrap_or_default()
    };
    let link_attr = regex::Regex::new(r#"(?is)<link\b[^>]*href="([^"]+)""#).unwrap();
    item.find_iter(xml).map(|m| {
        let b = m.as_str();
        let link = { let l = field(b, "link"); if l.is_empty() { link_attr.captures(b).map(|c| c[1].to_string()).unwrap_or_default() } else { l } };
        let date = [field(b, "pubDate"), field(b, "updated"), field(b, "published"), field(b, "dc:date")].into_iter().find(|d| !d.is_empty()).unwrap_or_default();
        let desc = [field(b, "description"), field(b, "summary"), field(b, "content:encoded"), field(b, "content")].into_iter().find(|d| !d.is_empty()).unwrap_or_default();
        (field(b, "title"), link, date, desc)
    }).collect()
}

/// Дата запису стрічки в секундах Unix (RFC 2822 чи RFC 3339).
pub fn feed_time(d: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc2822(d.trim()).or_else(|_| chrono::DateTime::parse_from_rfc3339(d.trim())).ok().map(|t| t.timestamp())
}

fn get(url: &str) -> Result<String, String> {
    let r = crate::net::agent_builder().timeout_connect(std::time::Duration::from_secs(15)).timeout_read(std::time::Duration::from_secs(40)).build()
        .get(url).set("User-Agent", "Mozilla/5.0 (STRILA overview reader)").call().map_err(|e| format!("{url}: {e}"))?;
    let mut s = String::new();
    use std::io::Read;
    r.into_reader().take(12_000_000).read_to_string(&mut s).map_err(|e| e.to_string())?;
    Ok(s)
}

fn epub_text(p: &Path) -> Result<String, String> {
    let f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    let mut names: Vec<String> = (0..z.len()).filter_map(|i| z.by_index(i).ok().and_then(|f| f.name().ok().map(|n| n.to_string())))
        .filter(|n| { let l = n.to_lowercase(); (l.ends_with(".xhtml") || l.ends_with(".html") || l.ends_with(".htm")) && !l.contains("nav") && !l.contains("toc") })
        .collect();
    names.sort();
    let mut out = String::new();
    for n in names {
        let mut s = String::new();
        if let Ok(mut f) = z.by_name(&n) { use std::io::Read; let _ = f.read_to_string(&mut s); }
        out.push_str(&strip_tags(&s));
        out.push('\n');
    }
    Ok(out)
}

/// Текст файлу: документи Office/ODF, TXT/MD, EPUB, PDF (через pdftotext, якщо є).
pub fn read_file(p: &Path) -> Result<String, String> {
    let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "epub" => epub_text(p),
        "pdf" => crate::hints::pdf_text(p).ok_or_else(|| crate::i18n::t("ov.pdf_tool").to_string()),
        "html" | "htm" => std::fs::read(p).map(|b| page_text(&String::from_utf8_lossy(&b)).1).map_err(|e| e.to_string()),
        _ => crate::glossary::extract_text(p),
    }
}

/// Збирає матеріали: файли й теки, сторінки, стрічки новин (записи за останні `hours` годин, до `per_feed` штук).
pub fn gather(items: &[String], hours: u32, per_feed: usize, log: &dyn Fn(String), cancel: &AtomicBool) -> Vec<Source> {
    let mut out: Vec<Source> = vec![];
    let now = chrono::Utc::now().timestamp();
    for it in items {
        if cancel.load(Ordering::Relaxed) { break; }
        let it = it.trim();
        if it.is_empty() { continue; }
        if it.starts_with("http://") || it.starts_with("https://") {
            match get(it) {
                Ok(body) => {
                    let head = &body[..body.len().min(2000)].to_lowercase();
                    if head.contains("<rss") || head.contains("<feed") || head.contains("<rdf:rdf") {
                        let mut items = parse_feed(&body);
                        items.retain(|(_, _, d, _)| hours == 0 || feed_time(d).map(|t| now - t <= hours as i64 * 3600).unwrap_or(true));
                        items.truncate(per_feed);
                        log(crate::i18n::tf("ov.feed_items", &[&items.len(), &it]));
                        // повні тексти статей паралельно (короткі описи стрічок рідко дають достатньо фактів)
                        let full: Vec<Option<String>> = std::thread::scope(|sc| {
                            let hs: Vec<_> = items.iter().map(|(_, link, _, _)| sc.spawn(move || {
                                if link.is_empty() { None } else { get(link).ok().map(|h| page_text(&h).1) }
                            })).collect();
                            hs.into_iter().map(|h| h.join().ok().flatten()).collect()
                        });
                        for ((title, link, date, desc), body) in items.into_iter().zip(full) {
                            let text = body.filter(|b| b.chars().count() > desc.chars().count() + 200).unwrap_or(desc);
                            out.push(Source { id: 0, title, origin: link, date, text });
                        }
                    } else {
                        let (title, text) = page_text(&body);
                        out.push(Source { id: 0, title: if title.is_empty() { it.to_string() } else { title }, origin: it.to_string(), date: String::new(), text });
                    }
                }
                Err(e) => log(e),
            }
            continue;
        }
        for p in crate::hints::expand(&[it.to_string()]).into_iter().chain(
            std::path::Path::new(it).extension().filter(|x| x.eq_ignore_ascii_case("epub")).map(|_| PathBuf::from(it))) {
            match read_file(&p) {
                Ok(text) => out.push(Source { id: 0, title: p.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                                              origin: p.display().to_string(), date: String::new(), text }),
                Err(e) => log(format!("{}: {e}", p.display())),
            }
        }
    }
    out.retain(|s| s.text.trim().chars().count() > 80);
    for (i, s) in out.iter_mut().enumerate() {
        s.id = i + 1;
        if s.text.chars().count() > PER_SOURCE {
            s.text = s.text.chars().take(PER_SOURCE).collect();
        }
    }
    out
}

/// Обрізає матеріали під бюджет символів, рівномірно між джерелами.
pub fn fit(sources: &[Source], budget: usize) -> Vec<Source> {
    let total: usize = sources.iter().map(|s| s.text.chars().count()).sum();
    if total <= budget { return sources.to_vec(); }
    let mut left = budget;
    let mut sorted: Vec<&Source> = sources.iter().collect();
    sorted.sort_by_key(|s| s.text.chars().count());
    let mut cut = std::collections::HashMap::new();
    for (k, s) in sorted.iter().enumerate() {
        let share = left / (sorted.len() - k);
        let n = s.text.chars().count().min(share);
        cut.insert(s.id, n);
        left -= n;
    }
    sources.iter().map(|s| Source { text: s.text.chars().take(cut[&s.id]).collect(), ..s.clone() }).collect()
}

// ------------------------------------------------------------------ сценарій

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Line {
    pub speaker: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Script {
    pub title: String,
    pub summary: String,
    pub lines: Vec<Line>,
    #[serde(default)]
    pub sources_used: Vec<usize>,
    #[serde(default)]
    pub cost: f64,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub template: String,
    pub minutes: u32,
    /// мова випуску (англійська назва, напр. Ukrainian)
    pub lang: String,
    pub tone: String,
    pub audience: String,
    pub focus: String,
    pub model: String,
    pub search: bool,
}

const RULES: &str = "SPEECH RULES (they matter more than anything else except accuracy):
- Accuracy: every factual claim, number, name and quote must come from the SOURCES. If something is missing or the sources disagree, say so plainly. Never invent statistics, quotes, studies or experts. Quotes are short (under 15 words) and attributed.
- Sound like knowledgeable people talking, not presenters performing. No hype words (fascinating, incredible, mind-blowing, game changer, revolutionary), no 'great question', no 'absolutely', no 'wow', no 'let's dive in / deep dive / unpack'.
- No rhetorical antithesis of the form 'it's not just X, it's Y' and no lists of three for rhythm. No sentence that only announces what comes next.
- Replies do not echo the previous speaker's last words and do not start with empty agreement. Agreement, when it happens, adds something new.
- Vary length: some lines are a few words, some are four or five sentences. A line never exceeds about 70 words.
- Prefer concrete details from the sources (a date, a figure, an example, a name) over general statements.
- Disagreement or doubt is welcome when the sources leave room for it.
- Write for the ear: short sentences, no parentheses, no bullet lists, numbers written as people say them, abbreviations expanded the first time.
- No greeting formula at the start and no 'thanks for listening, see you next time' at the end unless the shape asks for it.";

fn roles_text(t: &Template, uk: bool) -> String {
    t.roles.iter().map(|r| format!("- speaker \"{}\" ({}): {}", r.key, if uk { r.uk } else { r.en }, r.persona)).collect::<Vec<_>>().join("\n")
}

fn sources_text(sources: &[Source]) -> String {
    sources.iter().map(|s| format!("[{}] {}{}{}\n{}\n", s.id, s.title,
        if s.date.is_empty() { String::new() } else { format!(" ({})", s.date) },
        if s.origin.is_empty() { String::new() } else { format!(" <{}>", s.origin) }, s.text.trim())).collect::<Vec<_>>().join("\n")
}

/// Слів на хвилину мовлення для мови (українська повільніша за англійську через довші слова).
pub fn words_per_minute(lang: &str) -> u32 {
    match lang { "English" => 150, "Ukrainian" | "Russian" | "Polish" => 125, _ => 135 }
}

pub fn outline_prompts(p: &Plan, sources: &[Source]) -> (String, String) {
    let t = template(&p.template);
    let sys = format!("You are the editor of an audio show. You plan an episode from source material. Output JSON only.\n\n{RULES}");
    let user = format!(
        "FORMAT: {} — {}\nSHAPE: {}\nTONE: {}\nAUDIENCE: {}\nFOCUS: {}\nLENGTH: about {} minutes.\n\n\
         Plan the episode. Pick only what is genuinely worth hearing; leave out filler. Return\n\
         {{\"title\": \"...\", \"angle\": \"one sentence: the point of the episode\", \"blocks\": [{{\"heading\": \"...\", \"points\": [{{\"claim\": \"...\", \"source\": 1}}]}}], \"open_questions\": [\"...\"]}}\n\
         Write titles and claims in {}.\n\nSOURCES:\n{}",
        t.en, t.about_en, t.shape, p.tone, if p.audience.is_empty() { "general, curious adults" } else { &p.audience },
        if p.focus.is_empty() { "whatever is most important in the sources" } else { &p.focus }, p.minutes, p.lang, sources_text(sources));
    (sys, user)
}

pub fn script_prompts(p: &Plan, outline: &str, sources: &[Source]) -> (String, String) {
    let t = template(&p.template);
    let words = p.minutes * words_per_minute(&p.lang);
    let sys = format!("You write scripts for an audio show that people listen to because it sounds human and is accurate. Output JSON only.\n\n{RULES}");
    let user = format!(
        "FORMAT: {}\nROLES:\n{}\nSHAPE: {}\nTONE: {}\nLANGUAGE: write every line in {}.\nLENGTH: about {} words in total.\n\n\
         Write the script following the PLAN, using the SOURCES for every fact. Return\n\
         {{\"title\": \"...\", \"summary\": \"two sentences for the show notes\", \"lines\": [{{\"speaker\": \"A\", \"text\": \"...\"}}], \"sources_used\": [1, 2]}}\n\n\
         PLAN:\n{}\n\nSOURCES:\n{}",
        t.en, roles_text(t, false), t.shape, p.tone, p.lang, words, outline, sources_text(sources));
    (sys, user)
}

pub fn revise_prompts(p: &Plan, script: &Script, hits: &[(usize, String)]) -> (String, String) {
    let list = hits.iter().map(|(i, w)| format!("line {}: \"{}\"", i + 1, w)).collect::<Vec<_>>().join("\n");
    let sys = format!("You edit audio scripts so they sound human. Output JSON only, the same structure as the input.\n\n{RULES}");
    let user = format!("These lines contain phrases that make the show sound machine-written. Rewrite only those lines, keep \
        the meaning, facts, speakers and language ({}); keep every other line exactly as it is.\n\nPROBLEMS:\n{}\n\nSCRIPT:\n{}",
        p.lang, list, serde_json::to_string(&json!({"title": script.title, "summary": script.summary, "lines": script.lines, "sources_used": script.sources_used})).unwrap_or_default());
    (sys, user)
}

pub fn parse_script(text: &str) -> Result<Script, String> {
    let j = crate::refine::extract_json(text).ok_or("no JSON in the answer")?;
    let mut s: Script = serde_json::from_str(j).map_err(|e| e.to_string())?;
    s.lines.retain(|l| !l.text.trim().is_empty());
    for l in &mut s.lines { l.text = l.text.trim().to_string(); l.speaker = l.speaker.trim().to_uppercase(); }
    if s.lines.is_empty() { return Err("empty script".into()); }
    Ok(s)
}

/// План, сценарій, перевірка штампів і одна правка. `progress(крок, частка)`.
pub fn write_script(client: &Client, p: &Plan, sources: &[Source], progress: &dyn Fn(&str, f32), cancel: &AtomicBool) -> Result<Script, String> {
    let budget = if crate::oai::is_local(&p.model) { 40_000 } else { 600_000 };
    let src = fit(sources, budget);
    let mut cost = 0.0;
    let mut gen = |sys: &str, user: &str| -> Result<String, String> {
        if cancel.load(Ordering::Relaxed) { return Err(crate::i18n::t("trn.cancelled").into()); }
        let out = client.generate(&p.model, sys, user, p.search, "low").map_err(|e| e.to_string())?;
        let (pi, po) = crate::vtx::price(&p.model, false);
        cost += out.tokens_in as f64 * pi / 1e6 + out.tokens_out as f64 * po / 1e6;
        Ok(out.text)
    };
    progress(crate::i18n::t("ov.st_outline"), 0.1);
    let (s1, u1) = outline_prompts(p, &src);
    let outline = gen(&s1, &u1)?;
    let outline = crate::refine::extract_json(&outline).map(String::from).unwrap_or(outline);
    progress(crate::i18n::t("ov.st_script"), 0.35);
    let (s2, u2) = script_prompts(p, &outline, &src);
    let mut script = parse_script(&gen(&s2, &u2)?)?;
    let hits = lint(&script.lines);
    if !hits.is_empty() {
        progress(&crate::i18n::tf("ov.st_revise", &[&hits.len()]), 0.7);
        let (s3, u3) = revise_prompts(p, &script, &hits);
        if let Ok(fixed) = gen(&s3, &u3).and_then(|t| parse_script(&t)) {
            if fixed.lines.len() + 2 >= script.lines.len() { script = fixed; }
        }
    }
    script.cost = cost;
    Ok(script)
}

pub fn to_markdown(s: &Script, t: &Template, sources: &[Source], uk: bool) -> String {
    let name = |k: &str| t.roles.iter().find(|r| r.key == k).map(|r| if uk { r.uk } else { r.en }).unwrap_or(k).to_string();
    let mut md = format!("# {}\n\n{}\n\n", s.title, s.summary);
    for l in &s.lines {
        md.push_str(&format!("**{}:** {}\n\n", name(&l.speaker), l.text));
    }
    md.push_str(if uk { "## Джерела\n\n" } else { "## Sources\n\n" });
    for src in sources.iter().filter(|x| s.sources_used.is_empty() || s.sources_used.contains(&x.id)) {
        md.push_str(&format!("{}. {}{}\n", src.id, src.title, if src.origin.is_empty() { String::new() } else { format!(" — {}", src.origin) }));
    }
    md
}

// ------------------------------------------------------------------ озвучення

#[derive(Clone, Debug)]
pub struct VoiceOpts {
    /// gemini або local
    pub engine: String,
    pub tts_model: String,
    pub local_url: String,
    pub local_model: String,
    /// голос кожної ролі за ключем (A, B, C)
    pub voices: Vec<(String, String)>,
}

/// Склеює репліки з паузами: між різними мовцями довша, ніж між репліками одного.
pub fn join_lines(parts: &[(String, Vec<i16>)], rate: u32) -> Vec<i16> {
    let mut out = vec![];
    for (i, (spk, pcm)) in parts.iter().enumerate() {
        if i > 0 {
            let ms = if parts[i - 1].0 == *spk { 180 } else { 380 };
            out.extend(std::iter::repeat_n(0i16, rate as usize * ms / 1000));
        }
        out.extend_from_slice(pcm);
    }
    out
}

/// Озвучує сценарій. Повертає шлях до WAV (і MP3 поруч, якщо є ffmpeg).
pub fn voice(client: &Client, o: &VoiceOpts, t: &Template, s: &Script, dir: &Path, progress: &(dyn Fn(f32) + Sync), cancel: &AtomicBool) -> Result<PathBuf, String> {
    let style = |k: &str| t.roles.iter().find(|r| r.key == k).map(|r| r.style).unwrap_or("");
    let voice = |k: &str| o.voices.iter().find(|(r, _)| r == k).map(|v| v.1.clone())
        .or_else(|| t.roles.iter().find(|r| r.key == k).map(|r| r.voice.to_string())).unwrap_or_else(|| "Kore".into());
    let n = s.lines.len();
    let done = std::sync::atomic::AtomicUsize::new(0);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: std::sync::Mutex<Vec<Option<Result<Vec<i16>, String>>>> = std::sync::Mutex::new(vec![None; n]);
    // кілька реплік паралельно: випуск на 10 хвилин озвучується за хвилину-дві, а не за десять
    let workers = if o.engine == "local" { 1 } else { 4 };
    std::thread::scope(|sc| {
        for _ in 0..workers {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n || cancel.load(Ordering::Relaxed) { break; }
                let l = &s.lines[i];
                let mut r = Err(String::new());
                for attempt in 0..3 {
                    r = if o.engine == "local" {
                        crate::vtx::local_tts(&o.local_url, &o.local_model, &voice(&l.speaker), &l.text)
                    } else {
                        client.tts(&o.tts_model, &l.text, &voice(&l.speaker), style(&l.speaker)).map_err(|e| e.to_string())
                    };
                    if r.is_ok() || cancel.load(Ordering::Relaxed) { break; }
                    std::thread::sleep(std::time::Duration::from_secs(2 << attempt));
                }
                results.lock().unwrap()[i] = Some(r);
                let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                progress(d as f32 / n as f32);
            });
        }
    });
    if cancel.load(Ordering::Relaxed) { return Err(crate::i18n::t("trn.cancelled").into()); }
    let mut parts = vec![];
    for (i, r) in results.into_inner().unwrap().into_iter().enumerate() {
        match r {
            Some(Ok(pcm)) => parts.push((s.lines[i].speaker.clone(), pcm)),
            Some(Err(e)) => return Err(crate::i18n::tf("ov.tts_failed", &[&(i + 1), &e])),
            None => return Err(crate::i18n::t("trn.cancelled").into()),
        }
    }
    let rate = TTS_RATE;
    let pcm = join_lines(&parts, rate);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let wav = dir.join("overview.wav");
    let spec = hound::WavSpec { channels: 1, sample_rate: rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(&wav, spec).map_err(|e| e.to_string())?;
    for x in pcm { w.write_sample(x).map_err(|e| e.to_string())?; }
    w.finalize().map_err(|e| e.to_string())?;
    if let Some(ff) = crate::tools::find(crate::tools::Tool::Ffmpeg) {
        let mp3 = dir.join("overview.mp3");
        let ok = crate::tools::command(&ff).args(["-v", "error", "-y", "-i"]).arg(&wav).args(["-c:a", "libmp3lame", "-q:a", "3"]).arg(&mp3)
            .status().map(|s| s.success()).unwrap_or(false);
        if ok { return Ok(mp3); }
    }
    Ok(wav)
}

/// Тека випуску: Документи/STRILA/Огляди/<дата назва>.
pub fn out_dir(base: &Path, title: &str) -> PathBuf {
    let safe: String = title.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect::<String>()
        .split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
    base.join(format!("{} {}", chrono::Local::now().format("%Y-%m-%d_%H-%M"), if safe.is_empty() { "overview".into() } else { safe }))
}

pub fn save(dir: &Path, script: &Script, md: &str, sources: &[Source]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("script.md"), md).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("script.json"), serde_json::to_string_pretty(script).unwrap_or_default()).map_err(|e| e.to_string())?;
    let src: Vec<Value> = sources.iter().map(|s| json!({"id": s.id, "title": s.title, "origin": s.origin, "date": s.date})).collect();
    std::fs::write(dir.join("sources.json"), serde_json::to_string_pretty(&src).unwrap_or_default()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lint_finds_slop_and_echo() {
        let l = |s: &str, t: &str| Line { speaker: s.into(), text: t.into() };
        let lines = vec![l("A", "Сьогодні давайте зануримося в тему лісів."), l("B", "Це не просто дерева, це екосистема."),
                         l("A", "Ліс росте повільно."), l("B", "Росте повільно, і саме тому..."), l("A", "У 2024 році площа зросла на два відсотки.")];
        let hits = lint(&lines);
        assert!(hits.iter().any(|(i, w)| *i == 0 && w.contains("зануримося")));
        assert!(hits.iter().any(|(i, _)| *i == 1));
        assert!(hits.iter().any(|(i, w)| *i == 3 && w == "echo"), "{hits:?}");
        assert!(!hits.iter().any(|(i, _)| *i == 4));
    }

    #[test]
    fn feed_page_and_fit() {
        let rss = r#"<rss><channel><item><title>Перша новина</title><link>https://example.org/1</link><pubDate>Tue, 29 Dec 2026 10:00:00 +0200</pubDate><description><![CDATA[<p>Короткий опис</p>]]></description></item>
            <item><title>Друга</title><link>https://example.org/2</link><pubDate>Mon, 01 Jan 2024 10:00:00 GMT</pubDate><description>Стара</description></item></channel></rss>"#;
        let items = parse_feed(rss);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].0, "Перша новина");
        assert_eq!(items[0].1, "https://example.org/1");
        assert_eq!(items[0].3, "Короткий опис");
        assert!(feed_time(&items[0].2).unwrap() > feed_time(&items[1].2).unwrap());
        let atom = r#"<feed><entry><title>A</title><link href="https://example.org/a"/><updated>2026-12-30T08:00:00Z</updated><summary>S</summary></entry></feed>"#;
        assert_eq!(parse_feed(atom)[0].1, "https://example.org/a");
        let (title, text) = page_text("<html><head><title>Тест &amp; приклад</title><script>var x=1;</script></head><body><nav>меню</nav><article><h1>Заголовок</h1><p>Перший абзац.</p><p>Другий&nbsp;абзац.</p></article></body></html>");
        assert_eq!(title, "Тест & приклад");
        assert!(text.contains("Перший абзац.") && text.contains("Другий абзац.") && !text.contains("меню") && !text.contains("var x"));
        let s = |id, n| Source { id, title: String::new(), origin: String::new(), date: String::new(), text: "x".repeat(n) };
        let f = fit(&[s(1, 100), s(2, 10_000), s(3, 10_000)], 3000);
        assert_eq!(f[0].text.len(), 100);
        assert!(f[1].text.len() + f[2].text.len() <= 2900 && f[1].text.len() > 1000);
    }

    #[test]
    fn script_parse_join_and_prompts() {
        let s = parse_script(r#"Ось: {"title":"T","summary":"S","lines":[{"speaker":"a","text":" Привіт "},{"speaker":"B","text":""}],"sources_used":[1]}"#).unwrap();
        assert_eq!(s.lines, vec![Line { speaker: "A".into(), text: "Привіт".into() }]);
        let j = join_lines(&[("A".into(), vec![1; 10]), ("A".into(), vec![2; 10]), ("B".into(), vec![3; 10])], 1000);
        assert_eq!(j.len(), 10 + 180 + 10 + 380 + 10);
        let p = Plan { template: "book".into(), minutes: 10, lang: "Ukrainian".into(), tone: "natural".into(), audience: String::new(),
                       focus: String::new(), model: "m".into(), search: false };
        let (sys, user) = script_prompts(&p, "{}", &[Source { id: 1, title: "Книга".into(), origin: String::new(), date: String::new(), text: "Текст".into() }]);
        assert!(sys.contains("SPEECH RULES") && user.contains("1250 words") && user.contains("[1] Книга"));
        assert_eq!(TEMPLATES.len(), 6);
        assert!(TEMPLATES.iter().all(|t| !t.roles.is_empty() && t.roles[0].key == "A"));
    }
}
