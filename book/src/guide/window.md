# The window

![raptaboard unlocked, with the NetworkTables tree open on the left and widgets on the grid](../images/window/editing.png)

From the top:

1. **The top row**: the raptaboard menu, ⚙ Settings, undo and redo, the alert history and the
   connection's status.
2. **The second row**: the lock, the bell, and what just happened.
3. **The tab bar**: one tab per page of widgets.
4. **The NetworkTables tree**, on the left, when it's shown.
5. **The grid**, where the widgets are.

## The top row

| Button | What it does |
| --- | --- |
| **raptaboard ▾** | A menu: **Open…**, **Save** and **Save as…** for [layout files](layouts.md) (Elastic's JSON layouts open too), **NetworkTables tree** to show or hide the tree, **Save a problem report…** for [when something goes wrong](troubleshooting.md#reporting-a-problem), **Settings…** (the same as ⚙), **About and licenses…** and **Exit**. |
| **⚙** | Settings, in tabs: **Connection** (where the robot is), **Window** (sound, the top bar, the robot's state on the window's border), **Robot code** (what it may do, and checklists), **Stream Deck** and **Content packs**. **About and licenses…** is under all of them. |
| **Undo** / **Redo** | For changes to the layout, while it's unlocked. |
| **Alerts** | Shows or hides the alert history: every alert the robot raised since connecting. With alerts active, it shows how many and the worst one's sign. |
| **Checklists** | The robot's [checkout checklists](checklists.md). There only if the robot has some. During one it says how far it is, such as **Checklist 5/10**. |
| **Robot pages** | Ticked, shows the [tabs robot code made](checklists.md#pages-from-the-robot) after your own. There only if the robot has some. |

The window's title has the layout file's name, with a **•** while it has unsaved changes. If an opened file
had values raptaboard couldn't show, a **⚠ fixed N problems** note lists what it changed: hover to read it,
right-click to copy it.

Last is the connection's status: see [Connecting to the robot](connecting.md). Point at it to see how
many tabs and widgets the layout has, and where its file is.

## The second row

| Button | What it does |
| --- | --- |
| **🔓 Unlocked** / **🔒 Locked** | Locked, nothing on the grid or the tab bar moves or changes by accident: lock it for driving. Unlocked, widgets and tabs can be added, moved, resized and edited. Widgets that send values (toggles, sliders, choosers) work either way. |
| **🔔** / **🔕** | Sounds on or off: the tone when a value can't be sent, the Alerts widget's and Driver Station's sounds, and plugins' sound. |

With a Deck tab or a Stream Deck, the [**Deck:** dropdown](stream-deck.md#which-tab-is-on-the-deck) comes
next. Last is what just happened ("Saved", "Packed: moved 2 widgets"). A long message is cut to fit:
hover to read all of it.

## Making them shorter

What doesn't fit goes on another row. To make the bars shorter, untick what you don't need in
**⚙ Settings → Window**, under **Top bar**:

- **Address and topics while connected**: off, only the green dot shows while connected. Point at
  it for the rest. When it isn't connected, the bar still says why.
- **Stream Deck's tab**: the **Deck:** dropdown and **Follow robot**. The deck works the same
  without them.
- **Robot menus**: the [menus, checkboxes and labels](checklists.md#menus-and-labels-from-the-robot) robot
  code puts there.

They're kept on this computer, not in the layout.

## The NetworkTables tree

The arrow at the left edge of the grid closes the tree, and opens it again. So does the tick in the
**raptaboard ▾** menu.

## Tabs

Click a tab to show it, or use Ctrl+1 to Ctrl+9. A tab with a widget that has something to say,
such as an Alerts widget with an error, shows its sign beside the name, so you see it from the
other tabs.

Tabs that don't fit go on another row, so all of them stay in sight.

![A narrow window with its tabs on several rows, a page from the robot last](../images/window/tab-rows.png)

The same window with the connection's text and the **Deck:** dropdown turned off:

![The same window with only a green dot for the connection, and no Deck dropdown](../images/window/short-bars.png)

Unlocked, a tab can be changed:

- **Rename** it by double-clicking, or right-click → Rename.
- **Move** it by dragging it along the bar, or right-click → Move left, Move right.
- **Close** it with right-click → Close.
- **Add** one with the **+** after the last tab.
- **Scale** it with right-click → Scale (see below).
- **Pop out** it into a window of its own with right-click → Pop out (see below).
- **Give it to robot code** with right-click → Copy as page: see [Make a page from a tab](checklists.md#make-a-page-from-a-tab).
- **Save a picture** of it with right-click → Save picture…: the grid (not the bars) as a PNG. On a
  high-resolution screen the picture has more pixels than the window's size in points (twice as
  many each way on a Retina Mac).

What goes on a tab, and how to arrange it, is in [Layouts](layouts.md).

### Fitting more, or making it larger

A tab's **Scale** draws everything on it larger or smaller: the grid, the widgets and their text. Go below 100% to fit more
on the tab, or above it to read a few values from across the pit.

![A tab at 75%, with the Scale menu open](../images/window/tab-scale.png)

- Unlocked, right-click the tab → **Scale**, and pick 50% to 200%.
- **Fit to window** makes it as large as shows every widget, whatever size the window is.
- Or hold Ctrl (⌘ on a Mac) and turn the mouse wheel over the grid.

Each tab has its own, saved with the layout. A tab in its own window uses it there too. Deck tabs have none, as their squares
are the Stream Deck's keys.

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

To change a value here, such as a boolean while testing, tick **Edit values**. Booleans become checkboxes,
and choosers become dropdowns. So does text or a whole number with a list of its names beside it, such as `mode` with
`modeOptions` or `modeNames`; **Type another…** is there for a value that isn't listed.
Click any other number or text to type a new one: the ✓ at the end of the box or Enter sends it, Escape doesn't. The Driver Station takes Enter
too, to disable the robot, so use the ✓ while it's enabled. It takes Space as an e-stop, so don't type text with spaces then. It works locked or unlocked, and
it's off again the next time raptaboard starts. Arrays and structs can't be changed this way. Robot code sees the change only if it
reads that topic, such as a tunable. A value robot code sends itself goes back at its next update. A tunable
marked read-only (`mutable=False`) has nothing to click, and one made with `robust=True` is changed at its `value`: raptaboard sends the new one to
its `tune`, where robot code listens.

![The tree with Edit values ticked: checkboxes for the booleans, and a box open to type a number in](../images/window/edit-values.png)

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
disabled, and a pop-up over the whole window when it's e-stopped. Set them in **⚙ Settings → Window**, under
**Robot state**. They're kept in the layout file, so save the layout to keep them.

## Robot code's tabs and notifications

Robot code can show a tab in the main window, and pop up a message over it. Both work the way
Elastic's do, so code that uses its library, ElasticLib, works unchanged.

![Three notifications in the bottom right corner: a warning, an error and an info](../images/window/notifications.png)

With ElasticLib (one file to copy into the robot project, from
[Elastic's repository](https://github.com/Gold872/elastic_dashboard/tree/main/elasticlib)):

Java:

```java
Elastic.selectTab("Climb");
Elastic.sendNotification(new Elastic.Notification(
    Elastic.NotificationLevel.WARNING, "Battery low", "Change it before the next match"));
```

C++:

```cpp
elastic::SelectTab("Climb");
elastic::SendNotification({.level = elastic::NotificationLevel::WARNING,
                           .title = "Battery low",
                           .description = "Change it before the next match"});
```

Python:

```python
import elasticlib

elasticlib.select_tab("Climb")
elasticlib.send_notification(elasticlib.Notification(
    elasticlib.NotificationLevel.WARNING, "Battery low", "Change it before the next match"))
```

Call them once, when something happens (the climb starts, the battery gets low), not every loop.

- **Tabs** are picked by name, or by number: counted from 0, left to right, without the
  [Deck tabs](stream-deck.md). If you're in the middle of something (a settings dialog, a drag,
  renaming a tab), raptaboard switches when you're done. A [page from robot code](checklists.md#pages-from-the-robot) can be picked by its
  title too. A tab that isn't there changes
  nothing, and the second row says which one was asked for. Tabs in windows of their own stay as
  they are. The Stream Deck's tab has [a topic of its own](stream-deck.md#choosing-the-decks-tab).
- **Notifications** show for 3 s unless robot code sets another time; with a time of 0 they stay
  until closed. Click one to close it. The same message sent again while it's showing counts up
  ("3 times") instead of filling the screen, and at most five show at once. For a problem that
  lasts, use WPILib's alerts and an [Alerts widget](widgets.md): a notification is gone after a few
  seconds.

To turn either off, untick **Robot code can switch tabs** or **Show robot code's notifications**
in **⚙ Settings → Robot code**. They're kept in the layout file, so save the layout to keep
them.

Without the library, publish the topics yourself: `/Elastic/SelectedTab` is a string, the tab's
name or number, and `/Elastic/RobotNotifications` a string of JSON:

```json
{"level": "WARNING", "title": "Battery low", "description": "Change it before the next match",
 "displayTime": 3000, "width": 350, "height": -1}
```

`level` is `INFO`, `WARNING` or `ERROR`, `displayTime` is in milliseconds, `width` and `height` are
in pixels, and a `height` of -1 fits the text. Publish with the `keepDuplicates` option on, or
asking for the same tab twice in a row counts once.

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
| Ctrl+mouse wheel | Draw the tab larger or smaller (unlocked) |
| Escape | Deselect |
