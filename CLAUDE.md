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

Planned for 0.8.0: checkout checklists from robot code, and tabs that robot code builds and sends. Read `docs/checklists.md` (the
decisions, the NetworkTables format, safety and build order) and `schemas/checkout/` before working on them.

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
Windows `raptaboard.exe` 31.9 MiB (42.8 with unwinding), the macOS universal binary 55.5 MiB (63.3),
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
no admin, `%LOCALAPPDATA%\Programs\raptaboard`); macOS a zipped universal `raptaboard.app` (ad-hoc
signed only); Linux a `.tar.gz` with `install.sh` (per-user, `~/.local`). Each has README.txt (the user's
first steps), CHANGELOG.md, the licenses and `THIRD-PARTY-LICENSES.txt` (copied from `licenses/THIRD_PARTY_LICENSES.txt`, the
About window's list), plus a `-debug` archive. Nothing is code-signed yet (decided 2026-11-22), except through the Microsoft Store: with `--msix`
(the Release workflow's Windows job) `package.py` also makes an unsigned MSIX for the Store, which signs it
(`packaging/windows/msix/`: the manifest, and `store.json` with the identity from Partner Center), in
`dist-store/` and its own `store-msix` artifact, never on the GitHub release; it holds the same `raptaboard.exe`
as the other Windows packages, and not `raptaboard-cli.exe` (decided 2026-11-23: Partner Center refused 0.3.0's
second, hidden application as a "headless app" needing a waiver; an execution alias on the main application
worked in testing, but the Store package stays as simple as 0.2.1's; Store users get the CLI from GitHub). Each release's `.msix` is uploaded in Partner Center by hand for now.
`PRIVACY.md` is the privacy policy the Store listing links to (its GitHub URL on `main`, from the release after 0.2.1;
0.2.1's listing had the text pasted in), built into the About window's Privacy page
(`credits::PRIVACY`, drawn from its Markdown by `credits::policy_blocks`) (raptaboard collects nothing, connects only to the
NetworkTables server chosen, the cameras it lists and, when asked, the content sources, and stores only its settings, saved layouts,
imported images, content packs and checklist runs): update it, and its date, in the same PR as anything that makes raptaboard
connect somewhere new or store something new.

Content packs (`docs/spec.md` "Content packs"): sounds and widget plugins, downloaded only when the user chooses,
from `tuffinmuffin/raptaboard-content` (its signed `catalog.json`, its own repo and release process: tag `vN` there)
or sources the user adds. `content.rs` is the catalog, signature (`OFFICIAL_KEYS`, raptaboard-content's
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

- NetworkTables: the `nt4` crate from crates.io (`nt4::Client`, typed subscribers, `nt4::proto` for
  ports and URLs). Fix protocol bugs upstream in `nt4-rs`, not here.
- `crates/layout`: Elastic v1 model. Unknown fields go in `extra` maps so files round-trip.
  `ElasticLayout::sanitize` fixes values the app can't show (run on every opened file) and leaves
  valid layouts unchanged (`tests/sanitize.rs`).
- `crates/plugin-host`: manifest parsing and matching (`plugin.toml`: a table plugin's `type`/`path`/`has`, or a
  topic plugin's `topic_types`); `path` has topic path helpers (`.type` tables); `runtime.rs` runs plugins with
  wasmtime (`Runtime` compiles and keeps the clock behind the time limits, `Plugin` one compiled folder,
  `Instance` one widget: `subscriptions`, `update`, `render`, `tab_mark`, `on_input`, answering the plugin through
  a `Host`; a trap, a panic, running past `Limits::call_ms` or `memory_bytes` stops it for good, as `Stopped`;
  WASI with no network or environment and no files but the plugin's own folder, read-only at `/pack` (small saved
  values go through `storage-*` to `store.rs`, a folder per plugin the `Host` names), stdout to the
  log; `Instance::usage` its call times and memory; `Limits::for_manifest`: 100 ms a call, 3 s for the first render
  (loading), 64 MiB, unless plugin.toml's `[limits]` asks for more: `memory_mb` at most 512, `call_ms` at most 1000); `dev.rs` builds a plugins workspace
  (`repo_plugins()`: `plugins/`, once per test run). `tests/runtime.rs` runs them. `docs/spec.md` "Plugin system"
  has the plan (the example-widgets pack and Doom are done; next custom graphs, a 3D robot viewer, a log viewer).
- `crates/plugin-test`: `raptaboard-plugin-test`, the harness for testing a plugin with `cargo test`: `Harness::build`
  builds the plugin crate for wasm32-wasip2 (into `target/raptaboard-plugin-test/`, as the running `cargo test` may hold
  its own target folder) and runs it in `plugin-host`'s runtime with the real limits; a test sets values, properties,
  size, connection, theme and time, clicks regions by label, and reads what was drawn (`Drawn`: texts, regions,
  summary, redraw), the tab mark, sounds, published values and log lines. Its `dark_theme`/`light_theme` are checked
  against the app's (`plugins/convert.rs`); `measure_text` is an estimate. The `plugins/` workspace dev-depends on it
  (native only); its `Cargo.lock` pins the same versions as this one's.
- `crates/deck`: `raptaboard-deck`, Stream Deck support (`docs/streamdeck.md`). `thread.rs` is the deck thread (`Deck`: `start`, `show` the whole deck's picture, `events`, `status`,
  `set_brightness`; it finds the deck twice a second, notices unplugs by read error or USB's list, sends only keys
  that changed, leaves the splash (`set_goodbye`) or clears the keys when dropped, and on Ctrl+C through `quit.rs` in the app, and leaves the deck alone while Elgato's app runs). USB is behind
  `device.rs`'s `Usb` and `Device` traits: `hid.rs` is the real one (`HidUsb`, over `elgato-streamdeck` and `hidapi`;
  Linux builds need `libudev-dev`; Elgato's app found with `sysinfo` and `is_elgato_app`), and `thread.rs`'s tests use a
  fake, so the thread is tested in CI without a deck (`Timing` made short there). `lib.rs` has `Grid` (a model's keys)
  and `tiles` (the deck's picture cut into keys); `fake.rs` is the pretend deck (feature `fake`), for the thread's
  tests and the app's; `list.rs` lists the decks for `raptaboard-cli deck` (`cli::run_deck`, F6).
  The deck's brightness is the settings file's `deck_brightness` (⚙ Settings' slider, F5); Linux
  packages carry `packaging/linux/40-streamdeck.rules`, which `install.sh` offers with sudo (F4).
  `hid::tests::a_real_deck_takes_pictures_and_reads` is ignored: run it
  with a deck plugged in. Examples for a real deck: `probe` (times key pictures, shows presses) and `watch` (the deck
  thread's events while unplugging), `cargo run -p raptaboard-deck --release --example probe`; quit Elgato's app first.
  In the app (`deck/mod.rs` lists the modules): `deck/model.rs` (Deck tabs' models, `DeckModel`/`MODELS`, and `keep_on_deck`,
  which keeps edits on the keys or in the parking area past them (`parking`, `PARK_KEYS`; widgets parked
  there are off the deck); a Deck tab is a `Tab` with a `"deck": {"model": …}` object, `Tab::new_deck`,
  `deck_model`; `TabAction::NewDeck`/`SetDeckModel`; the grid view sizes `room` to the deck and draws its keys,
  `ui/tests/deck_tabs.rs`), `deck/keys.rs` (`KeyRenderer`: a Deck tab drawn for the keys on an egui context of its
  own, scaled to the keys' pixels, on the CPU), `ui/deck_out.rs` (the deck thread, `start_deck` from `main.rs`; the
  active Deck tab drawn for it each frame, at most 30 a second, sent when changed, its topics subscribed;
  `ui/tests/deck_keys.rs` runs it on the fake deck, presses included), `deck/action.rs` (keys' press actions,
  `KeyAction`, saved as a widget's `deck_action`; an Enum Toggle's or Enum Dropdown's key steps to its
  next name by default, C7, `Kind::CycleEnum`/`enum_step`, with "Fill from the enum" for a Cycle and
  "Radio keys from its names…" in its key's menu; a key's long press, C6, `deck_long_action` held
  `deck_hold_ms`, fired by `ui/deck_out.rs` `fire_holds` with a ring filling, `keys::draw_hold`; the tint, lit frame, missed outline and ring drawn by `keys::decorate` on the deck and the screen alike; on the screen's Deck tab a
  right-click is the long press at once, `long_press_key`, as a Mac touchscreen sends a long touch as one; Radio keys lit by `deck/keys.rs` `is_lit`, and a press whose
  value is replaced within 500 ms outlined, `ui/deck_out.rs` `check_presses`, on the deck and the screen; the
  tab bar's ⊞ green on the deck's tab; locked, clicking a key on the screen's Deck tab presses it,
  `grid_view.rs` `screen_key_input`, `deck_out.rs` `KeySource`, and the keys area is black with `keys::key_visuals`; written by `ui/deck_out.rs`, set in `ui/deck_settings.rs`, the settings
  dialog's "Deck key" page on Deck tabs), `widgets/shared/border.rs` (D: border rules, `border_rules`/`border_default`, drawn by `card::show` everywhere (and `card::draw` with only a painter; a List Layout child's round its row, `list_layout::draw_with`), inside a Radio key's lit frame, a "Border" section in every widget's settings; D4: the same engine's `RuleSet`s for the background, `background_rules`, and pictures' tint, `tint_rules`, lent to the drawing by `card::show` as `card::RuleColors`, "Background rules" and "Picture tint rules" sections, the latter for `WidgetType::tints_pictures`), `widgets/shared/card.rs`'s `title_place` (B5: the title's bar, inside or hidden, shown once locked; `card::set_editing` from the grid view keeps the bar while unlocked, unless the settings dialog's "Preview" is on: `DashboardApp::looks_locked`), `deck/radio.rs` with `ui/radio_wizard.rs` (C8: a Deck tab key's "New radio group…" makes one Label per choice with its Radio action, in a Group unless unticked; "Edit radio group…" on a Radio key or its Group opens it again on them, `radio::existing`; `deck/tint.rs`: a Radio group's tint, one per topic in the Deck tab's `"deck"` object, a key opting out with `deck_tint`), Groups on Deck tabs are on keys (`group::KEYS`, kept by `deck::model::fit_key_groups`: a key an inner cell, no title; on the deck only their widgets are drawn, `deck::keys::KeyWidget`/`key_widgets`, and pressed), `deck/choice.rs` (which Deck tab the deck shows: `DeckChoice`, the layout's top-level `"stream_deck"` object, and a
  robot's request by name or number on `/raptaboard/Deck/SelectedTab`) with `ui/deck_select.rs` (the top bar's
  `Deck:` dropdown and "Follow robot", publishing the choice and reading the robot's, `sync_deck_selection` from
  `deck_tick`), `deck/splash.rs` (B6: the splash, raptaboard's icon with its
  gear turning for 2 s when a deck is found, then a circle from the middle dissolving into the Deck tab, staying
  with no Deck tab picked; and while disconnected, a red circle and X fading in and out over the dimmed keys; shown
  by `ui/deck_out.rs`, `DeckOut::splash_for`), a tab plugin on the deck (G1, G2: an empty Deck tab with its tab name: `ui/deck_out.rs` `plugin_picture` and `press_plugin`, `KeyRenderer::draw_plugin`; its keys go to the plugin as "Deck 5x3 key 7", the SDK's `deck_key`), a plugin widget's keys (G5: `Kind::Plugin`, `press_plugin_widget`, counted from its own top left; `deck::model::tell_plugins_their_keys` keeps its `deck_keys` setting; one copy for the window and the deck, `plugins::share_workers`), `deck/raster.rs` draws egui's tessellated output on the CPU (the renderer chosen for
  keys, so it runs off the UI thread and is testable without a GPU). `examples/deck_render.rs` draws real widgets
  on a 5×3 deck on the CPU and the GPU, compares and times them, and shows them on a deck if one is plugged in
  (`cargo run -p raptaboard --release --example deck_render`; needs a GPU). `examples/deck_press.rs` times key
  presses reaching an in-process NT server through `NtConnection::write` (`-- --auto` needs no deck).
- Plugin sandbox (`raptaboard plugin dev <folder>`, `cli::PluginCommand`): `sandbox.rs` (no egui) runs an `nt4::Server`
  of its own on 127.0.0.1 (a free port) serving the topic or table the plugin's widget is bound to (`/Sandbox/value`,
  or `/Sandbox/<type>` with its `.type`), with the plugin's sample values (`[sandbox]` in `plugin.toml`,
  `plugin_host::SandboxValues`) and any added; `ui/sandbox_panel.rs` is its side panel (`DashboardApp::open_sandbox`:
  size presets, theme, the Connected switch (the address pointed at a closed port), locked, and the values to edit,
  add and remove; and the plugin's overlay: its regions outlined (`plugins::set_outline_regions`), each kind of call's
  time and its memory against the limits (`runtime::Instance::usage`, kept by the worker), its log, why it stopped,
  Restart; `plugins::dev_view`). `main.rs` starts it with nowhere to save settings and no content packs. With `--address`, no
  server: the widget is bound to `--topic`. `ui/tests/sandbox.rs` runs it with `topic-test` and `table-test`.
- Checkout checklists (`docs/checklists.md` has the plan, the format and the build order): `types/checkout.rs` (no egui) reads
  what robot code publishes on `/Checkout/` (`Checkout::update`, parsed again only when a text changes), lays lists inside
  lists out as `rows`, and has the `Board` the screen draws (the lists and the run); `ui/checkout_window.rs` opens it in a window of its own (`raptaboard window` with
  `Showing::checklists` set; `open_checklists`, `move_checklists`, and the window's own frame, `show_checklist_window`), or in
  the grid's place if set so or no window can open; `ui/checkout_view.rs` is the screen itself (`Checklists`:
  `show`'s menu, start, run and results pages and the pop-ups; `take_keys` keeps Space and Enter from pressing buttons
  and feeds the on-screen keys' boxes; `ready` is when a tap counts), its top-bar button and the notice for an offered
  list. raptaboard keeps the run, so it goes on while the robot is off: `types/checkout_run.rs` (`Run`, no clock or egui) has the rules, and `checkout_desk.rs` (`Desk`,
  only in the main window) keeps it and the robot's lists, does what's tapped (`act`), and gives the robot its copy (`for_robot`, sent on `/Checkout/Run` by `tell_robot`). The checklists' own window gets the
  `Board` over `window_link.rs` and sends its taps back; `checklists_while_hidden` keeps this going with the main window minimized. `checkout_runs.rs` (no egui) saves each run in `~/.raptaboard/checkouts/` as it goes (`Runs::record`;
  only the main window writes, tests have nowhere to save), and the lists and names for the next time, and makes its web page (`SavedRun::web_page`; everything goes through its `text`, which escapes it), and one sortable page of many (`Runs::export`, with `checkout_index.js` inside; a run's event, match and notes are raptaboard's, `About`, never the robot's);
  `types/checkout_report.rs` is a run in words, for the results, past runs and that page alike. A list's fingerprint (`List::fingerprint`) goes with its version there; `Run::changed` ends a run when the robot comes back with another version, fingerprint or commit. Changing how it's made makes every saved run look like another checklist (`a_fingerprint_changes_with_what_the_robot_sends_only`). A sensor's pass or fail and anything about motors always stays the robot's. The robot's side is robot-2027's
  `raptaboard_robot/`. A step's `widgets` are drawn by `group::show_scaled`, only to look at: input goes only to types whose `WidgetType::input_only_changes_view` is true, such as a graph's pause (`DashboardApp::step_widgets`, counted in `tab_topics`, `record_traces` and `plugins::frame_started` as the deck's are). In `judging`, a step with no `ask`, or one that's `passed`, shows Next instead of Yes and No (`acknowledge`). A `run` step's motors run while a person holds a *controller* button, which robot code reads from the Driver Station: this only shows which (`button_picture`, `controller::draw_button`) and must never start one. `ui/tests/checkout.rs` has a scripted robot, which can go away and come back; `record_checklist_pictures` (ignored) goes through
  robot-2027's `examples/dashboard-test/sample_checklists.py` with the real library and takes the book's pictures.
- The checker, `raptaboard-cli checkout check` (`checkout_check.rs`, no egui): the schemas (built in with `include_str!`, read by `json_schema.rs`, which knows only the keywords and patterns they use; a test fails
  when a schema uses another), then what they can't say, and with `--address` the server's topics. A new cross-check goes in `check`, with its `Place`, so that the window can tint the widget. `ui/check_window.rs` is the same check in a window, from the raptaboard menu, on the open layout too, with the tint on the widgets (`tint_findings`), only while it's open. `widgets/setting_kinds.rs` has the kind of value each setting takes: a new setting needs a line there (tests say so, and compare it with how `props` reads it). The book's `guide/writing-checklists.md` is the guide for other teams.
- Pages from the robot (`docs/checklists.md` "Pages"): `types/checkout.rs` reads them (`Page`, `/Checkout/Pages/<id>`), and
  `ui/robot_page.rs` has the **Robot pages** checkbox (all of them or none, `robot_pages`), their tabs after the layout's, and **Keep a copy**; a tab's menu has **Copy as page** (`copy_as_page`), a layout file with that tab for the library's `Page.from_file`. Pages aren't in the layout:
  `with_page` adds the shown one as the last tab, open and locked, only around what draws it or counts its widgets (the grid, `record_traces`,
  `tab_topics`, `plugins::frame_started`), and takes it out again. Anything new that needs the open tab's widgets goes inside it;
  the page's Stream Deck keys are a Deck tab after that one while they have the deck (`with_page_keys`, for the deck's drawing, topics and traces; not the grid);
  saving, undo, settings and pop-outs stay outside. A page opens from its tab, a checklist step's
  **Open page** button (`Checkout::page_now`; from the checklists' window, `FromWindow::OpenPage`), or when robot code asks as it does for a tab
  (`/Elastic/SelectedTab` with its title, id or topic: `ui/robot_requests.rs`, `show_page_for_robot`). Those opened by the last two have a tab with **Robot pages** off too (`asked`). `ui/tests/robot_page.rs`.
  A page's `controls` are help: what controller buttons and sticks do, in robot code's words (`page_controls` draws them). raptaboard sets no rules for them, so keep any policy or wording
  about when a button works out of it. What the robot says about those that aren't a `hint` (`/Checkout/PageControls`) goes under them, always as high; its `pressed` lights the hints in use. `say_open_page` publishes which page is shown
  (`/Checkout/OpenPage`); robot-2027's `Page.control` stops its motors by it, so anything that hides the page has to make `page_shown` false.
- The robot's menus, checkboxes and labels in the bars (`docs/checklists.md` "In the bars"): `BarItem` in `types/checkout.rs`
  (`/Checkout/Bar/<id>`; `bar_row` has the limits) and `ui/robot_bar.rs`, called from `panels::settings_bar`. Only kinds that are safe to click by
  accident: never a button. The robot's own row stays until it disconnects once used (`robot_row_used`), so tabs don't move. `ui/tests/robot_bar.rs`.
- Tab plugins (plugin.toml `tab = "…"`): `plugins::tab_plugin(tab)` finds the plugin claiming an empty tab's name,
  `tab_widget` its stand-in widget (its worker kept while the tab exists); `ui/plugin_tab.rs` draws it in place of the
  grid and turns the dashboard's shortcuts off while it has focus (`plugin_has_keys`); `PluginType::show_tab` and
  `widget::tab_inputs` turn egui's events into its input (with `capture_mouse` in plugin.toml, the cursor grabbed and hidden
  while it has focus, egui's raw `MouseMoved` as `mouse-motion`). Key names are egui's: "Up", "1", "Enter".
  A plugin gives the keyboard and mouse back itself with `release-focus` (a game's Quit; `Latest::release_focus`). Plugins' `play-audio` streams through `sound::AudioOut`
  (per window, set by `frame_started`; on and off with the bell).
- `crates/app/src/plugins/`: plugins in the app. `mod.rs` the registry (plugins from installed packs, `use_packs`, run by
  `ui/content_window.rs` at the first frame and after each install or remove; and from `--plugin`, which wins; saved in
  layouts as `plugin:<name>`, found by `widgets::find`; listed by `widgets::types_showing` and the settings dialog's
  widget choice after the built-ins; a changed `.wasm` is loaded again within a second and its widgets restart) and
  the workers, one per widget, by window (egui context) and the widget's type and settings, so a moved widget keeps its
  worker and a changed setting starts a new one; `frame_started` (from `ui/mod.rs` each frame) drops a window's workers
  whose widgets are gone. `worker.rs` runs a plugin on its own thread (values, frames and input in; the newest picture,
  tab mark, what stopped it and its requests (sounds, publishing, log lines) out; a new picture is asked for only when
  values, input, size, theme, connection or lock changed or the plugin's `redraw-in-s` came). `widget.rs` is
  `PluginType`, the `WidgetType` adapter (card, picture, regions as accessible controls, the summary as the widget's
  label, "Plugin stopped" with Restart, settings rows from `plugin.toml`); `draw.rs` the shapes in egui (images not
  yet); `convert.rs` values, settings and the theme in the plugin interface's types. `ui/tests/plugins.rs` runs the
  `topic-test` plugin beside a Text Display and `table-test` beside the built-in Alerts.
- `plugins/`: a workspace of its own, built for WebAssembly (`cd plugins && cargo build --release --target
  wasm32-wasip2`; needs `rustup target add wasm32-wasip2`): `sdk` is `raptaboard-plugin` (the `Widget` trait and
  `widget!` macro over the wit-bindgen bindings, and helpers), `topic-test` a topic plugin for the tests (a number
  topic as text, with its unit; fit by `measure-text`), `table-test` a table plugin (an Alerts group's counts, every
  group's with `all_groups`, a tone for a new error, its tab mark while closed), `limits-test` a plugin that misbehaves on purpose for the
  runtime and harness tests (its `region` mode draws a "Bell" button, `files` tries files in and out of `/pack`), and
  `tab-test` a plugin that fills a tab ("Tab test": a bouncing pixel frame at 35 Hz, keys, a beep through
  `play-audio`, a file from `/pack`), the small stand-in for Doom, and `deck-picker` the Stream Deck example of the
  book's `plugins/stream-deck.md` (its picture: `record_deck_picker_picture`, ignored, no GPU needed). The example plugins (Number, Alerts) moved to raptaboard-examples (2026-11-25), with
  their harness tests; its releases feed the content repo's `example-widgets` pack. CI lints and tests `plugins/` in the lint job.
- `crates/app`: the eframe app. `ui/` holds the window (`DashboardApp` in `ui/mod.rs` with file open/save and the edit and tab
  actions; its state is grouped in `ui/state.rs`: `file` (`LayoutFile`), `address`, `tree` (`TreeView`), `grid`
  (`GridState`: drags, where the grid was), `alerts` (the history and its panel) and `sends` (failed sends),
  beside `layout`, `current_tab`, `locked`, `selected` and `status`; `panels.rs` the two rows above the tabs (`settings_bar`, `app_menu`), the tab bar (`wrapped_row`: what doesn't fit goes on another row) and the tree's arrow (`tree_arrow`); `tree_panel.rs` the tree panel and adding topics;
  `grid_view.rs` the grid (a frame's input, drawing, outlines, then `apply`; inside a `ScrollArea` sized to the
  widgets, `GridView::area` the whole scrolled grid and `visible` the part on screen, with drags near an edge
  scrolling it, `edge_push`; `grid` draws `grid_scrolled` at the tab's scale (`docs/spec.md` "Tab scale") on a layer with a transform, so inside it
  everything is in the grid's own points: turn anything read straight from the pointer into them with `GridState::in_grid`, or `pointer::in_layer` in a
  widget, and test it at another scale, `ui/tests/scale.rs`); `drag.rs` drag and drop (the drag
  types, drop targets, previews and drops); `scrolling.rs` how scrolling feels (no bounce at the ends, one way at a time; use its `solid_bars`, not `ScrollStyle::solid`, which bounces); `dialogs.rs` the settings dialogs (`show_settings`: resizable,
  never larger than the window, its `Part::Body` scrolling between the pinned `Top` and `Bottom`; a
  widget's on pages, `Page`: General, Colors (the rule sections, `widget_settings::colors`) and, on Deck
  tabs, Deck key; the page picked kept for the run; tests switch with `ui/tests` `settings_page`); `live.rs`
  the topics the tab needs and graph recording; `style.rs` the drawing constants; each file adds
  its own `impl DashboardApp` block; `ui/tests/` runs the whole window headless against an
  in-process `nt4::Server` with one widget of every type (and struct and struct-array topics),
  the place for new UI tests (`mod.rs` the harness, test server, layouts and shared helpers; one file per
  area, such as window, tree, writing, field, deck_tabs, deck_keys, pop_out, plugins and clips); its `egui_kittest` harness finds
  tree rows and menu items by label and clicks or drags them;
  `DashboardApp::show` is one frame without an `eframe::Frame`), `connection.rs` the robot address modes,
  `cli.rs` the startup flags (`clap` derive, `cli::Args`: `--team`, `--address`, `--port`, `--alerts-port`,
  `--hide-tree`, `--plugin <folder>`; this run only; `cli::parse_all`) and `cli::Command` (`raptaboard packs …`, in `packs_cli.rs`, with `pack_folder.rs`
  for `--package`; `main.rs` runs it instead of the window, and on Windows release builds joins the terminal;
  `raptaboard-cli widgets --json` is the catalog of widgets and settings, `widgets/catalog.rs`, for programs that write layouts;
  `src/bin/raptaboard-cli.rs` is the same commands as a console program, shipped in every package (Windows: on
  the PATH from the installer, not in the Store package; macOS: inside the app; Linux: `install.sh` puts it in
  `~/.local/bin`): `cargo run --bin raptaboard-cli -- packs list`),
  `settings.rs` settings kept between runs (command line, then `./.raptaboard/settings.toml`, then
  `~/.raptaboard/settings.toml`, made on the first run, then defaults; changes saved to the local file
  if there is one, else the home file, by `settings::Tracker`; `ui/` only says what the current
  values are),
  `credits.rs` licenses and credits (no egui: raptaboard's license, `MEDIA` for every built-in clip, image and
  field, and the crate list and license texts from `licenses/`, made by `scripts/crate_licenses.py`; rerun it after
  dependency changes, a test checks it against `Cargo.lock`; a new built-in clip or image needs a `MEDIA` entry,
  a test checks that too), `ui/settings_window.rs` the ⚙ Settings window (on pages, `SettingsPage`: connection, sound, what the top bar shows (`settings::BarParts`), robot state; tests switch with `settings_page` too) and the About and
  licenses window, `ui/robot_state_view.rs` the robot's state for the whole window (`RobotView`: a border colored by
  state (none while disabled or with no robot unless set), a red flash after a disable (its own option), and the
  e-stop pop-up; the state from the first Driver Station widget's table or the
  server's `/DriverStation` / `/FMSInfo`, its topics asked for whatever tab is open; their settings, `Look`, are kept
  in the layout file's `"robot_state"` object, look and feel being the layout's and connections the settings file's,
  and changed with `History::set_everywhere` so undo leaves them alone), `robot_requests.rs` (no egui) and
  `ui/robot_requests.rs` what robot code asks of the window on ElasticLib's topics: `/Elastic/SelectedTab` and pop-up
  notifications, `/Elastic/RobotNotifications`; turned off in the layout's `"robot_code"` object, `nt.rs` the live connection (`NtConnection`: a 1-thread tokio runtime that owns the `nt4::Client`
  and restarts it when the address changes; the UI only makes non-blocking calls; `write` sends a
  widget's value to an announced topic in that topic's type (a robust tunable's `value` to its `tune`, `types/tunables.rs`), or returns a `WriteError` saying why
  not; every value is sent (`send_all`) and flushed at once, not on nt4's 0.1 s period, so quick presses arrive
  in about a millisecond and none are lost), `sound.rs` the sounds (`Sound`: a failed write's tone, and the Alerts widget's `Tone`s; its own
  thread, `rodio`; `Sound::silent` in tests), `types/` the robot data types raptaboard reads, apart
  from the widgets that draw them: no egui and no widget setting keys here, just topics in and typed
  data and rules out (`types/alerts.rs` WPILib's alert groups and `AlertWatch`, which spots new errors
  and keeps the last alerts seen; `types/chooser.rs` a SendableChooser's table; `types/angle.rs` headings (Rotation2d, Rotation3d yaw, a pose's, a gyro's degrees) and which way they count; `types/swerve.rs` swerve modules' speeds and angles; `types/motion.rs` a robot's velocity and spin (`ChassisSpeeds`); `types/pose3d.rs` 3D poses and quaternions (roll, pitch, yaw); `types/mechanism.rs` WPILib's Mechanism2d (roots, ligaments, where each lands); `types/enums.rs` named
  states and where their names come from, with `guess`; `types/field.rs` a field's size, image bounds and AprilTags, and poses in WPILib 2027's frame;
  `types/structs.rs` struct values decoded with (and `nested_struct`, a struct inside one, as its own type and bytes)
  the server's `/.schema/` topics (`nt4::proto::structs::StructDatabase` + `DynamicStruct`), and by either name for the ones WPILib 2027 renamed (`RENAMED`, `other_field`);
  `types::format_number`; more custom data structures go here), `images.rs` images widgets show (a Boolean Box's, a Label's icon: PNG, JPEG, SVG via `resvg`), found in `images/` folders as
  fields are, imported into `~/.raptaboard/images/`, or built in (`BUILT_IN`: the repo's `images/*.svg`, our own
  CC0 icons; credits for any outside image go in `images/README.md`; and Tabler Icons, `tabler.rs`, named
  `tabler/…`, packed into `media/tabler/` by `scripts/tabler_icons.py`), with a texture cache; `alert_history.rs` the alert history (every
  group from connect, count-based; its panel and top-bar button are `ui/alert_history_panel.rs`), `tree/` the NT tree (read-only unless **Edit values** is ticked: `edit.rs`, for booleans, numbers, text, choosers and enums (`enums::guess`), off at each start; `mod.rs` building it, `selection.rs` row picking in
  `TreeSelection` and the drag payload `DraggedTopics`, `view.rs` drawing and the right-click menu (Add to grid, Add as ▸
  any type that shows the row via `widgets::types_showing`, Add to list), `format.rs` short value text;
  values only for topics in open folders, via `NtConnection::watch_values`),
  `widgets/` the grid widgets,
  one file per type implementing `widgets::WidgetType` and listed in `widgets::TYPES`; `ui/` only talks to
  the trait and never names a widget type (hooks: `extra_topics` with the server's tables, `background_topics`,
  `tab_mark`, `traced` for recorded series, `takes_topics`/`add_topics` for topics dropped on a widget) (Text Display,
  Boolean Box (Elastic's Large Text Display opens as a Text Display with `fit_text` on: `widgets::upgrade`), Number Bar, Voltage View, Radial Gauge, Match Time, Battery (`builtin/battery.rs`), Single and
  Multi Color View, Graph (`egui_plot`; widgets needing a full `Ui` override `WidgetType::show`; records
  `history_kept` seconds, and paused, the wheel or a drag moves back through them, `graph::Window`, with lines
  thinned per pixel column, `graph::thin`; `show_stats` gives each line's min, max and average over the time shown or
  between the cursors, `graph::stats_between`), X/Y Graph and Polar Graph (`builtin/xy_graph.rs`: pairs of values
  recorded at the same time, `xy_graph::paired`, with a fading trail; `known_pair` for the structs that are an x and y),
  Toggle Switch and Toggle Button (`builtin/toggle.rs`), Number Slider (`builtin/number_slider.rs`), Dropdown and Split Button Chooser (`builtin/chooser.rs`: bound to a SendableChooser table, `table_types`, `sends_to` and `Frame::others`), Enum Dropdown and Enum Toggle (`builtin/enums.rs`: string or int topics, names from a list, a string[] topic or a chooser, guessed by `WidgetType::chosen`), Field (`builtin/field/`: a Pose2d/Pose3d (or array) struct topic or a `Field2d` table on a field from `fields.rs`,
  WPILib `fields` JSONs from the repo's `fields/` folder (2026 built in) or one picked with a file dialog;
  poses read by `types/field.rs` in the 2027 centered frame, `origin` for the old one; `layers.rs` the
  overlays: AprilTags, and layers of other robots, paths, the tags seen and objects (markers, on the field or
  robot-relative), each from a topic; `attachments.rs` cameras' views and parts fixed to the robot; the robot's trail comes from `trails.rs` (no egui; `Traces::trails`, recorded by `ui/live.rs` for every tab through `WidgetType::trail`, only while enabled); `target.rs` click to publish a target,
  through `Effect::PublishStruct` and `NtConnection::publish_struct`), Gyro (`builtin/gyro.rs`: a Rotation2d or Rotation3d struct topic, a number of
  degrees or a WPILib `Gyro` table, read by `types/angle.rs`; a Rotation3d's yaw too), SwerveDrive (`builtin/swerve.rs`: a `SwerveModuleState[]` with
  requested states, the whole robot's `ChassisSpeeds` (measured and requested) and a heading from other topics, or Elastic's `SwerveDrive` table, read by `types/swerve.rs`), Chassis Speeds (`builtin/chassis_speeds.rs`: a
  `ChassisSpeeds` or `Translation2d` as velocity and spin arrows, with requested speeds and a heading, read by `types/motion.rs`), 3D Pose (`builtin/pose3d.rs`: a Pose3d, Transform3d,
  Rotation3d or Quaternion as turning X, Y, Z axes; drag to orbit the view; read by `types/pose3d.rs`), Struct
  (`builtin/struct_view.rs`: any other struct or struct array as its fields, the way the tree shows them; last in
  `TYPES`; every whole struct dragged from the tree makes one, the Field, Gyro, 3D Pose, swerve view and Chassis
  Speeds come from "Add as"), Table (`builtin/table.rs`: CSV text or an array of any struct as rows and columns, made only by "Add as"; read by `types/table.rs`), Label (`builtin/label.rs`: fixed text, bound to no topic, `WidgetType::bound` false; the grid's "New Label" menu item, `grid::add_label`; Stream Deck key names), Mechanism2d (`builtin/mechanism.rs`: WPILib's `Mechanism2d` table, its ligaments drawn on its
  canvas, zoomed to what the mechanism has used (`fit`); read by `types/mechanism.rs`), Alerts (`builtin/alerts.rs`, reading them with `types/alerts.rs`; tones through `Frame::effects`, tab marks through `WidgetType::tab_mark`, and the lists it needs while its tab is closed through `background_topics`), Driver Station (`builtin/driver_station.rs`: the Driver
  Station's table, 2027's `/DriverStation` (`ControlWord`) or 2026's `/FMSInfo` (`FMSControlData`), read by
  `types/robot_state.rs` with the match details: the state large with a built-in icon, the alliance, match, station,
  replay, event, game data and DS/FMS, each part on or off (`show_*`); a sound per state change, built in or a file,
  from `WidgetType::state_sounds`: the first Driver Station's plan goes to `NtConnection::set_state_sounds`, and
  `state_sounds.rs` plays it on the NT thread as values arrive (`Watch` finds the changes), so it works with the
  window in the background), Command, Subsystem and Scheduler (`builtin/commands.rs`: WPILib's command-based tables,
  read by `types/commands.rs` in 2027's or 2026's format; a Command can show a name for the driver, `command_label`, and an icon, with or without the name; a Command's or Subsystem's `allow_control`, off by default, lets a click start or cancel commands), PIDController (`builtin/pid.rs`: a PID controller's gains, setpoint, measurement and a graph of them, read by `types/pid.rs`, which joins 2027's `/Telemetry/X` and `/Tunables/X` by name; `allow_control` lets a click type in a gain, setpoint or goal), Controller (`builtin/controller.rs`: a game controller robot code logs, `HID:*` tables read by `types/hid.rs`, its buttons, sticks and triggers on one picture, `media/controller/gamepad.svg`, an `images::Source::Drawing`), Camera Stream (`builtin/camera/`: a camera's `/CameraPublisher/` table, read by `types/camera.rs`; `cameras.rs` reads the streams on threads of their own, `watch`, and closes one a second after it was last drawn, so hidden tabs don't stream; `cameras/webrtc.rs` the WebRTC ones, with a decoder from a content pack, `set_decoder`; tests use `cameras::tests::FakeCamera` and `cameras::webrtc::tests::FakeWhep`, and `a_real_whep_server_streams`, ignored, a real server; `views.rs` its named views, picked by robot code through a topic or stepped through by a tap; `docs/spec.md` "Cameras"); writing widgets return the value to send
  from `show`, and `Place::locked` says whether their input covers the whole card; `show_body` is
  the same for a List Layout child, which `list_layout::show` gives a `Ui` of its own); a type raptaboard
  doesn't have, such as a plugin not installed, draws as a placeholder), widget files in `widgets/builtin/`, `widgets/group.rs` (the Group: an inner grid at `INNER_CELL` pixels a cell, drawn on a scaled `Area` layer, `Mapping`, `place`; its `shared` settings reach children through `with_shared`, used wherever a child is drawn, subscribed or recorded), `widgets/list_layout.rs` (List Layout drawing
  and its settings dialog), helpers in `widgets/shared/`:
  `colors.rs` (the Material palette, `RED`, `GREEN`, `BLUE` and the rest: use these names instead of a
  color's numbers; `parse_hex` for hex text and `mix` for blending), `card.rs`, `entry.rs` (the box a value is typed into: Number Slider, editable Text Display), `pointer.rs` (where a
  tap really was: a touchscreen on macOS sends a whole tap in one frame and puts the cursor back, so
  positions come from the release event; `ui/taps.rs` `TapHold`, run from `raw_input_hook`, holds the
  move back to the mouse for the next frame so egui gives the tap to the widget tapped; tests replay it
  with `tap_burst`, mouse on another widget; a Windows touchscreen laptop worked without issues, tested by the
  user 2026-11-22), `sharp_text.rs` (text on a scaled layer laid out again at its size on the screen, so it isn't blurry), `format.rs` (number and
  enum text, `EnumDisplay`), `alert_sign.rs` (alert level colors and signs, for the widget, tab marks
  and history), `image_pick.rs` (an image drawn in a rectangle, the Import… button and the picture picker, a grid of
  pictures, `picker`/`image_row`: the Boolean Box's pictures and the Label's `icon`), `props.rs` (period, font size, colors; topic pickers: `topic_list`, the "Filter topics" box and
  the server's topics matching it, by the tree's rule `tree::matches_filter`, used in every topic drop-down and
  menu (`topic_picker`, `topic_menu`; their popups close on clicks outside only, so the box can be clicked)), `sound_pick.rs` (the sound dropdown:
  built-in and installed packs' sounds), `value_colors.rs` (color by value: thresholds or a gradient), `scale.rs` (bars' and gauges' shared settings,
  autoscale, and their `show`/`show_body`), `convert.rs` ("Show as": a number shown in another unit, from `types/units.rs`'s
table or a custom factor and offset, for types whose `WidgetType::converts` is true; the value a widget draws is
already converted by `WidgetValues::of`, and one it sends is converted back in `DashboardApp::send`; a Graph's lines
are converted as they're drawn), `stats.rs` (min, max and average under a number), `text_style.rs` (a title's and value text's font (Sans, Mono, Serif, Narrow, Digital), color, bold and italic: `TextStyle`, the dialog's "Style…" rows, and the fonts from `media/fonts/`), `robot_view.rs` (a robot from above with
  speed and spin arrows, for the swerve view and Chassis Speeds) and `settings.rs` (the settings dialog's shared
  rows; the dialog window is in `ui/dialogs.rs`); setting keys are constants in the file that owns them,
  listed in `docs/spec.md` under "raptaboard widget settings" (keep that table in step); adding a
  widget is a new file in `builtin/` (listed in `builtin/mod.rs`) plus one line in `TYPES`, `layout_file.rs` opening and saving layout files (atomic
  writes, Ctrl+O/S/Shift+S; a file that's missing or isn't a layout, at startup or from Open, gets a dialog,
  `LayoutFile::load_problem`, offering Open, a new layout saved at that path (missing only), or Close), `grid.rs` the snap-grid rules
  (snapping, overlap; `reflow` and `make_room` push what's in a drag's way to the nearest free spots, `DashboardApp::pushed_aside` draws them there mid-drag; `fill_space`, `pack` and `PINNED` for the right-click menus' Fill space, Pack widgets and Pin in place, done in `DashboardApp::arrange`; Alt-drags place over others, `fits_over`/`place_over`/`tidy_overlaps`, by `raptaboard_layout::overlap`'s rules (nothing hidden completely), drawn and clicked in `draw_order`) and `tabs.rs` tab actions (moving one by dragging it along the tab bar: `TabAction::Move`, `drop_place`, by row and then across, as tabs that don't fit wrap to another row) and their shortcuts, `edit.rs` undo/redo (`History`, which
  notices any layout change once a frame) and the widget editing shortcuts; the drag handling is in
  `ui/drag.rs` and `ui/grid_view.rs`. A widget draws from `widgets::Live`: its value (`Live::newest` for its topic's newest, the part for a
  widget bound to part of a struct), the frame's shared
  `Frame` (traces, the time, other topics' values, connection state, effects) and its `Place` (locked,
  input and free areas). `binding.rs` (no egui) is what a widget is bound to: `WidgetValues::of` (its value
  now: sampled per period, struct fields decoded) and `write_target` (where a sent value goes, or why it
  can't). Widget values come from a
  second set of subscriptions (`NtConnection::watch_widget_values`), one per `period` on the open
  tab, and `traces.rs` (`Traces`) records the values over time that graphs show (every value, from the NT client's event stream, fed by
  `ui/live.rs` `record_traces`; a growable ring buffer per series; and each series' lowest and highest since a reset,
  `Traces::range`, for autoscaled bars and gauges: `shared/scale.rs` `with_autoscale`; and statistics, min, max and
  average, since reset or reconnect, `since_reset`, or over the last seconds, `window`, for number widgets'
  `shared/stats.rs`; both reset from the right-click menu through `WidgetType::resettable`), `sampling.rs` (`Sampler`) has each widget take a new value only once per its period, so
  fast redraws (mouse moves) or the tree watching the same topic don't make it jump ahead. A widget bound to a table has no value of its own, so `WidgetValues::of` gives it a `Sampler::beat`: without one the window redraws only when idle, 4 times a second. For any new widget, read "When the window redraws" in `book/src/dev/widget-tutorial.md`, and test its redraw rate alone on a tab (`ui/tests/mod.rs` `longest_wait`).
  `tests/cpu_load.rs` is the ignored 30-widgets-at-50-Hz CPU test (runs with the tree shown and
  hidden; prints % of one core and of the machine); its `other_dashboard` test runs the same load against Elastic for comparison
  (set `RAPTABOARD_CPU_OTHER=elastic_dashboard`, Elastic on localhost, port 5810 free).
  Results are in `docs/spec.md`; VMs without hardware DX12 render in software, so their numbers
  don't count. Layout files open and save through native dialogs (`rfd`). Topics and struct fields
  drag from the tree onto the grid (`tree::DraggedTopic`, `widgets::for_topic`; struct fields use
  Elastic's `struct_meta`, read with `types::structs::field_value`).
- Pop-out tabs (`docs/spec.md` milestone 7): a tab in a window of its own (`Tab::window`, `"window"` in the
  layout), each window a program of its own (`raptaboard window`, a hidden subcommand: its own taskbar button
  or Dock icon). `window_link.rs` (no egui) the messages, lines of JSON over the window's stdin/stdout;
  the main window sends with `Sender::queued`, as a full pipe would freeze it (Windows' are small, which once hung the tests there);
  `ui/pop_out.rs` the main window's side (`Launch`/`ProcessLaunch` start windows, `pop_out_windows` keeps them
  in step and takes their edits, place, lock, undo/redo/save and close; the tab bar's mark and menu are in
  `panels.rs`); `ui/window_mode.rs` the window's (`DashboardApp::new_window`, `show_window`: one tab, its own
  lock, locked with no bar and a 🔒 over the top left corner while the pointer is there, unlocked Size presets
  and Close); `main.rs` `run_window`. The window exits when its input ends (the main window closed). On
  Windows each window sets its own AppUserModelID (`raptaboard_win_console::set_app_id`, the crate's second
  unsafe call); on macOS it runs from a hard link named "<tab> - raptaboard" in `~/.raptaboard/windows/`
  (`ProcessLaunch::named_in`), the Dock's name for it. `ui/tab_picture.rs` the tab menu's Save picture… (a grid-only PNG from a viewport
  screenshot). `ui/tests/pop_out.rs` runs a window as a second headless app over real pipes (`PipeLaunch`).
- `layouts/robot2027_sim.json`: a layout for trying widgets against the robot-2027 sim
  (`cargo run -p raptaboard -- --address sim layouts/robot2027_sim.json`). Its `/DashTest/`
  topics come from robot-2027's `examples/dashboard-test` (`dashboard_test_topics.py`; run its own
  sim there, `python -m robotpy sim`, on the RobotPy 2027 beta in a Python 3.15 environment of its
  own, as its `robot.py` says; changes go through PRs to robot-2027's `main`).
  It also keeps widgets for things that don't exist, on purpose, to test that handling: "Never
  published" and "Missing text" (topics never sent), "Missing field" (a field `OrbitPose` doesn't
  have), and the "Missing child" row in Module CAN. Keep them when editing the layout.
  Its Writing tab has a Toggle Switch and a Toggle Button on `/DashTest/Toggle` (published once
  by the test topics, never overwritten) and a Boolean Box on `/DashTest/ToggleEcho` (the value
  robot code read back), plus "Not published (fails)", a toggle on a topic that's never sent,
  for the failed-write flash, tone and message; keep it too. Two Number Sliders on
  `/DashTest/Setpoint` (0 to 100; one sends on release, one every value in steps of 5) with a Text
  Display on `/DashTest/SetpointEcho`, and "Setpoint (typed)", an editable Text Display. "Auto mode" (Dropdown) and "Test" (Split Button) are choosers on
  robot-2027's `/Tunables/DashTest/Auto mode` and `DashTest/Test mode` (2027 `tunables.Selectable` choosers). "Manual chooser" is on
  `/DashTest/ManualChooser`, one made by hand from plain topics (`.type` and all) to show a chooser is
  found by its `.type` at any path. "Robot code: show Cameras" (`/DashTest/ShowCameras`: the sim asks for the Cameras tab, then
  Writing after 5 s) and "Robot code: notify" (`/DashTest/SendNotification`: an info, a warning, then an error) try
  ElasticLib's requests, and "Robot code: show a page" (`/DashTest/ShowPage`) a page of the robot's; the sim never sends them unasked.
  Its Enums tab has enum widgets on robot-2027's `/DashTest/IntakeMode` (two-way: the robot steps
  it every 5 s, names in `IntakeModeOptions`) and `/DashTest/ArmLevel` (int, names listed), an
  Enum Toggle on the Test chooser, and watch-only (not editable) widgets. Its Widgets tab has a Boolean Box on `IntakeDeployed` showing the built-in `motor-on.svg` / `motor-off.svg`, a Struct on `/DashTest/CyclingMode` (an enum that
  steps through values, one with no name) and a Mechanism2d on robot-2027's
  `/Telemetry/DashTest/Lift` (an elevator rising and falling with an arm swinging on top). Its Field tab has Fields on `OrbitPose` (WPILib 2027's centered frame),
  one with layers for `Fleet`, `OrbitPath`, `SeenTags` (the tags Robot-2026's cameras would see), `Fuel` (balls,
  field positions) and `SeenFuel` (the balls ahead, robot-relative: each ring should land on a ball), with Robot-2026's two
  cameras and an intake (on `IntakeDeployed`, reaching `IntakeExtensionIn` inches) attached to the robot. Below the red-side one, "Field2d table (2027)" on robot-2027's `/Telemetry/DashTest/Field` (a WPILib Field2d: `Robot` on `OrbitPose` and the `Fleet`, each a `struct:Pose2d[]`). "Path and trail", below them, has a robot that strays from its path (`/DashTest/PathRobot`, with a 5 s trail, which needs the sim enabled) and the topics PathPlanner publishes, which robot-2027 pretends until its library is out for 2027. Two Gyros: one on `OrbitHeading` (a Rotation2d) and one on the `Gyro` table (degrees,
  clockwise), which should read the same, and two swerve views: `ModuleStates` (spinning) and robot-2027's
  drivetrain, `/Telemetry/Drive/MeasuredStates` against `SetpointStates` with `MeasuredSpeeds` against
  `CommandedSpeeds`, turned by `Pose` (the main robot's sim, not the example). Beside the red-side Field, a Chassis Speeds on `/Telemetry/Drive/MeasuredSpeeds` against
  `CommandedSpeeds` (the keyboard joystick can't spin the sim drivetrain: rotation is Xbox axis 4
  and it has three axes), and one on robot-2027's scripted `/DashTest/CommandedSpeeds` against
  `MeasuredSpeeds`, which lag 0.3 s and reach 90% of the speed and 80% of the spin. Below the Gyros, a 3D Pose on robot-2027's `TumblePose` (a
  Pose3d that pitches and rolls). Its Commands tab (after Alerts) has Commands on robot-2027's `/Tunables/DashTest/IntakeRun` (scheduled 2 s of
  every 4) and `IntakeIdle`, the `Intake` Subsystem (`/Telemetry/DashTest/`, as a subsystem can't be a tunable) and the
  `/Tunables/` `Scheduler`; IntakeRun and the Subsystem have `allow_control` on, so clicking them starts or cancels
  IntakeRun. Below them, PIDControllers on `LiftPID` (following the Lift) and `TurretPID` (profiled; it turns to a goal typed in). Its Controllers tab has robot-2027's `Driver` (an Xbox controller on port 0, moved by the sim GUI's joysticks) and `CoDriver` (a pretend DualSense that works itself). Its Cameras tab has robot-2027's sim cameras (`/CameraPublisher/`, drawn from the robot's place on the field): the front one, whose view robot code changes every 8 s (`/DashTest/CameraView`), "Vision Camera" (the same with a box on each AprilTag, as PhotonVision draws), "Front Camera (WebRTC)" (H.264, which needs the decoder pack, and `aiortc` in the sim's Python) and the back one; and "Never published camera", missing on purpose. Its Alerts tab shows robot-2027's alerts (its
  test topics add a warning, an info, and an error on for 3 s every 10 s, in the group `Alerts` on its stand-in for
  SystemCore's alerts server, port 6810: `/Netcomm/Alerts/Alerts`; "Every group" adds the pretend `CTRE` fault,
  on while the battery sags), and a Driver Station on `/DriverStation` (the sim
  runs RobotPy 2027; enabling, disabling or switching modes in the sim's Driver Station plays its sounds). The
  layout turns on the window border by state (cyan with no robot, none while disabled) and the red flash after a
  disable (its `"robot_state"` object). "Writing in a list" holds the toggles and a slider as List
  Layout children. Its Groups tab has two Groups (the book's Group pictures): "Drive panel" (6 by 5
  tab cells, 4 rows: 5 columns that fill it exactly; keep that fit if editing) and "Module CAN (no grid lines)". Its Deck tabs, before Overview, are for trying
  the Stream Deck by hand (`docs/streamdeck.md`): "Deck: driver" (MK.2, mostly one-key widgets: the toggle (a press toggles it)
  and its echo (only a long press, toggling it: a tap does nothing), "Hold: toggle" (momentary on the same topic; its picture tinted amber while `/DashTest/Blink` is true, a tint rule), enum toggles, "Setpoint 0/50/100" (a cycle; a long press sets 0; red over 75 and blue under 25, background rules), "→ Radio" (bottom right, switches the deck's tab), a 3D Pose
  on `Fleet[0]` and a Gyro, battery, match time, "Never published" for a key with no data, and two widgets parked
  past the keys), "Deck: XL
  gauges" (XL: widgets covering several keys, a graph, a mechanism and a gyro, and
  "Setpoint +10", a step), "Deck: mini" (Mini: "→ Driver", one widget
  parked and one past even the parking area, as a model change leaves it) and "Deck: radio" (MK.2: Radio keys
  Low/Mid/High on `/DashTest/ArmLevel`, Labels whose Radio actions name the topic, in a Group on the keys, "Rejected Write Key", a press the sim overwrites, for the missed-press
  outline, and "→ Driver" on the same key as "→ Radio", so it flips between the two); keep them when editing. Its last tab, Overview, is the
  README's and the book introduction's picture (`tabs/overview.png`, taken with the sim in teleop): the Field, a
  Group, a Graph, an X/Y Graph and Driver Station; keep it last, so the widget pictures still come from the other tabs.
- `wit/dashboard.wit`: plugin ABI (0.3: widgets and tab plugins, shapes including `pixels`, regions, input,
  `play-audio`, the plugin's folder read-only at `/pack`). Bump the package version and `HOST_API` in plugin-host
  together; before 1.0 a plugin runs only on the same 0.x (`api_compatible`), so rebuild the plugins, raptaboard-examples
  (its SDK pin) and the content repo's packs with it.
- `plugins/arm`: a manifest only (no code); its `plugin.toml` is a test fixture.
- Build `plugins/` before `cargo test` after changing anything in it (CI does): the tests build it
  themselves if it's out of date (`dev::repo_plugins`), but the plugin tests waiting on that build then
  all start together, and their plugins can overrun the first render's time limit and be stopped
  (seen 2026-11-27: six tab and sandbox tests failing on the first run after a plugin change, none
  after building first).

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
- Keep `docs/spec.md` and this file up to date when a decision or milestone changes, so the next
  session (PC or web) can pick up from the repo alone.
