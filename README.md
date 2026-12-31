<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo-light.svg">
  <img src="assets/logo.svg" width="72" alt="STRILA logo">
</picture>

# STRILA

**Live speech translation for meetings and calls in 79 languages, English ⇄ Ukrainian by default, on Windows and macOS**

STRILA translates what people say in Zoom, Google Meet, Webex or any other app while they are still talking.
It shows the original and the translation side by side, puts captions over any window, speaks the translation
into your headphones or into the call, and turns meetings and videos into transcripts, summaries and dubbed video.

[![Latest release](https://img.shields.io/github/v/release/yevheniikhan/strila?include_prereleases&label=release&color=8b7cff)](https://github.com/yevheniikhan/strila/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/yevheniikhan/strila/total?color=8b7cff)](https://github.com/yevheniikhan/strila/releases)
[![CI](https://github.com/yevheniikhan/strila/actions/workflows/ci.yml/badge.svg)](https://github.com/yevheniikhan/strila/actions/workflows/ci.yml)
[![Platforms](https://img.shields.io/badge/platform-Windows%20%7C%20macOS-555)](#install)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-b7410e)](https://www.rust-lang.org)
[![MIT licence](https://img.shields.io/github/license/yevheniikhan/strila?color=555)](LICENSE)

[**Download**](https://github.com/yevheniikhan/strila/releases/latest) ·
[User guide](docs/en/user-guide.md) ·
[What's new](CHANGELOG.md) ·
[Українською](README.uk.md)

<a href="#a-70-second-tour"><img src="docs/media/strila-teaser-en.gif" width="860" alt="STRILA translating a meeting live: English on the left, Ukrainian on the right, captions on top of the screen"></a>

</div>

## What it does

**Live translation.** STRILA sends the sound of a meeting to Google Gemini Live Translate and gets back the
recognised speech, the translation and a translated voice within one to three seconds. The two texts appear in
columns next to each other, the voice plays in your headphones or goes into a virtual microphone so that the other
people in the call hear it, and F8 swaps the direction. "Both ways" runs two sessions at once: the other side is
translated for you while your own microphone is translated into their language. A Gemini Live connection lasts about
ten minutes, so STRILA opens the next one in advance and long meetings run without a gap.

**Captions and the pill.** Captions stay on top of every window, with ready styles for a laptop, a projector or a
green screen in OBS, and can also go out over MQTT to a browser page on another screen. A small pill at the bottom of
the screen shows what is running, how long and what it costs, and its menu holds the mode, the direction, the voice
and its volume, so the main window can stay closed.

**Meetings without translation.** The Meeting button records a call with the other side and your microphone on
separate channels, shows the transcript while people speak and writes a summary with decisions and action items
right after you stop.

**Video and recordings.** A file or a YouTube link becomes a transcript with speakers and timestamps, a proofread
text, short and detailed summaries, translated subtitles or a dubbed video. Dubbing keeps the background: the
original voice is removed and the new one is placed over music and room sound.

**Scenarios.** The video pipeline is drawn as a canvas of steps. Switch off what you do not need (subtitles only,
no translation), add another editing pass, or start from one of five ready scenarios. Quality tiers (Local, Economy,
Standard, Premium) choose the models separately, and the running job shows its progress on the nodes.

**Glossaries.** Your own term lists, the glossary used in live translation and the glossaries STRILA builds while it
recognises a video live on one page. Pairs can be edited, merged, exported to DeepL and imported from it. STRILA can
also build a glossary from presentations and documents, finding the established equivalents in terminology databases
and official sources through Google Search.

**Overviews.** Turn a book, a set of documents, a few links or a news feed into a talk between two hosts, a personal
column, a news bulletin, a book review, a debate or a five-minute brief. Every claim in the plan names its source, the
script follows rules of natural speech without the usual AI-podcast clichés, and each role gets its own voice.

**Browser tasks.** STRILA can drive a separate Chrome profile: start a model on a Colab GPU and use it as a local
server, make an audio overview in Gemini Notebook, send a prompt to AI Studio or carry out a task you describe. A
low-cost model takes one step at a time, and anything with consequences waits for your confirmation.

**Local and private when you want it.** Whisper, Telegram TinyASR or NVIDIA Parakeet recognises speech on your computer (TinyASR also live, while people speak), TranslateGemma
translates through Ollama or llama.cpp, Gemma, Qwen or Nemotron edit the text and write glossaries and summaries, and a
local speech server voices the result, so a recording never leaves the machine. The Models page installs, updates and
removes local models in a click. Prefer the cloud without Google? OpenRouter brings hundreds of models with one key.
Keys live in the system credential store and are never passed to other programs.

**Type to speak, conversation practice and AI assistants.** Type a line and STRILA says it into the call in the
other language. The Conversation page talks with Gemini Live Duplex, Google's full-duplex voice model. `strila-mcp`
lets Claude Desktop, Claude Code and other MCP clients read your saved translations and follow the meeting running now.

## A 70-second tour

https://github.com/user-attachments/assets/7d69b947-46cf-4b8e-bfb1-a9417b0034f8

<sub>The same tour in Ukrainian is in [README.uk.md](README.uk.md); the files are in [docs/media](docs/media).</sub>

## Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/images/live-en.png" alt="Live translation with captions on top of the screen"><br><sub>Live translation, captions over every window</sub></td>
    <td width="50%"><img src="docs/images/video-en.png" alt="Video translation pipeline with steps and progress"><br><sub>Video translation and dubbing, step by step</sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/scenarios-en.png" alt="Scenarios canvas with steps switched on and off"><br><sub>Scenarios: which steps run and with which models</sub></td>
    <td><img src="docs/images/glossaries-en.png" alt="Glossaries page with a list of glossaries and an editable table"><br><sub>Glossaries, DeepL import and export</sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/pill-en.png" alt="The pill widget with its menu open"><br><sub>The pill and its menu</sub></td>
    <td><img src="docs/images/light-en.png" alt="Main window in the light theme"><br><sub>Light theme</sub></td>
  </tr>
</table>

## Install

1. Download the latest version from [Releases](https://github.com/yevheniikhan/strila/releases/latest).
   On Windows take `…-windows-x64-setup.exe` (no administrator rights needed) or the portable `.zip`; on a Mac with
   Apple Silicon take `…-macos-arm64.zip` and move `STRILA.app` to Applications.
2. Get a Gemini API key at [aistudio.google.com/apikey](https://aistudio.google.com/apikey). Live Translate needs
   billing turned on for the key's project. A Google Cloud project (Agent Platform, formerly Vertex AI) works too,
   signed in through `gcloud`, a service account JSON or an express key.
3. Start STRILA, paste the key on the Connection page and press "Test the connection".
4. On the Audio page choose where the sound comes from and where the translated voice should go.
5. Press Start or F9.

The [user guide](docs/en/user-guide.md) walks through every step, with recipes for Zoom, Google Meet and Webex.

**Requirements.** Windows 10 version 2004 or later, or Windows 11, 64-bit; macOS on Apple Silicon (beta). An internet
connection and a Gemini API key or Google Cloud project, unless you use only the local models.

## Keyboard shortcuts

| Key | Action |
|---|---|
| F9 | start or stop |
| F8 | swap the direction |
| F7 | "My reply": translate my microphone in parallel |
| F10 | pause |
| F11 | voice on or off |
| Ctrl+Shift+R | start or stop a meeting recording |
| Ctrl+Shift+Y | type to speak |
| Ctrl+K | search and commands |
| Ctrl+L | show or hide captions |

## Questions

**Can STRILA translate a Zoom, Google Meet or Teams call?** Yes. On Windows choose "PC sound except STRILA" as the
source and it hears every other program but not its own voice. On a Mac use a virtual device such as BlackHole. To let
the other people hear the translation, send the voice into a virtual microphone (VB-Audio Cable or BlackHole) and pick
that microphone in the call.

**Which languages?** English and Ukrainian are the default pair, and all 79 languages of Gemini Live Translate can be
chosen on the Connection page. The interface is in English and Ukrainian.

**How much does it cost?** STRILA is free and open source. Google bills Gemini API usage to your own key or
project; the app shows the running cost of every session in USD, can stop a video job above a spending limit, and the local
models cost nothing.

**Does it work offline?** Recognition with Whisper, TinyASR or Parakeet, translation with TranslateGemma, editing, glossaries and
summaries with a local Ollama model, and the local voice all run without the internet. Live translation of a call needs Gemini.

**Where do my recordings go?** Sound goes only to Google (or nowhere, with local models). Transcripts and recordings
stay on your computer. Please record people only with their consent.

## Documentation

- [User guide](docs/en/user-guide.md) and [посібник українською](docs/uk/user-guide.md)
- [Transcription, summaries and dubbing](docs/uk/transcription.md) (Ukrainian)
- [MCP: history and the live transcript for AI assistants](docs/en/mcp.md)
- [STRILA as a service for a team of interpreters](docs/uk/remote-service.md) (Ukrainian)
- [Architecture](docs/architecture.md) and [building from source](docs/building.md)
- [Changelog](CHANGELOG.md) and [contributing](CONTRIBUTING.md)

## Build from source

```bat
git clone https://github.com/yevheniikhan/strila.git
cd strila
build.bat
```

`build.bat` installs Rust if needed (the GNU toolchain, no Visual Studio). That build has no voice and background
separation for dubbing, because ONNX Runtime ships binaries for MSVC only; the releases built by GitHub Actions have
everything. Details are in [docs/building.md](docs/building.md).

## Licence

[MIT](LICENSE) © Yevhenii Khan. Fonts: Inter and JetBrains Mono under the SIL Open Font License 1.1, Press Start 2P
under SIL OFL 1.1, see [assets/fonts](assets/fonts).

<sub>STRILA is short for Smart TRanslation In Live Audio.</sub>
