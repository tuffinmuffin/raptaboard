# Checklists

Robot code can bring checkout checklists: "after a match", "after a repair". raptaboard takes the pit
crew through them one step at a time. The robot checks what it can with its own sensors, you answer
the rest, and raptaboard keeps every result.

The **Checklists** button is in the top row once a robot with checklists has been connected. How to write
them is at the [end of this page](#writing-checklists).

![The Checklists screen: one list for after a match, and its two parts alone](../images/window/checklists.png)

## Their own window

Checklists open in a window of their own, so the dashboard can be used beside them. Tapping **Checklists** again brings
that window to the front. Its size and place are remembered.

- **Main window**, at its top right, shows them in the main window instead, in place of the tab: for a computer
  with one small screen. **Own window** moves them back out. raptaboard remembers which.
- Right-clicking **Checklists** has the same choice, for a window left on a screen that isn't connected any more.
- Closing the checklists' window loses nothing: tap **Checklist 5/10** in the top row to carry on. Closing raptaboard ends the run.

## Starting

1. Disable the robot. A checklist can't start while it's enabled.
2. Tap **Checklists**, then a list. The parts of a longer list can be done alone too.
3. Pick who is doing it. The last name used is picked already, and **No name** is fine.
4. If you like, tap **Event…**, **Match…** or **Notes…** to say what it's for. They go with the results. The event is
   filled in for the next run, until you change it. The match and notes start empty each time.
   raptaboard keeps them on this computer.
5. Tap **Start**.

![The start of a checklist: who is doing it, the event, match and notes, and the Start button](../images/window/checklist-start.png)

Robot code can also suggest a list, after a match for example. A small notice asks, with **Open it** and
**Not now**. Nothing opens by itself.

## With the robot off

raptaboard keeps a copy of the robot's checklists, so you can start one with the robot off, such as to read the battery's
voltage first. After new robot code, connect once so raptaboard gets the new lists. The top of the Checklists screen
says where the lists came from:

- **From the robot now**, or **saved lists** while the robot is away, with when they were saved.
- **Code:** the git branch and commit of the robot's code, in orange if it had changes that weren't committed, such as
  **main @ 4a40603 (uncommitted code 3f2a1b)**. The last part is different for different changes.
- **Address:** which robot it was. **This computer** means the simulator.

![The Checklists screen without the robot: the saved lists, with their code, when they were saved and the address](../images/window/checklists-saved.png)

A list's version is after its name, such as **Intake (v2)**, if the team gave it one. Tap a list for its **Version** line, which also has a short
fingerprint, `2 (3f2a1b)`: that changes when anything in the list does, even if the team forgot to change the version. For setting these in robot code, see
[Checklist versions](checklist-versions.md).

While the robot is off:

- Steps you answer yourself work at any time.
- A step that needs the robot says **Turn the robot on and connect to it**. Do that, or skip it. The robot then gets everything done so far.
- If the robot goes off or restarts partway through a step, your results stay, and that step starts again when it's back.
  A motor needs a new press.
- The last steps can be done with the robot off again.
- If the robot comes back with different code, or a different version of the checklist, the run ends as **Aborted** and says what
  changed. What was done is kept in the report. Tap **Do it again** to start the new one.

![The last step of a checklist: turn the robot off and change the battery](../images/window/checklist-robot-off.png)

A run lasts as long as raptaboard is open. If you close raptaboard, the run can't be carried on. What was done is in
**Past runs**, as **Aborted**.

## A step

![A step of a running checklist: the robot says to keep the beam blocked and asks whether it shows broken](../images/window/checklist-question.png)

The steps are at the left with how each went, and the one to do now is large.

| The step | What to do |
| --- | --- |
| Something to look at | **Pass** or **Fail** |
| Something the robot sees, such as a beam being blocked | Do what it says in the blue box. It may ask a question (**Yes** or **No**). Once it says **Passed**, tap **Next** |
| Something the robot moves, such as a flywheel | Keep clear, enable the robot in Utility mode, then hold the controller button in the picture. See [below](#steps-that-run-motors) |
| A value | Tap in the number, or pick one |

A step can show widgets too. One that checks a sensor has a light that says what the robot reads, such as
**broken** or **clear**, so you can compare it with where your hand is. They're only for looking at: tapping them does
nothing.

![A step that has passed: the wheel's position as a graph and a number, and a green Next button](../images/window/checklist-next.png)

Once the robot has seen what it needs, such as a beam blocked and then clear, or a wheel turned far enough, the step says
**Passed** and waits. Take your time, then tap **Next**. A few go on by themselves, such as waiting for the Driver Station to connect. If the robot is happy but you aren't, tap **It doesn't work**.

A longer list has parts, such as the feeder. Each part first says what it's for and what's in it: **Start** it, or
**Skip all of it…**.

![A part of a longer checklist before it starts: what it's for, its three steps, Start, and Skip all of it](../images/window/checklist-list.png)

### Steps that run motors

![A step that spins a flywheel: which controller button to hold, on a picture of the controller, with a graph of the speed](../images/window/checklist-motor.png)

You hold a button on a controller, not in raptaboard, so you can watch the robot. The step says which button and
controller, and rings it on the picture.

1. A list starts with the robot disabled, and asks you to enable it right before its first motor. If the box is orange, do
   what it says first, one line at a time, such as plugging in the controller or clicking Enable in the Driver Station.
2. Keep clear, and hold the button. The motor stops as soon as you let go. For some steps one press starts it and the next stops it.
3. If the step has a question, it shows once the robot has seen enough. Keep holding while you look, then let go to
   stop the motor and answer. With no question, the motor stops by itself.

![The same step with the motor running: the question to look at, and the graph of its speed](../images/window/checklist-motor-look.png)

To go over a graph, click its **⏸**. The picture freezes, and you can drag it or use the mouse wheel to look back. Click it twice to
measure between two times, and **▶** to go back to live.

The motor also stops when the robot is disabled or the step's time is up. To start it again, let go of the button and
press it again. It never runs with the FMS connected. **Your way to stop everything is still the Driver Station's
disable:** keep it in reach.

The robot's normal buttons for that part do nothing during the step. **Also started** in the box
names another command that began meanwhile, for another part of the robot: keep clear of that too. If a button did
it, robot code should make that button work only in Teleop.

### Other choices

- **It failed:** fix it and **Try again**, or **Go on** and leave it failed. Every try is kept.
- **Skip…** asks for a reason. Inside a longer list it can also skip the rest of that part, "The rest of Feeder".
- **Back** goes to the step before. **Keep the last result** moves on again without redoing a step.
- **Add a note…** keeps a few words with the step's result.
- **End run…** stops early. What's done is in **Past runs**, as **Aborted**.

For half a second after a step changes its buttons are dim, so the second tap of a double-tap doesn't answer
a step nobody has read.

![Skipping a step: only this one or the rest of its list, and a reason to pick](../images/window/checklist-skip.png)

## No keyboard needed

The Driver Station uses the keyboard even while raptaboard is in front: **Space is its e-stop**. So on this
screen Space and Enter never press a button, and words and numbers are tapped in on keys on the screen. The real
keyboard types too, but only while the robot is disabled.

![Entering the battery's voltage on the screen's number pad](../images/window/checklist-number.png)

## The end

![The results: what failed or was skipped first, then what passed](../images/window/checklist-results.png)

What failed or was skipped comes first. **See the results** on the Checklists screen shows the last run again, until
the next one starts or raptaboard is closed.

**Open as web page** makes a page of the results and opens it in your browser, to print or send. It's one file that
needs no internet. It says who did the run, and who did each step if more than one person did.

### Past runs

raptaboard keeps every run on this computer, from its first result on. **Past runs** on the Checklists screen lists them, newest
first, with what failed or was skipped and why. Tap one for all of it. With no robot connected, use **raptaboard** in the top
left corner → **Checklist runs…**.

![Past runs: each run of a list with a box to tick, how it ended, and why some steps didn't pass](../images/window/checklist-past-runs.png)

A report also says which robot code the checklist came from (its git branch and commit), and the checklist's version if the team gave it one, after its name: **After match (v1)**. Runs from before a list had a version don't show one. Every list has its fingerprint in the report.

The dates are this computer's.

- **Export all** makes one web page with every run and opens it in your browser. Click a column's name to sort by it. Search,
  or tick checklists, events and results to see only those, such as **Passed** and **Some steps skipped**. With none ticked in a box, all show. Click a run's **to look at** line for its steps, the versions of the lists inside it and the robot code's commit.
- **Delete all…** removes the runs from this computer, after asking. A run that's still going stays.
- Tick the boxes of some runs first, and the buttons export or delete only those.

The exported page is `index.html` in `.raptaboard/checkouts` in your home folder. It's one file with the runs in it, so you can
send it or put it on a USB stick. It shows the runs as they were then: export again for newer ones. The next export replaces it, and
deleting runs removes it, so copy it somewhere else to keep it.

Deleting doesn't touch the robot, which has its own log of each run.

## Pages from the robot

Robot code can also build a whole tab, such as one for zeroing the swerve modules. When it has some, a
**Robot pages** checkbox is in the top row. Tick it to show them all, and untick it to hide them. raptaboard
remembers which.

![A page from robot code: its tab after the layout's own, with a graph, a button and a slider](../images/window/robot-page.png)

Each page is a tab after your own, past a line. Click one to open it. Its widgets work as on any
tab: buttons and sliders send their values. It's locked, and it isn't part of your layout, so nothing you save has it.

Robot code can open one of its pages, such as a test's when you pick that test. The page then has a tab even with **Robot
pages** unticked. When robot code takes it back, you're back where you were. To stop robot code from changing tabs, untick **Robot code can switch
tabs** in ⚙ Settings, under **Robot code**.

A checklist's step can have a page too, such as a large graph or a control. Tap **Open page: …** on the step: the page opens in
the main window, and the checklist stays where it was.

- **Keep a copy** makes an ordinary tab of it, to change and save. Unlock first.
- If robot code changes the page while it's open, it changes here too. If it takes the page back, as when
  a test ends, its tabs go, and you're back on your own tab.
- A page too big for the window is drawn smaller, so all of it shows.
- A page added while you're connected has its name in blue until you open it.

### Make a page from a tab

A page doesn't have to be written as code. Arrange an ordinary tab, and give it to robot code:

1. Unlock, right-click the tab and pick **Copy as page**.
2. Paste it into a new file in the robot project, such as `pages/flywheel.json`.
3. Load it in robot code, with Raptacon's Python library:

   ```python
   # in robot.py's __init__, with "from pathlib import Path" at the top
   page = Page.from_file(Path(__file__).parent / "pages/flywheel.json", "flywheel")
   page.publish()
   ```

The page has the tab's name, widgets, Groups and scale. Code can still add widgets, hints and Stream Deck keys to it before publishing. The
file is an ordinary layout file too, so **Open…** shows it. To change the page, change the tab and copy it again.

Pictures you imported and widgets from plugins are only named in it, so another computer needs them installed too.

### What the controller does

A page can show what controller buttons, sticks and triggers do, so whoever is testing knows what to press:

![A page with two hints over it: hold B on the driver controller, and the right trigger on the mechanisms controller](../images/window/robot-page-hints.png)

These are the robot code's own words. raptaboard only shows them: it doesn't read the controller, and what a button does, and in which
mode, is up to the robot. The robot can also say which ones are being used, and their pictures light up while you press the button or
move the stick: a quick check that you have the right controller.

Some pages also say how it's going, in a line under the buttons, and light the button that runs:

![A flywheel's page while A is held: the two buttons with what they do, the one that runs in green, over a graph, a gauge and a slider](../images/window/robot-page-controls.png)

Raptacon's Python library has such buttons ready-made, for running motors from a page. With those:

- **Hold** runs for as long as you hold the button. **Press … to start and stop** turns it on, and the next press off.
- The robot has to be enabled in Utility mode, and the line says what to do first.
- **They work only while the page is open.** Opening another tab stops the motors, and so do letting go,
  unplugging the controller, disabling the robot and the time limit. After that, let go and press again.
- One button runs at a time, and meanwhile the robot's usual buttons for the same parts do nothing.

A button isn't an emergency stop: keep the Driver Station's disable in reach. **Keep a copy** copies the widgets, not this help.

### A page's Stream Deck keys

A page can come with Stream Deck keys. They have a tab of their own beside the page's, marked **⊞** as Deck tabs are. It
shows the keys as they are on the deck, and clicking one presses it, with or without a deck. The page has keys for each deck
model, and raptaboard uses the ones for the deck plugged in, so there's no model to choose.

To put them on the deck, pick them in the **Deck:** dropdown. They stay there, whatever tab you open, until you pick
another, and the tab's ⊞ is green. They're in the dropdown while **Robot pages** is ticked.

![The tab with the page's Stream Deck keys: a toggle, three setpoints with the one chosen lit, a number and a graph](../images/window/robot-page-keys.png)

## Menus and labels from the robot

Robot code can put a few things at the top of the window, where they stay whatever tab is open:

- **A menu**, such as the auto to run. Your pick is orange until the robot has it.
- **A checkbox**, to turn something on or off.
- **A label**, such as which code the robot has. An orange one is worth a look. Point at a long one to
  read all of it.

![The robot's own row under the two bars, with a menu, a checkbox and a label, and an orange label on the top row](../images/window/robot-menus.png)

They have a row of their own, under the other two, or go at the end of one of those. The robot can add
and remove them as it goes, such as a menu of tests in Utility mode. To hide them all, untick **Robot menus** in
⚙ Settings, under **Top bar**.

## What it can't do yet

- Run motors from a button on the screen or the Stream Deck: it takes a controller.
- Carry on with a run after raptaboard is closed.
- Answer from the Stream Deck.

## Writing checklists

A checklist is Python in the robot's code, with the `raptaboard_robot` folder from
[robot-2027](https://github.com/Raptacon/robot-2027):

```python
feeder = Checklist("feeder", "Feeder", when="repair")
feeder.watch("beam", "Block the feeder's beam", beam_break(feed.beam_broken),
             ask="Is your hand in the beam, and does the light say broken?")

after_match = Checklist("after-match", "After match", when="match")
after_match.enter("battery", "Battery's resting voltage", unit="V", low=0, high=15)
after_match.confirm("loose", "Nothing loose or bent")
after_match.sublist(feeder)
```

`beam_break` and `pressed` bring their light, and `moved` and `within` a number, with no topic to publish. For anything
else, give the step its own: `widgets=[graph("/Telemetry/Feeder/rollerTurns")]`.
A graph on a step shows at least as long as the step's `limit_s`, so all of it can be gone over at the end.

A step can run one of your commands while a controller button is held:

```python
flywheel = Checklist("flywheel", "Flywheel", when="repair")
flywheel.watch("enable", "Enable the robot in Utility mode", seen(RobotState.is_utility_enabled))
flywheel.run("spin", "Spin to 2000 rpm", shooter.spin_at(2000),
             button=controller_button(0, "face_down"),  # A on an Xbox controller
             check=within(shooter.rpm, 2000, tolerance=50, for_s=1.0, unit="rpm"), limit_s=10,
             ask="Did the graph settle without swinging?")
```

Ending the command has to stop the motor. While the step is up it owns the command's subsystems, so their normal
buttons and default commands do nothing, with no change to your code. A few things are still yours:

- **Other subsystems' buttons still work.** Give the step `also_own=[drivetrain]` to keep the sticks from driving, or let
  a button work only in Teleop: `controller.a().and_(Trigger(RobotState.is_teleop)).while_true(intake)`.
- **An arm that its default command holds up will drop.** Give the step an `idle` command that holds it.
- **Code that sets a motor without a command** isn't stopped by this.

A page is made the same way, and published once from `robot.py`:

```python
page = Page("flywheel", "Flywheel")
page.row(graph("/Telemetry/Flywheel/rpm", title="Speed", size=(6, 3)),
         slider("/Tunables/Flywheel/setpoint", 0, 6000))
page.publish()
```

`page.show()` opens it in raptaboard. ElasticLib's `selectTab("Flywheel")` does too, with the page's title. To put it on a step's **Open page** button, give the step
`page=page`; the checklist publishes it. `Checklist(…, page=page)` does that for all of a list's steps.

Its `examples/dashboard-test` has a sample with sensors you set in the sim's window and a flywheel to spin, to try this screen in the simulator. Robot
code in another language can publish the same topics: the format is in
[docs/checklists.md](https://github.com/tuffinmuffin/raptaboard/blob/main/docs/checklists.md).
