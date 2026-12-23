# Checklists and robot pages: spec

Robot code runs checkout checklists ("after the match", "after a repair"), and raptaboard shows them to
the pit crew one step at a time. Robot code can also send its own test pages: tabs and Stream Deck tabs
with the readings and controls for one job, such as zeroing the swerve modules. Planned for 0.8.0.
Status: **format proposed 2026-12-23, nothing built yet.**

## Decisions

| Decision | Choice | Date |
| --- | --- | --- |
| Who runs a checklist | robot code; raptaboard shows it and sends the operator's answers. The robot has the sensors, limits and motors, a restarted laptop picks up where it was, and it can be tested in the sim | proposed |
| Moving motors | held by default: letting go stops it. A step or page can be a toggle instead (tracking test: turn the tracker on, then move the camera target) | the user, 2026-12-23 |
| Who judges a step | robot code, the operator, or both: the robot checks first, then the operator is asked ("Did it show broken while your hand was there?"). It catches a broken wire or a misaligned sensor that either alone would miss | the user, 2026-12-23 |
| Skipping a step | allowed, but a pop-up asks for a reason, which is logged | the user, 2026-12-23 |
| Skip reasons | picked from a list of common ones, as the Driver Station takes Space and Enter while the robot is enabled | the user, 2026-12-23 |
| Who did it | asked once, at the start of a run, where a stray Space or Enter does the least harm; filled in with the last name used, so nobody has to retype it and stops bothering | the user, 2026-12-23 |
| Zeroing the swerve modules | the steer motors are in coast while the wheels are turned by hand; the drive motors don't matter | the user, 2026-12-23 |
| Results | in the robot's log, and in a file on the laptop that can be shown as a web page | the user, 2026-12-23 |
| Release | 0.8.0; 0.7.0 goes out without it | the user, 2026-12-23 |
| Python library | starts in robot-2027, in a folder of its own that imports nothing else from it, so it can go to PyPI once the format settles | proposed |
| Pages' format | raptaboard's own tab format, as in layout files. No second format to learn, and a page can be designed in raptaboard and copied into code | proposed |

## On NetworkTables

Everything is under `/Checkout/`. Values are JSON in string topics, described by
[`schemas/checkout/`](../schemas/checkout/). Its `examples/` are for a made-up robot: their topics don't exist.

| Topic | Who writes | What |
| --- | --- | --- |
| `Format` (int) | robot | this format's version, 1 |
| `Lists/<id>` | robot | one checklist: its title and steps |
| `Pages/<id>` | robot | one page: a tab, and Deck tabs for the decks it supports |
| `State` | robot | the run now: the step, what it's waiting for, and every result so far |
| `LastRun` | robot | the last finished run, for a laptop that missed the end |
| `Request` | dashboard | one answer or action from the operator |
| `Hold` | dashboard | "still held", sent over and over (below) |

Lists and pages are published once and again when they change, so code can adjust one at any time.
Changing readings aren't in the JSON: a step names ordinary topics (`live`), shown beside it.

## A checklist

`title`, an optional `when` (`match`, `day`, `repair` or `any`, for grouping the menu) and its `steps`. Every
step has an `id` (unique in its list), a `kind`, a `title`, and optionally `text` (the instructions),
`live` (topics to show) and `page` (a page to open with it).

| Kind | Passes when | Its own settings |
| --- | --- | --- |
| `confirm` | the operator says so | |
| `watch` | the robot sees it: an encoder moved, a beam break tripped | `verdict`, `ask`, `limit_s` (optional) |
| `run` | the robot moved something, and it's judged right | `control` (`hold` or `toggle`), `verdict`, `ask`, `limit_s` (required) |
| `enter` | a value was typed or picked | `value` (`number`, `text` or `choice`), `unit`, `min`, `max`, `choices` |
| `list` | the other list finished | `list`, its id |

How a `watch` or `run` step decides stays in robot code; its result says what was measured. A list can't
contain itself, directly or through another.

### Two checks on one step

`verdict` says who judges a `watch` or `run` step: `robot` (the default), `operator`, or `both`. With `operator` or
`both`, `ask` is the question the operator answers.

With `both`, the robot goes first. If its check fails, the step fails and nobody is asked. If it passes, the
operator is asked, and the step passes only if they agree. The result keeps both answers, so the log shows when they
differ. For a longer second look, such as studying a graph, use a `confirm` step after it instead.

- **PID reaches its target:** the robot checks the speed held within 50 rpm for a second, then asks "Did the graph settle
  at 2000 rpm without swinging?".
