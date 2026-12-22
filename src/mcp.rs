//! MCP-сервер STRILA (stdio): історія записів і транскриптів та живий транскрипт для ШІ-клієнтів
//! (Claude Desktop, Claude Code та інші). Лише читання: сервер нічого не змінює й не надсилає в мережу.
//!
//! Історія лежить у теці результатів (`output_dir`): Dialogue_*, Meetings/*, Captions/*, Transcripts/*.
//! Живий стан програма з вікнами пише в `<app_dir>/live/live.json` (знімок, оновлюється щосекунди).
use crate::config::{app_dir, Settings, APP_VERSION};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

pub const PROTOCOLS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
const MAX_FILE: u64 = 8 * 1024 * 1024;
const TEXT_EXT: &[&str] = &["txt", "md", "srt", "jsonl", "json", "vtt"];

// ---------------------------------------------------------------- живий знімок

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct LiveLine {
    /// 0: оригінал (або співрозмовники на нараді), 1: переклад (або я)
    pub ch: u8,
    pub time: String,
    pub lang: String,
    pub text: String,
    #[serde(default)]
    pub event: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LiveSnapshot {
    /// час запису знімка (unix, с)
    pub updated: f64,
    /// translate | meeting | captions | "" (нічого не йде)
    pub job: String,
    pub running: bool,
    /// напрям, наприклад «EN → UK»
    #[serde(default)]
    pub direction: String,
    /// назви каналів, наприклад ["EN", "UK"] або ["Співрозмовники", "Я"]
    #[serde(default)]
    pub channels: [String; 2],
    #[serde(default)]
    pub partial: [String; 2],
    #[serde(default)]
    pub lines: Vec<LiveLine>,
}

pub fn live_path() -> PathBuf {
    app_dir().join("live").join("live.json")
}

/// Атомарний запис знімка (тимчасовий файл і перейменування), щоб читач ніколи не бачив половину.
pub fn write_live(path: &Path, snap: &LiveSnapshot) -> std::io::Result<()> {
    if let Some(d) = path.parent() { std::fs::create_dir_all(d)?; }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(snap).unwrap_or_default())?;
    std::fs::rename(&tmp, path)
}

fn now_unix() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

// ---------------------------------------------------------------- історія

#[derive(Clone, Debug)]
pub struct Session {
    /// шлях відносно теки результатів, через «/»
    pub id: String,
    /// translation | meeting | captions | transcript
    pub kind: &'static str,
    pub title: String,
    pub when: String,
    pub mtime: f64,
    pub dir: PathBuf,
    pub files: Vec<String>,
}

impl Session {
    /// Головний текстовий файл сесії: транскрипт, діалог або живий транскрипт.
    pub fn main_file(&self) -> Option<String> {
        for f in ["transcript.txt", "dialogue.txt", "live_transcript.txt", "transcript.md"] {
            if self.files.iter().any(|x| x == f) { return Some(f.to_string()); }
        }
        self.files.iter().find(|f| f.ends_with(".txt") || f.ends_with(".md")).cloned()
    }
}

fn mtime(p: &Path) -> f64 {
    p.metadata().and_then(|m| m.modified()).ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn text_files(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| {
            let p = e.path();
            let ext = p.extension()?.to_str()?.to_ascii_lowercase();
            TEXT_EXT.contains(&ext.as_str()).then(|| e.file_name().to_string_lossy().into_owned())
        }).collect();
    v.sort();
    v
}

/// «2026-12-22_14-05» → «22.12.2026 14:05»; решта імені (після дати) стає назвою.
fn parse_stamp(name: &str) -> (String, String) {
    let b = name.as_bytes();
    let ok = b.len() >= 16 && b[4] == b'-' && b[7] == b'-' && b[10] == b'_' && b[13] == b'-'
        && name[..4].chars().all(|c| c.is_ascii_digit());
    if !ok { return (String::new(), name.to_string()); }
    let when = format!("{}.{}.{} {}:{}", &name[8..10], &name[5..7], &name[..4], &name[11..13], &name[14..16]);
    let mut rest = &name[16..];
    // секунди (-SS) і суфікс повтору (_2)
    if rest.len() >= 3 && rest.as_bytes()[0] == b'-' && rest[1..3].chars().all(|c| c.is_ascii_digit()) { rest = &rest[3..]; }
    let title = rest.trim_start_matches(['_', '-', ' ']).replace('_', " ");
    (when, title)
}

