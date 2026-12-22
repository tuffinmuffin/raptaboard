# The window

![raptaboard unlocked, with the NetworkTables tree open on the left and widgets on the grid](../images/window/editing.png)

From the top:

1. **The settings bar**: the tree and lock buttons, the bell, ⚙ Settings, the alert history and
   the connection's status.
2. **The file bar**: open and save layouts, undo and redo, and the layout's name.
3. **The tab bar**: one tab per page of widgets.
4. **The NetworkTables tree**, on the left, when it's shown.
5. **The grid**, where the widgets are.

## The settings bar

| Button | What it does |
| --- | --- |
| **◀ Tree** / **▶ Tree** | Hides or shows the NetworkTables tree. |
| **🔓 Unlocked** / **🔒 Locked** | Locked, nothing on the grid or the tab bar moves or changes by accident: lock it for driving. Unlocked, widgets and tabs can be added, moved, resized and edited. Widgets that send values (toggles, sliders, choosers) work either way. |
| **🔔** / **🔕** | Sounds on or off: the tone when a value can't be sent, the Alerts widget's and Driver Station's sounds, and plugins' sound. |
| **⚙** | Settings: the robot connection, sound, the robot's state on the window's border, content packs, and About and licenses. |
| **Alerts** | Shows or hides the alert history: every alert the robot raised since connecting. With alerts active, it shows how many and the worst one's sign. |

Then the connection's status: see [Connecting to the robot](connecting.md).

## The file bar

**Open…**, **Save** and **Save as…** open and save layout files (Elastic's JSON layouts open
too). Next come **Undo** and **Redo** for changes to the layout, then the layout file's name, with
an orange dot when it has unsaved changes, and the last thing that happened ("Saved", "Opened 7
tabs, 75 widgets"). If an opened file had values raptaboard couldn't show, a **⚠ fixed N
problems** note lists what it changed: hover to read it, right-click to copy it.

## Tabs

Click a tab to show it, or use Ctrl+1 to Ctrl+9. A tab with a widget that has something to say,
such as an Alerts widget with an error, shows its sign beside the name, so you see it from the
other tabs.

Unlocked, a tab can be changed:

- **Rename** it by double-clicking, or right-click → Rename.
- **Move** it by dragging it along the bar, or right-click → Move left, Move right.
- **Close** it with right-click → Close.
- **Add** one with the **+** after the last tab.
- **Pop out** it into a window of its own with right-click → Pop out (see below).
- **Save a picture** of it with right-click → Save picture…: the grid (not the bars) as a PNG. On a
  high-resolution screen the picture has more pixels than the window's size in points (twice as
  many each way on a Retina Mac).

What goes on a tab, and how to arrange it, is in [Layouts](layouts.md).

### A tab in its own window

A tab popped out gets a window of its own, to put on another screen: a pit display, or a coach's
monitor. Each such window has its own button on the taskbar (its own icon in the Dock on a Mac),
named for its tab ("Pit - raptaboard"), so it can be picked, moved and minimized like a program of
its own. The main
window goes on as before: its tabs work as always, and it can show the same tab too. The tab gets
a small window sign in the tab bar, and its right-click menu has **Show its window** and **Close
its window**.

The window works like the main grid: unlocked, widgets can be moved, resized and edited there,
and the main window gets the changes. Undo (Ctrl+Z) and Save (Ctrl+S) in the window are the main
window's, as the layout is kept there. Closing the main window closes the tabs' windows too.

Each window has a lock of its own, starting as the main window's is. Locked, it has no bar: the
grid has the whole window. Move the pointer to its top left corner and a 🔒 button shows there;
click it to unlock. Unlocked, its bar has:

- **Size**: makes the grid exactly 1280 × 720, 1920 × 1080, 1024 × 768 or 800 × 600, for a
  screen of that size or pictures that come out the same each time.
- **🔓 Unlocked**: locks the window.
- **Close**: closes the window, as closing it does. The tab stays in the main window.

Where each window was, its size and its lock are saved with the layout: open the layout again
and its tabs come back in their windows.

## The tree

The tree lists every topic the server has, in folders, with their values for the folders you
open. **Filter topics** narrows it to names containing what you type; **Show metadata** also lists
the topics that describe others (`.type`, `.schema`). WPILib structs show their fields. A topic
whose robot code gives it a unit (WPILib 2027's `unit` property, set by `telemetry.log_unit`) shows
it after the value, such as `3120.5 rpm`. Hover over a topic to see its full name and its
properties (`unit`, `persistent`, `retained` and any others robot code sets): they travel with the
topic, so they aren't topics of their own in the tree. Every
list of topics in a widget's settings has the same **Filter topics** box at its top: type part
of a name, then click the topic, or press Enter for the first one listed.

Drag a topic onto the grid to make a widget for it, or right-click it for **Add to grid**, **Add
as** (any widget type that can show it), **Add to list** and **Add to group**. [Widgets](widgets.md) has the rest.

## The grid

Widgets sit on a grid of squares (128 pixels each unless the layout sets another size, as in
Elastic). Unlocked, each widget has a resize corner, and when the layout is bigger than the window
the scroll bars and the mouse wheel move around it. Locked, the grid stays where it is, with no
scroll bars, so a stray swipe on a touchscreen can't move it.

Locked, the window is as a driver sees it:

![The Widgets tab locked, as a driver sees it](../images/tabs/widgets.png)

## The robot's state

The window's border can show the robot's state from any tab: a color for autonomous, teleop, test,
e-stop and no robot or no Driver Station (disabled has none unless you pick one), a red flash for 3 s when the robot is
disabled, and a pop-up over the whole window when it's e-stopped. Set them in ⚙ Settings, under
**Robot state**. They're kept in the layout file, so save the layout to keep them.

## Keyboard shortcuts

Ctrl is Cmd on macOS.

| Keys | Action |
| --- | --- |
| Ctrl+O, Ctrl+S, Ctrl+Shift+S | Open, save, save as |
| Ctrl+Z, Ctrl+Shift+Z | Undo, redo (unlocked) |
| Ctrl+1 to Ctrl+9 | Show tab 1 to 9 |
| Ctrl+Left, Ctrl+Right | Previous, next tab |
| Ctrl+Tab, Ctrl+Shift+Tab | Next, previous tab (Windows and Linux) |
| Enter | Edit the selected widget's settings (unlocked) |
| Ctrl+D | Duplicate the selected widget (unlocked) |
| Delete | Delete the selected widget (unlocked) |
| Escape | Deselect |
