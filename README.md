<div align="center">

# @OpenCluely V2

**The invisible, 100% local-first AI desktop copilot.**

Rebuilt from scratch in **Tauri v2, Rust, React 19, and `coss.com/ui`** with a dark-only **X ("Lights Out")** workspace theme. It stays lightweight, supports **local agent CLI/ACP harnesses** (`agy`, `opencode`, `grok`, `claude`, `codex`, `gemini`, and custom harnesses) alongside BYOK APIs, hides from screen share on Windows (best-effort on Linux), hears mic and call audio offline, reads your screen in milliseconds, moves clean code into its own sidebar, surfaces actionable **error toasts with one-click Copy**, and types solutions smoothly into your editor.



---

## What It Is

**OpenCluely V2** is a free, private, open-source AI desktop helper built for coding interviews, live debugging, calls, and daily coding. It floats quietly above your apps while staying invisible on Zoom, Google Meet, Microsoft Teams, Discord, and OBS.

No accounts, no monthly fees, and zero telemetry. Every API key stays encrypted on your computer inside Windows Credential Manager, your chats stay saved locally until you delete them, and requests go straight from your PC to the AI provider you pick (or stay 100% offline with Ollama + Whisper).

---

## What Is New in V2

Compared to the [v1 Electron edition (`v1` branch)](https://github.com/basharkhan7776/OpenCluely/tree/v1), **V2** moves the entire app to native **Rust + Tauri v2**:

| Area | OpenCluely v1 ([`v1`](https://github.com/basharkhan7776/OpenCluely/tree/v1)) | **@OpenCluely V2** |
| :--- | :--- | :--- |
| **Desktop Runtime** | Electron + Chromium bundle | **Tauri v2 + Rust Core + React 19 + `coss.com/ui`** (Bun toolchain) |
| **Theme & Error UX** | Basic dark cards | **X Lights Out (dark-only `#000000`) + spacious padding + bottom-right Error Toasts with Copy** |
| **Screen-Share Stealth** | Basic content protection | **Windows Capture Hiding (`WDA_EXCLUDEFROMCAPTURE`) + Non-Focus Mode (`WS_EX_NOACTIVATE`)** |
| **Audio & Voice** | Python Whisper CLI / Azure | **Dual Capture (PipeWire/PulseAudio/ALSA on Linux; WASAPI on Windows) + Silero VAD v5 + built-in `whisper.cpp`** |
| **Screen Reading** | Full JPEG upload only | **Multi-Monitor Region Snip + Instant Local OCR + Vision Fallback** |
| **AI Providers & Harnesses** | Gemini primary | **Local Agent Harnesses (`agy`, `opencode`, `grok`, `claude`, `codex`, `gemini`, custom ACP/CLI) + 7 BYOK APIs** |
| **Code Workflow** | Inline Markdown blocks | **Dedicated Code Sidebar (Comment-Free) + Humanized Auto-Type (`Play` / `Pause` / `End`) + Admin `Ctrl+V` Fallback** |
| **Chat Memory** | In-memory single view | **Saved Multi-Chat Sessions (`chats.json`) With `< >` Arrows & Isolated Context** |
| **Dependencies** | Required Node/Python setup | **Self-contained C++ runtime, automatic WebView2 check, bundled Inter font** |

---

## Core Highlights

- **Invisible on Screen Share & Focus-Safe:** Hides from Zoom, Teams, Meet, Discord, and OBS. Toolbar and answer buttons never steal keyboard focus, preventing unwanted tab-switch alerts in standard browsers.
- **Offline Dual Audio Input:** Captures both your microphone and computer speaker audio together on Windows. Built-in Whisper voice models (`Base`, `Small`, `Large v3 Turbo`) run locally on CPU with Pause/Resume/Cancel download controls and zero cloud voice cost. Stopping listening (`Alt+R`) flushes any trailing spoken sentence automatically.
- **Full Screen Snap & Multi-Monitor Region Snip:** Snap your whole monitor (`Ctrl+Shift+S`) or drag a box over just the problem on whichever monitor your cursor is on (`Ctrl+Shift+A`). Local Windows OCR extracts problem text in milliseconds before falling back to vision for diagrams.
- **Clean Code Sidebar & Auto-Type:** Cuts code blocks out of chat replies into a clean right-hand Code Sidebar (preventing duplicate clutter) stripped of comments for quick copying or humanized Auto-Type (`Play`, `Pause`, `End`/`Esc`). If targeting an Administrator window blocked by Windows UIPI, code is copied automatically for quick `Ctrl+V`.
- **Saved Multi-Chat History (`< >`):** Every Screen Snap, Region Snip, Voice Question, Dropped File, and Chat Follow-up goes straight to your active chat. Switch saved chats anytime with `< >` arrows, create `+ New Chat`, or delete individual chats.
- **Drag-and-Drop Solving & Resume Profile:** Drop screenshots (`.png`, `.jpg`, `.webp`) or code/text files directly onto the toolbar or answer box to solve, or drop a `.txt`/`.md` resume in Preferences to personalize behavioral answers.
- **Local Agent Harness Proxy + BYOK Failover:** Auto-detects and runs local CLI/ACP agents (`agy`, `opencode`, `grok`, `claude`, `codex`, `gemini`, and custom harnesses like Hermes, Dusk, Aider, Pi, or Qwen) in the same ordered failover chain as Gemini, Groq, OpenRouter, OpenAI, Anthropic, Ollama, and Custom APIs. Supports both **Stream-JSON CLI (default)** and **ACP stdio JSON-RPC 2.0**, running inside an isolated scratch directory with no auto-approve flags and automatic denial of ACP permission prompts.
- **Error Toasts With One-Click Copy:** Dedicated bottom-right frameless toast window (`index.html#toast`) plus in-window stacks pin errors, deduplicate repeats (`×2`), redact API tokens, and provide a **Copy** button for formatted diagnostic details.
- **In-App Guide, Logs & Polish:** Live filtered logs (`ALL`, `ERROR`, `WARN`, `INFO`) in **Preferences -> Guide & Logs**, plain-English `(i)` tooltips across every setting, one-click **Reset Defaults**, and an **About** tab with live GitHub repository metrics.

---

## Download

| Platform | Installer | Status & Notes |
| :--- | :--- | :--- |
| **Windows 10 / 11 (x64)** | [OpenCluely V2 Setup `.exe`](https://github.com/basharkhan7776/OpenCluely/releases/latest) | **NSIS Installer (~6 MB):** Self-contained runtime, silent WebView2 check, clean upgrade overwrite, and solid dark Setup Wizard on first run. |
| **macOS & Linux** | Available in `v1` | Pre-built V2 installers currently target Windows x64. For macOS and Linux Electron builds, see the [`v1` branch](https://github.com/basharkhan7776/OpenCluely/tree/v1). |

> **First-Time Windows SmartScreen Notice:** Direct unsigned GitHub builds show *"Windows protected your PC -> More info -> Run anyway"* until signed with an Authenticode certificate. Every release ships with `SHA256SUMS.txt` for verification.

---

## How It Works

1. **First Launch Setup:** Opens the solid dark **@OpenCluely V2** Onboarding walkthrough. Verify screen-share invisibility, choose your AI provider (**Google Gemini**, **Groq**, **OpenRouter**, or offline **Ollama**) and click **Test**, then pick your default offline Whisper model.
2. **Whole Screen (`Ctrl+Shift+S`) or Region Snip (`Ctrl+Shift+A`):** Captures your problem and opens the Answer Box immediately with a loading card, streaming explanations on the left and clean code into the **Code Sidebar** on the right.
3. **Live Voice & Dictation (`Alt+R`):** Listens to your mic and speaker audio simultaneously, shows live captions, and dictates directly into your active chat session.
4. **Stay in One Chat or Switch Chats (`< >`):** All queries stay connected in the selected chat until you click `+ New Chat` or delete it.
5. **Auto-Type Into Editors:** Click **Type** inside the Code Sidebar, focus your editor, and pause, resume, or stop anytime with `Play` / `Pause` / `End` (or `Esc`).

---

## Keyboard Shortcuts

| Action | Shortcut | Description |
| :--- | :--- | :--- |
| **Snap Screen** | `Ctrl + Shift + S` | Capture full screen and stream solution into active chat |
| **Snip Area** | `Ctrl + Shift + A` | Drag across any region on the monitor under your cursor to solve |
| **Toggle Voice** | `Alt + R` | Start / stop dual mic + speaker transcription (drains trailing speech) |
| **Open / Focus Chat** | `Ctrl + Shift + C` | Open the Answer & Code Sidebar window and focus follow-up input |
| **Click-Through Mode** | `Alt + A` | Let mouse clicks pass straight through the floating Toolbar & Answer Box |
| **Show / Hide Overlay** | `Ctrl + Shift + V` | Instantly hide or restore all OpenCluely windows |
| **Preferences** | `Ctrl + ,` | Open / close Preferences (`Models`, `Audio`, `Skills`, `Stealth`, `Logs`, `About`) |
| **Panic Clear** | `Ctrl + Alt + Q` | Immediately hide overlay, stop audio/typing, and wipe active session state |
| **Stop Action** | `Esc` | Abort Auto-Type immediately or cancel an active region snip |

---

## Build From Source

### Prerequisites

- **[Bun](https://bun.sh/) 1.2+** (used for installs, dev server, type checking, Vitest, and Tauri commands)
- **Rust (`stable`)** via [rustup.rs](https://rustup.rs)
- **Windows 10 / 11 x64:** Visual Studio 2022 Build Tools (`Desktop development with C++`, Windows SDK, CMake, Ninja) and **LLVM (`libclang`)** (`LIBCLANG_PATH`)
- **Linux:** `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `libx11-dev`, `libxtst-dev`, and runtime tools (`pw-record` / `parec` / `arecord`, optional `grim`, `tesseract`, `wtype` / `xdotool`). Under GNOME Wayland, OpenCluely automatically selects `GDK_BACKEND=x11` (XWayland) when `DISPLAY` is available for reliable overlay geometry. Note: Linux screen-share capture exclusion (`captureExcluded: false`) is honestly reported as unsupported by X11/Wayland, and API keys are stored in an owner-only (`0600`) JSON file under `$XDG_CONFIG_HOME/dev.opencluely.app/secrets.json` (or `~/.config/dev.opencluely.app/secrets.json`).

### Run Tests & Dev Mode

```bash
git clone https://github.com/basharkhan7776/OpenCluely.git
cd OpenCluely
bun install

# Run frontend TypeScript check, Vitest suite, and production build
# Note: use `bun run test` (Vitest + jsdom), NOT bare `bun test`.
bun run check
bun run test
bun run build

# Run Rust formatting, linter, and unit tests
cd src-tauri
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
cd ..

# Launch live desktop dev mode
bunx tauri dev
```

### Build Windows NSIS Setup `.exe`

```bash
bunx tauri build --bundles nsis
```

Output installer is written to:
`src-tauri/target/release/bundle/nsis/OpenCluely_<version>_x64-setup.exe`

---

## License

OpenCluely is released under the [MIT License](LICENSE).

---

## Privacy & Ethics

OpenCluely collects zero analytics, sends zero telemetry, and requires zero accounts. Audio capture, VAD, Whisper transcription, Windows OCR, chat storage (`chats.json`), and settings (`settings.json`) stay strictly on your local disk, and API keys stay encrypted by **Windows Credential Manager**. Requests only leave your machine to the AI or cloud STT endpoints you explicitly enable.

OpenCluely is designed for learning, interview practice, and personal productivity. You are responsible for respecting the rules and policies of any platform, employer, or assessment you participate in.


---

<div align="center">

Built & maintained by **Bashar Khan** · **[GitHub @basharkhan7776](https://github.com/basharkhan7776)** · **[X @_bashar_khan_](https://x.com/_bashar_khan_)**

If **@OpenCluely V2** helped you, please give the repo a star ⭐

</div>
