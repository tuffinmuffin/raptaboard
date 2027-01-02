# Changelog

What changes in each raptaboard release. Newest first.

## Unreleased

- **Breaking: `raptaboard-cli check`** is the new name of `raptaboard-cli checkout check`, which finds mistakes in checklists
  and pages from robot code.
- **Breaking: saved checklist runs** go in `.raptaboard/checklists` in your home folder, not `.raptaboard/checkouts`. Runs
  saved before aren't listed any more. To keep them, rename the folder while raptaboard is closed.
- **Problem reports name the robot's library** and its version, if robot code uses a
  [raptaboard-lib](https://github.com/Raptacon/raptaboard-lib) new enough to say it.

## 0.8.1

A small release for robot code: the topics that checklists, pages and menus come on have new names.

- **Breaking, for robot code with checklists, pages or menus:** their topics are under `/raptaboard/` now, not
  `/Checkout/`. Robot code made for 0.8.0 doesn't show them in 0.8.1, and the other way around, so update the robot's library
  and raptaboard together. Your layouts, saved runs and everything else stay as they were.

  | 0.8.0 | 0.8.1 |
  | --- | --- |
  | `/Checkout/Format` | `/raptaboard/Format` |
  | `/Checkout/Pages/`, `OpenPage`, `PageControls` | `/raptaboard/Pages/`, `OpenPage`, `PageControls` |
  | `/Checkout/Bar/` | `/raptaboard/Menus/` |
  | `/Checkout/Lists/`, `Run`, `Step`, `Offer`, `Readings/` | `/raptaboard/Checklists/Lists/`, `Run`, `Step`, `Offer`, `Readings/` |

- **The robot code library has a repo of its own,** [raptaboard-lib](https://github.com/Raptacon/raptaboard-lib), for
  Python, Java and C++. Python comes first. The book has
  [how to install it](https://tuffinmuffin.github.io/raptaboard/guide/robot-library.html).
- **From here on, new versions keep running older checklists:** when the format changes, raptaboard goes on reading the old
  one, at least until the season is over. If a robot's library is too old or too new, it says which side to update.

## 0.8.0

Checklists, tabs and menus that robot code brings with it, tabs drawn at any size, and problem
reports.

### Checklists

- **Checkout checklists:** robot code can bring a checklist, for after a match or a repair, and
  raptaboard shows it one step at a time. The robot checks its own sensors and asks about the rest.
  The **Checklists** button is there once a robot with some has been connected. They open in a
  window of their own or in the main window, with large buttons to tap, as the Driver Station uses
  Space and Enter.
- **A step can show widgets**, such as a light for the sensor it's checking or a graph to pause and
  go over. It can run motors while you hold a button on a controller, and a picture shows which
  button. After a measurement it waits for **Next**, so there's time to look.
- **They work with the robot off too**, such as to measure the battery first: raptaboard keeps the
  lists and the run, and the robot does its steps when it's on. If it comes back with different
  code, the run ends as **Aborted**, so a report is always about one version.
- **A part of a longer list** can be skipped whole before it starts.
- **Closing raptaboard during a checklist** asks first, as that ends the run.
- **Results are kept on this computer:** **Past runs** lists every run with what failed or was
  skipped and why, also with no robot (raptaboard menu → **Checklist runs…**). A run can have an
  event, a match and notes, entered before it starts. **Open as web page** makes a page to print or
  send. **Export** puts all runs, or the ones you tick, on one web page to sort, search and filter,
  and **Delete** removes them.
- **Every report says which code it's about:** the robot code's commit, and the checklist's version
  if it has one, with a fingerprint that changes when the checklist does. The Checklists screen
  shows them too.
- **`raptaboard-cli checkout check`** finds mistakes in checklists and pages from robot code, in
  files or on a running robot or simulator, such as a topic nothing publishes. **Check layout and
  robot pages…** in the raptaboard menu does the same in a window, for the open layout too, and
  tints the widgets it's about.
- The book has new pages on using checklists, writing them in Python or any other language, and
  setting their versions.

### From robot code

- **Pages:** robot code can build a tab, such as one for zeroing the swerve modules. The new **Robot
  pages** checkbox shows them after your own tabs, with a new one's name in blue until you open it.
  They aren't part of your layout; **Keep a copy** adds one. Robot code or a checklist's step can
  open one.
- **Pages can have Stream Deck keys**, in a tab beside them: pick them in the **Deck:** dropdown.
  They can also show what the robot's controller buttons and sticks do, and light the ones being
  used.
- **Copy as page:** right-click a tab to give one you arranged by hand to robot code.
- **Menus:** robot code can put a few menus, checkboxes and labels at the top of the window, such as
  the auto to run or which code the robot has, there whatever tab is open. ⚙ Settings can hide them.
- **`raptaboard-cli widgets`** lists every widget and its settings (`--json` for programs that write
  layouts).

### Tabs and the window

- **Tab scale:** right-click a tab → **Scale** to draw it smaller, to fit more, or larger, to read
  it from further away. **Fit to window** shows every widget. Ctrl and the mouse wheel over the
  unlocked grid change it too.
- **A tidier top bar:** **Open…**, **Save**, **Save as…**, **Settings…** and **Exit** are in a menu
  under the raptaboard name. The layout file's name is only in the window's title, with a • for
  unsaved changes. An arrow at the left edge of the grid opens and closes the NetworkTables tree.
  Point at the connection to see how many tabs and widgets the layout has.
- **A shorter top bar:** ⚙ Settings can turn the connection's text into only a green dot while
  connected, and hide the **Deck:** dropdown.
- **Tabs and bars that don't fit** go on another row. Before, they ran off the side of the window.
- The **Settings** window has tabs: Connection, Window, Robot code, Stream Deck and Content packs.
  It scrolls when raptaboard's window is short.
- **Scrolling** with a trackpad stops at the end instead of bouncing, and goes up and down or
  sideways, not both at once.
- **About** has raptaboard's icon, and links to [raptacon.org](https://raptacon.org) and [Raptacon
  on GitHub](https://github.com/Raptacon).

### Widgets

- **Table widget:** shows CSV text, or an array of structs, as rows and columns, such as every
  swerve module's offset. Right-click a topic → **Add as** → **Table**. Stripes and lines between
  its cells are settings.
- **Text Display** shows text of several lines as lines, and can have a **Copy button**, such as for
  offsets to paste into robot code.
- **Typed values have a ✓ button** that sends them: in a Text Display, a Number Slider, a
  PIDController and the tree. Enter still does, but the Driver Station also takes it, to disable the
  robot.
- **Edit values in the tree:** tick **Edit values** above the NetworkTables tree to tick booleans
  there, pick from choosers and named states (enums), and click a number or text to type a new one.
  It's off each time raptaboard starts.
- **Groups:** text in a Group is sharp at any size. Graphs, 3D views and tables in a Group can be
  used while unlocked. Picking a topic in the tree outlines just its widget in a Group, not a row
  across it.
- **Remove from group** in a widget's right-click menu puts it on the grid, in the nearest free
  space. Before, it deleted the widget.
- **Graphs:** a value that stays the same and then jumps is drawn as a step, not a slope. The
  PIDController's graph too.

### The Field

- **Your robot's trail:** a line behind it shows where it has been while enabled, up to the last 60
  seconds. It stays after autonomous to look at. Turn it on with **Trail** in the Field's settings.
- **Paths** can be dashed or dotted and have a width, and **Add PathPlanner's path** shows the path
  its library is following and where the robot should be on it.
- **Fields from content packs:** a pack can add fields, or correct a built-in one, so a new season's
  field doesn't need a new raptaboard. A Field set to **Newest season**, as new ones are, changes to
  it by itself. Pick a field by name to keep it.

### WPILib 2027

- **Tunables:** one made with `robust=True` can be changed, by widgets, Stream Deck keys and the
  tree. One marked read-only (`mutable=False`) says so instead of seeming to take a change.
- **Single and Multi Color View** take 2027's `Color` and `Color8Bit`, as well as text such as
  `#FF8800`.
- **Fixed:** with a 2027 robot, a Mechanism2d drew nothing, and swerve and chassis speed widgets
  saved with a 2026 robot stayed empty, as WPILib renamed what they show. An X/Y Graph takes the
  renamed chassis speeds too.
- **Fixed:** Driver Station no longer shows red before the robot has an alliance.

### When something goes wrong

- **Logs and problem reports:** raptaboard keeps a log of its last runs, and what went wrong if it
  crashes. The next start says so in the bar. **Save a problem report…** in the raptaboard menu puts
  the logs in a zip file, to look at and send to whoever helps you. raptaboard never sends anything
  by itself.
- **A clear message when raptaboard can't start,** such as graphics it can't use or a mistake in a
  shortcut's options: what went wrong, what to try and where to report it. Before, a Windows
  computer showed nothing.

### Other fixes

- A slider in a Group, or a Field's target, goes where you tap or let go; before, it could land
  somewhere else. The same for the times and values read off a graph or X/Y graph in a Group.
- A graph opened on another tab no longer starts with an old value as a flat line.
- Shortcuts are off while the Radio wizard is open. Before, Delete could remove the selected widget
  behind it.
- A widget with an absurdly long update period, in a layout file or from robot code, closed
  raptaboard.

### macOS

- raptaboard is now for Apple Silicon (M1 or newer) only, which makes the app less than half the
  size. The last version for Intel Macs is 0.7.0.

## 0.7.0

Cameras, numbers in the unit you want, and plugins on the Stream Deck.

- **Camera Stream widget:** a robot camera's live picture (MJPEG, as WPILib's camera server sends).
  Ask for a lower frame rate, size or quality to save network traffic, or turn on **Low rate** to
  switch with a tap on the picture. Cameras on hidden tabs don't stream, and a picture that stopped says so.
- **Camera views:** a Camera Stream can have several named views (another camera, a lower rate, off). A tap
  steps through them, and robot code can pick one by name.
- **WebRTC cameras** (H.264), as SystemCore and Limelight send in 2027: about an eighth of MJPEG's network
  traffic. They need a video decoder, Cisco's OpenH264, a content pack that downloads it from Cisco. A camera with
  both kinds of stream shows MJPEG without it, or while WebRTC doesn't work. Tried with a test server only, not yet
  with a real SystemCore or Limelight.
- **Robot code can switch tabs and pop up notifications**, on the same topics as Elastic, so robot code that
  uses ElasticLib works unchanged. ⚙ Settings can turn either off.
- The **Full rate / Low rate** button is larger, for touchscreens.
- **Show a number in another unit:** radians as degrees, meters as feet, rpm as rotations per second,
  °C as °F and more, or your own factor and offset. Pick it in a number widget's settings, **Show as**.
  Sliders and typed values are sent in the robot's own unit.
- **Graphs show units**, and each line can be shown in another one, to compare degrees with radians on one
  scale.
- Typing `V` as a Voltage View's unit now keeps it, when the topic has another unit of its own.
- **Tab plugins on the Stream Deck:** an empty Deck tab with a tab plugin's name shows the plugin
  across the deck's keys, and its keys go to the plugin.
- **Plugin widgets on the Stream Deck** get their keys' presses, counted from the widget's own top
  left corner. The book has a guide to writing one, with an example.
- **A plugin that stopped** has its **Restart** button right under the reason, not at the bottom edge
  of the tab, and a long reason wraps instead of running off the sides.
- Closing raptaboard leaves its logo on the Stream Deck, not the last keys, also when it's stopped with
  Ctrl+C.

## 0.6.0

Stream Deck keys, robots on WPILib 2027, tabs in windows of their own, and widgets for commands, PID
controllers and game controllers. 2026 robots work as before.

- **Stream Deck:** plug in an Elgato Stream Deck (MK.2, Original, V2, Mini, XL or Neo) and lay out its
  keys as a tab: right-click the tab bar's **+** → **New Deck tab**. Any widget works on a key, or
  across several. A press can toggle, set, step, cycle or hold a value, or switch the deck's tab, and
  a long press can do something else. A wizard makes radio groups (Low, Mid, High), and robot code
  can choose which tab the deck shows. Quit Elgato's own app first: both can't use the deck at once.
- **WPILib 2027:** choosers, Field2d, the Driver Station's state and alerts are read in 2027's
  formats as well as 2026's. Alerts come from SystemCore's own server too (port 6810, changed in
  ⚙ Settings or with `--alerts-port`).
- **Pop-out tabs:** right-click a tab → **Pop out** to give it a window of its own, for a second
  screen or a coach's monitor.
- **Command, Subsystem and Scheduler widgets:** what's running on the robot. A Command can show a
  name and icon meant for the driver, and with **Allow control** on, a click starts or cancels it.
- **PIDController widget:** the gains, setpoint and measurement, with a graph of how well it's
  following. With **Allow control** on, click a gain or the setpoint to type a new one.
- **Controller widget:** the buttons, sticks and triggers of a game controller that robot code
  logs, on one picture, with each type of controller's own names.
- **Colors that follow values:** rules for any widget's border and background, and for a picture's
  tint, from its own value or another topic's.
- **Labels and icons:** a Label shows fixed text, an icon or both. Pictures now include thousands of
  Tabler icons, with a search box.
- **Units:** a unit the robot publishes with a topic is shown by bars, gauges, sliders, Text Displays
  and the tree. Each widget can show its own unit instead, or none.
- **FMSInfo is now Driver Station:** the same widget, renamed; layouts with the old name still
  open. It also shows the OpMode, and says **No DS** when no Driver Station is connected.
- **Smoother tables:** a tab with only table widgets, such as a Mechanism2d, redraws smoothly
  instead of four times a second.
- **Starts on every Windows computer:** raptaboard no longer needs Microsoft's Visual C++
  runtime (`vcruntime140.dll`), so it starts on computers that don't have it installed.
- **Smaller program:** even with everything new, raptaboard itself is about a fifth smaller on Windows
  (34 MB, from 43), and a little smaller on macOS and Linux.

## 0.5.0

Arranging the dashboard: widgets that make room, overlap, Groups, and text styles, with the book
covering all of raptaboard. Back in the Microsoft Store.

- **Widgets make room:** a widget moved or resized onto others, a topic dropped from the tree, or
  a list's widget dragged out pushes what's in the way aside to the nearest free spots, shown as
  you drag, instead of being refused. One Undo puts them all back; Escape calls a drag off.
- **Overlap with Alt:** hold Alt (Option on a Mac) while dragging or resizing a widget, dropping
  topics from the tree, or dragging a widget out of a list or Group, to place it partly over
  others, in front, such as a label on a camera view. No widget can be hidden completely.
  **Bring to front** and **Send to back** are in the right-click menu of anything overlapping
  another, Groups and lists too.
- **Fill space, Pack widgets and Pin in place:** right-click a widget for **Fill space** (it
  grows into the empty cells around it) or **Pin in place** (nothing pushes it aside or packs it),
  or empty grid for **Pack widgets** (everything slides up and left, closing the gaps).
- **Groups:** a card with a small grid of its own, so widgets sit side by side in one card at any
  size. Make one from the empty grid's right-click menu, a widget's (**Put in a new group**) or
  the tree's (**Add to group**), then drag widgets or topics into it; move and resize them inside,
  or drag them back out. Its rows set its cells' size, and as many columns as fit go across;
  resizing the Group scales everything in it, text too.
- **Settings for every widget in a Group or list:** turned on in its settings, a Group or List
  Layout sets the update period, text and title style of every widget inside (a list styles its
  labels); one widget can opt out to keep its own.
- **Text style:** a widget's title, and the value text of Text Display, Boolean Box and Struct,
  can be Sans, Mono, Serif, Narrow or Digital (a seven-segment display), bold, italic and any
  color, from the settings dialog's **Style…** buttons; the title's size too.
- **X/Y and Polar Graphs:** the X/Y Graph plots one value against another (a joystick, a robot's
  path, commanded against measured speeds) and the Polar Graph a distance at an angle (a turret's
  aim), each with a fading trail. Make one with **Add as** on a number, then drop the second value
  on it from the tree, or on a Pose, Translation or ChassisSpeeds for its x and y at once.
- **Screen readers:** every control in the settings dialogs is named by its row's label.
- **Fixes:** **Add to list** in the tree offered Groups too, and put widgets on top of each other
  there; opening a layout now also fixes a Group's widgets (off its cells, or on top of each
  other).
- **Documentation:** the book at <https://tuffinmuffin.github.io/raptaboard/> now covers all of
  raptaboard: every widget with pictures from the sim robot, layouts and arranging them,
  troubleshooting, a tutorial for adding a built-in widget, testing and releasing, and the plugin
  guide's reference and tutorial.
- **Microsoft Store:** 0.5.0 goes to the Store too (it stayed at 0.3.0 through 0.4.0).

## 0.4.0

Widget plugins: widgets and whole tabs made as small WebAssembly programs, installed from content
packs without updating raptaboard.

- **Plugin widgets** from content packs: ⚙ Settings → Content packs lists what each plugin may do
  (send values to the robot, play sounds, keep running while its tab is closed, save values on
  this computer) and what else it needs (a tab it fills, holding the mouse, more memory or time)
  before installing, and raptaboard holds it to that. A plugin's widgets are in "Add
  as" and the settings dialog for the topics and tables it shows, after the built-in ones. A
  plugin that stops shows why, with Restart; one can't slow the window down or use more than its
  share of memory.
- **The "Example widget plugins" pack:** Number and Alerts, raptaboard's Text Display and Alerts
  widgets remade as plugins, to show what plugins can do and as examples for writing your own.
- **Tab plugins:** a plugin can fill a whole tab, which takes the keyboard (and the mouse, if it
  asks) when clicked; Shift+Escape gives them back, as does the plugin stopping. It can play sound
  through raptaboard's (off with the bell) and keep its settings between runs.
- **The "Doom: the 2026 field" pack:** Doom on the 2026 FRC field, with KitBots as the monsters
  (Freedoom's game data, the room4doom engine): an empty tab named "Doom" becomes the game.
- **For plugin authors:** the plugin interface (API 0.3: shapes and pixel images, regions, keys
  and the mouse, sound, the plugin's own files, small saved values), a Rust SDK, a test harness for
  `cargo test` (`raptaboard-plugin-test`), `raptaboard plugin dev <folder>` (the plugin alone in a
  window, with sample values, its time and memory against its limits, and its log), and the
  examples in [raptaboard-examples](https://github.com/tuffinmuffin/raptaboard-examples). Packs can
  take their files from a plugin's own repository's releases.
- **Pre-release packs:** "Pre-releases" beside the official source in the Content window (or
  `raptaboard packs list --prereleases`) offers packs being tried before they're released, still
  signed.
- **Driver Station** as the server choice now works: the robot's address comes from the
  Driver Station on the same computer, the 2027 one or the NI one, as in Elastic.
- **Documentation:** a book at <https://tuffinmuffin.github.io/raptaboard/>: installing,
  connecting, the window, building raptaboard and writing plugins, with more pages coming.
- **Not in the Microsoft Store:** the Store stays at 0.3.0 until 0.5.0. Get 0.4.0 from GitHub.

## 0.3.0

Content packs: extra sounds (and later plugins, fields and layouts) to download when you choose,
and a command line to manage them.

- **Content packs** from raptaboard-content on GitHub: offered with each pack's license on the
  first start and after an update, never downloaded without asking. ⚙ Settings → Content packs
  installs, updates and removes them, and can add other sources. Every download is checked
  (the official list is signed); without internet nothing changes.
- **The IT Crowd clips** are now a pack ("IT Crowd clips"), not built in; every package, the
  Microsoft Store's too, can install it. "disabled 1/2" and "fire 1/2" play tones until it is.
- **Update check:** about once an hour while the robot isn't enabled (change or turn off in
  ⚙ Settings), a dismissible "📦 Content" notice in the bar says when there's something new.
- **Sound pickers** (FMSInfo's sounds, the Alerts tone) list the packs' sounds too: "fire 1"
  plays the newest pack's, or pick one pack's or the built-in one. An Alerts widget can now
  play a pack's sound.
- **raptaboard-cli** (also `raptaboard packs …`): `raptaboard-cli packs list`, `install`,
  `update`, `remove`, from a pack folder (`--package`) or another catalog (`--url`) too. On
  Windows the installer can add it to the PATH (on by default); the Microsoft Store version
  doesn't include it. On macOS it's inside the app, on Linux `install.sh` installs it.
- **Privacy policy** in ⚙ Settings → About and licenses → Privacy, and online at
  <https://github.com/tuffinmuffin/raptaboard/blob/main/PRIVACY.md>.

## 0.2.1

- **Microsoft Store package:** an MSIX the Store signs, so Windows trusts it. The Store build
  leaves out the IT Crowd clips and plays tones in their place.

## 0.2.0

Measuring and the robot's state: scales that fit the values, min/max/average, graph history,
and the robot's state for the whole window.

- **Autoscale** for Number Bar, Voltage View and Radial Gauge: the scale follows the lowest and
  highest values seen (short peaks too), optionally keeping the set range, with Reset scale in
  the right-click menu.
- **Min, max and average** under the value on Text Display, Number Bar, Voltage View and
  Radial Gauge: over the last few seconds or since a reset (the robot reconnecting, or Reset
  min/max in the right-click menu), from every value received so short peaks count.
- **Graph history:** graphs keep the last minute (the new "History kept" setting, up to 10
  minutes); paused, drag or use the mouse wheel to look back through it, Ctrl or ⌘ with the
  wheel to zoom, and measure anywhere in it with the cursors.
- **Graph statistics:** each line's min, max and average over the time shown, or between the
  measuring cursors.
- **Robot state for the whole window** (⚙ Settings, kept in the layout): a pop-up over everything
  when the robot is e-stopped (on by default), a window border colored by the robot's state, and
  a red border flashing after a disable (both off by default; colors per state).
- The Settings window opens below the bars, so the ⚙ and Undo stay clickable while it's open.
- Touchscreens tested on Windows (a laptop), without issues.

## 0.1.0

The first release: the basics of a driver dashboard, opening Elastic layouts.

- **Layouts:** opens and saves Elastic layout files, and reopens the last one at start. Tabs,
  a snap grid, List Layouts, undo and redo, and a lock so nothing moves while driving.
- **NetworkTables:** connects by team number, the Driver Station, SystemCore or the sim. A live
  tree of every topic, WPILib structs included; drag topics onto the grid to make widgets.
- **Widgets:** Text Display, Boolean Box, Number Bar, Voltage View, Radial Gauge, Battery, Graph,
  Match Time, Color Views, Toggles, Number Slider, Choosers and Enum widgets, Field, Gyro,
  Swerve, Chassis Speeds, 3D Pose, Mechanism2d, Struct and Alerts (with an alert history).
- **Settings:** colors that follow the value, fitted text, icons and images on Boolean Boxes,
  and copying one list child's settings to the rest.
- **Packages:** Windows installer and portable zip, macOS app, Linux tarball. Not signed yet;
  see README.txt for the first start.
