# The robot and the field

These widgets read WPILib structs, such as a `Pose2d` or `SwerveModuleState[]`. raptaboard decodes
them with the schemas the robot publishes, so any struct works, including your team's own.

## Field

![The Field, with the robot, other robots, a path, cameras and game pieces](../../images/widgets/field.png)

The robot on a top-down view of the field. Make one with **Add as** → Field on a `Pose2d` or
`Pose3d` topic (an array of them is the robot and others), or drag a WPILib `Field2d` table from
the tree.

| Setting | What it does |
| --- | --- |
| **Field** | Which field. **Newest season** is the newest you have, and changes by itself when a [content pack](../content-packs.md#fields-from-a-pack) brings a newer one. 2026 REBUILT is built in, and **Open field file…** opens a WPILib field JSON. |
| **Poses' origin** | Where (0, 0) is: the field's center (WPILib 2027) or the blue alliance's corner (before 2027). |
| **View** | Turn the field: 0, 90, 180 or 270 degrees. 180 is the view from the red side. |
| **Robot length (m)**, **Robot width (m)**, **Robot color** | How the robot is drawn. |
| **Trail (s, 0: off)**, **Trail color** | A line where your robot has been, up to 60 seconds of it, to compare with the path it was meant to drive. See [The robot's trail](#the-robots-trail). |
| **AprilTags** | Show the field's AprilTags. Tags a camera layer sees light up. |
| **Other objects**, **Trajectories** | A `Field2d` table's other objects, as robots, or as paths when they have many poses or "traj" or "path" in their name. |
| **Click to set a target** | A click on the field publishes a target pose there (**Target topic**); drag to set which way it faces, right-click to clear it. The robot code reads it. |
| **Cameras** | **Add camera**: a camera's field of view on the robot, with range bands (**Bands to (m)**). |
| **Parts** | **Add part**: a part of the robot, such as an intake, **Shown while** a boolean topic is true, or with its **length from** a number topic. |
| **Layers** | **Add layer**: other robots, paths and game pieces from their own topics, drawn as circles, rings, X's or squares of a set **Size (m)**, on the field or **Relative to the robot** (as a camera reports what it sees). Dropping a topic onto the field adds one. A path can be **Solid**, **Dashed** or **Dotted**, and has a **Width**. **Add PathPlanner's path** adds the two topics its library publishes. |

### The robot's trail

![A Field with a planned path, dashed, where the robot should be on it, and the trail of where it went](../../images/widgets/field-trail.png)

The trail counts only the time the robot is enabled. When it's disabled the trail stays, so you can look at it after
autonomous, and it starts again the next time the robot is enabled. **Clear trail** in the right-click menu starts it
again too. It's recorded even while another tab is open. The line breaks where the pose jumps, such as when robot code
resets it.

It's drawn from the pose your robot code publishes. If that pose is wrong, so is the trail: it shows where the robot
thinks it was.

### Showing a planned path

Any `Pose2d[]` topic can be a path. With PathPlanner's library, **Add PathPlanner's path** adds:

- `/PathPlanner/activePath`, the path being followed, as a line. The last path stays until another starts.
- `/PathPlanner/targetPose`, where the robot should be on it now, as a second robot.

You can add them before the robot has them. PathPlanner doesn't publish them in its competition mode. All layers use the
Field's **Poses' origin**, so if a path is on the wrong side of the field, check which origin your version of
PathPlanner uses.

## Gyro

![A Gyro](../../images/widgets/gyro.png)

Which way the robot faces, on a compass dial with 0° straight up, a robot outline, a needle, and the
angle below. Make one with **Add as** → Gyro on a `Rotation2d` topic, a `Rotation3d` (its yaw), a
number of degrees, or a WPILib `Gyro` table. Rotations count counterclockwise, as WPILib does; for
numbers and Gyro tables, **Counterclockwise** says which way they count (off unless set, as most
gyros' `getAngle` counts clockwise).

## Swerve Drive

![A Swerve Drive](../../images/widgets/swervedrive.png)

The robot from above with its four modules, each wheel turned the way it points and an arrow for
its speed. Make one with **Add as** → SwerveDrive on a `SwerveModuleState[]` topic, the measured
states, or drag Elastic's `SwerveDrive` table.

| Setting | What it does |
| --- | --- |
| **Requested states** | The states asked for, drawn as dashed arrows against the measured ones. |
| **Heading** | Turns the robot the way it faces: a rotation, a pose, or degrees counterclockwise. |
| **Turn with heading** | Off, the front is always up. |
| **Robot speeds**, **Requested speeds** | `ChassisSpeeds` topics: the whole robot's motion, an arrow from its center and an arc for its spin (requested ones dashed). |
| **Full arrow (m/s)** | The speed of a full-length arrow. |
| **Angles in** | For Elastic's table: degrees or radians. |

Dropping topics from the tree onto it fills these in: states set the requested states, chassis
speeds the robot's speeds (measured first, then requested), and a rotation or pose the heading.

## Chassis Speeds

![Chassis Speeds](../../images/widgets/chassis-speeds.png)

How the robot is moving, drawn on the robot from above: an arrow for its velocity and a curved
arrow round it for its spin. Make one with **Add as** → Chassis Speeds on a `ChassisSpeeds` topic
(robot-relative, as measured speeds are). The numbers are written below when the card has room.
**Requested speeds** draws the speeds asked for, dashed against the measured ones; **Heading**,
**Full arrow (m/s)** and dropping topics on it work as on a Swerve Drive. raptaboard's own.

## 3D Pose

![A 3D Pose](../../images/widgets/3d-pose.png)

Which way something is turned in 3D: X, Y and Z arrows (red, green, blue) and a box that turn with
it, over faint fixed axes, with its position and its roll, pitch and yaw below. For a `Pose3d`,
`Transform3d`, `Rotation3d` or `Quaternion` topic, or a `Pose2d`, flat: **Add as** → 3D Pose. Drag the card to look from another side; double-click to look from the usual
corner again. raptaboard's own.

## Mechanism2d

![A Mechanism2d](../../images/widgets/mechanism2d.png)

WPILib's `Mechanism2d` drawing of an arm, elevator or other mechanism, as robot code publishes it.
Drag its table from the tree (under `SmartDashboard`) to make one. **Fit** zooms to the part of the
canvas the mechanism has used (double-click to start over), or shows the whole canvas.

## Struct

![A Struct](../../images/widgets/struct.png)

Any struct, or array of them, as a list of its fields, the way the tree shows them: nested structs
indented, arrays as `[0]`, `[1]`, ..., and enum fields by name. It's the usual widget for a struct
dragged from the tree. The values' text can be [styled](../widgets.md#text-style) (Mono unless
set). raptaboard's own.