- **Beam break:** the robot first checks that the beam reads clear, so a sensor stuck on "broken" (which a cut wire
  can look like) fails at once. It asks for the beam to be blocked and waits to see it break. Then, *with it
  still blocked*, it asks "Is your hand in the beam, and does it show broken?". Last, it waits for the beam to clear.
  A "no" means something else tripped it, such as a misaligned sensor or the wrong channel. A flickering
  signal fails too, as the robot counts the changes.

`message` tells the operator what to do at each point ("Block the beam", "Now take your hand out").

## A run

`State` has the `run` number, the `path` of lists the operator is in (`["after-match", "flywheel"]`), the
`step`, its `phase`, a `message` from robot code, and the `results`.

- **Phases:** `waiting` (for the operator, or for a `watch`), `ready` (a `run` step that can start),
  `running`, `judging` (the operator is asked the step's `ask`), and `blocked` with the reason
  in `message` ("Enable in Utility mode").
- **Results:** `pass`, `fail` or `skip`, with `reason`, `measured`, `value` and a `note`. A step with two checks
  also has what each said, `robot` and `operator`. A failed step can
  be tried again; every try is kept.
- A finished list is `pass` only if everything in it passed. With skips it's `skip`, with any
  step's last try failed it's `fail`.
- After a sub-list's last step the run goes back to the list it came from.

`Request` names what it answers: `{"id", "action", "run", "path", "step", "try"}`. The robot ignores one that isn't
for the current step and try, so a late or doubled click can't pass the next step. `State.answered` has the last
request's `id`, and why it was refused if it was. Actions: `begin` (with `list`), `pass`, `fail`, `skip`
(with `reason`), `enter` (with `value`), `note`, `retry`, `back` and `end`.

**Name:** starting a list asks who is running it, before its first step, while the robot is still disabled. The last name
used is already filled in, so it's usually one tap on **Start**. It can be left empty. The skip pop-up doesn't ask again:
it shows the name, and a tap on it picks another, so a run can change hands halfway. Every request carries the name as
`by`, and the robot copies it into the result.

With the robot enabled, the start screen says to disable it first, and **Start** waits. A sub-list doesn't ask again.

Robot code can **offer** a list (`State.offer`), after a match for example. raptaboard shows a notice with
**Start** and **Not now**, only while the robot is disabled. It never opens one or changes tabs by itself.

## No keyboard needed

The Driver Station listens to the keyboard even when another window is in front. **Space is the e-stop** (WPILib's
docs), and Enter disables the robot. Typing "belt was loose" as a skip reason could e-stop the robot. The FIRST Driver
Station for 2027 listens in the background as well; its keys still need checking. So:

1. **Everything can be done with taps:** on the touchscreen, with a mouse, and pass, fail and hold on the Stream Deck.
2. **Skip reasons are a list.** The built-in ones are "Not testable in current location", "Not enough time", "Checked
   by hand", "Part isn't installed", "Waiting for a repair" and "Doesn't apply today". A list's or a step's
   `skip_reasons` go first, and "Other…" is always last: it asks for a few words (rule 5) and can't be left empty.
   The pop-up has nothing picked at first, so a reason is a choice.
3. **Names are a list** of those used on this laptop, with the last one already picked.
4. **Numbers** have a number pad on the screen.
5. **"Other…", a new name and notes** open a small keyboard on the screen. The real keyboard works in these boxes only
   while the robot is disabled. When it's enabled they say "Robot enabled: use the keys on the screen".
6. **Space and Enter never press a button** on the checklist screen. Otherwise an e-stop could also press **Pass**.

raptaboard can't stop the Driver Station from seeing a key, so rule 5 can't make typing safe by itself. Tapping is
always the easy way.

## Safety

1. **raptaboard can't enable the robot.** Motors move only while the Driver Station has it enabled in Utility
   mode (Test mode before 2027). The library checks, not each step.
2. **Not in a match.** With the FMS connected the library refuses to run motors.
3. **Hold means still holding.** NetworkTables keeps a topic's last value when a laptop crashes or loses the
   network, so a plain `true` would keep a motor running. While a control is held, or its toggle is on,
   raptaboard sends `Hold` every 100 ms with a count that goes up. The robot stops the step 300 ms after the
   count last changed, and at once when told it was let go.
4. **A toggle isn't a latch.** It turns off when the operator leaves the step or page, closes raptaboard, or
   the robot is disabled. It has to be turned on again by hand.
5. **Every `run` step has a time limit,** and so does a page's control.
6. **One laptop holds at a time.** `Hold` names its sender, and the first one keeps it until it lets go.
7. Stopping comes from robot code: ending the command must stop the motors, as `ModuleCheck` does.

A software hold isn't an emergency stop. The Driver Station's disable stays within reach.

## Pages

A page is `{"id", "title", "tab", "decks", "control", "limit_s"}`. `tab` and each of `decks` are a tab as in a layout
file (`docs/spec.md` "Layout JSON"; a Deck tab has its `"deck"` object, `docs/streamdeck.md` A5).

- raptaboard opens a page as a temporary tab, marked as the robot's and locked. It never goes in the layout
  file. **Keep a copy** makes an ordinary tab of it.
- The deck shows the one for its model while the page is open, then goes back to the tab it had. With no
  Deck tab for the connected model, the page is on the screen only.
- A page with a `control` gets a bar with the hold button or toggle, and robot code allows its motors only
  while that's on. Setpoints and steps on the page then change what the motor does, not whether it runs.
- Publishing a page again updates it in place.
- The **Utility** menu in the top bar lists every list and page the robot has.

Nearly every widget is there already (graphs, PIDController, Radio and step keys, toggles). New: a Text Display
option to copy its text, for the offsets to paste into the config.

## Results

- **Robot:** `State` and `LastRun` go into the `.wpilog`, as every NetworkTables value does in robot-2027.
- **Laptop:** each run is a JSON file in `~/.raptaboard/checkouts/`, written as the run goes and dated by the
  laptop's clock. **Open as web page** makes one HTML file that needs no internet, to print or send (with the names in it). A list of
  runs shows what failed or was skipped, and why. `PRIVACY.md` gets the new file, and that names typed in are kept there and in the robot's log.

## Checking a list

- **Structure** (the schema, plus what it can't say: ids used twice, lists that don't exist or contain
  themselves): the library checks when a list is made, so `robotpy test` catches it, and
  `raptaboard-cli checkout check <files>` checks saved ones.
- **Against a robot or the sim:** `raptaboard-cli checkout check --address sim` also reports topics in `live` and
  on pages that nothing publishes, and widgets that overlap or don't exist.

## The Python library

```python
flywheel = Checklist("flywheel", "Flywheel", page=flywheel_page)
flywheel.watch("turn", "Turn the flywheel by hand", moved(shooter.position, at_least=0.5))
flywheel.run("low", "Spin to 2000 rpm", shooter.spin_at(2000),
             check=within(shooter.rpm, 2000, tolerance=50, for_s=1), limit_s=5,
             ask="Did the graph settle at 2000 rpm without swinging?")  # both must say yes

feeder = Checklist("feeder-sensors", "Feeder sensors")
feeder.watch("beam", "Block the feeder's beam", beam_break(feed.beam_broken),
             ask="Is your hand in the beam, and does it show broken?")

after_match = Checklist("after-match", "After match", when="match")
after_match.sublist(flywheel)
```

A step's work is an ordinary `commands2` command. The rules (which step is next, which answers count, the hold
timer) don't import WPILib, so they're tested alone.

