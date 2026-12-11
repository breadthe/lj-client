# LJ Client manual

[← Back to the README](README.md)

> LJ Client is **unofficial**: not affiliated with, endorsed by or sanctioned by LaraJobs. Use it for your own **personal, non-commercial** job search only, as the [LaraJobs terms](https://larajobs.com/terms-of-service) require.

The screenshots were taken on macOS and show made-up companies and jobs. Windows and Linux look much the same.

- [Getting started](#getting-started)
- [Search profiles](#search-profiles)
- [Jobs](#jobs)
- [Pipeline](#pipeline)
- [Settings](#settings)
- [Tray and notifications](#tray-and-notifications)
- [The hourly allowance](#the-hourly-allowance)
- [Where your data is](#where-your-data-is)
- [Troubleshooting](#troubleshooting)

## Getting started

[Install the app](README.md#install). You need a free LaraJobs account with a verified email.

### Opening it the first time

None of the downloads are code-signed, so your system can't tell who made them and warns you. This is expected. Only go on if you downloaded the file from [this project's releases page](https://github.com/breadthe/lj-client/releases); if you'd rather not, you can [build it yourself](README.md#run-it-from-source).

#### macOS

Drag **LJ Client** to Applications and open it. macOS says it was not opened:

<img src="docs/screenshots/macos-not-opened.png" alt="macOS dialog: LJ Client Not Opened, with Move to Trash and Done buttons" width="360">

1. Click **Done**, not Move to Trash.
2. Open **System Settings → Privacy & Security** and scroll down to **Security**.
3. Next to the line saying "LJ Client" was blocked, click **Open Anyway**. The button is only there for about an hour after you tried to open the app; if it's gone, open the app again.
4. Confirm with **Open Anyway** and your password or Touch ID.

Or, instead of those steps, remove the download flag in Terminal and open the app as usual:

```bash
xattr -dr com.apple.quarantine "/Applications/LJ Client.app"
```

You do this once. A new version you download needs it again.

#### Windows

Your browser may hold the download back as not commonly downloaded: choose to keep it. When you run the installer and see **Windows protected your PC**, click **More info**, then **Run anyway**.

#### Linux

There's no warning to get past. An AppImage only needs to be made runnable (`chmod +x`).

### First run

On the first run nothing is connected and there are no searches yet.

![First run](docs/screenshots/first-run.jpg)

### 1. Connect your account

Open **Settings** (or click **Connect your account**) and press **Connect to LaraJobs**. Your browser opens; sign in and approve access, then come back to the app. It waits up to 5 minutes.

![Connecting your LaraJobs account](docs/screenshots/connect.jpg)

The sign-in is stored in your system's keychain, not in the app's database. Your system may ask you to let LJ Client use it. **Disconnect**, on the same card, removes it.

### 2. Make a search profile

Open **Search profiles** and press **New profile**. The first check of a profile records what's open now, without notifying you. After that you hear about what's new.

### 3. Set your rules

In **Settings**, say what you like and what to hide, then press **Save settings**. Your jobs are scored again straight away.

## Search profiles

A profile is a saved search that the app checks on a timer.

![Search profiles](docs/screenshots/profiles.jpg)

Each card shows what the profile looks for, when it was last checked and how many jobs were new.

- **Check now** checks just this profile.
- **Pause** / **Resume** stops or restarts its timed checks.
- **Edit** changes it. Changing the search itself starts it over with a silent first check.
- **Delete** asks you to click twice. Jobs it already found stay.

### The form

![New profile form](docs/screenshots/profile-form.jpg)

![New profile form, continued](docs/screenshots/profile-form-bottom.jpg)

| Field | Meaning |
| --- | --- |
| Name | Shown on the card and in notifications. Required. |
| Keywords | Up to 10 words, matched by LaraJobs against title, company, location and so on. |
| Workplace, Seniority, Employment | A job matches **any** of the ones you pick. |
| Skills, Focus | A job must have **all** of the ones you pick, so pick few. Focus is assigned by LaraJobs' AI. |
| Country | A two-letter code such as `DE`, or empty for anywhere. |
| Pay, at least | Annual, in USD. This leaves out every job that doesn't state its pay. |
| Posted within | Ignores older postings. |
| Check this profile | Off means paused. |
| Notify me about new matches | Optionally only for jobs scoring at least the number you give. |

## Jobs

Everything your profiles have found, best match first.

![Jobs](docs/screenshots/jobs.jpg)

Along the top you can search title or company, pick a profile, filter by status and sort by best match or newest.

On each job:

- The **number** is its [score](#the-score). Darker means a better match. Click it to see where the points came from.
- A **dot** after the title means it's still New. The count beside **Jobs** in the sidebar is how many are.
- The **title** opens the posting in your browser. **Apply** opens the application link.
- The **status** menu moves it along: New, Seen, Saved, Applied, Interview, Offer, Rejected or Hidden. Hidden and Rejected jobs leave the default list; pick them in the status filter to see them again.
- Once you've acted on a job, it says how long ago, such as "applied 12 days ago".
- Red text warns that it expires within a week, or that your follow-up is due.

### Reposts

Postings with the same company and title show as one job, with **+1 more posting** under it. Open that to see each one, with its own location, status and notes. If you've saved or applied to one of them, that's the one on show.

**Hide all** on the job takes the one on show and its untouched reposts; others you've saved or applied to stay. **Save** and **Apply** act only on the posting you press them on, and so does **Hide** on one in the opened list. Two real openings can share a title, so check before hiding them all.

Grouping is only for this list: the Pipeline, the new-job count, notifications and the tray menu count each posting.

### Getting through new jobs

- **Save** and **Hide** on a job do it in one click. Saved jobs also appear in the Pipeline.
- **Mark all as seen** turns every New job in the current list into Seen. Seen jobs stay in the list without the dot, and leave the count.
- **Hide company** adds the employer to **Hide these companies** in Settings. Jobs you've already saved or applied to stay. That list matches parts of names, so hiding a short name can also hide longer ones that contain it.

After hiding or marking jobs, press **Undo** at the bottom of the window to take it back.

The keyboard works too, on the Jobs page:

| Key | What it does |
| --- | --- |
| `j` / `k` | select the next / previous job |
| `s` | save the selected job, or unsave it |
| `h` | hide the selected job |
| `o` | open its posting in your browser |

LaraJobs doesn't confirm that an employer is still hiring, so check the posting before you apply. The app only shows what LaraJobs sends, which doesn't include the full job description.

### Notes and follow-ups

Press **Notes** on a job.

![Notes and follow-up date](docs/screenshots/job-notes.jpg)

Notes are saved when you click elsewhere. Set a follow-up date to be reminded in the Pipeline. Below are the dates you changed the job's status, its source, when you first saw it and which profiles matched it. Status changes made before version 1.1 have no dates.

## Pipeline

The jobs you've acted on, in columns: Saved, Applied, Interview, Offer and Rejected. Scroll sideways to reach the columns that don't fit.

![Pipeline](docs/screenshots/pipeline.jpg)

**Follow-ups due** at the top lists jobs whose follow-up date is today or earlier, except those at Offer or Rejected. Change a job's status to move it to another column.

## Settings

On macOS, press `⌘ ,` or choose **LJ Client > Settings…** from the menu bar.

### Checking for jobs

![Settings: account and checking](docs/screenshots/settings.jpg)

- **Check on a timer** while the app runs, including when its window is closed.
- **Every** 15 minutes up to 4 hours.
- **Leave N calls an hour** unused by the timer, for your other LaraJobs tools.
- **Desktop notifications** on or off, for all profiles.

### Your rules

These apply on top of every profile's search. They never hide a job you've saved or applied to.

![Settings: preferences](docs/screenshots/settings-rules.jpg)

![Settings: blocklists, appearance and about](docs/screenshots/settings-about.jpg)

Rules that **hide** jobs:

| Rule | Hides |
| --- | --- |
| Hide these companies | Companies whose name contains any line. |
| Hide titles containing | Jobs whose title or company contains any line. Parts of words count: `intern` also hides "internal". |
| Hide jobs only in these countries | Jobs where every location is in your list. Worldwide remote jobs are never hidden this way. |
| Hide jobs open to more than N countries | Postings that list dozens of eligible remote countries. |

Press **Save settings** to apply changes.

### Startup and appearance

These apply at once.

**Start LJ Client in the tray when I sign in to my computer** is off unless you turn it on. The app then starts without its window; open it from the tray. If you move the app afterwards, turn this off and on again.

**Appearance** matches your computer, or is always light or dark.

### The score

Preferences give each job 0 to 100 points. The score sorts the list and decides which new jobs are worth a notification.

| Points | When |
| --- | --- |
| up to 40 | preferred skills the job lists (full marks at 4 matches, or all of yours if you picked fewer) |
| up to 15 | preferred focus |
| 30 | the job is in a preferred country, or is worldwide remote |
| 10 | preferred seniority |
| 15 | the job's top pay reaches your salary floor |
| 10 | you prefer remote and it's remote or worldwide |
| 10 | a company you like |
| 10 or 5 | listed in the last 24 hours, or the last 3 days |

The total is capped at 100. Click a job's score to see which of these it got.

## Tray and notifications

Closing the window **doesn't quit** the app: it stays in the tray (the menu bar on macOS) and keeps checking.

![Tray icon with the number of new jobs](docs/screenshots/tray-icon.jpg)

On macOS the number of new jobs appears beside the icon. Windows and some Linux desktops don't show it.

![Tray menu](docs/screenshots/tray-menu.jpg)

The menu opens the window, lists the five best new jobs (click one to open its posting), says when it last checked, and has **Poll now** and **Quit**.

When a profile finds new matches you get one notification with the count and the best job. Starting the app while it's already running just brings its window back.

## The hourly allowance

LaraJobs allows **30 calls an hour per account**, shared by every app and tool you've connected, AI assistants included.

- Checking a profile costs one call, or a few when many jobs are new.
- The sidebar shows the calls **this app** made in the last hour.
- Timed checks stop short of your reserve. **Check now** may use it.
- If LaraJobs says to slow down, the app pauses for as long as it asks.

Fewer profiles or a longer interval use less. Four profiles every 15 minutes is already 16 calls an hour.

## Where your data is

Jobs, notes, profiles and settings are in one SQLite file, `larajobs.db`, on your computer:

| System | Folder |
| --- | --- |
| Windows | `%APPDATA%\io.github.breadthe.lj-client\` |
| macOS | `~/Library/Application Support/io.github.breadthe.lj-client/` |
| Linux | `~/.local/share/io.github.breadthe.lj-client/` |

To back it up, quit the app and copy the folder. The app sends nothing anywhere except to LaraJobs.

Jobs you never touched are removed a day after they expire. Jobs you saved or tracked are kept.

To remove everything: turn off **Startup** and **Disconnect** in Settings, quit from the tray, uninstall, then delete the folder above.

## Troubleshooting

| Problem | What to try |
| --- | --- |
| "Not connected" after it worked before | Connect again in Settings. |
| Sign-in fails or times out | Finish in the browser within 5 minutes. Check that nothing blocks connections to `127.0.0.1`, which is how the browser hands the sign-in back. |
| Keychain error on Linux | Install and unlock GNOME Keyring or KWallet. |
| No tray icon on Linux | On GNOME, install the AppIndicator extension. Starting the app again shows the window. |
| Blank window on Linux | Start it with `WEBKIT_DISABLE_DMABUF_RENDERER=1`. |
| No notifications | Check that they're on in Settings, on the profile and in your system's settings. A profile's first check never notifies. |
| A job is missing | It may be hidden by one of your rules, or by the status filter. |
| Polling is paused | LaraJobs asked the app to wait, or your reserve is reached. It resumes by itself. |

Still stuck? [Open an issue](https://github.com/breadthe/lj-client/issues). Don't paste access tokens.
