# raptaboard

An FRC driver dashboard written in Rust, from FRC Team 3200 (Raptacon). It started from
[Elastic](https://github.com/Gold872/elastic-dashboard) and aims past it: everything Elastic does,
a richer set of widget settings, and **widget plugins**: small WebAssembly programs that load
without rebuilding the dashboard and draw a NetworkTables table, such as an arm subsystem, or fill
a whole tab.

Status: **0.8.1** is the latest release, with checklists, tabs and menus from robot code, tabs drawn
at any size, and problem reports (see [CHANGELOG.md](CHANGELOG.md)). It opens and saves
Elastic layouts, connects to the robot over NetworkTables (by team number, the Driver Station,
SystemCore or the sim), shows a live tree of every topic, and has most of Elastic's widgets and more
of its own (X/Y and Polar Graphs, a Field widget with layers, Alerts with a history), widget plugins
and content packs. An Elgato Stream Deck plugged into the laptop shows values on its keys and sends
values to the robot when they're pressed.

**Documentation: [tuffinmuffin.github.io/raptaboard](https://tuffinmuffin.github.io/raptaboard/)**:
using raptaboard, developing it, and writing plugins. Its source is in [`book/`](book/src/SUMMARY.md).

![raptaboard locked as a driver sees it, with the robot sim in teleop: the Field with its cameras, paths and game pieces, a Group of swerve modules, a toggle, a timer and the battery, a Graph, an X/Y Graph of the robot's orbit, and the match state](book/src/images/tabs/overview.png)

## Highlights

- **Elastic layouts open**, and raptaboard saves files Elastic can open again.
- **The Field** with layers: other robots, paths, the AprilTags your cameras see, game pieces, and
  cameras' views and parts riding on the robot.
- **Arranging that keeps out of your way**: widgets slide aside to make room as you drag, hold Alt
  to overlap them, and **Fill space**, **Pack widgets** and **Pin in place** tidy up.
- **Groups and List Layouts** hold widgets together, and can set every widget's text and update
  rate at once.
- **Graphs that look back**: pause and scroll back up to ten minutes, statistics between
  cursors, X/Y and Polar Graphs.
- **Text styles**: Sans, Mono, Serif, Narrow or a seven-segment Digital font, bold, italic, any
  color.
- **Stream Deck keys**: lay out a deck's keys as a tab, with values, colors and icons on them, and
  keys that toggle, set, step, cycle or hold values on the robot (see below).
- **Checklists from robot code**: a checkout after a match or a repair, one step at a time. The robot
  checks its own sensors and asks about the rest, and every run's results are kept.
- **Tabs and menus from robot code**: such as a page for zeroing the swerve modules, there when
  you're connected to that robot. [raptaboard-lib](https://github.com/Raptacon/raptaboard-lib) is the library for these and
  for checklists, in Python, Java and C++ ([how to install it](https://tuffinmuffin.github.io/raptaboard/guide/robot-library.html); Python comes first).
- **Tab scale**: draw a tab smaller, to fit more, or larger, to read it from further away.
- **Pop-out tabs**: put a tab in a window of its own, for a second screen or a coach's monitor.
- **Colors that follow values**: border, background and picture tint rules on any widget, from
  its own value or another topic's.
- **The robot's state** on the window's border, a sound for each change, and alerts with a history.
- **Plugins and content packs**: widgets and whole tabs as WebAssembly plugins, sounds and more,
  downloaded only when you choose.

See [the book](https://tuffinmuffin.github.io/raptaboard/) for all of it.

## Stream Deck

![The Deck: driver tab: a 5 by 3 grid of black keys showing a toggle, its echo, enum toggles, a
setpoint, the battery, the match time, a 3D pose and a gyro](book/src/images/tabs/deck-driver.png)

raptaboard drives an Elgato Stream Deck (MK.2, Original, Mini, XL or Neo) over USB, without
Elgato's software. A **Deck tab** is laid out like any other tab, one grid cell a key, and saved in
the layout with the rest of the dashboard. Its widgets are drawn on the keys: values, colors,
text and icons (raptaboard's own and the thousands of [Tabler icons](https://tabler.io/icons)).
Pressing a key does what its widget's **press action** says: toggle a boolean, set a value, step
or cycle a number, hold a value while the key is down, pick one of a radio group, or switch the
deck to another Deck tab; a long press can do something else. The robot can choose which Deck
tab the deck shows, through `/raptaboard/Deck/SelectedTab` (a climb tab in the endgame, say).
Locked, clicking a key on the screen's Deck tab presses it too, so a layout can be tried
against the robot simulator with no deck plugged in. While the robot isn't connected, presses are
ignored rather than saved up.

Quit Elgato's Stream Deck app on the Driver Station laptop first: while it runs, raptaboard leaves
the deck alone. On Linux, `install.sh` offers the udev rule older distributions need.
`raptaboard-cli deck` lists the decks raptaboard can see. The book's
[Stream Deck chapter](https://tuffinmuffin.github.io/raptaboard/guide/stream-deck.html) has the
rest, robot code included.

## Install

**Windows: the [Microsoft Store](https://apps.microsoft.com/detail/9N5CLXQLBQNF)** is the easiest:
signed, no "Windows protected your PC" prompt, and it updates itself. Store updates can come a
little after a GitHub release, and the Store version doesn't include `raptaboard-cli`; for those,
use the files below.

Or download the file for your computer from the
[latest release](https://github.com/tuffinmuffin/raptaboard/releases/latest):

| System | File |
| --- | --- |
| Windows, installed (Start menu, uninstaller; no admin needed) | `raptaboard-<version>-windows-x64-setup.exe` |
| Windows, portable (unzip and run; settings stay in its folder) | `raptaboard-<version>-windows-x64.zip` |
| macOS 11+, Apple Silicon (M1 or newer; Intel Macs up to 0.7.0) | `raptaboard-<version>-macos-arm64.zip` |
| Linux x64 (`./install.sh` adds it to your menu, for you only) | `raptaboard-<version>-linux-x64.tar.gz` |

**Updating?** Quit raptaboard first, then install.

These builds aren't signed yet, so the first start asks first. **Windows:** at "Windows protected
your PC", click "More info", then "Run anyway". **macOS:** right-click raptaboard.app, choose
Open, then Open again. Each package has a README.txt with first steps.

## Building from source

With [Rust](https://rustup.rs) installed: `cargo run -p raptaboard` and `cargo test --workspace`.
See [Building from source](https://tuffinmuffin.github.io/raptaboard/dev/building.html) for the
options, Linux's libraries and building the book.

## Contributing

Work happens on branches with pull requests into `main`; see
[Contributing](https://tuffinmuffin.github.io/raptaboard/dev/contributing.html).

## License

MIT, see `LICENSE`. raptaboard includes sounds, images and fields from others and is built from
open-source crates: see [License](https://tuffinmuffin.github.io/raptaboard/license.html).