## Build order

1. **This format**, its schema and examples.
2. **Python library** (robot-2027): `confirm`, `watch`, `enter` and `list` steps, requests, the structure check, tests.
3. **The checklist screen** (raptaboard), the skip pop-up and on-screen keys, and lists in `examples/dashboard-test`.
4. **Pages:** temporary tabs, then Deck tabs, and the Python builder. *Swerve zeroing is usable from here.*
5. **`run` steps:** hold and toggle, on the screen and the deck, and the flywheel example.
6. **Results:** the laptop's log and its web page. **The checker**, and the guide for other teams.

## Open questions

- **Swerve zeroing isn't proven yet:** robot-2027's new modules and its calibration guide haven't been fully tested on a
  robot (the user, 2026-12-23), so the `swerve-zero` example is a draft. Its steps get checked on the real robot before
  anyone relies on them. The guide's settings table says brake for the steer motors; the list switches them to coast
  for the turning step, and back to their normal setting when the step or the run ends, however it ends.
- **The Driver Station's keys:** try Space and Enter in the 2027 Driver Station, enabled and disabled. If Space also e-stops
  a disabled robot, the real keyboard stays off in these boxes whenever a Driver Station is connected.
- **To measure in step 2:** how large a list or page NetworkTables carries without delaying other values, and whether
  300 ms is long enough on field Wi-Fi not to stop a held step by mistake.
