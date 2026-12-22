# Commands and control

These widgets show what robot code's command-based parts are doing. They only show it: starting
and cancelling commands is up to robot code. Each one is bound to the table robot code publishes,
in WPILib 2027's format (`telemetry.log`, under `/Telemetry/`) or 2026's (SmartDashboard). Drag the
table from the tree to make one.

## Command

The command's name in a pill, green while the command is scheduled and outlined while it isn't.
For a table whose `.type` is `Command`, which robot code makes with `telemetry.log("Intake/Run",
command)`.

## Subsystem

The command using the subsystem now, and its default command: **Running: IntakeRun** with a green
dot, **Running: IntakeIdle (default)** with a grey one when the default command is the one running,
or **Running: nothing**. For a table whose `.type` is `Subsystem`.

## Scheduler

The commands the command scheduler is running, one a line, or **Nothing running**. When they don't
all fit, the last line says how many more there are. For the scheduler's table (`.type`
`Scheduler`), which robot code makes with `telemetry.log("Scheduler", CommandScheduler.getInstance())`.

These are WPILib's commands2 (version 2) tables; the Java-only Commands v3 isn't shown yet.
