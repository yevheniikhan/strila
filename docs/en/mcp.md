# MCP: history and live transcript for AI assistants

`strila-mcp` is a [Model Context Protocol](https://modelcontextprotocol.io) server that lets AI assistants (Claude
Desktop, Claude Code and other MCP clients) read STRILA data. It only reads files on this computer, changes nothing
and sends nothing over the network by itself. Only the client you connect sees the text.

## Connecting

The server sits next to the app: `strila-mcp.exe` in the STRILA folder on Windows,
`STRILA.app/Contents/MacOS/strila-mcp` on macOS. The quickest way is Settings › Connection › MCP and one of its buttons.

**Claude Desktop.** "Config for Claude Desktop" copies the `mcpServers` block. In Claude Desktop open Settings ›
Developer › Edit Config, paste it into `claude_desktop_config.json` (if other servers are already there, add only
`"strila": {...}`) and restart Claude.

```json
{
  "mcpServers": {
    "strila": { "command": "C:\\Program Files\\STRILA\\strila-mcp.exe", "args": [] }
  }
}
```

**Claude Code.** "Command for Claude Code" copies a line such as

```
claude mcp add strila -- "C:\Program Files\STRILA\strila-mcp.exe"
```

## What it offers

Tools:

| Name | Returns |
|---|---|
| `get_live` | The conversation running now: state, direction, original and translation lines with times. `minutes` keeps the last N minutes, `channel` picks original or translation, `since` returns only new lines (the `next` cursor from the previous call). After a session stops it returns its last lines. |
| `list_sessions` | Saved sessions, newest first: translations (`Dialogue_*`), meetings, captions, file transcripts. |
| `read_session` | A session's text: the main transcript or a named file (summary `.md`, subtitles `.srt`), in parts for long texts. |
| `search_history` | Lines from all transcripts and summaries that contain every word of the query. |

Prompts (in Claude Desktop under "+" › STRILA) put the needed text in for you:

- `quick_summary`: a short summary of the conversation;
- `catch_up`: what happened in the last few minutes while you were away;
- `action_items`: decisions, tasks with owners, open questions;
- `reply_ideas`: a few short replies to type into type-to-speak;
- `session_summary`: a summary of a saved session.

Resources `strila://live` and `strila://session/<id>` are there for clients that attach resources.

## Live transcript

While translation, a meeting or captions run, STRILA updates a local snapshot of the conversation every second
(`%APPDATA%\STRILA\live\live.json` on Windows), which `get_live` reads. The "Share the live transcript and
translation" switch in the same section turns the snapshot off and deletes the file; the client then sees only the
saved history.

Things to ask the assistant:

- "What are they discussing now? Three bullet points."
- "I was away for 10 minutes, what did I miss?"
- "Find when we talked about the work schedule."
- "Summarise yesterday's meeting with its decisions."

## Where the history is

In the output folder (the Dialogue page), by default `Documents\STRILA`: `Dialogue_*` for translations,
`Meetings`, `Captions` and `Transcripts`. The server reads only text files (`.txt`, `.md`, `.srt`, `.jsonl`) in
these folders and never outside them.
