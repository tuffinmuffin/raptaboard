# Text and numbers

## Text Display

![A Text Display](../../images/widgets/text-display.png)

Shows any value as text: a number, a string, a boolean, an array, or one field of a struct. It's
the usual widget for a number or a string dragged from the tree. Elastic's Text View and Large Text
Display open as Text Displays.

| Setting | What it does |
| --- | --- |
| **Decimal places** | **Fixed** writes numbers with this many decimal places; off, as many as they need. |
| **Whole numbers** | For whole-number topics: decimal, hex or binary, with **Digits** to pad them (`0x00FF`). |
| **Enum shows** | For an enum field of a struct: its name, its number, or both. |
| **Unit** | For a number: written after it, such as `rpm`. Left empty (**automatic**), the topic's own unit shows, if robot code gives it one; untick the box beside it for none. |
| **Show as** | Another unit to show the number in: see [Showing another unit](#showing-another-unit). |
| **Fit text** | The text as large as fits the card (Elastic's Large Text Display). |
| **Text** | The text's size (when not fitted) and its [style](../widgets.md#text-style): font (Mono unless set), color, bold, italic. |
| **Color by value** | Colors the card by the number: thresholds (red below one value, yellow between, green above, or your own colors) or a gradient between them. |
| **Min / max** | Writes the lowest, highest and average values under the number, over the last few seconds or since the last reset (right-click → **Reset min/max**). Every value received counts, not just the ones shown, so short peaks show. |
| **Copy button** | A button in the corner that copies the whole text, such as offsets from a calibration to paste into robot code. |
| **Editable** | Lets you type a value to send to the robot. |

**Several lines.** Text with line breaks shows as lines, made smaller than the size you set if they
don't fit.

![Six lines of robot code in a Text Display, with a Copy button in its top right corner](../../images/widgets/text-display-copy.png)

**Typing a value.** An editable Text Display has a blue dot in its corner. Click it (locked, the
whole card; unlocked, below the title bar) to open a box with the value selected, type, and press
**Enter** to send it. Text that isn't a number for a number topic, or `true`/`false` for a boolean,
turns red and isn't sent. Escape closes the box without sending. Arrays and struct fields can't be
typed in.

## Number Bar and Voltage View

![A Number Bar](../../images/widgets/number-bar.png)
![A Voltage View](../../images/widgets/voltage-view.png)

A number as a bar filled from the minimum, with the value above it and labels along it. A dot past
an end shows the value is beyond the bar. Voltage View is the same widget set up for volts (4 to
13 V, yellow); it's kept so Elastic layouts open.

| Setting | What it does |
| --- | --- |
| **Minimum**, **Maximum** | The bar's range (-1 to 1 for a Number Bar). |
| **Autoscale** | Instead of a set range, follow the lowest and highest values seen (right-click → **Reset scale** starts over). |
| **Labels** | How many labels along the bar (5). |
| **Direction** | **Fill from the far end** fills from the maximum instead. |
| **Orientation** | Horizontal or vertical. |
| **Fill** | One color, or a color by the value (the same thresholds or gradient as Color by value). |
| **Unit** | Written after the value, such as `V` or `rpm`. Left empty (**automatic**), the topic's own unit shows, if robot code gives it one (WPILib 2027's `unit` topic property, set by `telemetry.log_unit`). Untick the box beside it for no unit at all. **Value** shows or hides the value and unit, and the second **Labels** row shows or hides the labels. |
| **Show as** | Another unit to show the number in: see [Showing another unit](#showing-another-unit). |
| **Min / max** | As on a Text Display. |

## Radial Gauge

![A Radial Gauge](../../images/widgets/radial-gauge.png)

A number on a round dial, with a filled arc, a needle, labels round the edge and the value in the
middle. Elastic's Simple Dial opens as one.

| Setting | What it does |
| --- | --- |
| **Minimum**, **Maximum** | The dial's range (0 to 100). |
| **Start angle (°)**, **End angle (°)** | Where the dial starts and ends, in degrees clockwise from straight up (-140 to 140). |
| **Label steps** | How many labels round the edge. |
| **Wrap** | Wraps values outside the range round the dial, for an angle. |
| **Needle**, **Ticks** | Show the needle, and the tick marks. |
| **Autoscale**, **Fill**, **Unit**, **Show as**, **Min / max** | As on a Number Bar. |

## Battery

![A Battery](../../images/widgets/battery.png)

The robot's battery voltage as a battery, filled by charge and colored by level: green, then yellow,
then red. The volts and charge are written on it. It lies on its side on a wide card and stands up
on a tall one. Make one with **Add as** → Battery on a voltage topic.

| Setting | What it does |
| --- | --- |
| **Empty (V)**, **Full (V)** | The voltages for an empty and a full battery (11 and 13 V). |
| **Yellow below (V)**, **Red below (V)** | Where the color changes (12 and 11.5 V). |

## Number Slider

![A Number Slider](../../images/widgets/number-slider.png)

Shows a number on a slider, and sends a new one when you drag it. Press anywhere on the slider and
the knob jumps there; drag and it follows. The value is sent when you let go. Escape while dragging
cancels it. Click the written value to type one instead, and click the ✓ to send it. Enter sends it
too, but the Driver Station also takes Enter, to disable the robot.

| Setting | What it does |
| --- | --- |
| **Minimum**, **Maximum** | The slider's range. |
| **Step (0 for any)** | Values snap to a multiple of this. A whole-number topic always gets whole numbers. |
| **Send** | **Every value while dragging** sends as you drag, not just when you let go. |
| **Labels**, **Unit**, **Show as**, **Value** | As on a Number Bar. |

## Showing another unit

![A Number Bar showing radians as degrees, with its settings open](../../images/window/show-as.png)

Robot code often works in radians or meters when you'd rather read degrees or feet. **Show as**, in the
settings of a Text Display, Number Bar, Voltage View, Radial Gauge or Number Slider, shows the number in
another unit. The robot's own value doesn't change.

It lists the units that fit the one the value comes in:

| Measures | Units |
| --- | --- |
| Angle | deg, rad, rot (rotations) |
| Length | m, cm, mm, in, ft |
| Speed | m/s, ft/s, in/s, mph, km/h |
| Spin | rpm, rot/s, rad/s, deg/s |
| Acceleration | m/s², ft/s², g |
| Temperature | °C, °F, K |
| Mass | kg, lb |
| Time | s, ms, min |
| Part of a whole | 0 to 1, % |

raptaboard knows what the value comes in when robot code gives the topic a unit. If it doesn't, type the
unit in **Unit** first, such as `rad`; the list then has degrees and rotations.

**Custom** is for anything else: the robot's value is multiplied by **Multiply by**, then **Then add** is
added, and **Shown unit** is written after it. For a 4-inch wheel's speed in feet a second from its rpm,
multiply by 0.01745 (4 × π ÷ 12 ÷ 60).

- The minimum, maximum, step, thresholds and color rules are in the unit shown. When you pick a unit, the
  ones you've set change to match.
- A slider, or a value typed into an editable Text Display, is sent to the robot in its own unit.
- A Stream Deck key that sets or steps a value still uses the robot's unit.
- If robot code changes the topic's unit, the number shown stays right.

## Match Time

![Match Time](../../images/widgets/match-time.png)

The time left in the match, as large as fits, colored by how little is left: blue above 60 s, green
to 60 s, yellow and then red near the end.

| Setting | What it does |
| --- | --- |
| **Show** | Minutes and Seconds (`1:05`) or Seconds Only (`65`). |
| **Yellow from (s)**, **Red from (s)** | When the color changes (30 and 20 s). |

## Table

![A Table of every swerve module's offset](../../images/widgets/table.png)

Rows and columns, for results such as every swerve module's offset. raptaboard's own. Right-click a topic in the tree →
**Add as** → **Table**. It shows two kinds of topic:

- **Text as CSV**, as a spreadsheet saves it: the first line names the columns, and each line after it is a row. Put `"`
  round a cell that has a comma in it.
- **An array of structs**: a row for each one, numbered from 0 as in robot code, and a column for each field.

Columns of numbers line up at the right. The names stay at the top while the rows scroll, also while the layout is locked.
Every other row is grey, to read along it. In the settings, turn that off or on for the rows and for the columns, pick another
color, or turn on **Grid** for lines between the cells.

The table is only for looking at. The cells' text can be [styled](../widgets.md#text-style) (Mono unless set).

In robot code, send the whole table as one piece of text whenever it changes:

```python
rows = [f"{name},{offset:.4f}" for name, offset in offsets.items()]
telemetry.log("Offsets", "\n".join(["Module,Offset (rot)", *rows]))
```
