# Stream Deck

![The Deck: driver tab, locked: a 5 by 3 grid of black keys showing a toggle, its echo, enum
toggles, a setpoint, the battery, the match time, a 3D pose and a gyro, with two widgets parked
past the keys](../images/tabs/deck-driver.png)

raptaboard can drive an Elgato Stream Deck plugged into the Driver Station laptop. Its keys show
NetworkTables values with colors, text and icons, and pressing a key sends values to the robot:
toggle the intake, pick an arm level, nudge a setpoint, switch the drive to field relative. You
lay out the keys in raptaboard as you lay out any tab, and the layout file keeps them with the
rest of the dashboard. Elgato's own software isn't used or needed.

| Deck | Keys |
| --- | --- |
| Stream Deck MK.2, Original and V2 | 5 by 3 |
| Stream Deck Mini | 3 by 2 |
| Stream Deck XL | 8 by 4 |
| Stream Deck Neo | 4 by 2 (its touch points aren't used) |

The Stream Deck + (knobs and a touch strip) and the Pedal aren't supported. One deck at a time.

## Plugging it in

Plug the deck in, before or after starting raptaboard: it's found within a second or two, and
shows raptaboard's logo with its gear turning before the keys appear. Unplug it whenever you like.
When raptaboard closes, the logo goes back on the keys.

- **Elgato's Stream Deck app** must not be running: both programs would draw on the keys and both
  would get the presses. While it runs, raptaboard leaves the deck alone and the status line says
  **Elgato's Stream Deck app is running: quit it to use the deck here**. Quit it (and stop it
  starting with the computer) on the Driver Station laptop.
- **Windows and macOS** need nothing installed.
- **Linux**: current distributions let the person at the computer use a Stream Deck already. On
  older ones raptaboard needs a udev rule: `install.sh` offers to add it
  (`40-streamdeck.rules`, which asks for your password).

To check what raptaboard can see, run `raptaboard-cli deck` in a terminal: it lists each deck's
model, keys, serial number and firmware, and says whether Elgato's app is running.

In **⚙ Settings → Stream Deck**:

| Setting | What it does |
| --- | --- |
| **Brightness** | How bright the keys are, in percent (70 unless set). |
| **Refresh at least every** | How often the keys are redrawn while nothing has changed, in milliseconds (250 unless set). Keys are redrawn at once when a value changes, up to 30 times a second. |
| **Deck tab topic** | The topic the robot uses to choose the deck's tab (see [Robot code](#robot-code)). |

## Deck tabs

The deck shows a **Deck tab**: a tab whose grid is the deck's keys, one grid cell a key.

- **Make one** by right-clicking the tab bar's **+** → **New Deck tab** → the deck's model. Deck
  tabs are marked ⊞ in the tab bar. A tab's right-click menu has **Deck model** to change it later;
  widgets that no longer fit stay where they were, marked, until you drag them back.
- **Put widgets on it** as on any tab: drag topics from the tree, or right-click a key for **New
  Label** and the other menu items. Widgets snap to whole keys. A widget can cover several keys,
  such as a gauge two keys wide: it's drawn across them as one picture.
- **Park widgets** you're not using yet in the shaded **parking area**, two keys wide, to the right
  of and below the keys. Parked widgets are dimmed and marked **Parked: not on the deck**: they're
  never shown on the deck or pressed.

Any widget works on a key, built in or from a plugin. Widgets made for big cards still read at a
key's 72 pixels, but a key has room for little: set **Title place** (on the General page of the
widget's settings) to **Inside, top**, **Inside, bottom** or **Hidden** to give the key's whole
face to the value. Titles go to their place once the layout is locked. **Preview**, at the
bottom of the settings, shows the keys as the deck draws them while the dialog is open, and starts
on for Deck tabs.

