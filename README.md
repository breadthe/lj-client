# LaraJobs Client

A desktop app that watches the [LaraJobs MCP](https://larajobs.com/developers) for you. It polls on a timer, applies your own rules, keeps every job in a local SQLite database, notifies you about the good ones, and tracks the ones you pursue.

- **Saved searches.** Each has its own LaraJobs filters, its own checkpoint (so it only asks for what's new) and its own notification threshold.
- **Your rules.** Blocklists (companies, keywords, countries) and a "more than N eligible countries" limit hide jobs. A 0–100 score ranks the rest.
- **Pipeline.** New → Saved → Applied → Interview → Offer, with notes and a follow-up date.
- **Quota aware.** LaraJobs allows 30 tool calls per hour per account, shared with every other app you've connected. The sidebar shows what the app used, and the scheduler keeps a reserve for you.
- **Runs in the tray.** Closing the window hides it; polling continues.

## Stack

Same as `dentist-accounting`: Tauri 2, SvelteKit 3 (static SPA), Svelte 5, Tailwind 4, shadcn-svelte components (nova, neutral), pnpm, Node 24, Rust 2024.
Left out because nothing here uses them: the updater plugin, bits-ui, tw-animate-css, date pickers, image cropping, the seed script.
Added: SQLite (`rusqlite`, bundled), `reqwest`, `keyring` (OS keychain), and the notification plugin.

## Requirements

- Node 24 (`nvm use` reads `.nvmrc`) and pnpm 12 (`npm i -g pnpm@12.16.1`; pnpm older than 9 can't read the lockfile)
- Rust stable (https://rustup.rs)
- Linux only: the WebKitGTK packages from the [Tauri prerequisites](https://tauri.app/start/prerequisites/)

## Commands

```sh
./build.sh            # checks (svelte-check, fmt, clippy, tests), then a release build
./build.sh --fast     # skip the checks
./build.sh --check    # checks only
./build.sh --debug    # unoptimized build
pnpm install && pnpm tauri dev   # run the app with hot reload
```

`pnpm dev` alone only serves the frontend; the app talks to Rust for everything, so use `pnpm tauri dev`.
The installer ends up in `src-tauri/target/release/bundle/`.

## How it works

```
scheduler ─► poller ─► rules (hide + score) ─► SQLite ─► UI
               │                                  └────► notifications
               └─ MCP client ─ OAuth tokens (OS keychain)
```

- **Checkpoint.** After a complete run the app stores the server's `poll_until` and next time asks `since = checkpoint − 5 min` (an overlap; jobs are de-duplicated by id). The first run is a silent inventory. A run cut short by the page limit or a rate limit keeps its old checkpoint, so nothing is skipped.
- **Quota.** Every `tools/call` is logged. The timer won't spend the last few calls of the hour (default 6); "Check now" may. A 429 pauses polling for the `Retry-After` the server gave.
- **Score.**

  | Points | When |
  | --- | --- |
  | up to 40 | preferred skills the job lists |
  | up to 15 | preferred intents |
  | 30 | the job is in a preferred country (or worldwide remote) |
  | 10 | preferred seniority |
  | 15 | the job's top pay reaches your salary floor |
  | 10 | you prefer remote and it's remote or worldwide |
  | 10 | preferred company |
  | 10 / 5 | listed in the last 24 hours / 3 days |

- **Retention.** Jobs you never touched are dropped a day after they expire. Anything you've saved or tracked is kept.
- **Job text is untrusted.** It's shown as plain text, and only http(s) links are opened.

## Connecting

The app signs in with OAuth (authorization code + PKCE, loopback redirect, dynamic client registration) and keeps tokens in the OS keychain. LaraJobs doesn't document its OAuth endpoints, so the app discovers them from the server's `.well-known` metadata. **That flow hasn't been tried against the real server.** If it fails, set `LARAJOBS_MCP_ACCESS_TOKEN` in the environment to use a token you already have, and note the error text.

## Tests

`cargo test --lib` (in `src-tauri`) covers the filters, scoring, database, OAuth helpers, MCP parsing and the whole polling loop against a local stand-in server.
