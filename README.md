<div align="center">

<img src="extension/icon128.png" width="96" alt="RDM logo">

# RDM: Rust Download Manager

**The IDM-style download manager for Windows that your AI agent can use too.**

Every file is split across up to 32 connections and written straight into place.<br>
It catches your browser's downloads, saves the video you're watching, and takes orders from Claude Code or Codex.

**[Download for Windows](https://github.com/CharisChakim/RDM/releases/latest)** · [Use it from an AI agent](#use-rdm-from-ai-agents) · [How the engine works](#how-the-engine-works)

![Windows](https://img.shields.io/badge/Windows-x64-0078D6) ![Rust](https://img.shields.io/badge/Rust-stable-CE422B) ![MCP](https://img.shields.io/badge/MCP-server_built_in-6E56CF) ![Idle memory](https://img.shields.io/badge/idle_in_tray-3_MB-2EA043)

<img src="design/screenshot.png" width="860" alt="RDM downloading a file, with one block per connection in the progress bar">

</div>

## Why RDM

- **Your agent gets a real download manager.** An agent that runs `curl` on a 5 GB file gets one connection and a command that may time out. With RDM it hands over the URL, gets an id back and checks in when it wants. You watch the same download in the app, and can pause it there.
- **No "assembling" at 99%.** IDM saves parts to temporary files and merges them at the end. RDM writes each segment directly into its final position in one file, so when the last byte arrives, it's done.
- **Pick up where you left off.** Progress is saved every second. Pause, reboot, come back tomorrow, and RDM checks that the file on the server hasn't changed before it continues. (The server has to support resuming, and `.m3u8` streams start over.)
- **Video, with the quality you want.** A button appears on the playing video. YouTube, Vimeo, Instagram, X, TikTok and plain `.m3u8` streams work, separate audio tracks included.
- **3 MB in the tray.** That's what it uses after starting with Windows, at 0% CPU. The window is native, with no Electron or WebView behind it.

### Next to IDM

| | RDM | IDM 6.42 |
|---|---|---|
| Memory after starting with Windows, tray only | **3 MB** | 11 MB |
| Splits a file across connections | Up to 32 | Up to 32 |
| End of a download | Rename | Merge the parts |
| Built-in MCP server for AI agents | **Yes** | No |
| Queue, scheduler, speed limiter | Not yet | Yes |
| Price | Free, open source (MIT) | Paid after a 30-day trial |

Memory was measured on the same PC; [details below](#background-use). The things RDM can't do yet are listed under [Known gaps](#known-gaps-vs-idm).

## Get it running

Download `RDM_<version>_x64-setup.exe` from the [latest release](https://github.com/CharisChakim/RDM/releases/latest) and run it. It installs for your user only and doesn't ask for admin rights. The installer isn't code-signed, so SmartScreen may warn you: choose **More info → Run anyway**, or [build RDM yourself](#build-and-run).

Then add what you need:

1. **Browser downloads and video:** unzip `RDM_<version>_extension.zip` from the same release and [install the extension](#install-the-extension-chrome--edge) in Chrome or Edge.
2. **AI agents:** [one command](#use-rdm-from-ai-agents) connects Claude Code or Codex.
3. **YouTube and other video pages:** `winget install yt-dlp.yt-dlp`, plus Node. Add `ffmpeg` to get `.mp4` files from streams.

## Use RDM from AI agents

While RDM is running, it is also an [MCP](https://modelcontextprotocol.io) server at `http://127.0.0.1:47123/mcp`. Any agent that supports MCP over HTTP can download with it, and there is nothing extra to install.

Claude Code:

```bash
claude mcp add --transport http --scope user rdm http://127.0.0.1:47123/mcp
```

Codex:

```bash
codex mcp add rdm --url http://127.0.0.1:47123/mcp
```

Then ask in plain words:

> Download the Ubuntu ISO with RDM into `D:\isos` and tell me when it's done.

> Get the audio of this YouTube video with RDM and put it in the project's `assets` folder.

| Tool | What it does |
|---|---|
| `download` | Starts a file, `.m3u8` stream or video page. Optional: `dir` (absolute folder), `file_name`, `quality` (for example `720p` or `audio`; the default is the best) |
| `list_qualities` | Lists the qualities of a stream or video page |
| `download_status` | Progress, saved path and errors. `wait_seconds` (up to 50) waits for the download to end |
| `pause_download`, `resume_download` | Stop and continue a download |

Agents' downloads appear in the list like any other, but don't bring the window up. They never overwrite an existing file; a taken name becomes `name (1).ext`. Agents can't delete downloads or read the rest of the list. Requests that come from a browser, including extensions, are refused on this address because it can save to any folder.

## Using the app

- **Add a download:** click **Add URL** or press `Ctrl+V` in the list. It accepts a file link, an `.m3u8` stream or a video page, and offers a quality picker when there is more than one choice.
- **Double-click a download** to choose **Open File** or **Open Folder**. **Open File** is available for finished downloads that are still in place and opens the file with its default app; if Windows has no app for that file type, RDM shows the file in Explorer. Unfinished, failed or moved downloads can still be opened in their folder. To continue a download, use **Resume**.
- **See where files go:** each row shows its folder under the file name.
- **Open Folder** shows the selected file in Explorer.
- **Manage the list:** **Resume**, **Stop**, **Delete** and **Delete Completed**. Delete asks whether to only remove the entry or also delete the file.
- **Select several:** `Ctrl+click`, `Shift+click` or `Ctrl+A`. `Delete` removes the selection.
- **Filter:** the sidebar groups downloads by type (compressed, documents, music, programs, video) and by status (unfinished, finished).
- **Options:** download folder, connections per download (1 to 32) and **Start with Windows**.

## Install the extension (Chrome / Edge)

1. Open `chrome://extensions` (or `edge://extensions`) and turn on **Developer mode**.
2. Click **Load unpacked** and pick the `extension/` folder (from the release zip or from this repository). Keep the folder where it is; the browser loads it from there.
3. If IDM is installed, turn off its browser integration, not just its extension: in IDM go to **Options → General** and untick **Use advanced browser integration**. IDM captures downloads system-wide through its network driver, so it grabs them before any extension sees them. In testing it took every `.zip` from a fresh Chrome profile with no IDM extension, even after `IDMan.exe` had been closed.

What the extension does:
- **Downloads:** each browser download is paused and handed to RDM with the browser's own Cookie, Referer and User-Agent. The browser copy is then cancelled. If RDM isn't running, the browser keeps the download.
- **Video:** media responses (`video/*`, `audio/*`, HLS playlists, ≥256 KB) are listed per tab. Each HLS stream is expanded into its qualities, and child playlists (single qualities, audio tracks) are hidden because they would only repeat those choices. Like IDM's panel, a **Download this video** button pins itself to the corner of a video as soon as it starts playing. It only does this for real videos (at least 320×180 and longer than 10 s, so not ads or animated thumbnails), it also shows on hover, and × hides it for that page. When playback starts, the qualities are fetched in the background, and the button shows the best one (for example `2160p60`). On YouTube, clicking opens the full list in about 60 ms instead of after the ~10 s yt-dlp needs. If the network shows nothing usable, as on YouTube, the list comes from the page itself through yt-dlp. The popup has the same list and a **Find qualities** button.
- **Files linked on the page:** the popup scans the page for links to downloadable files (archives, installers, documents, audio and video, plus any `<a download>`). Tick the ones you want and send them to RDM together, like IDM's "Download all links".
- **Right-click → Download with RDM** works on links, images, video and audio.

## Project layout

```
engine/      download engine (library) + tests
core/        download list, persistence, localhost API for the extension, MCP server for AI agents, yt-dlp resolver
desktop/     native Windows app: Slint UI (software renderer, no browser engine), tray, autostart
cli/         `rdm` command-line front end, used for benchmarks
extension/   Chrome/Edge MV3 extension
installer/   NSIS script for the per-user installer
bench/       IDM vs RDM benchmark script + local test server (Range, per-connection throttle)
```

## How the engine works

- **Probe without an extra round trip.** The first request asks for `Range: bytes=0-`. If the server answers 206, that response becomes connection #1.
- **Dynamic segmentation, like IDM.** When a connection becomes idle, it takes the segment with the most bytes left, splits it in half and downloads the second half. The original connection stops at the new midpoint. Connections keep doing this until no remaining piece is worth splitting (256 KiB minimum). All connections open at once; IDM opens 4 and adds the rest about 1.5 s later. If a server answers 429/503 to an extra connection, that connection gives up and the others take over its part.
- **No "assembling" phase.** IDM writes parts to temporary files and merges them at the end. RDM writes every segment directly into one sparse `.part` file using positioned writes, then renames it when done.
- **Resume.** Segment state is saved to `<name>.part.json` every second. On resume, the file size, ETag and Last-Modified must still match.
- **HLS (`.m3u8`).** RDM lists every quality in a master playlist. The app's Add URL dialog and the extension's video menu let you pick one, and the default is the best quality. When a quality has a separate audio track (`EXT-X-MEDIA TYPE=AUDIO`), RDM downloads that track too, preferring AAC when a video is listed once per audio codec. Segments download in parallel and are written in order. RDM handles AES-128 encryption and fMP4 (`EXT-X-MAP`). If `ffmpeg` is on PATH, the result is remuxed or muxed to `.mp4` without re-encoding. Without ffmpeg, video and audio are kept as separate files.
- **Video pages: YouTube, Vimeo, Instagram, X, TikTok and others.** These sites don't expose plain media URLs, so RDM asks [yt-dlp](https://github.com/yt-dlp/yt-dlp) to resolve the page into stream URLs. It offers one choice per resolution, preferring H.264 and stereo AAC for compatibility, plus an audio-only option. The RDM engine then downloads video and audio at the same time, each multi-connection and resumable, and ffmpeg joins them. This is the same split IDM uses: something finds the streams, and the engine downloads them. Install yt-dlp with `winget install yt-dlp.yt-dlp`. For YouTube it uses Node as its JavaScript runtime.

## Build and run

You need Windows and a stable [Rust toolchain](https://rustup.rs).

Run all tests:

```bash
cargo test
```

Run the desktop app:

```bash
cargo run --release -p rdm-desktop
```

Use the command-line front end:

```bash
cargo run --release -p rdm-cli -- https://example.com/file.zip -c 8 -d .
```

| Flag | Meaning |
|---|---|
| `-d`, `--dir` | Folder to save into (default: current folder) |
| `-c`, `--connections` | Number of connections (default: 8) |
| `-H`, `--header` | Extra request header, can be repeated |
| `-o`, `--output` | File name. Naming an unfinished download resumes it |

Build the per-user installer (`target/release/RDM_<version>_x64-setup.exe`) with NSIS (`winget install NSIS.NSIS`):

```bash
cargo build --release -p rdm-desktop
makensis installer/rdm.nsi
```

Use the release build or the installed app. The debug build (`target/debug/RDM.exe`) opens a console window on purpose, for logs.

The installer puts RDM in `%LOCALAPPDATA%\Programs\RDM`. The download list and settings live in `%APPDATA%\dev.rdm.app`, so they survive updates and uninstalling.

### Updating

1. Download the latest release, or pull the latest code and build the installer as above.
2. Run the installer. It closes a running RDM and replaces it.
3. Open `chrome://extensions` (or `edge://extensions`), click **Reload** on RDM Integration, then refresh tabs that were already open.

`RDM.exe <url>` works like `IDMan.exe /d <url>`: the URL goes through Add URL, including the quality picker for streams and video pages. If RDM is already running, it hands the URL to the running copy.

### Background use

The extension only works while RDM is running, so RDM lives in the tray:
- **Closing the window keeps RDM running.** To exit, use **Quit** in the tray icon's menu.
- **Start with Windows** (on by default, toggle it in Options) launches RDM with `--hidden`, straight into the tray without a window.
- **Single instance.** Launching RDM again just shows the running one.

Measured idle footprint (private memory / CPU). The UI is Slint with its software renderer, so there's no WebView or GPU process:

| | RDM | IDM 6.42 |
|---|---|---|
| Started with Windows, tray only | 3 MB / 0% | 11 MB / 0% |
| Window open | 7 MB / 0% | 11 MB / 0% |
| Window closed to tray | 7 MB / 0% | — |

The earlier WebView2 UI (Tauri) needed about 99 MB with the window open.

The app listens on `127.0.0.1:47123` for the extension. It rejects requests that carry a web page `Origin`.

## Benchmark

`bench/compare.ps1` times IDM and RDM on the same URL, alternating runs. It needs IDM installed and the RDM command-line build:

```powershell
cargo build --release -p rdm-cli
.\bench\compare.ps1 -Url https://proof.ovh.net/files/10Mb.dat -Size 10485760 -Rounds 2
```

`-Size` must be the exact size of the file in bytes. For a local, repeatable test, `node bench/serve.js <sizeMiB> [perConnectionKiBps] [port]` serves a generated file at `http://127.0.0.1:47950/test.bin`.

## Known gaps vs IDM

- YouTube and other video sites depend on yt-dlp, which has to be updated when sites change (`winget upgrade yt-dlp.yt-dlp`). DRM-protected streams (Netflix and similar) can't be downloaded.
- DASH `.mpd` playlists seen on the network aren't parsed directly. They only work through a page yt-dlp supports.
- For HLS with several audio languages, the playlist's default track is used, with no language picker.
- Form-POST downloads are left to the browser.
- HLS downloads restart from the beginning instead of resuming.
- There is no queue, scheduler or speed limiter.

## Support RDM

RDM is free. If it saves you time, **Donate** in the app's toolbar opens a QRIS code (Indonesia) and a [PayPal.Me](https://paypal.me/undagicc) link.

## License

RDM's own code is under the [MIT License](LICENSE). The libraries it uses keep their own licenses. The user interface is built with [Slint](https://slint.dev), used under its royalty-free license.

<a href="https://slint.dev"><img src="https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png" height="64" alt="Made with Slint"></a>
