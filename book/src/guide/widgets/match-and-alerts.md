# Match and alerts

## Driver Station

![Driver Station](../../images/widgets/driver-station.png)

The Driver Station's view of the robot and the match: the robot's state large, with an icon and
in its own color (Disabled, Autonomous, Teleop, Test or E-Stop); the alliance color; the match,
station and event; the op mode robot code has chosen (WPILib 2027); and whether the DS and FMS are
attached. With no robot connected it says **No robot**, and with the robot connected but no Driver
Station attached, **No DS**. A 2027 robot enabled in a mode it doesn't name shows **Enabled**. It was called FMSInfo before; layouts
with an FMSInfo widget, and Elastic's (FMSInfo, or DSInfo in 2027), open with it. Drag the Driver Station's table
from the tree to make one: `/DriverStation` (WPILib 2027) or `/FMSInfo` (2026).

Each part (robot state, state icon, alliance color, match, station, replay, event name, game data,
OpMode, DS and FMS) can be shown or hidden in the settings; replay and game data are hidden unless turned
on.

**Sounds.** Driver Station can play a sound when the robot's state changes: disabled, autonomous, teleop
or test starting, e-stopped, the robot connecting again or being lost, and the Driver Station or
FMS leaving.
Each one is off, a built-in tone, a sound from a content pack, or an MP3 or WAV file
(**File…**), with **Play it** to hear it; **Volume** sets how loud. Only the first Driver Station in the
layout plays them, from any tab, and only when the state really changes (not for the state found
on connecting). The 🔔 button in the settings bar mutes them.

## Alerts

![The Alerts widget, with its list](../../images/widgets/alerts.png)

The robot's active alerts, from WPILib's `Alert` class: a circle with a red ✕ for errors, a yellow
! for warnings and a blue i for infos. Each sign lights while there's an alert of its level, with
a count when there's more than one, and the most urgent grows large in the middle. Small, it's a
status light; big, it lists the alerts' text too. Drag an alert group's table from the tree to
make one.

On a 2027 robot (SystemCore), alerts aren't on robot code's server but on SystemCore's own, port
6810. raptaboard connects there too, on the same address, and shows them in the tree under
`Netcomm` › `Alerts`: robot code's own alerts in the group `Alerts`, and SystemCore's groups, such
as `CTRE` for Phoenix 6 device faults. Drag a group to make an Alerts widget for it. The settings
bar says "+ SystemCore alerts" while that connection is up. A 2026 robot's alert groups (under
`SmartDashboard`) work as before.

| Setting | What it does |
| --- | --- |
| **Groups** | **Every alert group on the server**, instead of just this one. |
| **Text** | **List the alerts' text**, errors first and each level newest first. **Text goes** beside or below the circle. |
| **Show down to** | The least urgent level listed: error, warning or info. |
| **Pulse** | **Pulse when a new error arrives**, for **Pulse for (s)** seconds or until no error is active. |
| **Sound** | Play a tone when a new error arrives; **Tone** picks which. The 🔔 button mutes it. |

While the robot is disconnected the widget keeps showing the last alerts it saw, greyed, so what
was wrong just before isn't lost. The **Alerts** button in the settings bar shows every alert since
connecting.
