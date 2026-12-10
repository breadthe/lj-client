# LJ Client

Desktop client for LaraJobs. **[Read the manual](MANUAL.md)** · [Download](https://github.com/breadthe/lj-client/releases/latest)

> [!IMPORTANT]
> **Unofficial.** LJ Client is not affiliated with, endorsed by or sanctioned by LaraJobs.
> **Personal, non-commercial use only:** it reads jobs through the [LaraJobs MCP](https://larajobs.com/developers) with your own account, and the [LaraJobs terms](https://larajobs.com/terms-of-service) limit that to your own job search. Don't use it to run alerts or feeds for other people, or to republish job data.

![The Jobs page, with made-up jobs](docs/screenshots/jobs.jpg)

It checks LaraJobs on a timer, applies your own rules, keeps the jobs in a database on your computer, notifies you about the good ones and tracks the ones you pursue.

- **Saved searches.** Each has its own LaraJobs filters, its own checkpoint (so it only asks for what's new) and its own notification threshold.
- **Your rules.** Blocklists (companies, keywords, countries) hide jobs. A 0–100 score ranks the rest, and shows where its points came from.
- **Quick triage.** Save, hide, hide a company or mark everything seen, with the keyboard or the mouse.
- **Pipeline.** New → Saved → Applied → Interview → Offer, with notes and a follow-up date.
- **Quota aware.** LaraJobs allows 30 tool calls per hour per account, shared with every other app you've connected. The app shows what it used and keeps a reserve for you.
- **Runs in the tray.** Closing the window hides it; checking continues. It can start there when you sign in.

## Install

Get the file for your system from the [latest release](https://github.com/breadthe/lj-client/releases/latest). You also need a free LaraJobs account with a verified email.

> [!WARNING]
> **None of the downloads are code-signed.** macOS and Windows will block the app the first time and say they can't verify it. [How to open it anyway](MANUAL.md#opening-it-the-first-time). Only download it from this repository's releases page, or [build it yourself](#run-it-from-source).

The Windows and Linux builds are **untested** so far: please [open an issue](https://github.com/breadthe/lj-client/issues) if something doesn't work.

| System | File | Notes |
| --- | --- | --- |
| Windows 10 / 11 (x64) | `…x64-setup.exe` | [Blocked on first run](MANUAL.md#windows). Installs for your user only. |
| macOS (Apple Silicon and Intel) | `…universal.dmg` | Drag to Applications. [Blocked on first run](MANUAL.md#macos). |
| Ubuntu 22.04+, Debian 12+ | `…amd64.deb` | `sudo apt install ./<file>.deb` |
| Fedora and other RPM distros | `…x86_64.rpm` | `sudo dnf install ./<file>.rpm` |
| Arch and others | `…amd64.AppImage` | `chmod +x <file>.AppImage`, then run it. |

On Linux you also need:

- **A Secret Service keyring** to keep you signed in: GNOME Keyring or KWallet. Full desktops have one; a bare window manager may not.
- **A system tray.** GNOME needs the [AppIndicator extension](https://extensions.gnome.org/extension/615/appindicator-support/) (Ubuntu has it built in). Without a tray, start the app again to bring its window back.

## Run it from source

### 1. Install the tools

Every system needs [Git](https://git-scm.com), [Node 24](https://nodejs.org) (`nvm use` reads `.nvmrc`), pnpm and [Rust stable](https://rustup.rs):

```bash
npm install --global pnpm@12.16.1
```

Then the system's own build tools:

**Windows 10 / 11:** [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the "Desktop development with C++" workload. [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) comes with Windows 11 and current Windows 10.

**macOS:**

```bash
xcode-select --install
```

**Ubuntu / Debian:**

```bash
sudo apt install build-essential curl wget file pkg-config libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev
```

**Arch:**

```bash
sudo pacman -S --needed base-devel curl wget file webkit2gtk-4.1 xdotool openssl libappindicator-gtk3 librsvg dbus
```

**Fedora:**

```bash
sudo dnf install @c-development curl wget file webkit2gtk4.1-devel libxdo-devel openssl-devel libappindicator-gtk3-devel librsvg2-devel dbus-devel
```

### 2. Get the code and run it

```bash
git clone https://github.com/breadthe/lj-client.git
```

```bash
cd lj-client
```

```bash
pnpm install
```

```bash
pnpm tauri dev
```

The app runs with hot reload. The first Rust build takes a few minutes. (`pnpm dev` alone only serves the frontend, and the app talks to Rust for everything.)

### 3. Build an installer

On any system:

```bash
pnpm tauri build
```

The results are in `src-tauri/target/release/bundle/`. You can only build for the system you're on.

On macOS and Linux (or Git Bash on Windows), `build.sh` runs the checks first:

| Command | What it does |
| --- | --- |
| `./build.sh` | checks (svelte-check, fmt, clippy, tests), then a release build |
| `./build.sh --fast` | skip the checks |
| `./build.sh --check` | checks only |
| `./build.sh --debug` | unoptimized build |

If bundling the AppImage fails on Arch or another new distro, set `NO_STRIP=true`.

## How it works

```
scheduler ─► poller ─► rules (hide + score) ─► SQLite ─► UI
               │                                  └────► notifications
               └─ MCP client ─ OAuth tokens (OS keychain)
```

- **Stack.** Tauri 2, SvelteKit (static SPA), Svelte 5, Tailwind 4, shadcn-svelte components, SQLite (`rusqlite`), `reqwest`, `keyring`.
- **Checkpoint.** After a complete run the app stores the server's `poll_until` and next time asks `since = checkpoint − 5 min` (an overlap; jobs are de-duplicated by id). The first run is a silent inventory. A run cut short by the page limit or a rate limit keeps its old checkpoint, so nothing is skipped.
- **Quota.** Every `tools/call` is logged. The timer won't spend the last few calls of the hour (default 6); "Check now" may. A 429 pauses polling for the `Retry-After` the server gave.
- **Sign-in.** OAuth (authorization code + PKCE, loopback redirect, dynamic client registration). The endpoints are discovered from the server's `.well-known` metadata, and the tokens are kept in the OS keychain. For development, `LARAJOBS_MCP_ACCESS_TOKEN` supplies a token when nothing is stored.
- **Retention.** Jobs you never touched are dropped a day after they expire. Anything you've saved or tracked is kept.
- **Job text is untrusted.** It's shown as plain text, and only http(s) links are opened.

The score is explained in the [manual](MANUAL.md#the-score).

## Tests

`cargo test --lib` (in `src-tauri`) covers the filters, scoring, database, OAuth helpers, MCP parsing and the whole polling loop against a local stand-in server. CI runs the checks on Windows, macOS and Linux.

## Screenshots

The manual's screenshots show made-up jobs in a separate copy of the app, so they never touch your data:

1. `pnpm tauri build --debug --config '{"identifier":"io.github.breadthe.lj-client.demo"}'`
2. Open that build once and quit it, so it creates its database.
3. `python3 scripts/demo-data.py <path to the demo's larajobs.db>` (the [manual](MANUAL.md#where-your-data-is) lists the folders)
4. Open it again and press **Save settings** to score the jobs.

## Releasing

1. Set the version in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`, and write `release-notes/<version>.md`.
2. Push a tag like `v1.0.0`.
3. The Release workflow builds every installer and creates a **draft** GitHub release. Check it, then publish.

## License

[MIT](LICENSE) covers this app's code. It gives you no rights to LaraJobs, its name or its job data: those are governed by the [LaraJobs terms](https://larajobs.com/terms-of-service).