/// Усі збережені сесії, найновіші першими.
pub fn scan(root: &Path) -> Vec<Session> {
    let mut out = vec![];
    let mut add = |dir: PathBuf, kind: &'static str, name: &str, id: String| {
        let files = text_files(&dir);
        if files.is_empty() { return; }
        let (when, title) = parse_stamp(name);
        let title = if title.is_empty() || title.chars().all(|c| c.is_ascii_digit()) { String::new() } else { title };
        out.push(Session { id, kind, title, when, mtime: mtime(&dir), dir, files });
    };
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if let Some(stamp) = name.strip_prefix("Dialogue_") {
            if e.path().is_dir() { add(e.path(), "translation", stamp, name.clone()); }
        }
    }
    for (sub, kind) in [("Meetings", "meeting"), ("Captions", "captions"), ("Transcripts", "transcript")] {
        for e in std::fs::read_dir(root.join(sub)).into_iter().flatten().flatten() {
            if !e.path().is_dir() { continue; }
            let name = e.file_name().to_string_lossy().into_owned();
            add(e.path(), kind, &name, format!("{sub}/{name}"));
        }
    }
    out.sort_by(|a, b| b.mtime.partial_cmp(&a.mtime).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// Шлях до файлу сесії, що не виходить за межі теки результатів.
fn resolve(root: &Path, id: &str, file: &str) -> Result<PathBuf, String> {
    let bad = |s: &str| s.split(['/', '\\']).any(|c| c == ".." ) || Path::new(s).is_absolute() || s.contains(':');
    if id.is_empty() || bad(id) || bad(file) || file.contains(['/', '\\']) {
        return Err(format!("Invalid session id or file name: {id} {file}"));
    }
    let p = root.join(id).join(file);
    if !p.is_file() { return Err(format!("No such file: {id}/{file}")); }
    if p.metadata().map(|m| m.len()).unwrap_or(0) > MAX_FILE { return Err("File is too large to read.".into()); }
    Ok(p)
}

fn read_text(p: &Path) -> String {
    String::from_utf8_lossy(&std::fs::read(p).unwrap_or_default()).into_owned()
}

/// Шматок тексту за символами (не байтами), з ознакою, чи є продовження.
fn slice_chars(s: &str, offset: usize, max: usize) -> (String, Option<usize>) {
    let total = s.chars().count();
    let part: String = s.chars().skip(offset).take(max).collect();
    let end = offset + part.chars().count();
    (part, (end < total).then_some(end))
}

// ---------------------------------------------------------------- сервер

pub struct Server {
    pub root: PathBuf,
    pub live: PathBuf,
    /// мова, якою клієнт має відповідати у промптах (назва англійською)
    pub answer_lang: String,
}

fn text_result(s: String) -> Value {
    json!({ "content": [{ "type": "text", "text": s }], "isError": false })
}
fn error_result(s: String) -> Value {
    json!({ "content": [{ "type": "text", "text": s }], "isError": true })
}

fn arg_str<'a>(a: &'a Value, k: &str) -> &'a str { a.get(k).and_then(|v| v.as_str()).unwrap_or("") }
fn arg_num(a: &Value, k: &str) -> Option<f64> { a.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok())) }

impl Server {
    pub fn from_settings() -> Self {
        let s = Settings::load();
        let answer_lang = match s.ui_lang.as_str() { "uk" => "Ukrainian", _ => "English" }.to_string();
        Self { root: PathBuf::from(&s.output_dir), live: live_path(), answer_lang }
    }

    fn instructions(&self) -> String {
        format!("STRILA is a live speech translation and captioning app. This server is read-only. \
Use get_live for the session running now (live transcript and translation; poll with `since` for new lines), \
list_sessions / read_session / search_history for saved translations, meetings, captions and transcripts. \
Prompts quick_summary, catch_up, action_items, reply_ideas and session_summary embed the text for you. \
Answer in {} unless the user asks otherwise.", self.answer_lang)
    }

