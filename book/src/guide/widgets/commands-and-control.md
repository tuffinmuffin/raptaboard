# Commands and control

These widgets show what robot code's command-based parts are doing, and a Command or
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
