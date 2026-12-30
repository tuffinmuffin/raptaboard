# Commands and control

These widgets show what robot code's commands and controllers are doing, and a Command or
Subsystem can cancel commands too, once you [allow it](#starting-and-cancelling-commands). Each one is bound to the table robot code publishes,
in WPILib 2027's format (`telemetry.log`, under `/Telemetry/`) or 2026's (SmartDashboard). Drag the
table from the tree to make one.

## Command

![A Command named Intaking, with an icon, while it runs](../../images/widgets/command.png)

The command's name in a pill, green while the command is scheduled and outlined while it isn't.
For a table whose `.type` is `Command`, which robot code makes with `telemetry.log("Intake/Run",
command)`.

Robot code's names are for programmers. To make a Command that means something to a driver, set in
its settings:

- **Name shown**: what to call it, such as **Aligning** for `alignToDetectedTag`. Left empty, it's
  the command's own name.
- **Icon**: a picture, picked as for a [Label](../stream-deck.md#labels-and-icons): try searching for `target`. It goes
  beside the name, or above it when the widget is narrow.
- **Show name**: turn it off to show only the icon.

![Commands, a Subsystem and the Scheduler while IntakeRun runs: at the bottom, the same command
with a driver's name and icon, and with only an icon](../../images/tabs/commands.png)

The title bar still shows the widget's title, which you can change or hide. Hover over a Command
that allows control to see robot code's name for it.

## Subsystem

![The Subsystem widget](../../images/widgets/subsystem.png)

The command using the subsystem now, and its default command: **Running: IntakeRun** with a green
dot, **Running: IntakeIdle (default)** with a grey one when the default command is the one running,
or **Running: nothing**. For a table whose `.type` is `Subsystem`.

## Scheduler

![The Scheduler widget](../../images/widgets/scheduler.png)

The commands the command scheduler is running, one a line, or **Nothing running**. When they don't
all fit, the last line says how many more there are. For the scheduler's table (`.type`
`Scheduler`), which robot code makes with `telemetry.log("Scheduler", CommandScheduler.getInstance())`.

## Starting and cancelling commands

Clicks do nothing until you turn on **Allow control** in a Command's or Subsystem's settings, so
nobody moves the robot by accident. With it on, and the layout locked, click anywhere on the widget:

- **Command**: cancels the command if it's running, and starts it if it isn't. As always, most
  commands don't run while the robot is disabled.
- **Subsystem**: cancels the command using the subsystem, so its default command takes over. While
  the default command is running, a click does nothing.

Hover over the widget to see what a click will do, or why it can't do anything.

Robot code has to listen for the clicks. In WPILib 2027, tables made with `telemetry.log` are
read-only, so publish the commands and the scheduler with `tunables.publish` instead:

```python
tunables.publish("Intake/Run", run_command)
tunables.publish("Scheduler", CommandScheduler.get_instance())
telemetry.log("Intake", intake)  # a subsystem can only be logged
```

A Subsystem cancels through that scheduler, so it works on a logged subsystem as long as the
scheduler is published this way. If two running commands have the same name, it won't guess which
to cancel: give them different names. 2026's SmartDashboard tables take clicks as they are.

These are WPILib's commands2 (version 2) tables; the Java-only Commands v3 isn't shown yet.

## PIDController

![The PIDController widget: gains on the left, the measurement following the setpoint on the right](../../images/widgets/pidcontroller.png)

A PID controller's gains (**P**, **I**, **D**), its **Setpoint** (where it should be), what it
**Measured** (where it is) and the **Error** between them. The graph shows the measurement (blue)
following the setpoint (orange), which is what to watch while tuning. The times along the
bottom are seconds before now, to judge how long it takes to settle. **IZone** is listed only
while I isn't 0, as it does nothing otherwise.

For a table whose `.type` is `PIDController` or `ProfiledPIDController`. A profiled controller also
has a **Goal**: where it's going in the end, while the setpoint is where it should be on the way.

In its settings, **Show graph** and **Time shown** set the graph. A widget too small for the graph
shows only the numbers.

### Tuning

Turn on **Allow control** to change gains from the dashboard. Click a gain, the setpoint or the
goal, type a new number and click the ✓; Escape leaves it as it was. Enter works too, but the Driver Station also
takes it and disables the robot. The robot uses the new gain
right away, so be ready to disable it.

In WPILib 2027, publish the controller both ways, by the same name:

```python
tunables.publish("Lift/PID", self.pid)  # once: takes changes from the dashboard
telemetry.log("Lift/PID", self.pid)     # every loop: the measurement and error
```

The widget joins the two, whichever you drag from the tree. With only `telemetry.log` it can't
change anything, and with only `tunables.publish` there's no measurement, so no graph. 2026's
SmartDashboard controllers work as they are.

- A gain in **amber** was sent, but the robot is using another. That's normal for a moment; if it
  stays, robot code is setting that gain itself.
- Robot code that gives the setpoint each loop, as in `pid.calculate(measurement, setpoint)`,
  overwrites a setpoint typed in.
- Changes last until robot code restarts. Copy the gains you like into the code.

## Controller

![An Xbox controller with A and the left bumper lit, the right trigger partly pulled and both sticks pushed](../../images/widgets/controller.png)

What a driver is doing with their controller: buttons light up while they're pressed, the sticks
move, and the triggers fill as they're pulled. A stick is outlined once it's pushed more than a
tenth of the way. Use it to check that a controller is on the right port, to spot a stick that
drifts, or to see what the driver pressed. Hover over it for the exact numbers.

It only shows. Robot code logs the controller every loop, in WPILib 2027:

```python
telemetry.log("Driver", self.driver)  # an XboxController, DualSenseController, ...
```

Then drag its table from the tree. It works for each of WPILib's controllers: Xbox, Gamepad,
DualSense and DualSense Edge, DualShock 4, GameCube, Logitech F310, Steam, and the Switch ones
(Pro, Pro 2, GameCube and N64). All are drawn on the same picture, with their own names on the
buttons, or PlayStation's colored shapes.

![An Xbox controller and a DualSense, side by side](../../images/tabs/controllers.png)

- Buttons the picture has no place for, such as paddles and touchpads, are named below it while
  they're pressed.
- A plain `Joystick` or `GenericHID` logs nothing in WPILib 2027, so there's nothing to show. The
  same goes for 2026's controllers.
- In numbers, a stick pushed **away** from the driver reads **negative** Y, as in robot code.