    fn tools() -> Value {
        json!([
            {
                "name": "get_live",
                "title": "Live transcript and translation",
                "description": "The session running in STRILA now (translation, meeting or captions): status and the transcript lines with times, original and translation. Use `minutes` for the last N minutes, or `since` (the `next` cursor from the previous call) to get only new lines. After a session ends, returns its last lines with running=false.",
                "inputSchema": { "type": "object", "properties": {
                    "minutes": { "type": "number", "description": "Only the last N minutes." },
                    "channel": { "type": "string", "enum": ["both", "original", "translation"], "description": "Which text to return (default both). In a meeting: original = others, translation = me." },
                    "since": { "type": "integer", "description": "Cursor from a previous call: return only lines after it." },
                    "max_lines": { "type": "integer", "description": "At most this many lines, newest kept (default 400)." }
                } },
                "annotations": { "readOnlyHint": true, "openWorldHint": false }
            },
            {
                "name": "list_sessions",
                "title": "List saved sessions",
                "description": "Saved STRILA sessions, newest first: translations (dialogues), meetings, live captions and file transcripts, with their id, date, title and text files.",
                "inputSchema": { "type": "object", "properties": {
                    "kind": { "type": "string", "enum": ["all", "translation", "meeting", "captions", "transcript"] },
                    "query": { "type": "string", "description": "Filter by words in the title or folder name." },
                    "limit": { "type": "integer", "description": "Default 20." }
                } },
                "annotations": { "readOnlyHint": true, "openWorldHint": false }
            },
            {
                "name": "read_session",
                "title": "Read a saved session",
                "description": "Text of a saved session: its main transcript by default, or another file it lists (summary .md, subtitles .srt). Long texts come in parts: pass `offset` = `next_offset` to continue.",
                "inputSchema": { "type": "object", "required": ["id"], "properties": {
                    "id": { "type": "string", "description": "Session id from list_sessions, or \"latest\"." },
                    "file": { "type": "string", "description": "File name inside the session (optional)." },
                    "offset": { "type": "integer" },
                    "max_chars": { "type": "integer", "description": "Default 60000." }
                } },
                "annotations": { "readOnlyHint": true, "openWorldHint": false }
            },
            {
                "name": "search_history",
                "title": "Search all transcripts",
                "description": "Find words in all saved transcripts, dialogues and summaries. Returns matching lines with the session id and file, so read_session can open the context.",
                "inputSchema": { "type": "object", "required": ["query"], "properties": {
                    "query": { "type": "string", "description": "Words to find (case-insensitive; all words must be on the line)." },
                    "kind": { "type": "string", "enum": ["all", "translation", "meeting", "captions", "transcript"] },
                    "limit": { "type": "integer", "description": "Default 30 lines." }
                } },
                "annotations": { "readOnlyHint": true, "openWorldHint": false }
            }
        ])
    }

    fn prompts() -> Value {
        let minutes = json!({ "name": "minutes", "description": "Only the last N minutes (empty: all).", "required": false });
        json!([
            { "name": "quick_summary", "title": "Quick summary of the live session", "description": "Short summary of what has been said so far in the session running now.", "arguments": [minutes] },
            { "name": "catch_up", "title": "What did I miss?", "description": "Catch up on the last few minutes of the live session.", "arguments": [{ "name": "minutes", "description": "Default 5.", "required": false }] },
            { "name": "action_items", "title": "Decisions and action items", "description": "Decisions, tasks with owners and deadlines, and open questions from the live session.", "arguments": [minutes] },
            { "name": "reply_ideas", "title": "Reply ideas", "description": "Short replies I could type into STRILA's type-to-speak, based on the last minutes.", "arguments": [{ "name": "minutes", "description": "Default 3.", "required": false }] },
            { "name": "session_summary", "title": "Summary of a saved session", "description": "Summary of a saved translation, meeting or transcript.", "arguments": [{ "name": "id", "description": "Session id from list_sessions (empty: the latest).", "required": false }] }
        ])
    }

    pub fn read_live(&self) -> Option<LiveSnapshot> {
        serde_json::from_slice(&std::fs::read(&self.live).ok()?).ok()
    }

