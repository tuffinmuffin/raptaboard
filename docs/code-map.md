# Code map

Where everything in raptaboard is and how it works, file by file: the long form of `CLAUDE.md`'s "Layout"
section, which has the short one. Read the part for what you're about to change, and update it in the same PR.

## Other crates

- NetworkTables: the `nt4` crate from crates.io (`nt4::Client`, typed subscribers, `nt4::proto` for ports and
  URLs). Fix protocol bugs upstream in `nt4-rs`, not here.
- `crates/layout`: Elastic v1 model. Unknown fields go in `extra` maps so files round-trip.
  `ElasticLayout::sanitize` fixes values the app can't show (run on every opened file) and leaves valid
  layouts unchanged (`tests/sanitize.rs`).
- `crates/plugin-host`: manifest parsing and matching (`plugin.toml`: a table plugin's `type`/`path`/`has`, or
  a topic plugin's `topic_types`); `path` has topic path helpers (`.type` tables); `runtime.rs` runs plugins
  with wasmtime (`Runtime` compiles and keeps the clock behind the time limits, `Plugin` one compiled folder,
  `Instance` one widget: `subscriptions`, `update`, `render`, `tab_mark`, `on_input`, answering the plugin
  through a `Host`; a trap, a panic, running past `Limits::call_ms` or `memory_bytes` stops it for good, as
  `Stopped`; WASI with no network or environment and no files but the plugin's own folder, read-only at
  `/pack` (small saved values go through `storage-*` to `store.rs`, a folder per plugin the `Host` names),
  stdout to the log; `Instance::usage` its call times and memory; `Limits::for_manifest`: 100 ms a call, 3 s
  for the first render (loading), 64 MiB, unless plugin.toml's `[limits]` asks for more: `memory_mb` at most
  512, `call_ms` at most 1000); `dev.rs` builds a plugins workspace (`repo_plugins()`: `plugins/`, once per
  test run). `tests/runtime.rs` runs them. `docs/spec.md` "Plugin system" has the plan (the example-widgets
  pack and Doom are done; next custom graphs, a 3D robot viewer, a log viewer).
- `crates/plugin-test`: `raptaboard-plugin-test`, the harness for testing a plugin with `cargo test`:
  `Harness::build` builds the plugin crate for wasm32-wasip2 (into `target/raptaboard-plugin-test/`, as the
  running `cargo test` may hold its own target folder) and runs it in `plugin-host`'s runtime with the real
  limits; a test sets values, properties, size, connection, theme and time, clicks regions by label, and reads
  what was drawn (`Drawn`: texts, regions, summary, redraw), the tab mark, sounds, published values and log
  lines. Its `dark_theme`/`light_theme` are checked against the app's (`plugins/convert.rs`); `measure_text`
  is an estimate. The `plugins/` workspace dev-depends on it (native only); its `Cargo.lock` pins the same
  versions as this one's.

## Plugins

- `wit/dashboard.wit`: plugin ABI (0.3: widgets and tab plugins, shapes including `pixels`, regions, input,
  `play-audio`, the plugin's folder read-only at `/pack`). Bump the package version and `HOST_API` in
  plugin-host together; before 1.0 a plugin runs only on the same 0.x (`api_compatible`), so rebuild the
  plugins, raptaboard-examples (its SDK pin) and the content repo's packs with it.
- `crates/app/src/plugins/`: plugins in the app. `mod.rs` the registry (plugins from installed packs,
  `use_packs`, run by `ui/content_window.rs` at the first frame and after each install or remove; and from
  `--plugin`, which wins; saved in layouts as `plugin:<name>`, found by `widgets::find`; listed by
  `widgets::types_showing` and the settings dialog's widget choice after the built-ins; a changed `.wasm` is
  loaded again within a second and its widgets restart) and the workers, one per widget, by window (egui
  context) and the widget's type and settings, so a moved widget keeps its worker and a changed setting starts
  a new one; `frame_started` (from `ui/mod.rs` each frame) drops a window's workers whose widgets are gone.
  `worker.rs` runs a plugin on its own thread (values, frames and input in; the newest picture, tab mark, what
  stopped it and its requests (sounds, publishing, log lines) out; a new picture is asked for only when
  values, input, size, theme, connection or lock changed or the plugin's `redraw-in-s` came). `widget.rs` is
  `PluginType`, the `WidgetType` adapter (card, picture, regions as accessible controls, the summary as the
  widget's label, "Plugin stopped" with Restart, settings rows from `plugin.toml`); `draw.rs` the shapes in
  egui (images not yet); `convert.rs` values, settings and the theme in the plugin interface's types.
  `ui/tests/plugins.rs` runs the `topic-test` plugin beside a Text Display and `table-test` beside the
  built-in Alerts.
- Tab plugins (plugin.toml `tab = "…"`): `plugins::tab_plugin(tab)` finds the plugin claiming an empty tab's
  name, `tab_widget` its stand-in widget (its worker kept while the tab exists); `ui/plugin_tab.rs` draws it
  in place of the grid and turns the dashboard's shortcuts off while it has focus (`plugin_has_keys`);
  `PluginType::show_tab` and `widget::tab_inputs` turn egui's events into its input (with `capture_mouse` in
  plugin.toml, the cursor grabbed and hidden while it has focus, egui's raw `MouseMoved` as `mouse-motion`).
  Key names are egui's: "Up", "1", "Enter". A plugin gives the keyboard and mouse back itself with
  `release-focus` (a game's Quit; `Latest::release_focus`). Plugins' `play-audio` streams through
  `sound::AudioOut` (per window, set by `frame_started`; on and off with the bell).
- Plugin sandbox (`raptaboard plugin dev <folder>`, `cli::PluginCommand`): `sandbox.rs` (no egui) runs an
  `nt4::Server` of its own on 127.0.0.1 (a free port) serving the topic or table the plugin's widget is bound
  to (`/Sandbox/value`, or `/Sandbox/<type>` with its `.type`), with the plugin's sample values (`[sandbox]`
  in `plugin.toml`, `plugin_host::SandboxValues`) and any added; `ui/sandbox_panel.rs` is its side panel
  (`DashboardApp::open_sandbox`: size presets, theme, the Connected switch (the address pointed at a closed
  port), locked, and the values to edit, add and remove; and the plugin's overlay: its regions outlined
  (`plugins::set_outline_regions`), each kind of call's time and its memory against the limits
  (`runtime::Instance::usage`, kept by the worker), its log, why it stopped, Restart; `plugins::dev_view`).
  `main.rs` starts it with nowhere to save settings and no content packs. With `--address`, no server: the
  widget is bound to `--topic`. `ui/tests/sandbox.rs` runs it with `topic-test` and `table-test`.
- `plugins/`: a workspace of its own, built for WebAssembly (`cd plugins && cargo build --release --target
  wasm32-wasip2`; needs `rustup target add wasm32-wasip2`): `sdk` is `raptaboard-plugin` (the `Widget` trait
  and `widget!` macro over the wit-bindgen bindings, and helpers), `topic-test` a topic plugin for the tests
  (a number topic as text, with its unit; fit by `measure-text`), `table-test` a table plugin (an Alerts
  group's counts, every group's with `all_groups`, a tone for a new error, its tab mark while closed),
  `limits-test` a plugin that misbehaves on purpose for the runtime and harness tests (its `region` mode draws
  a "Bell" button, `files` tries files in and out of `/pack`), and `tab-test` a plugin that fills a tab ("Tab
  test": a bouncing pixel frame at 35 Hz, keys, a beep through `play-audio`, a file from `/pack`), the small
  stand-in for Doom, and `deck-picker` the Stream Deck example of the book's `plugins/stream-deck.md` (its
  picture: `record_deck_picker_picture`, ignored, no GPU needed). The example plugins (Number, Alerts) moved
  to raptaboard-examples (2026-11-25), with their harness tests; its releases feed the content repo's
  `example-widgets` pack. CI lints and tests `plugins/` in the lint job.
- `plugins/arm`: a manifest only (no code); its `plugin.toml` is a test fixture.
- Build `plugins/` before `cargo test` after changing anything in it (CI does): the tests build it themselves
  if it's out of date (`dev::repo_plugins`), but the plugin tests waiting on that build then all start
  together, and their plugins can overrun the first render's time limit and be stopped (seen 2026-11-27: six
  tab and sandbox tests failing on the first run after a plugin change, none after building first).

## The window: `crates/app/src/ui/`

- `ui/` holds the window (`DashboardApp` in `ui/mod.rs` with file open/save and the edit and tab actions; its
  state is grouped in `ui/state.rs`: `file` (`LayoutFile`), `address`, `tree` (`TreeView`), `grid`
  (`GridState`: drags, where the grid was), `alerts` (the history and its panel) and `sends` (failed sends),
  beside `layout`, `current_tab`, `locked`, `selected` and `status`.
- `panels.rs` the two rows above the tabs (`settings_bar`, `app_menu`), the tab bar (`wrapped_row`: what
  doesn't fit goes on another row) and the tree's arrow (`tree_arrow`).
- `tree_panel.rs` the tree panel and adding topics.
- `grid_view/` the grid: `mod.rs` a frame of it, `input.rs` clicks, drags and menus (recorded in `Requests`),
  `draw.rs` the widgets and outlines, `deck.rs` what a Deck tab has besides, `apply.rs` making the changes and
  sending values. It's inside a `ScrollArea` sized to
  the widgets, `GridView::area` the whole scrolled grid and `visible` the part on screen, with drags near an
  edge scrolling it, `edge_push`; `grid` draws `grid_scrolled` at the tab's scale (`docs/spec.md` "Tab scale")
  on a layer with a transform, so inside it everything is in the grid's own points: turn anything read
  straight from the pointer into them with `GridState::in_grid`, or in a widget `pointer::in_layer` (on a plot
  `pointer::on_plot`, not egui_plot's `pointer_coordinate`), and test
  it at another scale, `ui/tests/scale.rs`).
- `drag.rs` drag and drop (the drag types, drop targets, previews and drops).
- `scrolling.rs` how scrolling feels (no bounce at the ends, one way at a time; use its `solid_bars`, not
  `ScrollStyle::solid`, which bounces).
- `dialogs.rs` the settings dialogs (`show_settings`: resizable, never larger than the window, its
  `Part::Body` scrolling between the pinned `Top` and `Bottom`; a widget's on pages, `Page`: General, Colors
  (the rule sections, `widget_settings::colors`) and, on Deck tabs, Deck key; the page picked kept for the
  run; tests switch with `ui/tests` `settings_page`).
- `live.rs` the topics the tab needs and graph recording.
- `style.rs` the drawing constants; each file adds its own `impl DashboardApp` block.
- `ui/tests/` runs the whole window headless against an in-process `nt4::Server` with one widget of every type
  (and struct and struct-array topics), the place for new UI tests (`mod.rs` the harness, test server, layouts
  and shared helpers; one file per area, such as window, tree, writing, field, deck_tabs, deck_keys, pop_out,
  plugins and clips); its `egui_kittest` harness finds tree rows and menu items by label and clicks or drags
  them.
- `DashboardApp::show` is one frame without an `eframe::Frame`.
- `ui/settings_window.rs` the ⚙ Settings window (on pages, `SettingsPage`: connection, sound, what the top bar
  shows (`settings::BarParts`), robot state; tests switch with `settings_page` too) and the About and licenses
  window.
- `ui/robot_state_view.rs` the robot's state for the whole window (`RobotView`: a border colored by state
  (none while disabled or with no robot unless set), a red flash after a disable (its own option), and the
  e-stop pop-up; the state from the first Driver Station widget's table or the server's `/DriverStation` /
  `/FMSInfo`, its topics asked for whatever tab is open; their settings, `Look`, are kept in the layout file's
  `"robot_state"` object, look and feel being the layout's and connections the settings file's, and changed
  with `History::set_everywhere` so undo leaves them alone).
- `robot_requests.rs` (no egui) and `ui/robot_requests.rs` what robot code asks of the window on ElasticLib's
  topics: `/Elastic/SelectedTab` and pop-up notifications, `/Elastic/RobotNotifications`; turned off in the
  layout's `"robot_code"` object.

## The app, outside `ui/`

- `connection.rs` the robot address modes.
- `cli.rs` the startup flags (`clap` derive, `cli::Args`: `--team`, `--address`, `--port`, `--alerts-port`,
  `--hide-tree`, `--plugin <folder>`; this run only; `cli::parse_all`) and `cli::Command` (`raptaboard packs
  …`, in `packs_cli.rs`, with `pack_folder.rs` for `--package`; `main.rs` runs it instead of the window, and
  on Windows release builds joins the terminal; `raptaboard-cli widgets --json` is the catalog of widgets and
  settings, `widgets/catalog.rs`, for programs that write layouts; `src/bin/raptaboard-cli.rs` is the same
  commands as a console program, shipped in every package (Windows: on the PATH from the installer, not in the
  Store package; macOS: inside the app; Linux: `install.sh` puts it in `~/.local/bin`): `cargo run --bin
  raptaboard-cli -- packs list`).
- `settings.rs` settings kept between runs (command line, then `./.raptaboard/settings.toml`, then
  `~/.raptaboard/settings.toml`, made on the first run, then defaults; changes saved to the local file if
  there is one, else the home file, by `settings::Tracker`; `ui/` only says what the current values are).
- `credits.rs` licenses and credits (no egui: raptaboard's license, `MEDIA` for every built-in clip, image and
  field, and the crate list and license texts from `licenses/`, made by `scripts/crate_licenses.py`; rerun it
  after dependency changes, a test checks it against `Cargo.lock`; a new built-in clip or image needs a
  `MEDIA` entry, a test checks that too).
- `nt.rs` the live connection (`NtConnection`: a 1-thread tokio runtime that owns the `nt4::Client` and
  restarts it when the address changes; the UI only makes non-blocking calls; `write` sends a widget's value
  to an announced topic in that topic's type (a robust tunable's `value` to its `tune`, `types/tunables.rs`),
  or returns a `WriteError` saying why not; every value is sent (`send_all`) and flushed at once, not on nt4's
  0.1 s period, so quick presses arrive in about a millisecond and none are lost).
- `sound.rs` the sounds (`Sound`: a failed write's tone, and the Alerts widget's `Tone`s; its own thread,
  `rodio`; `Sound::silent` in tests).
- `types/` the robot data types raptaboard reads, apart from the widgets that draw them: no egui and no widget
  setting keys here, just topics in and typed data and rules out (`types/alerts.rs` WPILib's alert groups and
  `AlertWatch`, which spots new errors and keeps the last alerts seen; `types/chooser.rs` a SendableChooser's
  table; `types/angle.rs` headings (Rotation2d, Rotation3d yaw, a pose's, a gyro's degrees) and which way they
  count; `types/swerve.rs` swerve modules' speeds and angles; `types/motion.rs` a robot's velocity and spin
  (`ChassisSpeeds`); `types/pose3d.rs` 3D poses and quaternions (roll, pitch, yaw); `types/mechanism.rs`
  WPILib's Mechanism2d (roots, ligaments, where each lands); `types/enums.rs` named states and where their
  names come from, with `guess`; `types/field.rs` a field's size, image bounds and AprilTags, and poses in
  WPILib 2027's frame; `types/structs.rs` struct values decoded with (and `nested_struct`, a struct inside
  one, as its own type and bytes) the server's `/.schema/` topics (`nt4::proto::structs::StructDatabase` +
  `DynamicStruct`), and by either name for the ones WPILib 2027 renamed (`RENAMED`, `other_field`);
  `types::format_number`; more custom data structures go here).
- `images.rs` images widgets show (a Boolean Box's, a Label's icon: PNG, JPEG, SVG via `resvg`), found in
  `images/` folders as fields are, imported into `~/.raptaboard/images/`, or built in (`BUILT_IN`: the repo's
  `images/*.svg`, our own CC0 icons; credits for any outside image go in `images/README.md`; and Tabler Icons,
  `tabler.rs`, named `tabler/…`, packed into `media/tabler/` by `scripts/tabler_icons.py`), with a texture
  cache.
- `alert_history.rs` the alert history (every group from connect, count-based; its panel and top-bar button
  are `ui/alert_history_panel.rs`).
- `tree/` the NT tree (read-only unless **Edit values** is ticked: `edit.rs`, for booleans, numbers, text,
  choosers and enums (`enums::guess`), off at each start; `mod.rs` building it, `selection.rs` row picking in
  `TreeSelection` and the drag payload `DraggedTopics`, `view.rs` drawing and the right-click menu (Add to
  grid, Add as ▸ any type that shows the row via `widgets::types_showing`, Add to list), `format.rs` short
  value text; values only for topics in open folders, via `NtConnection::watch_values`).
- `layout_file.rs` opening and saving layout files (written by `whole_file.rs`, as are the settings, checklist
  runs and pack state: all of a file or none; Ctrl+O/S/Shift+S; a file that's missing or isn't a layout, at
  startup or from Open, gets a dialog, `LayoutFile::load_problem`, offering Open, a new layout saved at that
  path (missing only), or Close).
- `grid.rs` the snap-grid rules (snapping, overlap; `reflow` and `make_room` push what's in a drag's way to
  the nearest free spots, `DashboardApp::pushed_aside` draws them there mid-drag; `fill_space`, `pack` and
  `PINNED` for the right-click menus' Fill space, Pack widgets and Pin in place, done in
  `DashboardApp::arrange`; Alt-drags place over others, `fits_over`/`place_over`/`tidy_overlaps`, by
  `raptaboard_layout::overlap`'s rules (nothing hidden completely), drawn and clicked in `draw_order`).
- `tabs.rs` tab actions (moving one by dragging it along the tab bar: `TabAction::Move`, `drop_place`, by row
  and then across, as tabs that don't fit wrap to another row) and their shortcuts.
- `edit.rs` undo/redo (`History`, which notices any layout change once a frame) and the widget editing
  shortcuts.
- The drag handling is in `ui/drag.rs` and `ui/grid_view/input.rs`.

## Where a widget's value comes from

- A widget draws from `widgets::Live`: its value (`Live::newest` for its topic's newest, the part for a widget
  bound to part of a struct), the frame's shared `Frame` (traces, the time, other topics' values, connection
  state, effects) and its `Place` (locked, input and free areas).
- `binding.rs` (no egui) is what a widget is bound to: `WidgetValues::of` (its value now: sampled per period,
  struct fields decoded) and `write_target` (where a sent value goes, or why it can't).
- Widget values come from a second set of subscriptions (`NtConnection::watch_widget_values`), one per
  `period` on the open tab.
- `traces.rs` (`Traces`) records the values over time that graphs show (every value, from the NT client's
  event stream, fed by `ui/live.rs` `record_traces`; a growable ring buffer per series; and each series'
  lowest and highest since a reset, `Traces::range`, for autoscaled bars and gauges: `shared/scale.rs`
  `with_autoscale`; and statistics, min, max and average, since reset or reconnect, `since_reset`, or over the
  last seconds, `window`, for number widgets' `shared/stats.rs`; both reset from the right-click menu through
  `WidgetType::resettable`).
- `sampling.rs` (`Sampler`) has each widget take a new value only once per its period, so fast redraws (mouse
  moves) or the tree watching the same topic don't make it jump ahead. A widget bound to a table has no value
  of its own, so `WidgetValues::of` gives it a `Sampler::beat`: without one the window redraws only when idle,
  4 times a second.
- For any new widget, read "When the window redraws" in `book/src/dev/widget-tutorial.md`, and test its redraw
  rate alone on a tab (`ui/tests/mod.rs` `longest_wait`).
- `tests/cpu_load.rs` is the ignored 30-widgets-at-50-Hz CPU test (runs with the tree shown and hidden; prints
  % of one core and of the machine); its `other_dashboard` test runs the same load against Elastic for
  comparison (set `RAPTABOARD_CPU_OTHER=elastic_dashboard`, Elastic on localhost, port 5810 free). Results are
  in `docs/spec.md`; VMs without hardware DX12 render in software, so their numbers don't count.
- Layout files open and save through native dialogs (`rfd`). Topics and struct fields drag from the tree onto
  the grid (`tree::DraggedTopic`, `widgets::for_topic`; struct fields use Elastic's `struct_meta`, read with
  `types::structs::field_value`).

## Widgets

- `widgets/` the grid widgets, one file per type implementing `widgets::WidgetType` and listed in
  `widgets::TYPES`; `ui/` only talks to the trait and never names a widget type (hooks: `extra_topics` with
  the server's tables, `background_topics`, `tab_mark`, `traced` for recorded series,
  `takes_topics`/`add_topics` for topics dropped on a widget).
- Text Display, Boolean Box (Elastic's Large Text Display opens as a Text Display with `fit_text` on:
  `widgets::upgrade`), Number Bar, Voltage View, Radial Gauge, Match Time, Battery (`builtin/battery.rs`),
  Single and Multi Color View.
- Graph (`egui_plot`; widgets needing a full `Ui` override `WidgetType::show_body`; records `history_kept`
  seconds, and paused, the wheel or a drag moves back through them, `graph::Window`, with lines thinned per
  pixel column, `graph::thin`; `show_stats` gives each line's min, max and average over the time shown or
  between the cursors, `graph::stats_between`).
- X/Y Graph and Polar Graph (`builtin/xy_graph.rs`: pairs of values recorded at the same time,
  `xy_graph::paired`, with a fading trail; `known_pair` for the structs that are an x and y).
- Toggle Switch and Toggle Button (`builtin/toggle.rs`), Number Slider (`builtin/number_slider.rs`).
- Dropdown and Split Button Chooser (`builtin/chooser.rs`: bound to a SendableChooser table, `table_types`,
  `sends_to` and `Frame::others`).
- Enum Dropdown and Enum Toggle (`builtin/enums.rs`: string or int topics, names from a list, a string[] topic
  or a chooser, guessed by `WidgetType::chosen`).
- Field (`builtin/field/`: a Pose2d/Pose3d (or array) struct topic or a `Field2d` table on a field from
  `fields.rs`, WPILib `fields` JSONs from the repo's `fields/` folder (2026 built in) or one picked with a
  file dialog; poses read by `types/field.rs` in the 2027 centered frame, `origin` for the old one;
  `layers.rs` the overlays: AprilTags, and layers of other robots, paths, the tags seen and objects (markers,
  on the field or robot-relative), each from a topic; `attachments.rs` cameras' views and parts fixed to the
  robot; the robot's trail comes from `trails.rs` (no egui; `Traces::trails`, recorded by `ui/live.rs` for
  every tab through `WidgetType::trail`, only while enabled); `target.rs` click to publish a target, through
  `Effect::PublishStruct` and `NtConnection::publish_struct`).
- Gyro (`builtin/gyro.rs`: a Rotation2d or Rotation3d struct topic, a number of degrees or a WPILib `Gyro`
  table, read by `types/angle.rs`; a Rotation3d's yaw too).
- SwerveDrive (`builtin/swerve.rs`: a `SwerveModuleState[]` with requested states, the whole robot's
  `ChassisSpeeds` (measured and requested) and a heading from other topics, or Elastic's `SwerveDrive` table,
  read by `types/swerve.rs`).
- Chassis Speeds (`builtin/chassis_speeds.rs`: a `ChassisSpeeds` or `Translation2d` as velocity and spin
  arrows, with requested speeds and a heading, read by `types/motion.rs`).
- 3D Pose (`builtin/pose3d.rs`: a Pose3d, Transform3d, Rotation3d or Quaternion as turning X, Y, Z axes; drag
  to orbit the view; read by `types/pose3d.rs`).
- Struct (`builtin/struct_view.rs`: any other struct or struct array as its fields, the way the tree shows
  them; last in `TYPES`; every whole struct dragged from the tree makes one, the Field, Gyro, 3D Pose, swerve
  view and Chassis Speeds come from "Add as").
- Table (`builtin/table.rs`: CSV text or an array of any struct as rows and columns, made only by "Add as";
  read by `types/table.rs`).
- Label (`builtin/label.rs`: fixed text, bound to no topic, `WidgetType::bound` false; the grid's "New Label"
  menu item, `grid::add_label`; Stream Deck key names).
- Mechanism2d (`builtin/mechanism.rs`: WPILib's `Mechanism2d` table, its ligaments drawn on its canvas, zoomed
  to what the mechanism has used (`fit`); read by `types/mechanism.rs`).
- Alerts (`builtin/alerts.rs`, reading them with `types/alerts.rs`; tones through `Frame::effects`, tab marks
  through `WidgetType::tab_mark`, and the lists it needs while its tab is closed through `background_topics`).
- Driver Station (`builtin/driver_station.rs`: the Driver Station's table, 2027's `/DriverStation`
  (`ControlWord`) or 2026's `/FMSInfo` (`FMSControlData`), read by `types/robot_state.rs` with the match
  details: the state large with a built-in icon, the alliance, match, station, replay, event, game data and
  DS/FMS, each part on or off (`show_*`); a sound per state change, built in or a file, from
  `WidgetType::state_sounds`: the first Driver Station's plan goes to `NtConnection::set_state_sounds`, and
  `state_sounds.rs` plays it on the NT thread as values arrive (`Watch` finds the changes), so it works with
  the window in the background).
- Command, Subsystem and Scheduler (`builtin/commands.rs`: WPILib's command-based tables, read by
  `types/commands.rs` in 2027's or 2026's format; a Command can show a name for the driver, `command_label`,
  and an icon, with or without the name; a Command's or Subsystem's `allow_control`, off by default, lets a
  click start or cancel commands).
- PIDController (`builtin/pid.rs`: a PID controller's gains, setpoint, measurement and a graph of them, read
  by `types/pid.rs`, which joins 2027's `/Telemetry/X` and `/Tunables/X` by name; `allow_control` lets a click
  type in a gain, setpoint or goal).
- Controller (`builtin/controller.rs`: a game controller robot code logs, `HID:*` tables read by
  `types/hid.rs`, its buttons, sticks and triggers on one picture, `media/controller/gamepad.svg`, an
  `images::Source::Drawing`).
- Camera Stream (`builtin/camera/`: a camera's `/CameraPublisher/` table, read by `types/camera.rs`;
  `cameras.rs` reads the streams on threads of their own, `watch`, and closes one a second after it was last
  drawn, so hidden tabs don't stream; `cameras/webrtc.rs` the WebRTC ones, with a decoder from a content pack,
  `set_decoder`; tests use `cameras::tests::FakeCamera` and `cameras::webrtc::tests::FakeWhep`, and
  `a_real_whep_server_streams`, ignored, a real server; `views.rs` its named views, picked by robot code
  through a topic or stepped through by a tap; `docs/spec.md` "Cameras").
- Widgets that write return the value to send from `show_body`, and `Place::locked` says whether their input
  covers the whole card; a List Layout child is the same `show_body`, given a `Ui` of its own by
  `list_layout::show`. On the grid, `WidgetType::show` puts it in the standard card; a widget with a card of
  its own overrides that.
- A type raptaboard doesn't have, such as a plugin not installed, draws as a placeholder.
- Widget files are in `widgets/builtin/`. Two that are nearly the same are one type with two kinds
  (`ChooserWidget`, `EnumWidget`, `xy_graph::Kind`).
- `widgets/group.rs` (the Group: an inner grid at `INNER_CELL` pixels a cell, drawn on a scaled `Area` layer,
  `Mapping`, `place`; its `shared` settings reach children through `with_shared`, used wherever a child is
  drawn, subscribed or recorded).
- `widgets/list_layout.rs` (List Layout drawing and its settings dialog).

## `widgets/shared/`

- `colors.rs` (the Material palette, `RED`, `GREEN`, `BLUE` and the rest: use these names instead of a color's
  numbers; `parse_hex` for hex text and `mix` for blending).
- `card.rs`, `entry.rs` (the box a value is typed into: Number Slider, editable Text Display).
- `pointer.rs` (where a tap really was: a touchscreen on macOS sends a whole tap in one frame and puts the
  cursor back, so positions come from the release event; `ui/taps.rs` `TapHold`, run from `raw_input_hook`,
  holds the move back to the mouse for the next frame so egui gives the tap to the widget tapped; tests replay
  it with `tap_burst`, mouse on another widget; a Windows touchscreen laptop worked without issues, tested by
  the user 2026-11-22).
- `sharp_text.rs` (text on a scaled layer laid out again at its size on the screen, so it isn't blurry).
- `format.rs` (number and enum text, `EnumDisplay`).
- `alert_sign.rs` (alert level colors and signs, for the widget, tab marks and history).
- `image_pick.rs` (an image drawn in a rectangle, the Import… button and the picture picker, a grid of
  pictures, `picker`/`image_row`: the Boolean Box's pictures and the Label's `icon`).
- `props.rs` (period, font size, colors; topic pickers: `topic_list`, the "Filter topics" box and the server's
  topics matching it, by the tree's rule `tree::matches_filter`, used in every topic drop-down and menu
  (`topic_picker`, `topic_menu`; their popups close on clicks outside only, so the box can be clicked)).
- `sound_pick.rs` (the sound dropdown: built-in and installed packs' sounds).
- `value_colors.rs` (color by value: thresholds or a gradient).
- `scale.rs` (bars' and gauges' shared settings, autoscale, and their `show`/`show_body`).
- `convert.rs` ("Show as": a number shown in another unit, from `types/units.rs`'s table or a custom factor
  and offset, for types whose `WidgetType::converts` is true; the value a widget draws is already converted by
  `WidgetValues::of`, and one it sends is converted back in `DashboardApp::send`; a Graph's lines are
  converted as they're drawn).
- `stats.rs` (min, max and average under a number).
- `text_style.rs` (a title's and value text's font (Sans, Mono, Serif, Narrow, Digital), color, bold and
  italic: `TextStyle`, the dialog's "Style…" rows, and the fonts from `media/fonts/`).
- `robot_view.rs` (a robot from above with speed and spin arrows, for the swerve view and Chassis Speeds).
- `settings.rs` (the settings dialog's shared rows; the dialog window is in `ui/dialogs.rs`).
- Setting keys are constants in the file that owns them, listed in `docs/spec.md` under "raptaboard widget
  settings" (keep that table in step).
- Adding a widget is a new file in `builtin/` (listed in `builtin/mod.rs`) plus one line in `TYPES`.

## Checklists and pages from robot code

- Checklists (`docs/checklists.md` has the plan, the format and the build order): `types/from_robot.rs`
  (no egui) reads what robot code publishes on `/raptaboard/` (`FromRobot::update`, parsed again only when a text
  changes), lays lists inside lists out as `rows`, and has the `Board` the screen draws (the lists and the
  run); `ui/checklist_window.rs` opens it in a window of its own (`raptaboard window` with
  `Showing::checklists` set; `open_checklists`, `move_checklists`, and the window's own frame,
  `show_checklist_window`), or in the grid's place if set so or no window can open; `ui/checklist_view/` is
  the screen itself (`Checklists`: `mod.rs` its state, menu and start page, `step.rs` the run page, `past.rs`
  the results and saved runs, `popups.rs` the pop-ups and on-screen keys; `take_keys`
  keeps Space and Enter from pressing buttons and feeds the on-screen keys' boxes; `ready` is when a tap
  counts), its top-bar button and the notice for an offered list. raptaboard keeps the run, so it goes on
  while the robot is off: `types/checklist_run.rs` (`Run`, no clock or egui) has the rules, and
  `checklist_desk.rs` (`Desk`, only in the main window) keeps it and the robot's lists, does what's tapped
  (`act`), and gives the robot its copy (`for_robot`, sent on `/raptaboard/Checklists/Run` by `tell_robot`). The
  checklists' own window gets the `Board` over `window_link.rs` and sends its taps back;
  `checklists_while_hidden` keeps this going with the main window minimized. `checklist_runs.rs` (no egui)
  saves each run in `~/.raptaboard/checklists/` as it goes (`Runs::record`; only the main window writes, tests
  have nowhere to save), and the lists and names for the next time, and makes its web page
  (`SavedRun::web_page`; everything goes through its `text`, which escapes it), and one sortable page of many
  (`Runs::export`, with `checklist_index.js` inside; a run's event, match and notes are raptaboard's, `About`,
  never the robot's); `types/checklist_report.rs` is a run in words, for the results, past runs and that page
  alike. A list's fingerprint (`List::fingerprint`) goes with its version there; `Run::changed` ends a run
  when the robot comes back with another version, fingerprint or commit. Changing how it's made makes every
  saved run look like another checklist (`a_fingerprint_changes_with_what_the_robot_sends_only`). A sensor's
  pass or fail and anything about motors always stays the robot's. The robot's side is
  `raptaboardlib` (Raptacon/raptaboard-lib). Which versions of the format can run is `FormatFit`, for the desk, the screen and the checker alike. The library's own name and version (`LIBRARY_TOPIC`) is only for problem reports (`FromRobot::about_library`). A step's `widgets` are drawn by `group::show_scaled`, only to look at: input goes only
  to types whose `WidgetType::input_only_changes_view` is true, such as a graph's pause
  (`DashboardApp::step_widgets`, counted in `tab_topics`, `record_traces` and `plugins::frame_started` as the
  deck's are). In `judging`, a step with no `ask`, or one that's `passed`, shows Next instead of Yes and No
  (`acknowledge`). A `run` step's motors run while a person holds a *controller* button, which robot code
  reads from the Driver Station: this only shows which (`button_picture`, `controller::draw_button`) and must
  never start one. `ui/tests/checklists.rs` has a scripted robot, which can go away and come back;
  `record_checklist_pictures` (ignored) goes through robot-2027's
  `examples/dashboard-test/sample_checklists.py` with the real library and takes the book's pictures.
- The checker, `raptaboard-cli check` (`robot_check.rs`, no egui): the schemas (built in with
  `include_str!`, read by `json_schema.rs`, which knows only the keywords and patterns they use; a test fails
  when a schema uses another), then what they can't say, and with `--address` the server's topics. A new
  cross-check goes in `check`, with its `Place`, so that the window can tint the widget. `ui/check_window.rs`
  is the same check in a window, from the raptaboard menu, on the open layout too, with the tint on the
  widgets (`tint_findings`), only while it's open. `widgets/setting_kinds.rs` has the kind of value each
  setting takes: a new setting needs a line there (tests say so, and compare it with how `props` reads it).
  The book's `guide/writing-checklists.md` is the guide for other teams.
- Pages from the robot (`docs/checklists.md` "Pages"): `types/from_robot.rs` reads them (`Page`,
  `/raptaboard/Pages/<id>`), and `ui/robot_page.rs` has the **Robot pages** checkbox (all of them or none,
  `robot_pages`), their tabs after the layout's, and **Keep a copy**; a tab's menu has **Copy as page**
  (`copy_as_page`), a layout file with that tab for the library's `Page.from_file`. Pages aren't in the
  layout: `with_page` adds the shown one as the last tab, open and locked, only around what draws it or counts
  its widgets (the grid, `record_traces`, `tab_topics`, `plugins::frame_started`), and takes it out again.
  Anything new that needs the open tab's widgets goes inside it; the page's Stream Deck keys are a Deck tab
  after that one while they have the deck (`with_page_keys`, for the deck's drawing, topics and traces; not
  the grid); saving, undo, settings and pop-outs stay outside. A page opens from its tab, a checklist step's
  **Open page** button (`FromRobot::page_now`; from the checklists' window, `FromWindow::OpenPage`), or when
  robot code asks as it does for a tab (`/Elastic/SelectedTab` with its title, id or topic:
  `ui/robot_requests.rs`, `show_page_for_robot`). Those opened by the last two have a tab with **Robot pages**
  off too (`asked`). `ui/tests/robot_page.rs`. A page's `controls` are help: what controller buttons and
  sticks do, in robot code's words (`page_controls` draws them). raptaboard sets no rules for them, so keep
  any policy or wording about when a button works out of it. What the robot says about those that aren't a
  `hint` (`/raptaboard/PageControls`) goes under them, always as high; its `pressed` lights the hints in use.
  `say_open_page` publishes which page is shown (`/raptaboard/OpenPage`); robot-2027's `Page.control` stops its
  motors by it, so anything that hides the page has to make `page_shown` false.
- The robot's menus, checkboxes and labels in the bars (`docs/checklists.md` "In the bars"): `BarItem` in
  `types/from_robot.rs` (`/raptaboard/Menus/<id>`; `bar_row` has the limits) and `ui/robot_bar.rs`, called from
  `panels::settings_bar`. Only kinds that are safe to click by accident: never a button. The robot's own row
  stays until it disconnects once used (`robot_row_used`), so tabs don't move. `ui/tests/robot_bar.rs`.

## Pop-out tabs

- Pop-out tabs (`docs/spec.md` milestone 7): a tab in a window of its own (`Tab::window`, `"window"` in the
  layout), each window a program of its own (`raptaboard window`, a hidden subcommand: its own taskbar button
  or Dock icon). `window_link.rs` (no egui) the messages, lines of JSON over the window's stdin/stdout; the
  main window sends with `Sender::queued`, as a full pipe would freeze it (Windows' are small, which once hung
  the tests there); `ui/pop_out.rs` the main window's side (`Launch`/`ProcessLaunch` start windows,
  `pop_out_windows` keeps them in step and takes their edits, place, lock, undo/redo/save and close; the tab
  bar's mark and menu are in `panels.rs`); `ui/window_mode.rs` the window's (`DashboardApp::new_window`,
  `show_window`: one tab, its own lock, locked with no bar and a 🔒 over the top left corner while the pointer
  is there, unlocked Size presets and Close); `main.rs` `run_window`. The window exits when its input ends
  (the main window closed). On Windows each window sets its own AppUserModelID
  (`raptaboard_win_console::set_app_id`, the crate's second unsafe call); on macOS it runs from a hard link
  named "<tab> - raptaboard" in `~/.raptaboard/windows/` (`ProcessLaunch::named_in`), the Dock's name for it.
  `ui/tab_picture.rs` the tab menu's Save picture… (a grid-only PNG from a viewport screenshot).
  `ui/tests/pop_out.rs` runs a window as a second headless app over real pipes (`PipeLaunch`).

## Stream Deck

- `crates/deck`: `raptaboard-deck`, Stream Deck support (`docs/streamdeck.md`). `thread.rs` is the deck thread
  (`Deck`: `start`, `show` the whole deck's picture, `events`, `status`, `set_brightness`; it finds the deck
  twice a second, notices unplugs by read error or USB's list, sends only keys that changed, leaves the splash
  (`set_goodbye`) or clears the keys when dropped, and on Ctrl+C through `quit.rs` in the app, and leaves the
  deck alone while Elgato's app runs).
- USB is behind `device.rs`'s `Usb` and `Device` traits: `hid.rs` is the real one (`HidUsb`, over
  `elgato-streamdeck` and `hidapi`; Linux builds need `libudev-dev`; Elgato's app found with `sysinfo` and
  `is_elgato_app`), and `thread.rs`'s tests use a fake, so the thread is tested in CI without a deck (`Timing`
  made short there). `lib.rs` has `Grid` (a model's keys) and `tiles` (the deck's picture cut into keys);
  `fake.rs` is the pretend deck (feature `fake`), for the thread's tests and the app's; `list.rs` lists the
  decks for `raptaboard-cli deck` (`cli::run_deck`, F6).
- The deck's brightness is the settings file's `deck_brightness` (⚙ Settings' slider, F5); Linux packages
  carry `packaging/linux/40-streamdeck.rules`, which `install.sh` offers with sudo (F4).
- `hid::tests::a_real_deck_takes_pictures_and_reads` is ignored: run it with a deck plugged in. Examples for a
  real deck: `probe` (times key pictures, shows presses) and `watch` (the deck thread's events while
  unplugging), `cargo run -p raptaboard-deck --release --example probe`; quit Elgato's app first.
- In the app (`deck/mod.rs` lists the modules): `deck/model.rs` (Deck tabs' models, `DeckModel`/`MODELS`, and
  `keep_on_deck`, which keeps edits on the keys or in the parking area past them (`parking`, `PARK_KEYS`;
  widgets parked there are off the deck); a Deck tab is a `Tab` with a `"deck": {"model": …}` object,
  `Tab::new_deck`, `deck_model`; `TabAction::NewDeck`/`SetDeckModel`; the grid view sizes `room` to the deck
  and draws its keys, `ui/tests/deck_tabs.rs`).
- `deck/keys.rs` (`KeyRenderer`: a Deck tab drawn for the keys on an egui context of its own, scaled to the
  keys' pixels, on the CPU).
- `ui/deck_out.rs` (the deck thread, `start_deck` from `main.rs`; the active Deck tab drawn for it each frame,
  at most 30 a second, sent when changed, its topics subscribed; `ui/tests/deck_keys.rs` runs it on the fake
  deck, presses included).
- `deck/action.rs` (keys' press actions, `KeyAction`, saved as a widget's `deck_action`; an Enum Toggle's or
  Enum Dropdown's key steps to its next name by default, C7, `Kind::CycleEnum`/`enum_step`, with "Fill from
  the enum" for a Cycle and "Radio keys from its names…" in its key's menu; a key's long press, C6,
  `deck_long_action` held `deck_hold_ms`, fired by `ui/deck_out.rs` `fire_holds` with a ring filling,
  `keys::draw_hold`; the tint, lit frame, missed outline and ring drawn by `keys::decorate` on the deck and
  the screen alike; on the screen's Deck tab a right-click is the long press at once, `long_press_key`, as a
  Mac touchscreen sends a long touch as one; Radio keys lit by `deck/keys.rs` `is_lit`, and a press whose
  value is replaced within 500 ms outlined, `ui/deck_out.rs` `check_presses`, on the deck and the screen; the
  tab bar's ⊞ green on the deck's tab; locked, clicking a key on the screen's Deck tab presses it,
  `grid_view/deck.rs` `screen_key_input`, `deck_out.rs` `KeySource`, and the keys area is black with
  `keys::key_visuals`; written by `ui/deck_out.rs`, set in `ui/deck_settings.rs`, the settings dialog's "Deck
  key" page on Deck tabs).
- `widgets/shared/border.rs` (D: border rules, `border_rules`/`border_default`, drawn by `card::show`
  everywhere (and `card::draw` with only a painter; a List Layout child's round its row,
  `list_layout::draw_with`), inside a Radio key's lit frame, a "Border" section in every widget's settings;
  D4: the same engine's `RuleSet`s for the background, `background_rules`, and pictures' tint, `tint_rules`,
  lent to the drawing by `card::show` as `card::RuleColors`, "Background rules" and "Picture tint rules"
  sections, the latter for `WidgetType::tints_pictures`).
- `widgets/shared/card.rs`'s `title_place` (B5: the title's bar, inside or hidden, shown once locked;
  `card::set_editing` from the grid view keeps the bar while unlocked, unless the settings dialog's "Preview"
  is on: `DashboardApp::looks_locked`).
- `deck/radio.rs` with `ui/radio_wizard.rs` (C8: a Deck tab key's "New radio group…" makes one Label per
  choice with its Radio action, in a Group unless unticked; "Edit radio group…" on a Radio key or its Group
  opens it again on them, `radio::existing`; `deck/tint.rs`: a Radio group's tint, one per topic in the Deck
  tab's `"deck"` object, a key opting out with `deck_tint`).
- Groups on Deck tabs are on keys (`group::KEYS`, kept by `deck::model::fit_key_groups`: a key an inner cell,
  no title; on the deck only their widgets are drawn, `grid::WidgetAt`/`deck::keys::key_widgets`, and pressed).
- `deck/choice.rs` (which Deck tab the deck shows: `DeckChoice`, the layout's top-level `"stream_deck"`
  object, and a robot's request by name or number on `/raptaboard/Deck/SelectedTab`) with `ui/deck_select.rs`
  (the top bar's `Deck:` dropdown and "Follow robot", publishing the choice and reading the robot's,
  `sync_deck_selection` from `deck_tick`).
- `deck/splash.rs` (B6: the splash, raptaboard's icon with its gear turning for 2 s when a deck is found, then
  a circle from the middle dissolving into the Deck tab, staying with no Deck tab picked; and while
  disconnected, a red circle and X fading in and out over the dimmed keys; shown by `ui/deck_out.rs`,
  `DeckOut::splash_for`).
- A tab plugin on the deck (G1, G2: an empty Deck tab with its tab name: `ui/deck_out.rs` `plugin_picture` and
  `press_plugin`, `KeyRenderer::draw_plugin`; its keys go to the plugin as "Deck 5x3 key 7", the SDK's
  `deck_key`).
- A plugin widget's keys (G5: `Kind::Plugin`, `press_plugin_widget`, counted from its own top left;
  `deck::model::tell_plugins_their_keys` keeps its `deck_keys` setting; one copy for the window and the deck,
  `plugins::share_workers`).
- `deck/raster.rs` draws egui's tessellated output on the CPU (the renderer chosen for keys, so it runs off
  the UI thread and is testable without a GPU).
- `examples/deck_render.rs` draws real widgets on a 5×3 deck on the CPU and the GPU, compares and times them,
  and shows them on a deck if one is plugged in (`cargo run -p raptaboard --release --example deck_render`;
  needs a GPU). `examples/deck_press.rs` times key presses reaching an in-process NT server through
  `NtConnection::write` (`-- --auto` needs no deck).

## The sim layout

- `layouts/robot2027_sim.json`: a layout for trying widgets against the robot-2027 sim (`cargo run -p
  raptaboard -- --address sim layouts/robot2027_sim.json`). Its `/DashTest/` topics come from robot-2027's
  `examples/dashboard-test` (`dashboard_test_topics.py`; run its own sim there, `python -m robotpy sim`, on
  the RobotPy 2027 beta in a Python 3.15 environment of its own, as its `robot.py` says; changes go through
  PRs to robot-2027's `main`).
- It also keeps widgets for things that don't exist, on purpose, to test that handling: "Never published" and
  "Missing text" (topics never sent), "Missing field" (a field `OrbitPose` doesn't have), and the "Missing
  child" row in Module CAN. Keep them when editing the layout.
- Its Writing tab has a Toggle Switch and a Toggle Button on `/DashTest/Toggle` (published once by the test
  topics, never overwritten) and a Boolean Box on `/DashTest/ToggleEcho` (the value robot code read back),
  plus "Not published (fails)", a toggle on a topic that's never sent, for the failed-write flash, tone and
  message; keep it too. Two Number Sliders on `/DashTest/Setpoint` (0 to 100; one sends on release, one every
  value in steps of 5) with a Text Display on `/DashTest/SetpointEcho`, and "Setpoint (typed)", an editable
  Text Display. "Auto mode" (Dropdown) and "Test" (Split Button) are choosers on robot-2027's
  `/Tunables/DashTest/Auto mode` and `DashTest/Test mode` (2027 `tunables.Selectable` choosers). "Manual
  chooser" is on `/DashTest/ManualChooser`, one made by hand from plain topics (`.type` and all) to show a
  chooser is found by its `.type` at any path. "Robot code: show Cameras" (`/DashTest/ShowCameras`: the sim
  asks for the Cameras tab, then Writing after 5 s) and "Robot code: notify" (`/DashTest/SendNotification`: an
  info, a warning, then an error) try ElasticLib's requests, and "Robot code: show a page"
  (`/DashTest/ShowPage`) a page of the robot's; the sim never sends them unasked.
- Its Enums tab has enum widgets on robot-2027's `/DashTest/IntakeMode` (two-way: the robot steps it every 5
  s, names in `IntakeModeOptions`) and `/DashTest/ArmLevel` (int, names listed), an Enum Toggle on the Test
  chooser, and watch-only (not editable) widgets.
- Its Widgets tab has a Boolean Box on `IntakeDeployed` showing the built-in `motor-on.svg` / `motor-off.svg`,
  a Struct on `/DashTest/CyclingMode` (an enum that steps through values, one with no name) and a Mechanism2d
  on robot-2027's `/Telemetry/DashTest/Lift` (an elevator rising and falling with an arm swinging on top).
- Its Field tab has Fields on `OrbitPose` (WPILib 2027's centered frame), one with layers for `Fleet`,
  `OrbitPath`, `SeenTags` (the tags Robot-2026's cameras would see), `Fuel` (balls, field positions) and
  `SeenFuel` (the balls ahead, robot-relative: each ring should land on a ball), with Robot-2026's two cameras
  and an intake (on `IntakeDeployed`, reaching `IntakeExtensionIn` inches) attached to the robot. Below the
  red-side one, "Field2d table (2027)" on robot-2027's `/Telemetry/DashTest/Field` (a WPILib Field2d: `Robot`
  on `OrbitPose` and the `Fleet`, each a `struct:Pose2d[]`). "Path and trail", below them, has a robot that
  strays from its path (`/DashTest/PathRobot`, with a 5 s trail, which needs the sim enabled) and the topics
  PathPlanner publishes, which robot-2027 pretends until its library is out for 2027. Two Gyros: one on
  `OrbitHeading` (a Rotation2d) and one on the `Gyro` table (degrees, clockwise), which should read the same,
  and two swerve views: `ModuleStates` (spinning) and robot-2027's drivetrain,
  `/Telemetry/Drive/MeasuredStates` against `SetpointStates` with `MeasuredSpeeds` against `CommandedSpeeds`,
  turned by `Pose` (the main robot's sim, not the example). Beside the red-side Field, a Chassis Speeds on
  `/Telemetry/Drive/MeasuredSpeeds` against `CommandedSpeeds` (the keyboard joystick can't spin the sim
  drivetrain: rotation is Xbox axis 4 and it has three axes), and one on robot-2027's scripted
  `/DashTest/CommandedSpeeds` against `MeasuredSpeeds`, which lag 0.3 s and reach 90% of the speed and 80% of
  the spin. Below the Gyros, a 3D Pose on robot-2027's `TumblePose` (a Pose3d that pitches and rolls).
- Its Commands tab (after Alerts) has Commands on robot-2027's `/Tunables/DashTest/IntakeRun` (scheduled 2 s
  of every 4) and `IntakeIdle`, the `Intake` Subsystem (`/Telemetry/DashTest/`, as a subsystem can't be a
  tunable) and the `/Tunables/` `Scheduler`; IntakeRun and the Subsystem have `allow_control` on, so clicking
  them starts or cancels IntakeRun. Below them, PIDControllers on `LiftPID` (following the Lift) and
  `TurretPID` (profiled; it turns to a goal typed in).
- Its Controllers tab has robot-2027's `Driver` (an Xbox controller on port 0, moved by the sim GUI's
  joysticks) and `CoDriver` (a pretend DualSense that works itself).
- Its Cameras tab has robot-2027's sim cameras (`/CameraPublisher/`, drawn from the robot's place on the
  field): the front one, whose view robot code changes every 8 s (`/DashTest/CameraView`), "Vision Camera"
  (the same with a box on each AprilTag, as PhotonVision draws), "Front Camera (WebRTC)" (H.264, which needs
  the decoder pack, and `aiortc` in the sim's Python) and the back one; and "Never published camera", missing
  on purpose.
- Its Alerts tab shows robot-2027's alerts (its test topics add a warning, an info, and an error on for 3 s
  every 10 s, in the group `Alerts` on its stand-in for SystemCore's alerts server, port 6810:
  `/Netcomm/Alerts/Alerts`; "Every group" adds the pretend `CTRE` fault, on while the battery sags), and a
  Driver Station on `/DriverStation` (the sim runs RobotPy 2027; enabling, disabling or switching modes in the
  sim's Driver Station plays its sounds).
- The layout turns on the window border by state (cyan with no robot, none while disabled) and the red flash
  after a disable (its `"robot_state"` object).
- "Writing in a list" holds the toggles and a slider as List Layout children.
- Its Groups tab has two Groups (the book's Group pictures): "Drive panel" (6 by 5 tab cells, 4 rows: 5
  columns that fill it exactly; keep that fit if editing) and "Module CAN (no grid lines)".
- Its Deck tabs, before Overview, are for trying the Stream Deck by hand (`docs/streamdeck.md`): "Deck:
  driver" (MK.2, mostly one-key widgets: the toggle (a press toggles it) and its echo (only a long press,
  toggling it: a tap does nothing), "Hold: toggle" (momentary on the same topic; its picture tinted amber
  while `/DashTest/Blink` is true, a tint rule), enum toggles, "Setpoint 0/50/100" (a cycle; a long press sets
  0; red over 75 and blue under 25, background rules), "→ Radio" (bottom right, switches the deck's tab), a 3D
  Pose on `Fleet[0]` and a Gyro, battery, match time, "Never published" for a key with no data, and two
  widgets parked past the keys), "Deck: XL gauges" (XL: widgets covering several keys, a graph, a mechanism
  and a gyro, and "Setpoint +10", a step), "Deck: mini" (Mini: "→ Driver", one widget parked and one past even
  the parking area, as a model change leaves it) and "Deck: radio" (MK.2: Radio keys Low/Mid/High on
  `/DashTest/ArmLevel`, Labels whose Radio actions name the topic, in a Group on the keys, "Rejected Write
  Key", a press the sim overwrites, for the missed-press outline, and "→ Driver" on the same key as "→ Radio",
  so it flips between the two); keep them when editing.
- Its last tab, Overview, is the README's and the book introduction's picture (`tabs/overview.png`, taken with
  the sim in teleop): the Field, a Group, a Graph, an X/Y Graph and Driver Station; keep it last, so the
  widget pictures still come from the other tabs.
