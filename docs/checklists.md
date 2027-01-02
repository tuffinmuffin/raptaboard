# Checklists and robot pages: spec

Robot code brings checklists ("after the match", "after a repair"), and raptaboard takes the
pit crew through them one step at a time, also while the robot is off. Robot code can also send its own test pages: tabs and Stream Deck tabs
with the readings and controls for one job, such as zeroing the swerve modules. Planned for 0.8.0.
Status: **the format, the page builder (robot-2027 #56), the checklist screen (#211), its own window, inputs from the sim, widgets on a step, motor steps, pages from the robot with their controls, Copy as page, results on the laptop, and raptaboard keeping the run are built. The checklist library (robot-2027 #57) stays open for more changes. Next: the checker and the guide for other teams.**

## Decisions

| Decision | Choice | Date |
| --- | --- | --- |
| Who runs a checklist | raptaboard has the run, so it goes on while the robot is off; the robot brings the lists, checks the sensors and runs the motors of the step that's open ("raptaboard keeps the run"). Until then robot code had the run (2026-12-23) | the user, 2026-12-29 |
| Dashboards | one connected to the robot at a time. It's assumed, not enforced, so nothing sorts out two of them | the user, 2026-12-23 |
| Where it runs | on the Driver Station's computer. Also assumed, not enforced | the user, 2026-12-23 |
| Who does a checklist | a team of two, with the Driver Station in view, unless a test is written for one person (`sticky`). That's the test's design, not the screen's | the user, 2026-12-23 |
| Moving motors | held by default: letting go stops it. A step or page can be a toggle instead (tracking test: turn the tracker on, then move the camera target) | the user, 2026-12-23 |
| What is held | a button on a controller, read by the robot through the Driver Station as when driving, not a button in raptaboard. raptaboard shows which one | the user, 2026-12-27 |
| Normal buttons during a motor step | the step owns its subsystems, so the robot's own commands for them are refused; nobody has to change their button code or swap controllers | the user, 2026-12-27 |
| Who judges a step | robot code, the operator, or both: the robot checks first, then the operator is asked ("Did it show broken while your hand was there?"). It catches a broken wire or a misaligned sensor that either alone would miss | the user, 2026-12-23 |
| Skipping a step | allowed, but a pop-up asks for a reason, which is logged | the user, 2026-12-23 |
| Skip reasons | picked from a list of common ones, as the Driver Station takes Space and Enter while the robot is enabled | the user, 2026-12-23 |
| Who did it | asked once, at the start of a run, where a stray Space or Enter does the least harm; filled in with the last name used, so nobody has to retype it and stops bothering | the user, 2026-12-23 |
| Zeroing the swerve modules | the steer motors are in coast while the wheels are turned by hand; the drive motors don't matter | the user, 2026-12-23 |
| Picking up after an e-stop or a reboot | nothing to do: raptaboard still has the run. A run lasts as long as raptaboard is open; one cut off by closing it is in the reports as Aborted | the user, 2026-12-29 |
| Results | in the robot's log, and in a file on the laptop that can be shown as a web page | the user, 2026-12-23 |
| Where a checklist shows | in a window of its own, so the dashboard stays usable beside it ("Its own window") | the user, 2026-12-24 |
| Widgets on a step | a step can bring its own widgets, such as the beam break's status, drawn in an area of the step ("Widgets on a step") | the user, 2026-12-24 |
| Trying lists without a robot | the sim drives the sensors, where it doesn't get in the way of testing ("Inputs from the sim") | the user, 2026-12-24 |
| Release | 0.8.0; 0.7.0 goes out without it | the user, 2026-12-23 |
| Robot library | [raptaboard-lib](https://github.com/Raptacon/raptaboard-lib), for Python, Java and C++. The Python part (pages and checklists) moved there from robot-2027 | the user, 2026-12-31 |
| Pages' format | raptaboard's own tab format, as in layout files. No second format to learn, and a page can be designed in raptaboard and copied into code | proposed |

## raptaboard keeps the run

*Built (agreed with the user, 2026-12-29).* A checklist has steps with the robot off, such as reading the
battery's resting voltage, and may end by turning it off. At first the run was only in robot code's memory, so it was lost with the power, and
nothing could be answered while the robot was off. The sim never loses power, which hid this.

**What has to work** (the user, 2026-12-29):

1. Deploy, and open raptaboard with the robot connected. It gets the lists and keeps them on the computer.
2. Turn the robot off. Start a checklist, and do the steps a person answers.
3. Turn the robot on. It gets the run so far, and does the sensor and motor steps.
4. Turn it off again. The last steps, and the report, still get done.

**Who does what**

| Robot | raptaboard |
| --- | --- |
| the lists: steps, wording, limits, skip reasons | a copy of them, from the last time it was connected |
| a step's check: what it sees, and pass or fail | the run: which step is next, every result, tries, skips, going back |
| motors, and every safety rule | who did it, the event, match and notes, and the report |
| suggesting a list | asking the operator, and recording the answer |

**How it works** (the topics are in the next section):

- **`turn`** goes up each time a step is opened, also for **Start over** and after the robot was away. The robot starts its check over when it changes, and
  raptaboard ignores anything about an earlier one.
- **One owner.** raptaboard always has the run, and the robot has the copy. If each had it in turn, the rules for moving on would be needed twice, and
  after a power cut the two could disagree about which is newer.
- **The robot has all of it whenever it's on,** so robot code can use an earlier answer, and `Run` goes in its log. A run finished with the
  robot off is sent the next time it's connected, for the log.
- **With the robot off,** `confirm`, `enter`, skipping and going back work. A `watch` or `run` step says "Turn the robot on and connect", and can be skipped.
- **The robot goes away during a step:** the results stay. When it's back, the check starts again from its beginning. A motor needs a new press.
- **Motors:** a step's button counts only while `Run` says that step is open. raptaboard closing takes the topic away, and the robot stops the motor.
  The controller button, Utility mode, no FMS and the time limit stay checked on the robot.
- **A run lasts as long as raptaboard is open** (the user, 2026-12-29). The main window has it, so closing the checklists' own window loses nothing.
  Closing raptaboard ends it, after asking (`run_going_dialog`): it can't be carried on, and nothing loads a run from a file.
- **Aborted runs are in the report too,** as **Aborted**, with every result up to then: ended by the operator, or cut off by raptaboard closing. Each result is
  saved as it comes, so a run in a file with no end, that isn't the one going on, was aborted.
- **The robot comes back with different code or lists** (the user, 2026-12-29): the run ends as **Aborted**, saying what changed, so a report is always about
  one version. `Run::changed` compares the run's lists with the robot's when it connects: all that's in them (the fingerprint), `version` and `code` (the commit). The robot isn't given
  the run before that, so new code never starts a check of an old run. The same code after a restart goes on. Uncommitted changes
  have a short hash after the commit, `main @ 4a40603 (uncommitted code 3f2a1b)`, so editing code that was already uncommitted counts too (the user, same day):
  of git's diff in the sim, and of the deployed files on the robot, which has no git.
- **The lists are as old as the last connection.** The menu says which code they came from, when that was, and which address they came from, so the sim's aren't taken for the robot's.
- **An e-stop or a reboot** loses nothing. A subsystem whose motors have lost their positions may need its list from the start: **Back** goes there.
- **Given up:** changing laptops during a run.

**How it's tested:** raptaboard's tests turn a scripted robot off and on around and during a run (`ui/tests/checklists.rs`). By hand, `record_checklist_pictures` goes
through robot-2027's sample list with the real library, also with its program ended and started again at a sensor's step and at a motor's (2026-12-29).

## On NetworkTables

Everything is under `/raptaboard/`, as it's more than checklists: pages and menus too. In raptaboard 0.8.0 it was under `/Checkout/`, which
0.8.1 and later don't read (the user, 2026-12-31: nobody else used it yet). Values are JSON in string topics, described by
[`schemas/robot/`](../schemas/robot/). Its `examples/` are for a made-up robot: their topics don't exist.

| Topic | Who writes | What |
| --- | --- | --- |
| `Format` (int) | robot | this format's version, 2 ("The format's version") |
| `Library` | robot | the library that publishes all this and its version, such as `raptaboardlib 0.1.0 (Java)`: a plain string, for problem reports. Optional |
| `Checklists/Lists/<id>` | robot | one checklist: its title and steps |
| `Pages/<id>` | robot | one page: a tab, and Deck tabs for the decks it supports |
| `Menus/<id>` | robot | one menu, checkbox or label in the bars at the top of the window |
| `Checklists/Run` | raptaboard | the whole run: its `id`, the step that's open, its `turn`, whether the operator said yes, and every result so far |
| `Checklists/Step` | robot | how the open step is going, `{}` with none: the run's `id` and `turn` it's about, its phase and message, and in the end pass or fail with what was measured |
| `Checklists/Offer` | robot | the id of a list it suggests starting, a plain string, empty for none |
| `Checklists/Readings/<list>/<step>` (boolean or double) | robot | what the check of the step it's at reads now, for the widget the check brings |
| `OpenPage` | dashboard | the id of the page it shows, a plain string, empty for none. Sent only to a robot with a page that has controls |
| `PageControls` | robot | how that page's controls are doing, if robot code has anything to say ("Pages") |
| `Checklists/Hold` | dashboard | "still held", sent over and over (below). *Not used yet* |

The topics' NetworkTables type is `json`, `Run`'s too, so robot code has to subscribe to it as `json` (and as `string` too, for a
dashboard that sends plain strings).

Lists and pages are published once and again when they change, so code can adjust one at any time.
Changing readings aren't in the JSON: a step names ordinary topics (`live`), shown beside it.

### The format's version

**2 under `/raptaboard/` is the first one,** from raptaboard 0.8.1. 0.8.0 had the same format under `/Checkout/`. 1 was only used while checklists were being built, and was never
released. Neither is supported.

**Only the newest releases count** (the user, 2027-01-01), as with WPILib: once there's a new version of raptaboard or of the robot's library, the ones before are dropped.
A raptaboard release is one of two kinds:

- **It works with the library that's out,** which then needs no update. This is the usual one.
- **Lock step:** the format changed, so a new library comes out with it, and robot code updates to match.

raptaboard runs the checklists of any `Format` from `OLDEST_FORMAT` to `FORMAT` (`types/from_robot.rs`; both 2 today), and otherwise says which side to update.

- **Adding something doesn't change the number:** a key, a kind of step, a kind of bar item, a widget. An older raptaboard shows what it knows, and says when it
  can't do a step. An older library never sends it. A new key has to be safe to ignore: if a check or a motor's safety hangs on it, that's a new number.
- **The number goes up** only when one side without the change would get it wrong, such as if a key's meaning changed.
- **Then it's a lock step release,** and `OLDEST_FORMAT` goes up too. Reading the old one as well is only for when that's easy.
- **A library newer than raptaboard** can't be read ahead of time: the screen says to update raptaboard. Pages and the bars still show.

## Who owns what

| Part | Where | What |
| --- | --- | --- |
| Lists, checks and motors | robot | steps, wording, limits, skip reasons, versions; a sensor's pass or fail; everything about motors |
| Run and reports | raptaboard's main window (`checklist_desk.rs`, `types/checklist_run.rs`) | which step is next, whether an answer counts, tries, results, who did it, what it was for, the saved files |
| View | raptaboard's checklist screen, in its own window or the main one | draws the run (`Board`) and asks for what the operator tapped |

The view never works out a result or moves to the next step: it makes a request and waits for the run to change. So its window can be closed and
opened again. A rule about a sensor or a motor goes in the robot's library, one about the order of steps or the report in raptaboard.

The view keeps one small job, because only it can do it: keeping the keyboard safe ("No keyboard needed").

## A checklist

**Which version it is** (the user, 2026-12-29): a list has `code`, the git branch and commit the robot's code came from, which the library finds by itself, and
says if some changes weren't committed. It can have a `version`, which the team names and changes when the steps or limits do: the commit changes with any code. Both
are shown before it starts and are in every report. They come with the list, so they're right for a run with the robot off, and for one with an older copy of the lists.

**The fingerprint** (the user, same day: a team's own version can be forgotten, but says something to operators, which hashes don't): raptaboard makes a short hash of
each list, `List::fingerprint`, and shows it with the version, `1 (3f2a1b)`. It leaves out `version` and `code`, so a list that changed under the same version shows, and the steps' widgets, which saved runs don't have. Keys
raptaboard doesn't know are kept (`extra`) and count, and a key left out counts the same as one with its usual value, so a newer raptaboard gives an old list the
same one. For lists with text that changes, ⚙ Settings has a checkbox (`checklist_fingerprint`, on by default) so that only `version` and `code` end a run. A check's target and tolerance aren't in the JSON: only `code` changes with those. For teams: the book's `guide/checklist-versions.md`.


`title`, an optional `when` (`match`, `day`, `repair` or `any`, for grouping the menu), an optional `text` shown
before it starts, and its `steps`. Every
step has an `id` (unique in its list), a `kind`, a `title`, and optionally `text` (the instructions),
`live` (topics to show), `widgets` ("Widgets on a step") and `page` (a page to open with it).

| Kind | Passes when | Its own settings |
| --- | --- | --- |
| `confirm` | the operator says so | |
| `watch` | the robot sees it: an encoder moved, a beam break tripped | `verdict`, `ask` or `acknowledge`, `limit_s` (optional) |
| `run` | the robot moved something, and it's judged right | `control` (`hold` or `toggle`), `controller` (its `port`, `button` and `label`), `verdict`, `ask` or `acknowledge`, `limit_s` (required) |
| `enter` | a value was typed or picked | `value` (`number`, `text` or `choice`), `unit`, `min`, `max`, `choices` |
| `list` | the other list finished | `list`, its id |

How a `watch` or `run` step decides stays in robot code; its result says what was measured. A list can't
contain itself, directly or through another.

### Two checks on one step

`verdict` says who judges a `watch` or `run` step: `robot` (the default), `operator`, or `both`. With `operator` or
`both`, `ask` is the question the operator answers.

With `both`, the robot goes first. If its check fails, the step fails and nobody is asked. If it passes, the
operator is asked, and the step passes only if they agree. The result keeps both answers, so the log shows when they
differ.

A `run` step's motors run on once the check has passed, for as long as the button is held, with the question on the screen to look at:
stopping at once left no time to see the speed settle (the user, 2026-12-27). Letting go stops them and brings **Yes** and **No**; so do
the time limit and a disable.

- **PID reaches its target:** the robot checks the speed held within 50 rpm for a second, then asks "Did the graph settle
  at 2000 rpm without swinging?".
- **Beam break:** the robot first checks that the beam reads clear, so a sensor stuck on "broken" (which a cut wire
  can look like) fails at once. It asks for the beam to be blocked and waits to see it break. Then, *with it
  still blocked*, it asks "Is your hand in the beam, and does it show broken?". Last, it waits for the beam to clear.
  A "no" means something else tripped it, such as a misaligned sensor or the wrong channel. A flickering
  signal fails too, as the robot counts the changes.

`message` tells the operator what to do at each point ("Block the beam", "Now take your hand out").

**Going on, or waiting for Next** (the user, 2026-12-24 and 2026-12-27):

- **By itself:** the step passes as soon as the robot sees what it waits for, such as the Driver Station connecting or the
  robot being disabled. There's nothing more to look at.
- **`acknowledge`:** the step has passed, and waits until the operator taps **Next**, so they see that it
  did, and can look at the voltage or take their hand out of the beam. Its widgets stay live. **It doesn't work** fails it all the same, and **Start over** tries
  again. The time limit stops once the check passes, and the log has what the check found and what it read at the end.

In the library, every check waits unless told otherwise but `seen`: a beam's step used to go on as the hand came out, and it wasn't
clear that it had passed. `acknowledge=True` or `False` on a step changes that. A step with a question waits too when there was more
to do after the answer, as with a beam; when the "yes" was the last thing it needed, there's no second tap. A dashboard shows **Next**
in place of the question once it's answered, or when the step has no `ask`.

A list asks for the robot to be enabled only right before its first `run`
step (the user, 2026-12-24), and to be disabled again before anyone goes near it. What to do first is a numbered list of
actions, each saying where: "Pick Utility mode in the Driver Station", "Check that everyone is clear of the robot", "Click Enable in the
Driver Station" (the user, 2026-12-27).

**Two people or one:** a step may expect one person at the robot and one at the Driver Station, as the beam break above does. For one
person, the check can be **sticky**: once the robot has seen the change it stays seen. The beam break then waits for the
beam to clear before asking, with `message` saying what it saw ("Saw it break for 1.2 s, then clear"). `sticky` is a setting of the
check in the robot's library. raptaboard shows the step the same way.

## A run

A run has the `path` of lists the operator is in (`["after-match", "flywheel"]`), the `step`, a phase, a message and the results.

- **Phases on the screen:** `waiting` (for the operator, or for a `watch`), `ready` (a `run` step that can start),
  `running`, `judging` (the operator is asked the step's `ask`, or taps **Next**), `failed` (the operator picks **Try again** or **Go on**), `blocked`
  with the reason (such as "Turn the robot on and connect to it"), and `finished`.
- **Phases from the robot**, in `Step`: `waiting`, `asking` (it needs the operator's yes to go on, as with a hand still in the beam), `blocked`, `ready`, `running` and `done`.
- **Results:** `pass`, `fail`, `skip` or `stopped` (interrupted, with why in `reason`), with `reason`, `measured`, `value` and a `note`. A step with two checks
  also has what each said, `robot` and `operator`. A failed step can
  be tried again; every try is kept. A sub-list gets a result too, under its `list` step, when it ends.
- A finished list is `pass` only if everything in it passed. With skips it's `skip`, with any
  step's last try failed it's `fail`, also when the rest of that step's list was skipped afterwards, and ended early it's `stopped`.
- **A sub-list is a stop of its own** before its first step (the user, 2026-12-24): the run is at the `list` step, in the list
  around it. The screen shows what the sub-list is for and what's in it, and the operator starts it (`start`) or skips all of it
  (`skip`). `next` passes it by once it has a result, and `back` from its first step comes back here.
- After a sub-list's last step the run goes on in the list it came from.

**What the operator does** is a request too, inside raptaboard: from the checklists' own window it goes to the main one (`window_link.rs`). It names the run, the
step and the try it answers, so a late or doubled click can't pass the next step, and gets an answer: done, or why it was refused. Actions: `begin` (with `list`,
`by` and `about`), `pass`, `fail`, `skip` (with `reason`), `enter` (with `value`), `start` (a list inside), `note`, `retry`, `next`, `back` and `end`.

- **`next`** moves on from a failed step. It also moves on after `back`, from a step that already has a result, and keeps that result.
- **`skip` can also name the `list` step the run is inside,** with that step's path, to skip the rest of the sub-list: "Feeder is off the robot".

**A run's `id`** is different for every run, also on another laptop, so robot code never mixes two up. Its `number` is for people, and goes up by one each run on
that computer.

**Name:** starting a list asks who is running it, before its first step, while the robot is still disabled. The last name
used is already filled in, so it's usually one tap on **Start**. It can be left empty. The skip pop-up doesn't ask again:
it shows the name, and a tap on it picks another, so a run can change hands halfway. `begin`
carries the name as `by`, and so does every request after a change; it's in each result.

With the robot enabled, the start screen says to disable it first, and **Start** waits. A sub-list doesn't ask again.

Robot code can **offer** a list (`Offer`), after a match for example. raptaboard shows a notice with
**Open it** and **Not now**, only while the robot is disabled. It never opens one or changes tabs by itself.

## Its own window

**Checklists** opens the list in a separate window, so the operator can still see and use the dashboard.

- It works as pop-out tabs do (`docs/spec.md` milestone 7): a program of its own with its own connection to the robot, a taskbar
  button, and its size and place remembered (in the settings file).
- One window at a time: clicking **Checklists** again brings it to the front. The main window has the run, and sends
  the lists and the run to it.
- **Main window** in its corner moves it into the main window, for a computer with one small screen, and **Own window** back
  out. If a window can't open, the main window shows the list.
- Closing it leaves the run as it was. A motor step goes on only while its controller button is held, with or without the window. Closing raptaboard closes it too, and
  ends the run. The run goes on with the main window minimized (`checklists_while_hidden`).
- The notice offering a list stays in the main window. Space and Enter press nothing in the checklist's window, but the main
  window has its ordinary keys.

## Widgets on a step

A step can show widgets in an area between its instructions and its buttons: a light for a beam break, a
graph for a motor. `live` stays as the short way to show a value as text, and `page` for a whole tab.

```python
feeder.watch("beam", "Block the feeder's beam", beam_break(feed.beam_broken))  # brings its own light
feeder.watch("roller", "Turn the roller by hand", moved(feed.roller_turns, at_least=1, unit="turns"),
             widgets=[graph("/Telemetry/Feeder/rollerTurns")])                 # its own choice
```

- **Same format as pages:** `widgets` is a layout file's widgets, on 128-pixel cells, at most 24 across and down. The page
  builder's widget functions make them, so every widget and plugin works and the same checks catch mistakes. raptaboard
  leaves out one it can't read and shows the rest. No Groups or List Layouts yet.
- **It fits the window:** the area shrinks to keep the buttons on the screen, down to 40% of its size. In a window too small
  even for that, the step scrolls.
- **For looking at:** its widgets send nothing and play no sounds. Only those whose input changes nothing but the view take any
  (`WidgetType::input_only_changes_view`): a graph can be paused, looked back through and measured, and a 3D pose turned (the user,
  2026-12-27). A new try starts live again. Controls belong on a page, where the hold rules apply.
- **Graphs show the whole step:** in the library a step's graph shows 30 s, or 15 s more than the step's limit if that's longer, and keeps
  5 minutes to look back through. The usual 5 s was too short to review (the user, 2026-12-27). `time_displayed` and `history_kept`
  on the graph change that, but it never shows less than the step's limit.
- **A default:** the library publishes what a check reads (`Readings/<list>/<step>`, only for the step it's at), so
  `beam_break` and `pressed` bring a light that says "broken" or "clear", and `moved` and `within` a number, without the team
  publishing a topic. A question such as "does the light say broken?" then always has something to look at (the user
  found it missing, 2026-12-24). The light is amber, not green or red: whether "broken" is right depends on the step.

## Inputs from the sim

The sample list reads real WPILib inputs, so the code that reads a sensor is tried too. In the sim they're set by hand in its
window (the user, 2026-12-24), or by a script while the tunable `/Tunables/DashTest/PretendHands` is on: blocked 2 s after the step starts, then clear.

- It works without the sim's window (a `DIOSim` tried from a plain script, 2026-12-24), so automatic tests can use it.
- The script runs only in the sim, never on a robot.
- The rules' own tests keep plain functions, as they don't import WPILib and take no time to run.
- Later, a team's own list could be tried the same way: `robotpy test` runs it from start to finish with scripted inputs.

## No keyboard needed

raptaboard runs on the Driver Station's computer, and the Driver Station listens to the keyboard even when another window is in front. **Space is the e-stop** (WPILib's
docs), and Enter disables the robot. Typing "belt was loose" as a skip reason could e-stop the robot. The FIRST Driver
Station for 2027 listens in the background as well; its keys still need checking. So:

1. **Everything can be done with taps:** on the touchscreen, with a mouse, and pass, fail and hold on the Stream Deck.
2. **Skip reasons are a list,** all of them sent by the robot. The library's own are "Not testable in current location",
   "Not enough time", "Checked by hand", "Part isn't installed", "Waiting for a repair" and "Doesn't apply today". A
   step's reasons go first, then its list's, then these, and the library publishes the whole list in order as
   `skip_reasons`. raptaboard adds "Other…" last: it asks for a few words (rule 5) and can't be left empty.
   The pop-up has nothing picked at first, so a reason is a choice.
3. **Names are a list** raptaboard keeps on the computer, the last one used first and already picked.
4. **Numbers** have a number pad on the screen.
5. **"Other…", a new name and notes** open a small keyboard on the screen. The real keyboard works in these boxes only
   while the robot is disabled. When it's enabled they say "Robot enabled: use the keys on the screen".
6. **Space and Enter never press a button** on the checklist screen. Otherwise an e-stop could also press **Pass**.
7. **A double-tap answers once.** After a step changes, taps don't count for 0.4 s: the request names the step on the
   screen, so the run alone can't tell that the second tap was meant for the step before.

raptaboard can't stop the Driver Station from seeing a key, so rule 5 can't make typing safe by itself. Tapping is
always the easy way.

## Safety

1. **raptaboard can't enable the robot.** Motors move only while the Driver Station has it enabled in Utility
   mode (Test mode before 2027). The library checks, not each step.
2. **Not in a match.** With the FMS connected the library refuses to run motors.
3. **A controller button, not the dashboard** (the user, 2026-12-27; built). Robot code reads the button through the Driver Station, as
   when driving, so raptaboard freezing or closing can't keep a motor running (closing also takes `Run` away, which ends the step), and the operator can watch the robot instead of the
   screen. The motors stop at the next loop when it's let go, and when the controller is unplugged. Every start needs a new press: after a
   disable, a failed try or a cancelled command, the button has to be let go first.
4. **The step owns its subsystems** (built). For as long as the step is up, one command of the library's requires them and refuses to be
   interrupted (WPILib's `CANCEL_INCOMING`), so normal buttons and default commands for them do nothing. It can own more, such as the
   drivetrain. Another subsystem's command that starts meanwhile is pointed out in `message`, as its button most likely works in every
   mode. It can't stop code that sets a motor without a command.
5. **If the dashboard ever holds** (an on-screen button or a Stream Deck key, for a team without a controller; not built): NetworkTables keeps a topic's last value when a laptop crashes or loses the
   network, so a plain `true` would keep a motor running. While a control is held, or its toggle is on,
   raptaboard sends `Hold` every 50 ms, from a thread of its own, with a count that goes up (NetworkTables drops a repeated value). The robot stops the step 150 ms after the
   count last changed, and at once when told it was let go.
   The Driver Station is on the same computer, so if the computer or its network goes, the robot is disabled anyway. `Hold` is for
   what that misses: raptaboard freezing or crashing while the Driver Station carries on with the robot enabled.
6. **A toggle isn't a latch.** It turns off when the operator leaves the step, or
   the robot is disabled. It has to be turned on again by hand.
7. **Every `run` step has a time limit,** and so does each of a page's controls that the library runs.
8. **One dashboard is assumed.** If two were connected and both held a control, the motor would stop once both let go, or at the
   time limit.
9. Stopping comes from robot code: ending the command must stop the motors, as `ModuleCheck` does.

A software hold isn't an emergency stop. The Driver Station's disable stays within reach.

## Pages

A page is `{"id", "title", "tab", "decks", "controls"}`. `tab` and each of `decks` are a tab as in a layout
file (`docs/spec.md` "Layout JSON"; a Deck tab has its `"deck"` object, `docs/streamdeck.md` A5).

- raptaboard opens a page as a temporary tab, marked as the robot's and locked. It never goes in the layout
  file. **Keep a copy** makes an ordinary tab of it. *Built.* The pages stay while the robot is away.
- The `Deck:` dropdown lists the pages that have keys for the connected model, and picking one puts them on the deck until
  another is picked, whatever the window shows. *Built.* The choice published on `/raptaboard/Deck/SelectedTab` stays the
  layout's own. Opening a page leaves the deck alone.
- A page and its keys are two tabs, side by side, the keys' marked ⊞ and drawn as a Deck tab's are. *Built.* The user's choice
  (2026-12-24): they hold different widgets, so they're two pages. One tab with two views was tried first.
- **A page too big for the window is drawn smaller**, so all of it shows: it's locked, so it can't be scrolled. `"scale"` in its
  `tab` sets another scale (`docs/spec.md` "Tab scale"). *Built.*
- **A step's page:** a step or its whole list can name a `page`. The step then has an **Open page: …** button, there while the robot
  has the page. It opens in the main window, and a checklist in its own window stays open beside it. *Built.*
- **Robot code can open a page** as it opens one of the layout's tabs: `/Elastic/SelectedTab` with the page's title, id or topic
  (`/raptaboard/Pages/<id>`, which `rb.select_tab(page)` sends, as no tab has that name). *Built.* The user's choice (2026-12-26), in place of
  a notice that asked first: picking a test already says its page is wanted. One of the layout's tabs with that name comes first.
  As for tabs, it waits while the operator is in the middle of something, and **Robot code can switch tabs** turns it off. The
  Stream Deck stays as it was. When the robot takes the page back, the window goes back to the page or tab it showed before.
- A page opened by a step or by robot code has a tab with **Robot pages** off too, without the others. It stays until the robot
  takes it back or **Robot pages** is ticked and unticked.
- **Pages come and go.** One the robot takes back (`rb.remove(page)`) goes at once, on the screen and the deck. After robot
  code restarts, it has 10 s to publish them again. *Built.* In Utility mode a test or a subsystem publishes its page, with its
  readings and controls, when it starts, and takes it back when it ends (the user, 2026-12-24). Swerve calibration comes first,
  as a page, or as a checklist if that turns out better.
- **If there get to be too many tabs:** a list of checkboxes to choose which pages show, in place of all or none (the user's idea).
- **Controller hints** (*built*; the user, 2026-12-28): a page can say what controller buttons do, as help for whoever is testing. Each of its
  `controls` is `{"title", "hint", "control", "controller", "limit_s"}`, and raptaboard shows it above the page as a picture and a line such as
  "Hold B on the mechanisms controller: Run the intake". The controller has a number (`port`), a `name`, or both.
  - **raptaboard sets no rules here.** It doesn't read the controller, and doesn't decide what a button does or when it works.
  - **A `hint`** is about a button the robot has anyway, bound in the team's usual way. That's all there is to it: `page.hint(…)`.
  - **Those that aren't hints** can have a status from the robot too, on `/raptaboard/PageControls` (`{"page", "phase", "message", "running", "pressed"}`): what to do
    first, what's running, why it stopped. raptaboard shows it under the buttons, always as high, so nothing on the page moves under a finger.
  - **Lit while used** (*built*): `pressed` on the same topic lists the hints whose button is down, or stick or trigger moved, counted from 0 among all the
    page's controls, and raptaboard lights their pictures. The robot reads the controller, so a hint with only a name needs its number too
    (`page.hint(…, controller="driver", port=0)`) to light.
  - A toggle reads "Press X on controller 0 to start and stop: …", so it isn't taken for a button to press once.
  - raptaboard says which page is open on `/raptaboard/OpenPage` (a string: the id, or empty for a layout's tab, or the checklists in the main window).
    Robot code can use it or not.
- **Buttons that run motors** (*built*) are one ready-made way to use that, in the Python library: `page.control(…)`, for a test with no buttons of its own.
  Its rules are the library's, not raptaboard's:
  - A button is held or a toggle, as in a `run` step. A page can have several, such as an arm's up and down, and one runs at a time.
    Setpoints and steps on the page change what the motor does, not whether it runs.
  - They work only for the page that's open, so one button can do different things on different pages, and nothing on a page nobody is looking at.
    Another tab stops the motors, and so does closing raptaboard, as its topic goes with it.
  - Safety rules 1 to 4, 6, 7 and 9 hold as they are. The page owns the subsystems of all its controls while it's open and the robot is enabled in Utility mode.
    A checklist's `run` step comes first: the page's controls wait until it's done.
- Publishing a page again updates it in place. *Built.*
- The **Robot pages** checkbox in the top bar shows every page as a tab, or none. *Built;* it's there once the robot has a
  page, and off until ticked. (It was a Utility menu of pages and checklists; the user found that confusing beside the
  **Checklists** button, 2026-12-24.)

Nearly every widget is there already (graphs, PIDController, Radio and step keys, toggles). Added for the offsets to paste
into the config: a Text Display's **Copy button** (`copy_button`), and text of several lines shown as lines. *Built.*

**A Table widget** (the user's idea, 2026-12-23): CSV text, its first line the column names, or a struct array, shown as a
table, for results such as every module's offsets. *Built* (`widgets/builtin/table.rs`): only to look at, no sorting or editing.

## In the bars

*Built (the user, 2026-12-25).* A few things are wanted whatever tab is open: the auto to run, the test to run in Utility
mode, which code the robot has. Robot code puts them in the bars at the top of the window, and takes them out again.
An item is `{"id", "title", "kind", "topic", "hint", "row", "order", "warn"}`:

| `kind` | What it is | `topic` |
| --- | --- | --- |
| `choices` | a menu | a chooser's table: WPILib's `Selectable`, or an older `SendableChooser` |
| `checkbox` | on or off | a boolean |
| `info` | text to read, such as the commit | any value |

- **Picking or ticking one never moves anything.** So there's no button and no number to set: those go on a page. Robot code
  has to keep this rule, as raptaboard can't tell what a value does.
- **The robot decides.** The item only names an ordinary topic. A pick the robot hasn't confirmed is orange, and a checkbox
  shows the robot's value, so one it refuses goes back.
- **Three rows.** The robot's own, under raptaboard's two, is where they go unless `row` is 1 (the top row, before
  the connection) or 2 (after the lock, the bell and the `Deck:` dropdown). It's there only once something is in it, and then stays until the robot disconnects:
  items come and go as the robot is enabled, and the tabs mustn't move under a click.
- **Few and short:** six in the robot's row and two in each of the others, with `+2` for the rest. Titles are cut at 24
  characters, choices at 32 and text at 48, with all of it on hover.
- They show without **Robot pages** ticked, as they're not tabs. **Robot menus** in ⚙ Settings, Top bar hides them.
- A kind raptaboard doesn't know isn't shown, so a newer robot library works with an older raptaboard.
- A page added more than 3 s after connecting has its tab's name in blue until it's opened, so
  it's easy to find. Robot code that wants it seen at once opens it.

## The page builder

The Python half of pages: robot code describes a tab and its Stream Deck keys, and the builder makes the JSON. It knows
nothing about checklists, so it's useful alone, for a zeroing page, a test bench or a driver's layout.

```python
RPM = "/Telemetry/Flywheel/rpm"
SETPOINT = "/Tunables/Flywheel/setpoint"
POWER = "/Telemetry/Flywheel/power"

page = Page("flywheel", "Flywheel")
page.row(graph(RPM, SETPOINT, title="Speed and setpoint", size=(6, 3)),
         graph(POWER, title="Power", size=(4, 3)))
page.row(pid("/Tunables/Flywheel/pid", allow_control=True, size=(4, 2)),
         slider(SETPOINT, 0, 6000), gauge(RPM, 0, 6000))

page.deck(choices(SETPOINT, {"Off": 0, "2000": 2000, "4000": 4000}),
          step(SETPOINT, +100), step(SETPOINT, -100),
          gauge(RPM, 0, 6000, size=(2, 2), optional=True))

# Runs while A is held, the page is open and it's safe.
page.control("Spin at the setpoint", shooter.follow_setpoint(), button=controller_button(0, Gamepad.Button.FACE_DOWN), limit_s=60)
page.hint("Drive", Gamepad.Axis.LEFT_Y, controller=0)   # bound as usual: this only says so
rb.add(page)   # rb is the robot's one Raptaboard object
```

- **Placing:** `row` fills left to right in grid cells, and the next row goes below. `at=(column, row)` places one by hand.
  Widgets that overlap are an error.
- **Loops and functions:** a page is ordinary Python, so one function can make a swerve module's row and a loop makes four.
- **Widgets:** short functions for the common ones (text, number, graph, gauge, slider, toggle, button, PID, command, camera,
  field), and `widget("Any Type", topic, setting=value)` for the rest, plugins too. Settings have the names layout files use.
- **Stream Deck:** `deck` takes keys in order of importance and arranges them for every model. `optional` keys are left
  off a deck that's too small; a needed one that doesn't fit is an error. `page.deck_for("xl", …)` lays out one model by hand.
- **Hints:** `hint` says what a button or stick the robot already has does. It only shows it.
- **Motors:** `control` ties a command to a controller button, and `idle` is a command that runs between presses, such as one that holds an arm up.
- **Changing a page:** change it and `rb.add(page)` again. To put a new one in its place, `rb.remove(page)` the old one first. raptaboard updates it in place, within a second of the last change.
- **Opening a page:** its tab, a checklist step, or robot code (`rb.select_tab(page)`). See "Pages".

**Without code:** arrange a tab in raptaboard, right-click it → **Copy as page**, save it in the robot project, and load it
with `Page.from_file("pages/flywheel.json", "flywheel")`. Code can still add to it. *Built.* What's copied is a layout file with only that tab: its
name, widgets, Groups, List Layouts and scale, not its window. A Deck tab can't be copied: a page's keys come from `page.deck`.

**Without a robot:** `page.save("flywheel.json")` writes an ordinary layout file. It opens in raptaboard today, so the builder can
be made and tried before raptaboard shows pages itself. `Layout(page, …).save(…)` makes a whole layout the same way.

**Catching mistakes:** the builder checks widget types, their settings and which topics they can show against a catalog
that raptaboard writes (`raptaboard-cli widgets --json`, new), so a misspelled setting fails in `robotpy test`, not at the event.

**Its first page, zeroing the swerve modules:** for each corner the raw angle, the angle with today's offset and whether its
encoder is connected; the Calibrate button; and the offsets as text with **Copy**. Made by one loop over the robot's corners.

## Results

- **Robot:** `Run` has every result, and goes into the `.wpilog`, as every NetworkTables value does in robot-2027. A run finished with the robot off is
  sent when it's back.
- **Laptop** (*built*, `checklist_runs.rs`): each run is a JSON file in `~/.raptaboard/checklists/`, written as the run goes and dated by the
  laptop's clock. **Open as web page** makes one HTML file that needs no internet, to print or send (with the names in it). A list of
  runs (**Past runs**, and **Checklist runs…** in the raptaboard menu, also with no robot) shows what failed or was skipped, and why.
  - A file has the lists the run used (without widgets) and its results, from the first result on.
  - The main window writes; the checklists' own window only reads. A file with no end that isn't the run going on was cut off by closing raptaboard: it shows as **Aborted**,
    as does one ended early.
  - **Kept for the next time:** `robot-lists.txt` has the lists as the robot last sent them, with when and from which address. `next-run.txt` has the names, the last
    run's number, and the event.
  - **What a run is for** (*built*): an event, a match and notes, entered on the start page, all optional. They're raptaboard's own: the robot
    has no use for them, so it isn't told, and any robot code will do. The start page offers the event again. The match and notes start
    empty each run (the user, 2026-12-29).
  - **Export** (*built*, `index_page` and `checklist_index.js`): one page, `index.html`, with the ticked runs or all of them, to sort, search and
    filter. The runs are inside it, because browsers don't let a page opened from a folder read the files beside it. So it's as of when
    it was exported.
  - **Delete** (*built*): the ticked runs or all of them, after asking, except the one going on. The pages made from runs go too.

## Checking a list

*Built (2026-12-29):* `robot_check.rs`, with `json_schema.rs` for the schemas. The guide for other teams is the book's `guide/writing-checklists.md`.

- **Structure** (the schema, plus what it can't say: ids used twice, lists that don't exist or contain
  themselves): the library checks when a list is made, so `robotpy test` catches it, and
  `raptaboard-cli check <files>` checks saved ones.
- **Against a robot or the sim:** `raptaboard-cli check --address sim` also reports topics in `live` and
  on pages that nothing publishes, and widgets that can't show their topic's type. Files and robots alike are checked for widgets that overlap or don't exist, and settings
  that don't exist or have the wrong kind of value (`widgets/setting_kinds.rs`), and layouts for a version raptaboard can't open.
- **Mistakes, and things to look at:** a topic nothing publishes may only come later, such as in Utility mode, so it's reported without failing the check, unless `--strict`. A widget from a plugin isn't checked,
  as the command line loads none.

- **In the window** (the user, 2026-12-29): the raptaboard menu's **Check layout and robot pages…** (`ui/check_window.rs`) runs the same check every second on the connected robot and on the open layout (the user: a debug tool for more than robot code), and tints
  the widgets it's about, red or orange, only while that window is open. The Store version has no command line, so it's the only check there. The checklists' own window isn't tinted.

**raptaboard doesn't trust what it reads,** checked or not: bytes that aren't text become `�`, JSON it can't read is named on the screen and leaves out only that list or page (or keeps the
one before it), and widgets are kept in bounds. `nothing_robot_code_sends_crashes_the_window` tries bad text and absurd numbers on every widget type.

## The checklist library

```python
flywheel = Checklist("flywheel", "Flywheel", page=flywheel_page)
flywheel.watch("turn", "Turn the flywheel by hand", moved(shooter.position, at_least=0.5))
flywheel.run("low", "Spin to 2000 rpm", shooter.spin_at(2000),
             button=controller_button(0, Gamepad.Button.FACE_DOWN),  # A on an Xbox controller
             check=within(shooter.rpm, 2000, tolerance=50, for_s=1), limit_s=5,
             ask="Did the graph settle at 2000 rpm without swinging?")  # both must say yes

feeder = Checklist("feeder-sensors", "Feeder sensors")
feeder.watch("beam", "Block the feeder's beam", beam_break(feed.beam_broken),
             ask="Is your hand in the beam, and does it show broken?")
feeder.watch("hood-limit", "Press the hood's lower limit switch", pressed(hood.at_lower, sticky=True),
             ask="Did it show pressed only while you pressed it?")  # one person can do this one

after_match = Checklist("after-match", "After match", when="match")
after_match.sublist(flywheel)
```

A step's work is an ordinary `commands2` command. The rules (which step is next, which answers count, the hold
timer) don't import WPILib, so they're tested alone. `also_own` lists more subsystems for the step to own, and `idle` is a command for
between holds, such as one that holds an arm up while its default command is off.

## Build order

1. **This format**, its schema and examples.
2. **The page builder** (robot-2027), tried by saving layout files, with raptaboard's widget catalog. *The zeroing page can
   be used from here, opened as a file: it moves nothing. The flywheel page shows its readings, but its motor waits for step 6.*
3. **The checklist library** (robot-2027): `confirm`, `watch`, `enter` and `list` steps, the structure check, tests.
4. **The checklist screen** (raptaboard), the skip pop-up and on-screen keys, and lists in `examples/dashboard-test`.
   - *Then (built):* the checklist in its own window, and the sample list's inputs from the sim.
5. **Widgets on a step** (both; built). **Pages from the robot** (raptaboard): temporary tabs, the **Robot pages** checkbox and the page's Stream Deck keys (built), menus and labels in the bars (built), pages opened by a step or by robot code (built), and Copy as page (built). *Swerve zeroing is
   guided from here.*
6. **`run` steps:** hold and toggle with a controller button, owning the subsystems, and the flywheel example (built, in the sim; to try
   on a robot). **Page controls** the same way (built, in the sim).
7. **Results:** the laptop's log and its web page. **The checker**, and the guide for other teams (all built).
8. **raptaboard keeps the run** (both; built), so a list works with the robot off.

Steps 2 and 3 don't need each other, so they can be done in either order.

## Later: on a phone or tablet

*An idea to consider once checklists are finished (the user, 2026-12-24).* The person at the robot sees the steps on a phone or
tablet, and answers there. The computer still runs NetworkTables and the Driver Station.

- **The phone talks to raptaboard, not to the robot,** which passes the answers on. The robot still has one dashboard, and robot
  code doesn't change.
- **The connection is open:** Bluetooth (needs an app on iPhones), a web page over Wi-Fi (no app, but check the event rules on
  teams' own wireless), or the same page over USB.
- **Looking and answering first, no motors:** a hold that depends on a phone's connection needs its own safety work.

## Open questions

- **Swerve zeroing isn't proven yet:** robot-2027's new modules and its calibration guide haven't been fully tested on a
  robot (the user, 2026-12-23), so the `swerve-zero` example is a draft. Its steps get checked on the real robot before
  anyone relies on them. The guide's settings table says brake for the steer motors; the list switches them to coast
  for the turning step, and back to their normal setting when the step or the run ends, however it ends.
- **The Driver Station's keys:** try Space and Enter in the 2027 Driver Station, enabled and disabled. If Space also e-stops
  a disabled robot, the real keyboard stays off in these boxes all the time.
- **To measure in steps 3 and 5:** how large a list or page NetworkTables carries without delaying other values, and, if
  the dashboard ever holds, whether 150 ms is long enough on the robot's Wi-Fi not to stop a held step by mistake.