    /// Рядки живого знімка: (номер у знімку, рядок), відібрані за каналом, часом і курсором.
    fn live_lines<'a>(snap: &'a LiveSnapshot, channel: &str, minutes: Option<f64>, since: Option<usize>) -> Vec<(usize, &'a LiveLine)> {
        let cutoff = minutes.map(|m| {
            let t = chrono::Local::now() - chrono::Duration::seconds((m * 60.0) as i64);
            t.format("%H:%M:%S").to_string()
        });
        let now_s = chrono::Local::now().format("%H:%M:%S").to_string();
        snap.lines.iter().enumerate()
            .filter(|(i, _)| since.is_none_or(|s| *i >= s))
            .filter(|(_, l)| match channel { "original" => l.ch == 0, "translation" => l.ch == 1, _ => true })
            .filter(|(_, l)| match &cutoff {
                // рядки за сьогодні: ГГ:ХХ:СС порівнюються як текст; перехід через північ лишаємо все
                Some(c) if c.as_str() <= now_s.as_str() => l.time.as_str() >= c.as_str() || l.time.is_empty(),
                _ => true,
            })
            .collect()
    }

    fn format_live(&self, snap: &LiveSnapshot, channel: &str, minutes: Option<f64>, since: Option<usize>, max: usize) -> String {
        let age = now_unix() - snap.updated;
        let state = if snap.running && age < 15.0 { "running" } else { "stopped" };
        let job = if snap.job.is_empty() { "none" } else { snap.job.as_str() };
        let mut lines = Self::live_lines(snap, channel, minutes, since);
        let skipped = lines.len().saturating_sub(max);
        if skipped > 0 { lines.drain(..skipped); }
        let mut s = format!("STRILA live: {state}, mode: {job}");
        if !snap.direction.is_empty() { s += &format!(", direction: {}", snap.direction); }
        s += &format!(", updated {:.0} s ago\nchannels: original = {}, translation = {}\n",
                      age.max(0.0), if snap.channels[0].is_empty() { "original" } else { &snap.channels[0] },
                      if snap.channels[1].is_empty() { "translation" } else { &snap.channels[1] });
        if skipped > 0 { s += &format!("({skipped} earlier lines omitted; use `minutes` or a larger `max_lines`)\n"); }
        s += "\n";
        for (_, l) in &lines {
            if l.event { s += &format!("· {} ·\n", l.text); continue; }
            let who = if snap.channels[l.ch as usize & 1].is_empty() { l.lang.to_uppercase() } else { snap.channels[l.ch as usize & 1].clone() };
            s += &format!("[{}] {}: {}\n", l.time, who, l.text);
        }
        if lines.is_empty() { s += "(no lines yet)\n"; }
        for (i, p) in snap.partial.iter().enumerate() {
            if state == "running" && !p.trim().is_empty() && (channel == "both" || (channel == "original") == (i == 0)) {
                s += &format!("(still speaking, {}: {p})\n", if i == 0 { "original" } else { "translation" });
            }
        }
        s += &format!("\nnext: {}", snap.lines.len());
        s
    }

    fn live_text(&self, channel: &str, minutes: Option<f64>, since: Option<usize>, max: usize) -> Result<String, String> {
        match self.read_live() {
            Some(snap) => Ok(self.format_live(&snap, channel, minutes, since, max)),
            None => Err("No live session data. Start translation, a meeting or captions in STRILA \
(and keep \"Share the live transcript with MCP\" on in Settings › Connection).".into()),
        }
    }

    fn find_session(&self, id: &str) -> Result<Session, String> {
        let all = scan(&self.root);
        if id.is_empty() || id == "latest" {
            return all.into_iter().next().ok_or_else(|| format!("No saved sessions in {}", self.root.display()));
        }
        let norm = id.replace('\\', "/").trim_matches('/').to_string();
        all.into_iter().find(|s| s.id == norm).ok_or_else(|| format!("Unknown session id: {id}. Use list_sessions."))
    }

    fn call_tool(&self, name: &str, a: &Value) -> Value {
        let r: Result<String, String> = match name {
            "get_live" => {
                let ch = match arg_str(a, "channel") { "" => "both", c => c };
                let since = arg_num(a, "since").map(|x| x.max(0.0) as usize);
                let max = arg_num(a, "max_lines").map(|x| x.clamp(1.0, 4000.0) as usize).unwrap_or(400);
                self.live_text(ch, arg_num(a, "minutes"), since, max)
            }
            "list_sessions" => {
                let kind = arg_str(a, "kind");
                let q = arg_str(a, "query").to_lowercase();
                let limit = arg_num(a, "limit").map(|x| x.clamp(1.0, 500.0) as usize).unwrap_or(20);
                let all = scan(&self.root);
                let total = all.len();
                let rows: Vec<String> = all.into_iter()
                    .filter(|s| kind.is_empty() || kind == "all" || s.kind == kind)
                    .filter(|s| q.is_empty() || s.id.to_lowercase().contains(&q) || s.title.to_lowercase().contains(&q))
                    .take(limit)
                    .map(|s| format!("- id: {}\n  kind: {}{}{}\n  files: {}", s.id, s.kind,
                                     if s.when.is_empty() { String::new() } else { format!("\n  date: {}", s.when) },
                                     if s.title.is_empty() { String::new() } else { format!("\n  title: {}", s.title) },
                                     s.files.join(", ")))
                    .collect();
                if rows.is_empty() { Ok(format!("No matching sessions ({total} saved in {}).", self.root.display())) }
                else { Ok(format!("{} of {total} sessions (folder {}):\n{}", rows.len(), self.root.display(), rows.join("\n"))) }
            }
            "read_session" => (|| {
                let s = self.find_session(arg_str(a, "id"))?;
                let file = match arg_str(a, "file") { "" => s.main_file().ok_or("The session has no text files.")?, f => f.to_string() };
                let p = resolve(&self.root, &s.id, &file)?;
                let text = read_text(&p);
                let off = arg_num(a, "offset").map(|x| x.max(0.0) as usize).unwrap_or(0);
                let max = arg_num(a, "max_chars").map(|x| x.clamp(1000.0, 200_000.0) as usize).unwrap_or(60_000);
                let (part, next) = slice_chars(&text, off, max);
                let mut out = format!("session: {} ({}{})\nfile: {file}\nother files: {}\n\n{part}", s.id, s.kind,
                                      if s.when.is_empty() { String::new() } else { format!(", {}", s.when) },
                                      s.files.iter().filter(|f| **f != file).cloned().collect::<Vec<_>>().join(", "));
                if let Some(n) = next { out += &format!("\n\n[truncated: continue with offset {n}]"); }
                Ok(out)
            })(),
            "search_history" => {
                let words: Vec<String> = arg_str(a, "query").to_lowercase().split_whitespace().map(String::from).collect();
                if words.is_empty() { Err("Empty query.".into()) } else {
                    let kind = arg_str(a, "kind");
                    let limit = arg_num(a, "limit").map(|x| x.clamp(1.0, 300.0) as usize).unwrap_or(30);
                    let mut hits = vec![];
                    'outer: for s in scan(&self.root).iter().filter(|s| kind.is_empty() || kind == "all" || s.kind == kind) {
                        // субтитри й jsonl дублюють txt, тож шукаємо лише в .txt і .md
                        for f in s.files.iter().filter(|f| f.ends_with(".txt") || f.ends_with(".md")) {
                            let Ok(p) = resolve(&self.root, &s.id, f) else { continue };
                            for line in read_text(&p).lines() {
                                let low = line.to_lowercase();
                                if words.iter().all(|w| low.contains(w.as_str())) {
                                    let l: String = line.trim().chars().take(400).collect();
                                    hits.push(format!("{} › {f}: {l}", s.id));
                                    if hits.len() >= limit { break 'outer; }
                                }
                            }
                        }
                    }
                    Ok(if hits.is_empty() { "No matches.".into() } else { format!("{} matches:\n{}", hits.len(), hits.join("\n")) })
                }
            }
            _ => Err(format!("Unknown tool: {name}")),
        };
        match r { Ok(t) => text_result(t), Err(e) => error_result(e) }
    }

    fn get_prompt(&self, name: &str, a: &Value) -> Result<Value, (i64, String)> {
        let lang = &self.answer_lang;
        let minutes = arg_num(a, "minutes");
        let live = |m: Option<f64>| self.live_text("both", m, None, 1500).map_err(|e| (-32602, e));
        let (desc, text) = match name {
            "quick_summary" => ("Quick summary of the live session", format!(
                "Here is the live transcript from STRILA (original and translation).\n\n{}\n\n\
Give a quick summary in {lang}: 3–6 short bullet points with the main points, then one line on what is being discussed right now. \
Use the translation lines when they are in {lang}; do not invent anything that was not said.", live(minutes)?)),
            "catch_up" => ("What did I miss?", format!(
                "I stepped away. Here is what was said in the last {} minutes (STRILA live transcript):\n\n{}\n\n\
In {lang}, tell me briefly what I missed: who said what that matters, any question addressed to me, and anything I need to respond to.",
                minutes.unwrap_or(5.0), live(Some(minutes.unwrap_or(5.0)))?)),
            "action_items" => ("Decisions and action items", format!(
                "STRILA live transcript:\n\n{}\n\nIn {lang}, list: 1) decisions made; 2) action items with owner and deadline when stated; \
3) open questions. Quote times from the transcript. Write \"none\" for an empty group; do not guess owners or dates.", live(minutes)?)),
            "reply_ideas" => ("Reply ideas", format!(
                "I cannot speak in this call; I reply by typing into STRILA, which reads my text aloud in a synthesised voice. \
Here are the last {} minutes:\n\n{}\n\nSuggest 3–5 short replies (one sentence each) I could send now, in the language the others speak. \
Mark which one answers a direct question to me.", minutes.unwrap_or(3.0), live(Some(minutes.unwrap_or(3.0)))?)),
            "session_summary" => {
                let s = self.find_session(arg_str(a, "id")).map_err(|e| (-32602, e))?;
                let f = s.main_file().ok_or((-32602, "The session has no text files.".to_string()))?;
                let p = resolve(&self.root, &s.id, &f).map_err(|e| (-32602, e))?;
                let (body, next) = slice_chars(&read_text(&p), 0, 150_000);
                ("Summary of a saved session", format!(
                    "Saved STRILA session {} ({}{}), file {f}:\n\n{body}{}\n\n\
In {lang}, write a concise summary: topic and participants if known, key points, decisions, action items, open questions.",
                    s.id, s.kind, if s.when.is_empty() { String::new() } else { format!(", {}", s.when) },
                    if next.is_some() { "\n\n[the text continues; read the rest with read_session]" } else { "" }))
            }
            _ => return Err((-32602, format!("Unknown prompt: {name}"))),
        };
        Ok(json!({ "description": desc, "messages": [{ "role": "user", "content": { "type": "text", "text": text } }] }))
    }

    fn resources(&self) -> Value {
        let mut v = vec![json!({ "uri": "strila://live", "name": "live", "title": "STRILA live transcript", "mimeType": "text/plain",
                                  "description": "The session running now, original and translation." })];
        for s in scan(&self.root).into_iter().take(25) {
            let title = format!("{} {}{}", s.kind, s.when, if s.title.is_empty() { String::new() } else { format!(" · {}", s.title) });
            v.push(json!({ "uri": format!("strila://session/{}", s.id), "name": s.id, "title": title.trim(), "mimeType": "text/plain" }));
        }
        Value::Array(v)
    }

    fn read_resource(&self, uri: &str) -> Result<Value, (i64, String)> {
        let text = if uri == "strila://live" {
            self.live_text("both", None, None, 4000).map_err(|e| (-32002, e))?
        } else if let Some(id) = uri.strip_prefix("strila://session/") {
            let s = self.find_session(id).map_err(|e| (-32002, e))?;
            let f = s.main_file().ok_or((-32002, "No text files.".to_string()))?;
            read_text(&resolve(&self.root, &s.id, &f).map_err(|e| (-32002, e))?)
        } else {
            return Err((-32002, format!("Unknown resource: {uri}")));
        };
        Ok(json!({ "contents": [{ "uri": uri, "mimeType": "text/plain", "text": text }] }))
    }

    /// Обробляє одне повідомлення JSON-RPC; для сповіщень відповіді немає.
    pub fn handle(&self, msg: &Value) -> Option<Value> {
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let id = id?; // сповіщення (notifications/initialized тощо) й відповіді клієнта
        let res: Result<Value, (i64, String)> = match method {
            "initialize" => {
                let asked = params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or("");
                let ver = if PROTOCOLS.contains(&asked) { asked } else { PROTOCOLS[0] };
                Ok(json!({
                    "protocolVersion": ver,
                    "capabilities": { "tools": {}, "prompts": {}, "resources": {} },
                    "serverInfo": { "name": "strila", "title": "STRILA", "version": APP_VERSION },
                    "instructions": self.instructions()
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": Self::tools() })),
            "tools/call" => {
                let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                Ok(self.call_tool(name, &args))
            }
            "prompts/list" => Ok(json!({ "prompts": Self::prompts() })),
            "prompts/get" => {
                let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                self.get_prompt(name, &params.get("arguments").cloned().unwrap_or(json!({})))
            }
            "resources/list" => Ok(json!({ "resources": self.resources() })),
            "resources/templates/list" => Ok(json!({ "resourceTemplates": [] })),
            "resources/read" => self.read_resource(params.get("uri").and_then(|v| v.as_str()).unwrap_or("")),
            _ => Err((-32601, format!("Method not found: {method}"))),
        };
        Some(match res {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err((code, m)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": m } }),
        })
    }

    /// Цикл stdio: по одному JSON-повідомленню в рядку; журнал лише в stderr.
    pub fn run_stdio(&self) {
        let stdin = std::io::stdin();
        let mut out = std::io::stdout().lock();
        for line in stdin.lock().lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() { continue; }
            let reply = match serde_json::from_str::<Value>(&line) {
                Ok(Value::Array(batch)) => {
                    let r: Vec<Value> = batch.iter().filter_map(|m| self.handle(m)).collect();
                    (!r.is_empty()).then_some(Value::Array(r))
                }
                Ok(m) => self.handle(&m),
                Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": format!("Parse error: {e}") } })),
            };
            if let Some(r) = reply {
                let _ = writeln!(out, "{r}");
                let _ = out.flush();
            }
        }
    }
}

/// Команда запуску сервера для клієнтів MCP: поруч із програмою лежить strila-mcp(.exe).
pub fn server_command() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let name = if cfg!(windows) { "strila-mcp.exe" } else { "strila-mcp" };
    exe.parent().map(|d| d.join(name)).unwrap_or_else(|| PathBuf::from(name))
}

/// Фрагмент налаштувань для Claude Desktop (claude_desktop_config.json).
pub fn desktop_config() -> String {
    let cmd = server_command().to_string_lossy().into_owned();
    serde_json::to_string_pretty(&json!({ "mcpServers": { "strila": { "command": cmd, "args": [] } } })).unwrap_or_default()
}

/// Команда для Claude Code.
pub fn claude_code_command() -> String {
    let cmd = server_command().to_string_lossy().into_owned();
    format!("claude mcp add strila -- \"{cmd}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("strila-mcp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn server(root: &Path) -> Server {
        Server { root: root.to_path_buf(), live: root.join("live.json"), answer_lang: "Ukrainian".into() }
    }

    fn call(s: &Server, method: &str, params: Value) -> Value {
        s.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })).unwrap()
    }

    fn tool_text(v: &Value) -> String {
        v["result"]["content"][0]["text"].as_str().unwrap_or("").to_string()
    }

    #[test]
    fn stamps_parse_into_date_and_title() {
        assert_eq!(parse_stamp("2026-12-22_14-05"), ("22.12.2026 14:05".into(), "".into()));
        assert_eq!(parse_stamp("2026-12-22_14-05-33"), ("22.12.2026 14:05".into(), "".into()));
        assert_eq!(parse_stamp("2026-12-22_14-05_forest_walk"), ("22.12.2026 14:05".into(), "forest walk".into()));
        assert_eq!(parse_stamp("notes"), ("".into(), "notes".into()));
    }

    #[test]
    fn lists_reads_and_searches_history() {
        let root = tmp("hist");
        let d = root.join("Dialogue_2026-12-20_10-00-00");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("dialogue.txt"), "[00:00:01] EN  The bridge opens in May\n[00:00:02] UK  Міст відкриють у травні\n").unwrap();
        let m = root.join("Meetings").join("2026-12-21_09-30");
        std::fs::create_dir_all(&m).unwrap();
        std::fs::write(m.join("live_transcript.txt"), "[00:01] Others: budget for the garden\n").unwrap();
        std::fs::write(m.join("summary.md"), "# Summary\nGarden budget agreed\n").unwrap();
        std::fs::write(m.join("audio.wav"), b"RIFF").unwrap();
        let s = server(&root);

        let all = scan(&root);
        assert_eq!(all.len(), 2);
        let meeting = all.iter().find(|x| x.kind == "meeting").unwrap();
        assert_eq!(meeting.files, vec!["live_transcript.txt", "summary.md"]);
        assert_eq!(meeting.main_file().as_deref(), Some("live_transcript.txt"));

        let r = tool_text(&call(&s, "tools/call", json!({ "name": "list_sessions", "arguments": { "kind": "meeting" } })));
        assert!(r.contains("Meetings/2026-12-21_09-30") && !r.contains("Dialogue_"), "{r}");

        let r = tool_text(&call(&s, "tools/call", json!({ "name": "read_session", "arguments": { "id": "Dialogue_2026-12-20_10-00-00" } })));
        assert!(r.contains("Міст відкриють"), "{r}");
        let r = tool_text(&call(&s, "tools/call", json!({ "name": "read_session", "arguments": { "id": "Meetings/2026-12-21_09-30", "file": "summary.md" } })));
        assert!(r.contains("Garden budget agreed"), "{r}");

        let r = tool_text(&call(&s, "tools/call", json!({ "name": "search_history", "arguments": { "query": "GARDEN budget" } })));
        assert!(r.contains("Meetings/2026-12-21_09-30 › live_transcript.txt") && r.contains("summary.md"), "{r}");

        // за межі теки результатів не вийти
        let bad = call(&s, "tools/call", json!({ "name": "read_session", "arguments": { "id": "Meetings/2026-12-21_09-30", "file": "../../x.txt" } }));
        assert_eq!(bad["result"]["isError"], json!(true));
        assert!(resolve(&root, "../etc", "passwd").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn live_snapshot_cursor_and_prompts() {
        let root = tmp("live");
        let s = server(&root);
        let none = call(&s, "tools/call", json!({ "name": "get_live", "arguments": {} }));
        assert_eq!(none["result"]["isError"], json!(true));

        let now = chrono::Local::now().format("%H:%M:%S").to_string();
        let snap = LiveSnapshot {
            updated: now_unix(), job: "translate".into(), running: true, direction: "EN → UK".into(),
            channels: ["EN".into(), "UK".into()], partial: ["and then".into(), String::new()],
            lines: vec![
                LiveLine { ch: 0, time: "00:00:01".into(), lang: "en".into(), text: "Old line".into(), event: false },
                LiveLine { ch: 0, time: now.clone(), lang: "en".into(), text: "We plant oaks".into(), event: false },
                LiveLine { ch: 1, time: now.clone(), lang: "uk".into(), text: "Ми садимо дуби".into(), event: false },
            ],
        };
        write_live(&s.live, &snap).unwrap();
        let r = tool_text(&call(&s, "tools/call", json!({ "name": "get_live", "arguments": {} })));
        assert!(r.contains("running, mode: translate") && r.contains("UK: Ми садимо дуби") && r.contains("still speaking") && r.ends_with("next: 3"), "{r}");
        let r = tool_text(&call(&s, "tools/call", json!({ "name": "get_live", "arguments": { "since": 2 } })));
        assert!(!r.contains("We plant oaks") && r.contains("Ми садимо дуби"), "{r}");
        let r = tool_text(&call(&s, "tools/call", json!({ "name": "get_live", "arguments": { "channel": "original", "minutes": 1 } })));
        if now.as_str() >= "00:01:00" { assert!(!r.contains("Old line"), "{r}"); }
        assert!(r.contains("We plant oaks") && !r.contains("Ми садимо"), "{r}");

        let p = call(&s, "prompts/get", json!({ "name": "quick_summary", "arguments": {} }));
        let t = p["result"]["messages"][0]["content"]["text"].as_str().unwrap();
        assert!(t.contains("Ми садимо дуби") && t.contains("Ukrainian"), "{t}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn protocol_basics() {
        let root = tmp("proto");
        let s = server(&root);
        let init = call(&s, "initialize", json!({ "protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } }));
        assert_eq!(init["result"]["protocolVersion"], json!("2025-03-26"));
        assert_eq!(init["result"]["serverInfo"]["name"], json!("strila"));
        assert!(s.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        let tools = call(&s, "tools/list", json!({}));
        assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 4);
        assert_eq!(call(&s, "nope", json!({}))["error"]["code"], json!(-32601));
        let _ = std::fs::remove_dir_all(&root);
    }
}