A plugin that fills a tab can fill the deck too: name an empty Deck tab as the plugin's page or pack
says to. Its keys are then the plugin's. A plugin can also be a widget on the keys you choose, with presses
of its own ([Send to the plugin](#what-a-key-does-when-pressed)); to write one, see
[Stream Deck plugins](../plugins/stream-deck.md).

### Labels and icons

A **Label** is a widget with no topic: fixed text, an icon, or both, for a key whose face just says
what it does ("Intake", "Low", "Climb"). Right-click an empty key → **New Label**, and type its text.

| Setting | What it does |
| --- | --- |
| **Fit text** | The text as large as fits the key (on unless unticked), or the size set by **Text**. |
| **Background** | A color behind the text; the text turns black or white to suit. |
| **Icon** | A picture: one of raptaboard's (intake, shooter, arm up and down, alliance colors, swerve modules, health faces and more, drawn to read on a black key), one of the thousands of [Tabler icons](https://tabler.io/icons), or your own (see the [Boolean Box](widgets/booleans-and-choices.md#boolean-box)'s pictures). Alone, it fills the key; with text, it goes above it. |
| **Icon tint** | The color the icon is drawn in. Tabler's icons are white, so they take it exactly. |

## Which tab is on the deck

A layout can have many Deck tabs, such as one for teleop, one for climbing and one for pit tests.
The deck shows one of them:

- the **Deck:** dropdown in the top bar picks it, or a [page from the robot](checklists.md#pages-from-the-robot) that has keys. Its ⊞ in the tab bar turns green. You can look at
  any other tab on the screen meanwhile.
- a key with the **Switch deck tab** action (see below) picks another, from the deck.
- the robot can pick it, through a topic (see [Robot code](#robot-code)), while **Follow robot**
  beside the dropdown is ticked. Untick it to keep the robot from changing the deck, during a
  match say.

The latest choice wins, whichever made it. (Opening a [page from the robot](checklists.md#pages-from-the-robot) that has
keys counts as a choice too, until you leave it.) It's kept in the layout file, so the deck starts on it
next time, but changing it doesn't count as an unsaved change.

## What a key does when pressed

A widget's settings on a Deck tab have a **Deck key** page. **Key press** picks what a press does:

![The Deck key page of Setpoint 0/50/100's settings: Key press is Cycle through values, writing
0, 50, 100 to /DashTest/Setpoint, and Long press is Set a value, writing 0, held for 500
ms](../images/window/deck-key-settings.png)


| Key press | What it does |
| --- | --- |
| **Nothing** | Nothing: the key only shows its value. |
| **Toggle** | Sends the opposite of the boolean's value. |
| **Set a value** | Sends one value: `true`, a number or text. |
| **Cycle through values** | Sends the next value in a list, such as `1, 0.5, 0.25` for drive speed, going back to the first after the last, or with **Turn back at the ends**, back down the list. A value that isn't in the list sends the first. |
| **Next name (from its enum)** | Enum Toggle and Enum Dropdown keys: steps to the next of its states, as listed in the widget. |
| **Step up or down** | Adds **Step by** (negative to go down) to a number, kept between **Lowest** and **Highest**. |
| **Momentary (true while held)** | Sends `true` while the key is held and `false` when it's let go: "hold to intake". |
| **Radio (one of a group)** | Sends this key's value; see [Radio groups](#radio-groups). |
| **Send to the plugin** | Plugin widgets: the plugin decides what its keys do. |
| **Switch deck tab** | Shows another Deck tab on the deck (and on the screen). It works with no robot connected. |

- **Writes to**: the widget's own topic, unless another is typed or picked here. A key can show
  one topic and change another, such as a light showing the intake's state that turns the intake
  on.
- **If it doesn't exist**: a topic nobody has published yet is published with the type picked
  here; with **don't write**, the press does nothing and the status line says why.
- Toggle Switches and Toggle Buttons toggle, and Enum Toggles and Enum Dropdowns step to their
  next name, without any setting, and a plugin's widget gets its presses; **Nothing** turns that
  off.

The key always shows what the robot reports, not what was sent. If robot code (or another
dashboard) replaces the value within half a second of a press, the key flashes an amber outline,
so the driver knows the press didn't take.

### Long press

**Long press** is a second action, done when the key is held down for **Hold for** (500
milliseconds unless set). A ring fills round the key while it's held; at the hold time the long
press happens, while the key is still down. Let go sooner and the key does its ordinary press. A
key with only a long press ignores taps, which keeps an action that shouldn't happen by accident
(such as resetting the gyro) to a deliberate hold.

### Radio groups

![Deck: radio, locked: the Low, Mid and High keys tinted blue in a Group, with High lit by a green
frame, beside an Enum Toggle on the same topic showing High](../images/tabs/deck-radio.png)

A **Radio group** is a row of keys that each write one value to the same topic, such as Low, Mid
and High for the arm. The key whose value the topic holds is lit with a green frame. Making one
by hand means setting up each key alike, so raptaboard has a wizard for it:

![The Edit radio group window: the topic, how the keys go, the tint, Put the keys in a Group, the
choices table with names and values, and a picture of the deck showing where the keys
go](../images/window/radio-wizard.png)

1. Right-click the key where the group should start → **New radio group…** (or right-click a topic
   in the tree → **New radio group…** with a Deck tab open).
2. **Topic**: the topic the keys write, and its type if nobody publishes it yet.
3. **Keys go** along the row, down the column, or in a block some keys wide. The picture shows
   where they land; click or drag in it to move them. Keys that don't fit go past the deck's edge
   into the parking area, to move later.
4. **Choices**: each key's name and the value it writes. For an enum or a chooser, **Use the N
   names from …** fills them in.
5. **Tint the keys** gives the group a color of its own, so its keys read as belonging together;
   **Put the keys in a Group** keeps them together when dragged (both on unless unticked).
6. **Make keys** makes one Label per choice.

To change a group later (add a choice, rename one, move it), right-click one of its keys or its
Group → **Edit radio group…**, and **Save keys**. An enum widget's key menu also has **Radio keys
from its names…**, which starts the wizard filled with the enum's states.

A key's tint can be changed, or turned off for the whole group or one key, on its Deck key page.

## Colors that follow values

Every widget, on any tab, can change color with values: a key outlined green once the subsystem
it turns on says it's on, a key filled red while the robot isn't field relative. The **Colors**
page of a widget's settings has three sets of rules:

- **Border**: a colored border round the card.
- **Background rules**: the card's background; the text turns black or white to suit.
- **Picture tint rules** (Labels and Boolean Boxes): the color of the icon or picture.

In a List Layout, a widget's border and background go round its whole row, its label included.

Each rule reads the widget's own value (**its value**) or any other topic, and has a test: **is
true**, **is false**, **equals**, **doesn't equal**, **is less than**, **is at most**, **is more
than**, **is at least**, or **is from** one number **up to** another. Then a color, and **blinks**
to flash it twice a second. Rules are checked top to bottom and the first that passes wins; if
none does, **Otherwise** sets the color, or none. A rule reading a topic that hasn't been published
never passes.

## The deck on the screen

A Deck tab on the screen is drawn as the deck: black keys, in its layout. Locked, clicking a key
presses it, as the real key would: hold the mouse for a momentary key, and right-click for its
long press. This works with no deck plugged in, to try a layout against the robot simulator, or
to press a key from the laptop when the deck is out of reach.

## When the robot isn't connected

While raptaboard isn't connected to the robot, the keys are dimmed under a red circle and X that
fades in and out, and presses are ignored: they're never saved up to be sent later. When the
connection comes back, each key shows the robot's value as it is then. A momentary key left `true`
by the drop (its key let go meanwhile) is set back to `false`.

## Robot code

### Choosing the deck's tab

raptaboard publishes the name of the tab on the deck on `/raptaboard/Deck/SelectedTab` (a
string; the topic can be changed in **⚙ Settings → Stream Deck**). Robot code chooses a tab by
setting it to the tab's name, or to its number: the Deck tabs counted from 0, left to right.
Keep the publisher, and set it only when the choice changes, such as when the climb starts.

Java:

```java
import edu.wpi.first.networktables.NetworkTableInstance;
import edu.wpi.first.networktables.StringPublisher;

StringPublisher deckTab = NetworkTableInstance.getDefault()
    .getStringTopic("/raptaboard/Deck/SelectedTab").publish();

// When the climb starts:
deckTab.set("Climb");
```

C++:

```cpp
#include <networktables/NetworkTableInstance.h>
#include <networktables/StringTopic.h>

nt::StringPublisher deckTab = nt::NetworkTableInstance::GetDefault()
    .GetStringTopic("/raptaboard/Deck/SelectedTab").Publish();

// When the climb starts:
deckTab.Set("Climb");
```

Python:

```python
import ntcore

deck_tab = ntcore.NetworkTableInstance.getDefault().getStringTopic(
    "/raptaboard/Deck/SelectedTab").publish()

# When the climb starts:
deck_tab.set("Climb")
```

A name that isn't a Deck tab changes nothing, and raptaboard shows a ⚠ naming it beside the
**Deck:** dropdown. With **Follow robot** unticked, the robot's choices are ignored and the topic
goes back to the tab on the deck.

Robot code can choose the tab in the window too, on another topic: see
[Robot code's tabs and notifications](window.md#robot-codes-tabs-and-notifications).

### Reading what keys send

A key sends to a topic like any other dashboard widget, so robot code reads it as it would any
value. The easiest is for robot code to publish the topic with its starting value, and read it
back each loop:

```java
// In robotInit, or a subsystem's constructor: the key's topic, off to start.
SmartDashboard.putBoolean("Intake", false);

// Each loop: true while the "Intake" key says so.
boolean intake = SmartDashboard.getBoolean("Intake", false);
```

Point the key at `/SmartDashboard/Intake` (drag it from the tree onto the Deck tab). Robot code
that puts a value every loop overwrites the key's press at once, and the key flashes its amber
outline: put it once, then only read it.

## Troubleshooting

- **Nothing on the deck**: check the status line for Elgato's app, and run `raptaboard-cli deck`.
  On Linux, without the udev rule, `raptaboard-cli deck` says so. A deck showing raptaboard's logo
  without moving on has no Deck tab to show: pick one in the **Deck:** dropdown.
- **A press does nothing**: the robot isn't connected (the keys are dimmed), the key's topic
  doesn't exist and **If it doesn't exist** is **don't write** (the status line says so), or the
  layout is unlocked (on the screen, clicks edit rather than press).
- **A key flashes amber after a press**: something else put the value back within half a second;
  usually robot code setting the topic every loop.
