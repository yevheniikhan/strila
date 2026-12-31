# Changelog

All notable changes to STRILA are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [SemVer](https://semver.org/).

## [Unreleased]

## [0.9.6-beta] - 2026-12-31

### Fixed
- Captions with TinyASR chosen as the recogniser were still sent to Gemini Transcribe Live: the captions start code
  knew only Gemini and Whisper. TinyASR now runs locally, without the internet or a Gemini key.
- A checked list of other places that asked for Gemini although a local engine was chosen:
  - Speak text now voices with the local speech server in an offline mode or when the local voice engine is selected,
    and needs no Gemini key unless it translates with a Gemini model.
  - The meeting summary from the live transcript ran into "no key" even with a local model; it now runs the stages
    that use local or OpenRouter models.
  - Caption proofreading with a local model started only when a Gemini key was saved.
  - The glossary builders (from a topic and from files) asked for a Gemini key with a local model; PDFs are now read
    locally for local models.

### Added
- Captions: proofreading is an optional switch with its own model; a local model proofreads without a Gemini key.

## [0.9.5-beta] - 2026-12-31

### Added
- **Working mode**: one choice under the logo fills every stage of every mode: Online · quality, Online · cheaper,
  Offline · GPU, Offline · CPU. Offline uses TinyASR or Whisper for live text, Parakeet or TinyASR for files,
  TranslateGemma for translation, Gemma or Qwen for summaries and the OmniVoice or Piper voice. Hand-made changes are
  marked with an asterisk, missing local models are listed with an Install button, and voice translation and
  Conversation say plainly that they need the internet.
- **Text translation through DeepL or a language model** (Gemini, a local Ollama model or OpenRouter). DeepL Free
  (keys ending in `:fx`) and Pro are told apart by the key; the key check shows the characters used this month.
- **Live captions with translation**: the Captions page now has recognition (Gemini, TinyASR, Whisper), spoken
  language, translation (provider, model, target language) and output in one place; the translated line goes to the
  screen, the transcript, the files and MQTT, with the original above it if you like.
- **Meeting**: its own page with live text while recording; after stopping, the summary and the proofreading are
  separate switches, and a local model works without a Gemini key.
- **Models**: one button checks updates of all installed models (Ollama tags against the registry, Whisper, TinyASR,
  Parakeet, local voice packages); local voices can be updated and deleted; DeepL key card.
- **App page** with updates, **Reset settings** (keys, recordings, models, interface language and the output folder
  stay) and the log.

### Changed
- The menu has three groups: Do (Live, Captions, Meeting, Conversation, Speak text, Translate a file, Overviews,
  Browser), Library (Recordings, Glossaries, Scenarios, Hints) and Settings. Settings open in the centre with a back
  link and a breadcrumb, so exactly one menu item is highlighted; Esc goes back.
- Captions and Meeting moved out of the Transcription page, which is now Translate a file; model management moved to
  Models and updates to App. The same recognition choices and labels are used everywhere.

### Fixed
- Installing a local voice (Piper, OmniVoice) on Windows no longer fails on a broken Python link in the global uv
  store: STRILA keeps its own Python in its data folder and repairs it if it is damaged.

## [0.9.4-beta] - 2026-12-31

### Added
- **TinyASR** (Telegram, Apache 2.0) as a third local recogniser next to Whisper and Parakeet: 75 languages in
  language packs of 30–38 MB (Ukrainian, English and Russian share `en-ru-uk`), punctuation, capitals and word
  timestamps, language detection with tinylid, hotwords from the vocabulary. It is pure Rust with no dependencies and
  runs many times faster than real time (an 11-second clip in about a second including loading). For meetings and
  captions it is a real streaming engine: text appears while people speak and is refined at pauses, offline and free.
- **Overviews** (new page): a talk, a column, a news bulletin, a book review, a debate or a five-minute brief from your
  materials: files and folders (PDF, EPUB, Office, text, HTML), web pages and RSS/Atom feeds (items from the chosen
  period with the full articles). The script is planned with a source for every claim, written under explicit rules of
  natural speech, checked for AI-podcast clichés without a model and fixed once; then each role is voiced (Gemini TTS
  or the local speech server) in parallel and the lines are joined with pauses. Script, sources and MP3/WAV go to
  Documents/STRILA/Overviews; lines can be edited and voiced again.
- **Browser** (new page): STRILA drives a separate Google Chrome profile through the DevTools Protocol. Ready tasks:
  start a model in Google Colab on a GPU (the STRILA notebook installs Ollama and a temporary Cloudflare tunnel, and
  the address becomes STRILA's local server in one click), make an audio overview in Gemini Notebook, send a prompt to
  Google AI Studio, or describe your own task. A low-cost model (Gemini 3.8 Flash by default) sees the numbered page
  elements and takes one action at a time; actions with consequences wait for your confirmation and it never types
  passwords.
- **Parakeet Ultra** (Moondream's post-trained Parakeet v3, CC-BY-4.0) as the default Parakeet variant: the fewest
  Ukrainian errors among open models in published tests.

### Fixed
- **The black rectangle around the pill on Windows.** OpenGL transparency depends on the GPU driver; the pill and the
  hints window now take the shape of what they draw (a window region of rounded rectangles), so nothing else is shown
  whatever the driver does, and clicks outside reach the windows underneath.

### Changed
- The Chrome status and the list of TinyASR packs are checked in the background, so the pages that show them do not
  slow down drawing.

## [0.9.3-beta] - 2026-12-23

### Added
- **Models page** (Settings → Models): every model STRILA uses in one place.
  - **Ollama**: server status and version, installed models with size and the steps that use them, download, update
    (a fresh pull fetches only changed layers) and delete with progress and cancel, any model by name including
    `hf.co/…` GGUF repositories. "Use for…" assigns a model to translation, editing, glossary, summaries, voice casting
    or hints.
  - **Recommended local models** by task, checked against the Ollama library in December 2026: TranslateGemma 4B/12B/27B
    (translation only, 55 languages), Gemma 4 12B/26B/31B, Qwen 3.5 4B/9B, Qwen 3.8 27B, Qwen 4 35B-A3B (needs Ollama
    0.40.21+), NVIDIA Nemotron 3.5 Bolt E4B, Nemotron 3.5 Lightning 30B and Nemotron 3 Nano 4B, MamayLM (Gemma 3 12B tuned
    for Ukrainian).
  - **OpenRouter**: one key for hundreds of cloud models, kept in the system store; the key check shows the credit left;
    the catalogue loads with prices, favourites appear in every model picker; web search for editing and hints runs as
    the `openrouter:web_search` server tool.
  - Whisper models, local voices and HT-Demucs moved here as well.
- **Local and OpenRouter models in every text step.** A model name decides where the request goes: `local/<name>` goes to
  Ollama (native API with thinking turned off and a context window sized to the text, or any OpenAI-compatible server
  such as llama.cpp and LM Studio), `openrouter/<id>` goes to OpenRouter. Qwen, Gemma or Nemotron can now edit,
  build glossaries, write summaries and hints; the Local tier uses Gemma 4 12B for these steps, so it no longer drops
  editing, glossaries and summaries. Local models cost nothing in the estimate.
- **NVIDIA Parakeet TDT 0.6B v3** as a second local recogniser next to Whisper: 25 European languages including
  Ukrainian, automatic language detection, punctuation and timestamps; the int8 model (about 670 MB) downloads from
  Hugging Face with SHA-256 checks. Official builds include it (`--features parakeet`).
- **Whisper translates to English** while it listens (option under the local engine and in the recognition node).
  Turbo and English-only models were not trained for this, so STRILA warns and leaves the text untranslated with them.
- **Ready glossaries in scenarios.** The glossary node picks any glossary from the library or one built from an
  earlier recording, or imports a TXT, DeepL CSV or TSV file into the library. The ready glossary applies even when the
  automatic glossary step is off; with the step on, new terms are added to it.
- **Smart hints** (new sidebar page and a window on top of everything): while people talk, STRILA rereads the latest
  lines in the background, finds terms, acronyms and names of models, standards or organisations, checks them with
  Google Search and writes short notes; passages from files and folders you add (DOCX, PPTX, XLSX, text, PDF with
  pdftotext) are used when they relate to what was said. Hints can be pinned, copied or dismissed; the page shows the
  cost of the requests.
- Demo modes for recording videos and screenshots: `STRILA_DEMO_LIVE=<seconds>` plays a fictional meeting word by word,
  `STRILA_DEMO_WF=anim` runs the video steps one after another.

### Changed
- **New README in English and Ukrainian** (`README.md`, `README.uk.md`): what STRILA does, screenshots of the current
  interface, install steps, shortcuts and common questions; new 70-second overview videos in both languages
  (`docs/media/strila-overview-en.mp4`, `…-uk.mp4`) with short teasers, and a social preview image.
- **Window buttons in the Windows style** at the top right of the window: minimise, maximise or restore, close. Under
  the cursor the background fades in (red for close) and the glyph moves: the dash lengthens, the square grows a little,
  the cross turns a quarter turn. macOS keeps its own buttons.
- **The pill moves smoothly.** It grows from the small handle and shrinks back inside its window instead of resizing
  the window frame by frame, waits half a second before collapsing, and its menu and typing card rise and fade in and out.
  The level bars follow a smoothed level instead of trembling, and the recording dot sends out a soft ring.

### Fixed
- **The pill and other small windows no longer sit on a black rectangle.** Transparency is set for all windows at once,
  and the main window did not ask for it, so the pill, captions and hints were drawn on black on Windows.
- The scenario cards no longer jump between one and two rows when the page width changes by a pixel.

## [0.9.2-beta] - 2026-12-23

### Fixed
- **Pill buttons work again**: the drag area lay over the buttons and took their clicks, and the hover label moved the pill under the cursor. Cards above the pill are centred and shown one at a time.
- **Dubbing no longer stops at the daily TTS limit.** Requests are paced (10 a minute per model by default) and counted per Google day across runs; models used up today are skipped at once; phrase groups grow (up to 6000 characters, and all speakers in one voice if needed) so a video fits what is left. When every model is used up, the job waits for the reset and voices only the rest; "Try now" and "Assemble with silence" are there too. Phrases with nothing to say ("[music]", "...") are silence by design, not failures.
- **Stop is immediate**: the translated voice stops at once while the last phrases are written in the background; the button shows "Stopping…".
- The Transcription page no longer shows the steps and the progress twice.

### Added
- **Scenarios** (new sidebar tab): the video pipeline as a node canvas. Every step can be switched off (subtitles only, no translation), editor passes are added with "+", five ready scenarios (subtitles only, translated subtitles, dubbing, dubbing double-checked, notes and summaries), and the running job shows its state on the nodes. Quality tiers now choose models only.
- **Glossaries** (new sidebar tab): the conversation glossary, your own glossaries and those built during video recognition in one place; edit pairs, add to the main glossary, use for videos, export and import DeepL CSV/TSV, and build a glossary from documents (PPTX, DOCX, XLSX, PDF, TXT) with equivalents found in authoritative sources (IATE, UNTERM, legislation, official websites) through Google Search.
- **Pill menu**: modes, start and stop, direction, voice on/off with volume, where your typed lines go, widget view and size.
- **Frameless window** with macOS-style close, minimise and maximise buttons; drag by the sidebar header or the toolbar, resize from the edges. Settings › Sessions › Window brings back the system frame.
- **Detailed step logs**: every model request with size, time, tokens and retries, every voicing request, in the step log window (summary or detailed, with a filter) and in `logs/job.log` in the result folder.

## [0.9.1-beta] - 2026-12-22

### New look, in the spirit of Linear
- Whole interface redone on one design system: neutral greys with a single indigo accent, colour only where it means something (recording, errors, reverse direction).
- Inter (regular, medium, semibold) and JetBrains Mono are built in, so text looks the same on Windows and macOS.
- Content sits on an inset rounded panel next to a quiet sidebar; settings pages have a large title, sentence-case section headings and grouped cards with hairline rows.
- Switches instead of checkboxes, slimmer sliders, taller text fields, tabs-style segmented controls, a calmer Start/Stop (red only for the recording mark).
- Command menu (Ctrl+K) with groups and key caps; transcript headers without all-caps labels; the video pipeline uses the same type as the rest of the app.
- The floating widget lost the rainbow ring and uses the same greys as the app.

### MCP: history and live transcript for AI assistants
- New `strila-mcp` server (next to `strila.exe`, and inside `STRILA.app/Contents/MacOS`) lets Claude Desktop, Claude Code and other MCP clients read STRILA data. It is read-only and local.
- Tools: `get_live` (the session running now, original and translation, last N minutes or only new lines), `list_sessions`, `read_session`, `search_history` (all saved translations, meetings, captions, transcripts and summaries).
- Prompts for quick work with the live conversation: `quick_summary`, `catch_up` (what did I miss), `action_items`, `reply_ideas` (short replies to type into type-to-speak) and `session_summary`.
- Settings › Connection › MCP: switch for sharing the live transcript, and buttons that copy the Claude Desktop config or the Claude Code command.

### Added
- **Voicing with Gemini Live Translate** (Transcription → dubbing → Live Translate): the video's sound is streamed into
  live translation sessions, four at a time, in parts of about eight minutes cut at pauses. The translated speech comes
  back in a voice close to the speaker's and is placed where the original was. There are no separate speech requests,
  so the daily request limit of the TTS models does not apply; the glossary and translation instructions go in as the
  session instruction (dropped automatically if the model refuses it). The model takes sound only, not video.
- **Full-screen subtitles page** (`web/subtitles.html`): open it in any browser to show the MQTT subtitle broadcast on
  a screen or projector in the app's style. Broker address, topic, channel, text size and layout are kept in the
  browser; the page connects through the broker's WebSocket port.

- **Subtitles page on GitHub Pages**: the same page is published with the repository's GitHub Pages, so a screen or
  projector only needs the link; settings stay in that browser.

### Changed
- **Modes in words**: the toolbar starts with Translate, Both ways, Captions and Meeting; the one Start button (F9,
  also in the sidebar and the pill) starts the chosen mode and turns into Stop with the running time. The direction is
  one button that swaps the languages; pause, voice, subtitles, the pill and the mixer are quiet icons with names in
  their tooltips.
- **Light settings with depth on demand**: rarely needed sections (pass-through, economy, subtitle effects and window,
  second broker, prices, glossary tools, Whisper, maintenance, models) are tucked away in the simple view; a card at
  the bottom of each page shows how many and opens everything. Every settings section is also found by Ctrl+K and
  opens already expanded.
- **Compact pill sizes**: full, compact (state, wave and time) or minimal (state and time) while running, chosen from
  the pill menu; hovering always shows the full pill. Errors and warnings colour the pill's edge and replace its
  status line; Esc closes the type-to-speak card and stops speech.
- **The pill shows and controls everything**: what is running (translation, conversation, captions or meeting
  recording) with its languages, how long it has run and what it costs so far, a pulsing state light and a sound wave
  that follows the level, and buttons to pause, stop, type to speak and open the menu. Hovering a button names it
  inside the pill. At rest the pill opens into a Start button when the mouse is over it.
- **Type to speak lives in the pill**: the keyboard button (or Ctrl+Shift+Y) opens a composer right above the pill
  instead of a separate window: the text on top, where it plays (into the call, to you) and the speak and listen
  buttons below, a playback wave with time, quick phrases and recent lines to replay; the old floating panel is replaced by the pill (the toolbar switch now shows or hides
  the pill).
- **Subtitles no longer hide or go blank**: the subtitle window moves above the pill instead of covering it; when the
  reviewer or the block queue falls behind, the latest line is shown as is, and an empty subtitle window no longer
  draws a black box.
- **Daily TTS limit explained and worked around**: on the paid Tier 1 Google allows 100 requests a day for each TTS
  model, whatever is paid. When one model runs out, voicing continues with the other (Flash and Flash Lite have
  separate limits) instead of stopping, and the message says when the limit resets. Grouped requests now take up to
  about 3000 characters, so a two-hour video needs roughly half as many requests.

## [0.9.0-beta] - 2026-12-22

### Added
- **Pill widget** (on by default): a small floating bar at the bottom of the screen, in the spirit of Wispr Flow's Flow
  Bar. At rest it is a thin line; while STRILA works it shows what is happening (listening, speaking, preparing a
  voice, paused), a sound wave that follows the level and the languages. A click shows the latest line of translation
  above it, a right-click opens a menu (start or stop, pause, swap languages, live text, type to speak, hide for an
  hour, turn off, open STRILA), and it can be dragged anywhere; it remembers where it was left.
- **Search and commands** (Ctrl+K): one box to start or stop, swap languages, switch any window or mode on and off and
  open any page by typing a few letters; arrows and Enter work as expected.

### Changed
- **New main window**: a sidebar on the left, after Granola, with the search box, a large Start live button, the work
  pages (Live, Transcription, Conversation, Type to speak, Dialogue) and the settings below them, plus a card that
  shows whether the local voice is installed and running. Work pages open in the middle of the window; settings slide
  in from the right next to the live transcript, or take the middle when the window is narrow.
- **Dark theme by default**, with calmer colours, rounded buttons, fields and menus, and softer shadows. The theme
  switch, the pill switch and the interface language are at the bottom of the sidebar. Existing installations switch
  to the dark theme once; the light theme stays one click away.
- **Type to speak window** redrawn: rounded card, larger buttons, and a list of recent phrases that replays one
  without a new request.

## [0.8.7-beta] - 2026-12-22

### Added
- **Local speech in one click** (Transcription → dubbing → Local server): STRILA installs and runs its own local
  speech server, so dubbing works without Google's request limits and without sending the text anywhere.
  Two engines to choose from:
  - **OmniVoice** (k2-fsa, Apache 2.0): 600+ languages including Ukrainian, voice cloning. Best with an NVIDIA
    graphics card or a Mac with Apple Silicon; about 3–6 GB to download. Ready voices Olena, Iryna, Andrii and
    Taras keep the same timbre through the whole video; your own voice is added as a 5–15 s WAV in the voices folder.
  - **Piper** with the Ukrainian voices tetiana, mykyta and lada: fast on any CPU, about 200 MB.
  The installer fetches uv (Astral's Python manager, SHA-256 checked), Python 3.12, PyTorch for the graphics card
  if there is one, and the model. The server starts by itself when a dubbing job needs it and stops with the app.

### Changed
- **Several phrases per speech request** (Transcription → dubbing, on by default): neighbouring phrases of one voice,
  up to about 1500 characters, are voiced in one request and cut at the pauses, so a two-hour video needs tens of
  requests instead of more than a thousand. This matters under a daily model limit (for example 100 requests a day on
  a lower billing tier). Phrases already voiced one by one in an earlier run are reused.
- **Daily limit stops the step with a clear message**: when the speech model's daily request limit is used up, voicing
  stops at once instead of filling the track with silence and retrying for hours; voiced phrases are kept for the next
  run.
- **Faster video dubbing**: phrases are voiced 8 at a time across the whole recording instead of in batches of 24 that
  waited for their slowest phrase; the track is assembled once everything is voiced. When the service answers "too many
  requests", all workers pause for 20 s instead of each retrying on its own.
- **Fewer silent gaps in dubbing**: phrases that failed are tried again in two more rounds after a pause. Whatever still
  fails is reported with the most common reason (for example a request limit or an empty answer from the model). A
  wrong or blocked key stops the step at once instead of producing a silent track.
- **Faster translation**: six parts of the text are translated at once instead of three.

## [0.8.6-beta] - 2026-12-18

### Added
- **Floating "Type to speak" widget** (checkbox on the page or Ctrl+Shift+Y): a small window on top of all others that
  works with the main window minimised. Type and press Enter to speak into the virtual microphone, Ctrl+Enter to
  listen only; buttons for the microphone and headphones, Stop, repeat the last phrase, and your quick phrases
  (right-click a phrase to listen to it first).
- **What is being spoken, shown live**: a waveform of the current block whose spoken part lights up, the text
  highlighted as it is read out, a mark showing whether it goes to the microphone or only to you, and how many blocks
  are waiting. Shown in the widget and on the page.
- **Listen first**: the Listen button plays the text in your headphones only, nothing goes to the microphone. Phrases
  that were spoken can be played again into the microphone or only for you without new synthesis.
- Subtitles: a switch to turn the recognition vocabulary off, to compare recognition with and without it.

### Fixed
- Video dubbing showed "phrase 0 of N" for many minutes: progress was reported only once per batch of 24 phrases, and a
  speech request that hung waited 8 minutes before a retry. Progress now updates phrase by phrase (also on the step
  card, with the number of phrases that failed), and a speech request that gets no answer within 60 s is retried.
- Reviewed captions came in bursts with long gaps: each batch waited for the previous one, Google Search slowed every
  batch, and the auto glossary held up the display. Batches are now reviewed in parallel and shown in order, without
  search (search now runs only for the auto glossary, in the background); a batch not reviewed within 9 s is shown as
  recognised.
- Editing your terms restarted the reviewer and dropped the lines it was holding; the terms now update in place.
- Switching to a new recognition vocabulary could drop the start of a phrase. The session now ends the audio stream,
  waits for the last phrase and only then reconnects, at most once every 45 s.

## [0.8.5-beta] - 2026-12-18

### Added
- **Block captions** (Subtitles → Display mode → Blocks): captions appear as whole blocks of at most two lines
  (42 characters per line by default) and stay on screen for reading time (15 characters per second by default,
  at least 1.2 s), instead of growing word by word. An unfinished sentence waits for its end; when blocks pile up,
  the display speeds up so it does not fall behind. Partial text is not shown in this mode.
- **Reviewed captions** (Display mode → Reviewed): a second model reads each batch of recognised lines with the
  previous context, can check unfamiliar names and terms with Google Search, fixes only recognition errors and
  shows the corrected blocks a few seconds later (6 s by default). Your own terms and names can be added as hints.
  Fixes are listed in the log; reviewed lines are also published to MQTT under `{topic}/reviewed`.
- **Auto glossary**: while reviewing, the model works out the topic and key terms about every 1200 characters of
  text and uses them for later batches. The list is shown on the Subtitles page and can be added to your terms in
  one click.
- **Recognition vocabulary**: your terms (Subtitles → Topic and terms, now available in every display mode) and the
  auto glossary bias recognition itself. Gemini Transcribe Live gets them as its custom vocabulary (up to 100
  terms); when the list changes, the session reconnects in a pause between phrases and the audio waits in the queue,
  so nothing is lost. If a model does not accept the vocabulary, recognition carries on without it. For the local
  Whisper engine the terms go into the recognition prompt.
- **Cost of captions and extras**: during captions the toolbar shows their running time and estimated cost
  (live recognition per minute of audio, reviewer by tokens); the cost is also given when captions stop. Outside
  captions the toolbar shows extra costs since the app started: separate recognition of the original, reviewer,
  type-to-speak translation and speech.

## [0.8.4-beta] - 2026-12-18

### Added
- **Type to speak** (new page with the keyboard icon, Ctrl+Shift+T): for a speaker who cannot talk, typed text is read
  aloud by Gemini TTS into the virtual microphone (Zoom, Meet and Teams hear it as your voice) and, if chosen, into
  your headphones. Long text plays in blocks by sentence, the next block is voiced while the current one plays.
  Optional translation before speaking into any supported language; voice, style and volume; quick phrases (click to
  speak, right-click to remove); a list of what was spoken with its state; Stop cancels the queue.

## [0.8.3-beta] - 2026-12-18

### Fixed
- Ukrainian speech came out in the original column as Russian or Serbian: the live translation model guesses the
  input language itself and confuses similar languages. The original is now recognised by a separate Gemini Transcribe
  Live session told the input language (on by default, Connection › Model). Without it, lines that are plainly
  Russian or Serbian are labelled RU or SR instead of UK.
- A video job stopped at Proofread with "empty response (MALFORMED_FUNCTION_CALL)": the model broke its Google Search
  call. Such a request is now retried without search, and if proofreading still fails the job continues with the
  recognised text (the stage is marked failed and can be restarted by clicking it).
- Captions without translation listened to "PC sound" instead of the main source; they now use the source, device and
  gain from the Audio page.

### Added
- Input and output languages are set explicitly, from all 79 languages Gemini Live Translate supports, with native
  names and a search box.
- Captions: caption language (or Auto) and an optional second language for bilingual events.
- MQTT: a second broker, and a filter for each broker: everything, original only, translation only, or one language
  (for example Ukrainian to one broker and English to the other).

## [0.8.2-beta] - 2026-12-17

### Added
- **macOS build (Apple Silicon, beta)**: `strila-<version>-macos-arm64.zip` with `STRILA.app` (ad hoc signed, microphone
  permission prompt). PC sound on a Mac goes through a virtual device such as BlackHole; ffmpeg comes from Homebrew,
  which STRILA now finds even when started from Finder. The in-app updater offers the Mac archive on a Mac.
- Video jobs: click a stage in the workflow to restart from it (this and later stages run again, earlier results are
  reused from the same folder; a running job is stopped and restarted). Restarting from Glossary review keeps your
  edited glossary and only repeats the review.
- Right-click a stage to see its own log: start, finish, notes and errors with times; copy it or restart from there.
- "Start from scratch" button: a new folder and every stage again, nothing reused.

## [0.8.1-beta] - 2026-12-17

### Added
- **Captions without translation** (toolbar button, Ctrl+Shift+C, or Transcription page): live recognition of what
  is said (Gemini Transcribe Live or local Whisper) shown in the transcript, on the subtitle overlay and floating
  panel and published over MQTT when enabled. Choose the other side, me or both. Audio is not recorded; TXT and SRT
  are kept in `Captions/`.
- Translation progress inside the workflow: "parts 3 of 24 · 2:15" updates every second and the step bar moves
  while the model is thinking.
- Before a video job starts, STRILA says whether the link is new or an unfinished job will be resumed, with the
  video title and folder; the Download step shows the title too.

### Changed
- Connection page, Model section rebuilt: models from the catalogue as cards (latest, stable or preview), no
  duplicate text field; custom model and API version under Advanced. Languages are "other side ⇄ me" with a swap
  button and the full list with native names. Changing the model or languages mid-conversation restarts the session.
- Two-way mode: the EN ⇄ UK button (and F8) now swaps the languages and restarts both sessions instead of doing
  nothing.

### Fixed
- Two-way mode labelled Ukrainian speech as EN. The original line is now labelled with the language the model
  detected (`inputTranscription.languageCode`), falling back to the script.
- "Cancel" did not stop a video job while a long Gemini request was running. Requests are now interrupted at once;
  a request that gets no answer for 8 minutes is retried in smaller parts.

## [0.8.0-beta] - 2026-12-17

### Added
- **Conversation** page with Gemini Live Duplex 1 (`gemini-live-duplex-1`), Google's full-duplex voice model that
  listens and talks at once, gives listening cues and may interrupt. Uses the Live Interactions API (REST create,
  WebSocket attach, continuous 100 ms audio with silence keepalive, reconnection on `requires_reconnection`).
  Settings: role (assistant, experimental EN⇄UK interpreter for the profile's language pair, or a custom
  instruction), additional instruction, the translation profile's instructions and glossary as context, model
  (from the model catalogue), voice (default Fola), speech language, thinking level, backchannel and interruption
  (LOW/HIGH), Google Search grounding, microphone, audio output (e.g. VB-Cable for Zoom or Meet) and volume;
  mute, live transcript, copy. Duplex is optimised for English; other languages are not guaranteed.
- `live_duplex` model kind in the model catalogue; new Duplex models from the Gemini API list appear automatically.

## [0.7.1-beta] - 2026-12-17

### Fixed
- Video translation stopped with "empty response (CONTINUATION)" and produced no video. Gemini 4 ends a long
  generation that reaches the per-request token limit with `finishReason: CONTINUATION` and a continuation token;
  STRILA now resends the same request with the token and joins the parts (glossary, proofreading, translation,
  voice descriptions). Empty responses without a token are retried; blocked responses are not.

### Changed
- Translation runs in smaller parts, three at a time; a failed part is retried, split in half and finally tried
  with less thinking; segments the model skipped are requested again; a failed editor pass keeps the draft
  instead of stopping the job.
- Voice-over retries each phrase, falls back from a designed voice to a preset one, and no longer stops the whole
  video because of a few failed phrases (they stay silent and are reported).

### Added
- Resuming unfinished jobs: each job folder keeps `job.json`; starting again with the same source (YouTube links in
  any form) continues in the same folder and reuses the download, recognition, glossary (with your edits),
  proofreading, finished translation parts and voiced phrases. Folders from 0.7.0 are picked up too. The page shows
  when an unfinished job was found; errors say that pressing Start again continues the job.

## [0.7.0-beta] - 2026-12-15

### Added
- Video translation scenarios on the Transcription page, from free to premium: **Local** (Whisper, TranslateGemma
  via Ollama or llama.cpp, a local `/v1/audio/speech` server such as ZONOS3-Mini), **Economy** (Gemini Transcribe,
  Gemini 3.5 Flash-Lite, 3.8 Flash-Lite TTS), **Standard** (speakers, Gemini 4 Hydrogen with Google Search, 3.8 Flash
  TTS with a voice per speaker, voice-free background) and **Premium** (Gemini 4 Carbon, glossary review pause,
  editor pass, voices designed after the original speakers). Each card shows the estimated cost per minute at
  current and 2027 prices.
- Workflow view as an animated flowchart on a retro display panel (dot grid, scanlines, step counter) in a pixel style (bundled Press Start 2P font, SIL OFL 1.1): numbered
  blocks with the model, result and status tag of every step, arrows between them, a running border and moving data
  packets towards the active step, a segmented progress bar; shown for the chosen scenario before the start and as a
  live **Progress** panel at the top of the page during a job.
- Glossary of the video's own terms built from the transcript before translation (`glossary_<src>-<tgt>.txt`, profile
  format), used for proofreading and translation; optional pause to review and edit it.
- Spending limit: once the length is known the job pauses for confirmation if the estimate exceeds the limit.
- Automatic mode with no human input: the glossary model reviews and fixes the glossary instead of the pause (the
  draft is kept as `_draft`), and the spending limit becomes a hard stop before any translation or voice-over spend.
- Voice design for dubbing: Gemini describes each original speaker's voice and Gemini 3.8 TTS creates a matching new
  voice (`voices.txt`); voices are not cloned.
- Local translation and voice-over through OpenAI-compatible servers, with a server check; works without a Google key.
- Model catalogue that updates without a new app version: `catalog/models.json` from the repository (model lists,
  prices with announced change dates, recommended models of each scenario, TTS voices, replacements for retired
  models) plus new models found in the Gemini API list for your key (marked "new"). Cached, refreshed daily in the
  background or with "Refresh model list"; only validated data is accepted, never code.
- Step models: a separate model for recognition, glossary, proofreading, translation, voice design, voice-over and
  summaries; every picker accepts a typed model name; a retired model is replaced automatically with a log note.
- Live transcription and live translation model lists also come from the catalogue.
- API key security: the key's location and fingerprint, key check, removal, "don't store the key" (memory only),
  links to restrict the key and set budget alerts.

### Changed
- The fallback secrets file is encrypted with Windows DPAPI; old plain entries move to Credential Manager or are
  encrypted on first read.
- Key environment variables are no longer inherited by yt-dlp, ffmpeg, the installer or local servers; the Google
  key is never sent to local servers, and remote plain-http server addresses trigger a warning.

## [0.6.2-beta] - 2026-12-14

### Added
- Separate voice for the reverse direction ("Voice of my translation": same as forward, my own replicated voice or a
  preset voice), applied to F8 switching and to "My reply"; a hint warns when both directions use one preset voice.

### Changed
- "My reply" shows a crossed-out microphone on the toolbar and floating panel while it is off.

## [0.6.1-beta] - 2026-12-14

### Added
- Live meeting transcription while recording: Gemini Transcribe Live (Live API, interim and final text, one
  connection per channel, session resumption past the 10-minute limit, fallback to the previous model name) or
  Whisper on phrases cut at pauses. Lines show in the transcript panes (Others / Me) and subtitles when translation
  is not running, and always go to `live_transcript.txt` and `live_subtitles.srt` in the meeting folder.
- After stopping, the summary is made from the live transcript at once; "recognise the whole recording again" keeps
  the slower, more accurate pass.

## [0.6.0-beta] - 2026-12-14

### Added
- Meeting recording without translation (toolbar "Meeting", Ctrl+Shift+R): the other side (PC sound except STRILA,
  an output's loopback or an input device) and my microphone on separate channels of `Meetings/<date>/meeting.ogg`;
  after stopping, a transcript labelled "Others" and "Me" and a detailed summary with decisions and action items.
- Local Whisper recognition (whisper.cpp via whisper-rs) as an alternative to Gemini Transcribe: no key needed for
  the transcript, audio stays on the computer. Model manager reads the whisper.cpp repository on Hugging Face (new
  models appear without updating STRILA), downloads with SHA-256 verification, flags changed models as updates,
  deletes one or all. Default model large-v3-turbo-q8_0. Official builds target x64 CPUs with AVX2.
- Updates and removal: "Check for STRILA updates" (GitHub releases, on demand only) downloads the installer, verifies
  SHA-256 and updates in place; "Remove everything downloaded" deletes ffmpeg, yt-dlp and all models; the
  uninstaller asks whether to remove settings, components and models as well.
- "My reply" also on the floating panel and in the right-click menus of the panel and subtitles.
- "My reply" toolbar button (F7): translates my microphone the other way into the virtual microphone in a parallel
  session; it can be switched on and off mid-conversation without restarting the forward session. While it runs,
  the forward session mutes my live voice in the virtual microphone so it is not heard twice.

### Fixed
- Toolbar items overlapped in a narrow window: toggles shrink to icons (names in tooltips) and the level meters,
  timer and rotation readouts are hidden when there is no room.
- My live voice in the virtual microphone again works in the forward direction of a single session.

## [0.5.0-beta] - 2026-12-13

### Added
- Both directions at once: a second, parallel session translates my microphone into the opposite language for the
  virtual microphone while the first one translates the other side for me; one dialogue, shared pause, voice and
  volumes. Ducking, original through STRILA and MQTT stay with the forward session.
- Windows installer (Inno Setup): per-user install without administrator rights, Start menu shortcuts, uninstall
  entry; offers the VB-Audio Cable page when no virtual microphone is installed.
- Original through STRILA: the source sound plays on the translation output with the speaker's voice removed by
  DeepFilterNet 3 (built in, about 30 ms delay); background = original minus speech; separate voice and background
  levels. Works with Device, Output (loopback) and File sources; recognition still gets the full original.
- Mixer in the toolbar: translated voice, original voice, background and ducking of other programs, applied live.
- Background-only dubbing for recordings: HT-Demucs (stem-splitter-core, ONNX Runtime) removes the original voice
  from the track under the dub; long media is processed in 10-minute pieces. In official (MSVC) builds.
- Components on the transcription page: ffmpeg, yt-dlp and the HT-Demucs model with download, update and delete,
  DeepFilterNet status, "Update all".
- Test ducking (3 s) button and a list of programs being ducked; ducking logged.
- Animated overview in the README (docs/media/strila-overview.gif, .mp4).

### Changed
- Ducking of other programs follows the translated voice on every output (headphones, virtual microphone, monitor),
  the level applies live, goes down to 5 % (default 20 %) and holds for 1.2 s after each phrase.
- README rewritten as a sequential description.

## [0.4.1-beta] - 2026-12-13

### Added
- Source "PC sound except STRILA": Windows process loopback that excludes STRILA's own process, so the original
  and the translation can play on one output without the translation looping back into recognition (Windows 11
  or Windows 10 2004+).
- Ducking of other programs in the Windows mixer while the translation plays, or always, down to 10 %; the
  recording is boosted by the inverse gain so recognition keeps the original at full level; volumes are restored
  after a stop and, after a crash, on the next start.

### Changed
- "System sound" is now "Output (loopback)", with a note that it also records the translated voice.

## [0.4.0-beta] - 2026-12-13

### Changed
- New name **STRILA** (Smart Translation; Smart TRanslation In Live Audio): `strila.exe`, `strila-node`, archives
  `strila-<version>-windows-x64.zip`, node image `ghcr.io/yevheniikhan/strila-node`, hub workers `strila-hub` and
  `strila-gw`, repository `yevheniikhan/strila`.

## [0.3.2-beta] - 2026-12-13

### Fixed
- HTTPS requests outside live translation failed with "Unknown Scheme: cannot make HTTPS request because no TLS
  backend is configured": downloading ffmpeg and yt-dlp, transcription, proofreading, summaries, translation and
  dubbing, glossary building, and Vertex AI tokens for service-account and ADC sign-in. All HTTP requests now go
  through one client with the Windows TLS stack attached (src/net.rs), with a regression test.

### Changed
- HTTP requests honour HTTPS_PROXY / ALL_PROXY when set.

## [0.3.1-beta] - 2026-12-12

### Added
- Timer (Sessions & prices): stop translation automatically after a duration or at a set time, and start it
  automatically at a set time once, every day or Mon–Fri. Warning one minute before the stop, a marker in the
  dialogue, a Timer readout in the top bar. The count runs from pressing Start and survives direction switches
  and reconnections; a start more than 10 min late (computer asleep) is skipped.

## [0.3.0-beta] - 2026-12-12

### Added
- Transcription page (docs/uk/transcription.md): audio/video files, links (yt-dlp, audio only) or the current dialogue;
  conversion to Opus 32 kbps mono before upload (~14 MB per hour); Gemini Transcribe 1 with word timestamps,
  speaker identification, language hints and a term vocabulary; txt/md/srt/json output, saved after every part.
- Smart proofreading with Gemini 4: a context pass (with optional Google Search) finds likely misrecognised names
  and terms, a correction pass fixes only those; report corrections.md with sources.
- Short and detailed summaries with strict no-filler style rules, saved as .md, .txt and .pdf
  (XeLaTeX/LuaLaTeX if installed, otherwise Microsoft Edge headless printing).
- Translation of transcripts with the profile instructions and glossary, an optional reviser pass,
  and dubbing with Gemini 3.8 TTS: per-speaker voices, timing fitted to the original (atempo up to a limit),
  video copied without re-encoding, translated track first, original second, translated subtitles track.
- Glossary builder with Google Search (topic and/or transcript), saved in the profile format.
- Subtitle broadcasting over MQTT (TLS, credentials in the OS store, JSON per line, retained status, last will).
- Tools management: ffmpeg and yt-dlp downloaded from official GitHub releases with SHA-256 checks.

### Changed
- Rotation limits capped at the ~10-minute Live API connection lifetime (hard ≤ 9.8 min).

## [0.2.3-beta] - 2026-12-10

### Added
- Automatic input level (AGC), on by default: lifts quiet speech, tames loud speech with a soft limiter, does not
  boost pauses or noise; adjustable maximum boost; a status hint when the voice stays too quiet.

## [0.2.2-beta] - 2026-12-10

### Added
- One-way glossary sections in profile files (`[glossary uk>en]`), applied only to that direction.
- Example profile: a separate UK → EN glossary for colloquial variants and abbreviations, and extra UK → EN instructions.

## [0.2.1-beta] - 2026-12-10

### Added
- Gemini 4 Live Translate (`gemini-4-live-translate`) is the default model. Saved settings that still used
  `gemini-3.5-live-translate-preview` are switched once; any other custom model name is kept.
- Translation instructions (`systemInstruction`): separate instructions for each direction, a glossary field and a
  glossary/profile file with `[instructions xx>yy]`, `[instructions all]` and `[glossary xx-yy]` sections. The glossary
  is flipped automatically for the reverse direction. Size estimate, preview of the exact text per direction.
- The instruction is sent with every new connection, so it holds across session rotations; the profile file is
  re-read at each rotation. If the server rejects it, translation continues without it and a warning is shown.
- Optional preset voice (`speechConfig`); empty keeps the model's speaker voice replication.
- `profiles/example-en-uk.txt`: a fictional example profile (EN ⇄ UK), bundled in the Windows package.

## [0.2.0-beta] - 2026-12-09

### Added
- Remote interpreter service (see `docs/uk/remote-service.md`):
  - `strila-node`, a headless build of the translation engine driven by JSON lines on stdin/stdout
    (`cargo build --no-default-features --bin strila-node`).
  - PulseAudio devices in the engine: `pulse:<sink or source>` as input or output (via `parec`/`pacat`).
  - Node image `ghcr.io/yevheniikhan/strila-node`: Zoom for Linux, Xvfb, PulseAudio wiring, VNC on localhost only,
    and an agent that connects out to the hub and accepts a fixed set of commands.
  - Hub on Cloudflare Workers (`hub/`): mobile control panel behind Cloudflare Access, roles, audit log,
    write-only encrypted secrets, interpreter management, Docker Cloud Sandboxes launch, OpenMail mailboxes
    and login codes, TOTP, live transcript and meters, node screen via noVNC.
  - CI: Linux headless tests, node image build and push, manual hub deployment.

### Changed
- The crate is now a library plus two binaries (`STRILA` with the `gui` feature, `strila-node` without it).

## [0.1.4-beta] - 2026-12-02

### Fixed
- The empty "egui window" could still pop up with subtitles on. Background threads now address only the main window
  explicitly (previously the translation thread asked egui for the "current" window, which could resolve to a
  subtitle or panel window mid-frame). A guard detects any window the app did not open, removes it on the next frame
  of the main window and records it in the log.

### Added
- With **Verbose log** on, the log also records eframe's window creation and removal, to diagnose window issues.

## [0.1.3-beta] - 2026-12-02

### Fixed
- An empty extra window titled "egui window" could appear while subtitles were on and the mouse moved. Cause: repaint
  requests for the subtitle and panel windows sent from the background thread could arrive between frames, and egui
  then created a new default window. Only the main window is now repainted from outside; the subtitle and panel
  windows refresh themselves (every 80 ms and 250 ms while translating).
- The dialogue name in the transcript header no longer runs under the header buttons; it is shortened with "…" and
  shown in full on hover.

## [0.1.2-beta] - 2026-12-02

### Added
- Virtual microphone (Audio → Virtual microphone): the translated voice goes into a virtual cable (VB-Audio Cable,
  VoiceMeeter) that Zoom / Meet / Webex use as a microphone; automatic cable detection; optional pass-through of your
  live voice with its own level, level under translation and ducking while the translation plays.
- `strila.exe` now has its own icon and version details (Windows resources, `build.rs`).
- The window title and the version tooltip show the build commit, e.g. `STRILA 0.1.2 beta · fd40bc4`.

### Changed
- New logo "equaliser": five vertical bars of different heights inside a circle silhouette. The window and taskbar
  icon is a white tile with the black mark and a thin grey border, so it stays visible on dark and light backgrounds;
  the toolbar mark is light on the dark theme; README switches to a light logo on GitHub's dark theme.
- Author is Yevhenii Khan.

### Fixed
- Interface stalls: vsync is off (three windows no longer wait for the monitor in turn), repaint requests are merged
  to at most ~30 per second, subtitle and panel windows no longer re-send size or position every frame when Windows
  rounds or clamps them, and the transcript draws only the last 300 lines (the full text stays in the dialogue files).

## [0.1.0-beta.1] - 2026-12-02

First public beta under the name **STRILA** (previously developed as *Uluelu*, and before that as the Python
prototype *LiveTranslatorUA*).

### Added
- Live speech translation through Gemini Live Translate (`gemini-3.5-live-translate-preview`), EN → UK by default,
  with original text, translated text and translated voice.
- Reverse direction with separate devices, switched with F8, the toolbar or the floating panel; both directions are
  kept in one dialogue.
- Four connection methods: Gemini API key, Google Cloud Agent Platform (Vertex AI) with gcloud ADC, service-account
  JSON or express key.
- Gap-free long sessions: *Overlap* and *Resume* rotation strategies, GoAway handling, automatic fallback when the
  server rejects context compression or resumption, audio buffering during reconnects, exponential back-off.
- Audio sources: input device, WASAPI loopback of any output, audio files (WAV, MP3, FLAC, OGG, M4A, AAC);
  channel selection and gain; silence gate.
- Main and monitor outputs with independent volume, test tone and voice-lag limit.
- Always-on-top subtitle window with seven presets and full styling; drag, wheel and context-menu control;
  click-through mode.
- Floating always-on-top panel with direction, start / stop, pause, voice, rotation timer, duration and cost.
- Dialogue saving: live TXT and JSONL; HTML, Markdown, CSV and SRT on stop; optional WAV recordings; Save as…
- Cost estimate per session and per dialogue with configurable prices.
- Rotating log with secret redaction and a one-click diagnostic report.
- Ukrainian and English interface; dark and light themes.
- New interface inspired by professional desktop tools: toolbar with segmented LED meters and timecode readouts,
  two-column transcript, right-hand settings inspector, status bar, vector icons, square corners throughout.
- Automatic migration of settings and stored keys from Uluelu and LiveTranslatorUA.
- GitHub Actions: Windows test and build on every push, packaged zip artefact, releases from `v*` tags.
