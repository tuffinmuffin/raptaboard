# raptaboard

raptaboard is an FRC driver dashboard written in Rust, from FRC Team 3200 (Raptacon). It started
from [Elastic](https://github.com/Gold872/elastic-dashboard) and aims past it: everything Elastic
does, a richer set of widget settings, and **widget plugins**: small WebAssembly programs that load
without rebuilding the dashboard and draw a NetworkTables table, such as an arm subsystem, or fill
a whole tab.

It opens and saves Elastic layouts, with tabs, a snap grid where widgets make room for each other
(or overlap, with Alt), List Layouts and Groups, text styles, undo and a lock for driving. It
connects to the robot over NetworkTables (by team number, the Driver Station, SystemCore or the sim)
and shows a live tree of every topic, WPILib structs included; drag a topic onto the grid to make a
widget. Widgets: Text Display, Boolean Box, Number Bar, Voltage View, Radial Gauge, Battery, Graph,
X/Y Graph, Polar Graph, Match Time, Single and Multi Color View, Toggle Switch and Button, Number
Slider, Dropdown and Split Button Chooser, Enum Dropdown and Toggle, Field, Gyro, Swerve, Chassis
Speeds, 3D Pose, Mechanism2d, Struct, Table, Alerts (with an alert history) and Driver Station (the robot's state
and the match, with a sound for each change of state), and the Label (fixed text and an icon).
Content packs add sounds and plugins, downloaded only when you choose. An Elgato
[Stream Deck](guide/stream-deck.md) plugged into the laptop shows values on its keys, and its keys
send values to the robot. A tab can [pop out](guide/window.md#a-tab-in-its-own-window) into a window
of its own, for a second screen. Robot code can bring [checklists](guide/checklists.md), for after a
match or a repair, and tabs and menus of its own; [raptaboard-lib](https://github.com/Raptacon/raptaboard-lib) is the library for that.

![raptaboard locked as a driver sees it, with the robot sim in teleop: the Field with its cameras, paths and game pieces, a Group of swerve modules, a toggle, a timer and the battery, a Graph, an X/Y Graph of the robot's orbit, and the match state](images/tabs/overview.png)

## The Field widget

The Field widget draws the robot on the field from a Pose2d (or a Field2d table), with layers from
other topics: other robots, paths, the AprilTags the cameras see, and game pieces on the field or
seen from the robot. Cameras' views and parts such as an intake ride on the robot. The clip below
is the app itself, rendered headless against a scripted robot (Robot-2026's cameras and size, on
the 2026 field).

![The Field widget: a robot orbiting the 2026 field with its cameras' views, other robots, its path, balls and the AprilTags it sees](images/field.gif)

## This book

- **Using raptaboard**: installing it, connecting, the window, widgets, layouts, the
  Stream Deck, checklists and content packs.
- **Developing raptaboard**: building it, how the code is laid out, and adding a built-in widget.
- **Writing plugins**: widgets and tabs of your own, in your own repository, shared in a content
  pack.

What changed in each release is in the [changelog](https://github.com/tuffinmuffin/raptaboard/blob/main/CHANGELOG.md).
