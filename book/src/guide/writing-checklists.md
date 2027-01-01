# Writing checklists, in robot code

This page is for whoever writes a team's [checklists](checklists.md). It starts with a first list in Python, then adds the robot's sensors and motors. Robot code in
Java or C++ can bring checklists too: see [without the Python library](#without-the-python-library). [raptaboard-lib](https://github.com/Raptacon/raptaboard-lib) will have them for Java and C++ later.

You need raptaboard 0.8.1 or later and WPILib 2027.

## A first list

1. Get the Python library, `raptaboardlib`, from [raptaboard-lib](https://github.com/Raptacon/raptaboard-lib): copy its `python/raptaboardlib` folder into your robot project, beside
   `robot.py`. It isn't on PyPI yet, and some names will still change before its first release, so keep your copy until you have time to update.
2. Write a list, in a file of its own such as `checklists.py`:

   ```python
   from raptaboardlib import Checklist

   after_match = Checklist("after-match", "After match", when="match")
   after_match.enter("battery", "Battery's resting voltage", unit="V", low=0, high=15)
   after_match.confirm("bumpers", "Bumpers are tight", "Pull on each corner.")
   after_match.confirm("loose", "Nothing loose or bent")
   ```

3. Put it on the dashboard, in `robot.py`:

   ```python
   from raptaboardlib.checkout import Checkout

   # in __init__
   self.checkout = Checkout()
   self.checkout.add(after_match)

   # in robot_periodic
   self.checkout.periodic()
   ```

4. Start the simulator, and connect raptaboard to it. The **Checklists** button appears in the top row.

The first text of a list or step is its **id**, in lowercase letters, digits and dashes. Results are saved under it, so keep it when you
change the title.

## The kinds of step

| Call | The step passes when |
| --- | --- |
| `confirm` | the operator says it's right |
| `enter` | the operator enters a number, picks one of `choices`, or types text (`words=True`) |
| `watch` | the robot sees it happen |
| `run` | the robot moved something, and it went right |
| `sublist` | another list is finished |

**Write what to do, and where.** "Pull on each corner" is easier to follow than "Check bumpers". The title is a few words, and the text after it has the details.

**One list for each part of the robot** can be used alone after a repair, and as a part of a longer one:

```python
after_match.sublist(feeder)
```

**Skipping** always needs a reason, picked from a list. Give a step its own with `skip_reasons=["Feeder is off the robot"]`. They're offered before the usual ones.

## Let the robot check

A `watch` step has a check that reads your sensor. Give it a function that returns the value now:

```python
from raptaboardlib import Checklist, beam_break, moved, pressed

feeder = Checklist("feeder", "Feeder", when="repair")
feeder.watch("beam", "Block the feeder's beam", beam_break(lambda: not beam.get()),
             ask="Is your hand in the beam, and does the light say broken?")
feeder.watch("turn", "Turn the wheel by hand", moved(encoder.get_distance, at_least=1, unit="turns"))
```

| Check | Passes once |
| --- | --- |
| `beam_break(broken)` | the beam was clear, then blocked, then clear again |
| `pressed(is_pressed)` | the same for a switch |
| `moved(position, at_least=…)` | the position changed that much, either way |
| `within(value, target, tolerance=…)` | the value stayed close to the target for half a second, or `for_s` |
| `seen(condition)` | the condition was true once |

- **`ask` adds a question.** The step then passes only if the robot and the operator agree. That catches a sensor that works but is plugged into the wrong port.
- **One person alone** can't hold a hand in the beam and tap the screen. `beam_break(…, sticky=True)` asks after the hand is out.
- **A passed step waits for Next,** so people see that it passed. Only `seen` goes on by itself.
- **`limit_s=30`** fails the step after 30 seconds.

`beam_break` and `pressed` show a light, and `moved` and `within` a number. For anything else, give the step its own widgets. They replace the check's own:

```python
from raptaboardlib import graph

feeder.watch("turn-graph", "Turn the wheel by hand", moved(encoder.get_distance, at_least=1, unit="turns"),
             widgets=[graph("/Telemetry/Feeder/wheelTurns")])
```

A graph on a step shows at least as long as the step's `limit_s`, so all of it can be gone over at the end.

## Run motors

A `run` step runs one of your commands while someone holds a controller button. It needs `commands2`.

```python
from raptaboardlib import Checklist, controller_button, seen, within

flywheel = Checklist("flywheel", "Flywheel", when="repair")
flywheel.watch("enable", "Enable the robot in Utility mode", seen(RobotState.is_utility_enabled))
flywheel.run("spin", "Spin to 2000 rpm", shooter.spin_at(2000),
             button=controller_button(0, "face_down"),  # A on an Xbox controller
             check=within(shooter.rpm, 2000, tolerance=50, for_s=1.0, unit="rpm"), limit_s=10,
             ask="Did the graph settle without swinging?")
```

The library runs it only while the robot is enabled in Utility mode, and not connected to the field. It stops when the button is let go, the controller is
unplugged, the robot is disabled, the time is up or raptaboard closes. Every start needs a new press.

**Ending the command has to stop the motor.** That part is yours, so try it first: let go of the button, and watch that it stops.

While the step is up it owns the command's subsystems. Their normal buttons and default commands do nothing, with no change to your code. A few things are still yours:

- **Other subsystems' buttons still work.** Give the step `also_own=[drivetrain]` to keep the sticks from driving, or let
  a button work only in Teleop: `controller.a().and_(Trigger(RobotState.is_teleop)).while_true(intake)`.
- **An arm that its default command holds up will drop.** Give the step an `idle` command that holds it.
- **Code that sets a motor without a command** isn't stopped by this.

**The first time on a real robot, put it on blocks,** and keep a hand on the Driver Station's disable.

## Suggest a list

`self.checkout.offer(after_match)` shows a notice in raptaboard with **Open it** and **Not now**. Call it once, when the robot is disabled after a match. The list never opens by itself.

## Pages

A page is a tab from robot code, for controls or more room than a step has. It's published once, from `robot.py`:

```python
from raptaboardlib import Page, graph, slider

page = Page("flywheel", "Flywheel")
page.row(graph("/Telemetry/Flywheel/rpm", title="Speed", size=(6, 3)),
         slider("/Tunables/Flywheel/setpoint", 0, 6000))
page.publish()
```

- **To open it:** `page.show()`, or ElasticLib's `selectTab("Flywheel")` with the page's title.
- **From a step:** give the step `page=page`, for an **Open page** button. The checklist publishes it. `Checklist(…, page=page)` does that for all of a list's steps.
- **To arrange it by hand:** see [make a page from a tab](checklists.md#make-a-page-from-a-tab).

## Find mistakes

The Python library checks a list when the code runs: an id used twice, a page with overlapping widgets, a motor step with no time limit. So
`python -m robotpy test` finds those.

It can't know which topics exist, or what's on them. For that, use raptaboard's check, in the window or from a terminal.

### In raptaboard

Start the simulator and connect. Then pick **Check layout and robot pages…** in the raptaboard menu:

![The check's window under a page: a gauge tinted red, as its topic is text, and a text display tinted orange, as nothing publishes its topic](../images/window/robot-check.png)

- **It checks** what robot code sends, and [the layout you have open](layouts.md#check-a-layout). Untick either at the top.
- **The widgets it's about** are tinted: red for mistakes, orange for things to look at. Point at one to read why. Their tabs get an outline in the same color, and
  **Show** opens the page.
- **It checks again every second.** Fix the robot code, start the simulator again, and the tint goes.
- **Copy** copies everything it found, to send to whoever writes the code.
- **Closing the window** takes the tint away. It never opens by itself, so the pit crew won't see it.

Mistakes in a checklist's steps are only in the window's list.

### From a terminal

```sh
raptaboard-cli checkout check --address sim
```

```text
/Raptaboard/Pages/flywheel
  mistake: Radial Gauge "Now": it can't show "/Telemetry/Flywheel/state", which is a string
  look at: nothing publishes "/Telemetry/Flywheel/rmp", for Graph "Speed"

Checked 3 checklists, 1 page: 1 mistake, 1 thing to look at.
A topic may come later, such as in Utility mode or once a command has run.
```

Both ways say the same:

- **A mistake** won't work, or won't work as you meant.
- **Look at** may be fine. A misspelled topic looks the same as one that comes later, so read those.

For the terminal only:

- **A real robot:** `--address team --team 3200`, or the robot's IP address.
- **Files:** `raptaboard-cli checkout check pages/` checks a folder of pages saved with **Copy as page**, or of checklists as JSON. Give it all the files that name each other.
- **In a build:** it exits with 1 if there are mistakes, and 2 if it couldn't check, such as with no simulator running. `--strict` also fails for things to look at.

The check doesn't look at the settings of widgets that come from plugins, or whether a check has the right limits. Going through the list once in the simulator does.

`raptaboard-cli` comes with raptaboard, except from the Microsoft Store: see [installing](../install.md). With the Store version, use the window.

## Say which version it is

Reports show which robot code a list came from, and `Checklist(…, version="3")` adds a version of your own. [Versions, for robot code](checklist-versions.md) has the details.

## An example to try

robot-2027's `examples/dashboard-test` has a sample list with every kind of step, with sensors you set in the simulator's window and a pretend flywheel to spin.

## Without the Python library

Robot code in any language can publish the same topics. They hold JSON as text, with the type `json`.

**A list the operator does alone** needs only two topics, published once when the robot starts:

- `/Raptaboard/Format`: the integer `2`
- `/Raptaboard/Checklists/Lists/after-match`:

  ```json
  {
    "id": "after-match",
    "title": "After match",
    "when": "match",
    "steps": [
      {"id": "battery", "kind": "enter", "title": "Battery's resting voltage",
       "value": "number", "unit": "V", "min": 0, "max": 15},
      {"id": "bumpers", "kind": "confirm", "title": "Bumpers are tight",
       "text": "Pull on each corner."}
    ]
  }
  ```

raptaboard does the rest: which step is next, the answers and the report. `raptaboard-cli checkout check --address sim` tells you if something in it is wrong.

**For a step the robot checks** (`"kind": "watch"`), two more topics are a conversation. raptaboard sends the run on `/Raptaboard/Checklists/Run`. These are the parts that matter:

```json
{"id": "19b6a3f2c10-12", "path": ["feeder"], "step": "beam", "turn": 6, "open": true, "answered": false}
```

While `open` is true, look at the sensor for that step of the last list in `path`. Say how it's going on `/Raptaboard/Checklists/Step`, with the run's `id` and `turn`:

```json
{"run": "19b6a3f2c10-12", "turn": 6, "phase": "waiting", "message": "Block the beam"}
```

Then say what you found:

```json
{"run": "19b6a3f2c10-12", "turn": 6, "phase": "done", "passed": true, "measured": "broken for 1.2 s"}
```

- **A new `turn` means start over,** even for the same step: someone tapped **Try again**, or the robot was away.
- **`answered`** turns true when the operator says yes to the step's `ask`.
- **When `open` is false, or `/Raptaboard/Checklists/Run` is gone,** stop looking, and send `{}`.

**Motor steps** (`"kind": "run"`) need more care, as keeping them safe is all up to robot code: it reads the button and has to stop the motor. Read
[Safety](https://github.com/tuffinmuffin/raptaboard/blob/main/docs/checklists.md#safety) before you write one.

The whole format is in [docs/checklists.md](https://github.com/tuffinmuffin/raptaboard/blob/main/docs/checklists.md), and
[schemas/checkout](https://github.com/tuffinmuffin/raptaboard/tree/main/schemas/checkout) lists every key, with examples.
