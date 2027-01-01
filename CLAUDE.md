# CLAUDE.md

Guidance for Claude Code working in this repo. Work moves between Claude Code on a PC and claude.ai
project threads, so keep everything a new session needs in the repo.

## Project

raptaboard is an FRC driver dashboard in Rust for Team 3200 (Raptacon): it started from Elastic's
features and layouts and goes past them, with WebAssembly widget plugins bound to NetworkTables
tables, Stream Deck support and pop-out tabs.
The spec is `docs/spec.md` (also a Claude Doc: https://claude.ai/artifact/ExMFgLUirHFxwjPBW5wEdb).
Read its "Goal and decisions" and "Milestones" sections before starting work. Stream Deck support
(Deck tabs, key actions, border rules, icons) has its own spec, `docs/streamdeck.md`, and the book's
chapter `book/src/guide/stream-deck.md`; it was built on the `streamdeck-support` branch and merged
into `main` on 2026-12-21 (#140), so new deck work branches from `main` like anything else.

Decisions already made (don't reopen without asking the user): egui/eframe UI; our own NT4.1 client
(the published `nt4` crate, from `tuffinmuffin/nt4-rs`); plugins are WASM components only
(wasmtime + `wit/dashboard.wit`), no dynamic libraries, no scripting tier.

Elastic is the starting point, not the limit (decided 2026-11-18): the goal is a richer dashboard
that fixes Elastic's shortcomings. raptaboard doesn't have to keep Elastic's file format: teams aren't
expected to switch back and forth, so opening Elastic layouts and saving files Elastic can read is
nice to have, kept when it's cheap, never a reason to block a feature. Layout files are Elastic-shaped
today (`crates/layout`), and that can change; if raptaboard gets its own format, an import tool
converts Elastic layouts into it (one way). raptaboard-only widget settings, widgets and behavior are
welcome. Keep Elastic's names (`.type` strings, `/Elastic/` topics) where
robot code depends on them.

Planned for 0.8.0: checklists from robot code, and tabs that robot code builds and sends. Read `docs/checklists.md` (the
decisions, the NetworkTables format, safety and build order) and `schemas/robot/` before working on them.

## Commands

```sh
cargo build --workspace
(cd plugins && cargo build --release --target wasm32-wasip2)  # first, after plugins/ changes (see below)
cargo test --workspace            # unit tests, integration tests and doctests
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p raptaboard -- crates/layout/tests/data/elastic_sample.json
cargo run -p raptaboard -- --address sim crates/layout/tests/data/elastic_sample.json  # robot sim
cargo run -p raptaboard -- --help
# The book (book/, mdBook 0.5.4; published to GitHub Pages from main by book.yml):
mdbook serve book --open
python3 scripts/check_book.py      # every chapter, link and image resolves
# The book's Field clip (ui/tests/clips.rs: the app headless against a scripted robot, saved as a GIF
# in book/src/images/; needs a GPU, ~30 s):
cargo test -p raptaboard --lib record_field_clip -- --ignored --nocapture
# The Microsoft Store listing's screenshots (media/store/; needs a GPU and robot-2027's sim running here):
cargo test -p raptaboard --lib record_store_screenshots -- --ignored --nocapture
# The book's screenshots (book/src/images/tabs, widgets, window; needs a GPU and robot-2027's sim running here).
# Retake only the pictures that changed (RAPTABOARD_SHOTS: file names or folder/name), so the others keep their
# values and good moments; review each picture before committing, and revert any that came out worse:
# For full pictures the layout needs both robots' topics, enabled in teleop: run robot-2027's main sim as the server and
# examples/dashboard-test as an NT client of it, its clock from 0 (RAPTABOARD_SIM_PORT for a port other than 5810). A widget
# saying "no value" that isn't one of the layout's missing-on-purpose ones means a topic isn't there.
# The Cameras tab's WebRTC picture also needs RAPTABOARD_H264, the installed openh264 pack's library file.
RAPTABOARD_SHOTS=x-y-graph,tabs/styles cargo test -p raptaboard --lib record_docs_screenshots -- --ignored --nocapture
# Log pointer and touch input to the terminal (input_log.rs: egui's events each frame and what the
# Field's target made of them), for odd clicks and taps:
RAPTABOARD_LOG_INPUT=1 cargo run -p raptaboard -- --address sim layouts/robot2027_sim.json
# Plugins (their own workspace, for WebAssembly; plugin-host's tests build them too):
(cd plugins && cargo build --release --target wasm32-wasip2 && cargo clippy --target wasm32-wasip2 --all-targets -- -D warnings)
# Milestone 1 CPU test (opens a window, ~40 s; keep it visible):
cargo test -p raptaboard --release --test cpu_load -- --ignored --nocapture
```

Release builds (`--release`) use full LTO and one codegen unit, strip the program, and abort on a
panic rather than unwinding (`panic = "abort"`, from 0.6.0: no unwinding tables; plugins don't need
unwinding, as wasmtime stops a misbehaving plugin with a trap of its own). Sizes measured with that change alone (0.6.0 is 33.9 MiB on Windows with its features):
Windows `raptaboard.exe` 31.9 MiB (42.8 with unwinding), the macOS universal binary 55.5 MiB (63.3; Apple Silicon only from 0.8.0, 32.2 MiB where universal was 72.1),
Linux 38.1 MiB (42.3). Plugin support (wasmtime and its Cranelift compiler) is about a third of the
code, and fonts, the field image and the license texts about 4 MB; about 3 minutes to build. Debug
info goes to a file beside it
(`raptaboard.dSYM` on macOS, `.pdb` on Windows, `.dwp` on Linux) for decoding crash dumps; keep it with
each build handed out. Day-to-day work uses debug builds, which the release profile doesn't touch.

Windows builds link Microsoft's C runtime statically (`.cargo/config.toml`, `+crt-static`, from 0.6.0):
`VCRUNTIME140.dll` is only on computers with the Visual C++ Redistributable, and without it raptaboard
didn't start. `scripts/windows_dlls.py` stops the packaging if a Windows program needs a DLL that doesn't come with
Windows (its list is there; it runs on any system). When raptaboard itself can't start (graphics, a panic before the
first frame, options it doesn't know), `startup_error.rs` shows a message box, as a Windows release has no console.

Release packages (`scripts/package.py`, files in `packaging/`): Windows gets a portable zip (with its
own `.raptaboard/` settings folder) and a per-user Inno Setup installer (`packaging/windows/raptaboard.iss`;
no admin, `%LOCALAPPDATA%\Programs\raptaboard`); macOS a zipped `raptaboard.app` (Apple Silicon only; ad-hoc
signed only); Linux a `.tar.gz` with `install.sh` (per-user, `~/.local`). Each has README.txt (the user's
first steps), CHANGELOG.md, the licenses and `THIRD-PARTY-LICENSES.txt` (copied from `licenses/THIRD_PARTY_LICENSES.txt`, the
About window's list), plus a `-debug` archive. Nothing is code-signed yet (decided 2026-11-22), except through the Microsoft Store: with `--msix`
(the Release workflow's Windows job) `package.py` also makes an unsigned MSIX for the Store, which signs it
(`packaging/windows/msix/`: the manifest, and `store.json` with the identity from Partner Center), in
`dist-store/` and its own `store-msix` artifact, never on the GitHub release; it holds the same `raptaboard.exe`
as the other Windows packages, and not `raptaboard-cli.exe` (decided 2026-11-23: Partner Center refused 0.3.0's
second, hidden application as a "headless app" needing a waiver; an execution alias on the main application
worked in testing, but the Store package stays as simple as 0.2.1's; Store users get the CLI from GitHub). Each version tag sends its `.msix` to the Store (`.github/workflows/store.yml`, with "What's new" from `scripts/store_notes.py`), once the setup in `book/src/dev/releasing.md` is done.
`PRIVACY.md` is the privacy policy the Store listing links to (its GitHub URL on `main`, from the release after 0.2.1;
0.2.1's listing had the text pasted in), built into the About window's Privacy page
(`credits::PRIVACY`, drawn from its Markdown by `credits::policy_blocks`) (raptaboard collects nothing, connects only to the
NetworkTables server chosen, the cameras it lists and, when asked, the content sources, and stores only its settings, saved layouts,
imported images, content packs and checklist runs): update it, and its date, in the same PR as anything that makes raptaboard
connect somewhere new or store something new.

Content packs (`docs/spec.md` "Content packs"): sounds and widget plugins, downloaded only when the user chooses,
from `tuffinmuffin/raptaboard-content` (its signed `catalog.json`, its own repo and release process: tag `vN` there)
or sources the user adds. `content.rs` (its tests in `content/tests.rs`) is the catalog, signature (`OFFICIAL_KEYS`, raptaboard-content's
`catalog-key.pub`), checksums, the store in `~/.raptaboard/content/` and the download thread (`Content`; tests use
`Content::with_fetch` and `content::tests::Web`, never the network; the one real-network test is ignored);
`packs_cli.rs` is `raptaboard packs list|install|update|remove|sources` (docs/spec.md "Command line");
`ui/content_window.rs` the Content window (⚙ Settings → Content packs…) and the list offered on the first start and
after an upgrade (`content::State`: `last_version`, `offer_pending`, `shown`). `upgrade.rs` holds the one-time tasks
for a new version's first start: add any migration there. The background check (`content_check_minutes`, hourly by
default, only while the robot isn't enabled: `content::CheckTimer`) feeds `Content::news`, the bar's dismissible
"📦 Content: …" notice (`content_notice`). A pack holds sections
(`[[sound]]`, `[[image]]`, `[[field]]`, `[[plugin]]`, `[[layout]]`, `[[decoder]]`; sounds, plugins, fields and decoders are used so far; a `[[field]]` is a WPILib field JSON with its image beside it, `fields::use_packs`, and one from a newer season becomes the default field, `fields::newest`; `[[download]]` is a file that comes from its maker's server, such as Cisco's H.264 decoder: a `[[plugin]]` is its `.wasm` with its manifest beside it,
`alerts.toml` for `alerts.wasm`, the catalog giving its name and permissions, `content::PackPlugin`). A pack's sound may be new or use a
built-in name to replace it, the newest install winning (`sound::SoundLayers`, `installed_at`); a setting picks
`fire 1`, `pack:<id>/fire 1` or `builtin:fire 1` (`sound::SoundRef`), from the shared sound picker
(`widgets/shared/sound_pick.rs`, Driver Station and Alerts; `sound::sound_choices`). That's how the IT Crowd clips (the
`fan-clips` pack, not built in since 2026-11-23) come back. The signing key's private half is the content repo's
`CONTENT_SIGNING_KEY` secret, with a copy kept outside the repos by the user.

The icon is
`media/icon/raptaboard.svg` (Raptacon's raptor mark from its brand kit in a rust-red gear); `cargo run -p raptaboard --example make_icons` remakes the `.ico`,
`.icns` and `.png`, and `build.rs` puts the `.ico` into the Windows program. To release: bump
`version` in the workspace `Cargo.toml`, add its `## x.y.z` section to `CHANGELOG.md` (short: what's
in it, not every PR), merge, then push a tag `vx.y.z` on `main`; `.github/workflows/release.yml` builds
the packages and publishes the GitHub Release (a tag with a suffix, `vx.y.z-rc.1`, publishes a prerelease
instead, for trying the process; delete it afterwards with `gh release delete vx.y.z-rc.1 --cleanup-tag`) (it also builds them, without publishing, on every push to
`main`, kept as workflow artifacts for 14 days so the newest `main` can be tried, and on PRs that change packaging files;
`CHANGELOG.md` isn't one, so ordinary PRs stay quick).

CI (`.github/workflows/ci.yml`) runs fmt, clippy with `-D warnings` and tests on Linux, Windows and
macOS. Run the same locally before pushing. The tests run once more if one fails
(`scripts/retry_tests.sh`), with a warning on the run naming it: look at those, as they're flaky tests to fix.
GitHub often has no Mac free and cancels the job after 15 minutes (its own limit, no setting for it): `retry-mac.yml` runs
such CI and Release runs again by itself, up to ten tries, never after a real failure. Pushes to `main` skip the Mac tests unless
their build cache needs saving; both decisions are in `scripts/mac_runners.py`. CI's `coverage` job (cargo-llvm-cov, as in nt4-rs) posts a
coverage report on each PR, compared with the base branch, via `scripts/coverage_summary.py`
(one comment, edited each push; its first line links the commit measured and gives the time).
Locally: `cargo llvm-cov --workspace --ignore-filename-regex '(tests|examples|benches)/' --html`.

Logs and crash reports (`docs/spec.md`, milestone 6): use `run_log::note` for anything worth knowing after a problem, never `eprintln!` in the
window's code, and nothing typed by people in checklists (a line in the log can end up in a public issue). The bar's messages
(`DashboardApp::status`) are logged by themselves (`ui/run_notes.rs`), so keep names out of those too. `run_log.rs` keeps the log and
notices runs that were cut short, `crash.rs` writes and reads crash files, `problem_report.rs` makes the zip, `ui/report_window.rs` has the
notice and the window. Any new way for the program to exit must call `run_log::end`, or the next start says it didn't close normally.
Tests have no log. `RAPTABOARD_CRASH=1` makes raptaboard crash on purpose.

## Layout

`docs/code-map.md` says how each part works, file by file. Read its part for whatever you're changing before you
start, and update it in the same PR; add here only what every session needs.

| Where | What |
| --- | --- |
| `crates/app/src/ui/` | The window: `DashboardApp`, its state in `state.rs`, each file adding its own `impl` block. Tests in `ui/tests/` |
| `crates/app/src/widgets/` | The grid's widgets: `builtin/` (a file each, listed in `TYPES`), `group.rs`, `list_layout.rs`, helpers in `shared/` |
| `crates/app/src/types/` | The robot's data types: topics in, typed data and rules out. No egui, no setting keys |
| `crates/app/src/deck/` | Stream Deck keys in the app, with `ui/deck_*.rs`. The USB side is `crates/deck` |
| `crates/app/src/plugins/` | Plugins in the app. The runtime is `crates/plugin-host`, the test harness `crates/plugin-test` |
| `crates/app/src/checklist_*.rs`, `robot_check.rs` | Checklists (`docs/checklists.md`), with `types/checklist_*.rs`, `types/from_robot.rs` and `ui/checklist_*.rs` |
| `crates/app/src/nt.rs`, `binding.rs`, `sampling.rs`, `traces.rs` | The connection, and where a widget's value comes from |
| `crates/app/src/grid.rs`, `tabs.rs`, `edit.rs`, `layout_file.rs` | Rules for the grid, tabs, undo, and opening and saving |
| `crates/layout` | The layout file's model. Unknown fields are kept in `extra` |
| `wit/dashboard.wit`, `plugins/` | The plugin interface, and the SDK and test plugins (a workspace of their own) |
| `layouts/robot2027_sim.json` | The layout for trying things against the robot-2027 sim |

What's easy to break without knowing it:

- NetworkTables is the `nt4` crate: fix protocol bugs upstream in `nt4-rs`, not here.
- `ui/` never names a widget type: it only talks to the `WidgetType` trait.
- Save files with `whole_file::write`, so none is left half written.
- A new setting needs a line in `widgets/setting_kinds.rs` and in `docs/spec.md` "raptaboard widget settings".
- A tab can be drawn scaled: turn a position read straight from the pointer into the grid's points with
  `GridState::in_grid` (`pointer::in_layer` in a widget), and test at another scale (`ui/tests/scale.rs`).
- For a new widget, read "When the window redraws" in `book/src/dev/widget-tutorial.md` and test its redraw rate alone on
  a tab. A new built-in clip or image needs a `MEDIA` entry in `credits.rs`; after a dependency change, rerun
  `scripts/crate_licenses.py`.
- Use the names in `widgets/shared/colors.rs` instead of a color's numbers.
- Motors on a checklist run only from a controller button, which robot code reads: raptaboard must never start one. A
  sensor's pass or fail is the robot's too. Robot code's items in the bars are never buttons.
- What needs the open tab's widgets goes inside `with_page`, which adds a robot's page as a tab for that long. Anything
  that hides a page has to make `page_shown` false, as robot code stops its motors by it.
- `robot2027_sim.json` has widgets for things that don't exist, on purpose ("Never published" and others): the code map
  lists what to keep when editing it. Keep its Overview tab last.
- Bump `wit/dashboard.wit`'s version and `HOST_API` in plugin-host together.
- Build `plugins/` before `cargo test` after changing anything in it (CI does), or plugin tests can fail on their first
  run's time limits.

## Conventions

- Rust 2024 edition, MSRV in the workspace `Cargo.toml`. `unsafe` is forbidden workspace-wide.
- Readers include students new to programming: every public item gets a doc comment in plain
  language with units, and a short doctest where a student would call it.
- Mark tests written by Claude with a `// Tests written by Claude.` comment.
- Settings dialog rows name their control by the row's label, for screen readers and tests:
  `let name = ui.label("…").id;` then `.labelled_by(name)` on the control (a ComboBox's
  `.response`), or `props::name_control` for one of several controls in a row. The `props` row
  helpers do it; `settings::tests::every_settings_dialog_names_its_controls` checks every dialog.
- Symbols in button and label text: raptaboard's own fonts (egui's Ubuntu and Hack, and `media/fonts/`)
  have few; the rest (⚙, ⊞, 🔔, ✕) come from the computer's fonts on demand (eframe's system font
  provider), and a computer without them shows an empty box (✕ did on the user's machine,
  2026-12-17). Close and remove buttons use `×`, which raptaboard's fonts have
  (`choice_table::tests::the_remove_button_is_in_raptaboards_own_fonts`); prefer such characters or
  drawn shapes for anything new.
- NetworkTables is client/server: in code and comments say "server" for the NT side (the robot is
  only the default server; it can be the sim or another host), and keep "robot" for robot code itself.
- Match Elastic names exactly where robot code depends on them (`.type` strings, `/Elastic/` topics,
  layout keys).
- egui 0.37 API: implement `eframe::App::ui(&mut self, ui, frame)`; panels are `egui::Panel::top(..)`
  and `CentralPanel::default().show(ui, ..)`. Older examples online use `update` and
  `TopBottomPanel`.

## Git

- Work on a branch and open a PR into `main`; don't push to `main` directly.
- Keep `docs/spec.md`, `docs/code-map.md` and this file up to date when a decision, milestone or the code's
  layout changes, so the next session (PC or web) can pick up from the repo alone.
