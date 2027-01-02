# The robot code library

[raptaboard-lib](https://github.com/Raptacon/raptaboard-lib) is raptaboard's library for robot code, in **Python, Java and C++**, for WPILib 2027. With it, a robot can bring:

- [checklists](checklists.md), where the robot checks its own sensors
- [pages](checklists.md#pages-from-the-robot): tabs with their own Stream Deck keys, and buttons that run motors for a test
- [menus and labels](checklists.md#menus-and-labels-from-the-robot) at the top of the window

You don't need it to show values. raptaboard shows whatever robot code puts on NetworkTables.

## Install it

The library's README has the steps, with its newest version: **[Python](https://github.com/Raptacon/raptaboard-lib#install-it-python)**, or
**[Java and C++](https://github.com/Raptacon/raptaboard-lib#install-it-java-and-c)**.

It's an early preview, so some names may still change.

If you copied the `raptaboardlib` folder into your project before there was a package, delete it, as it would be used instead.

If you'd rather not use a library, robot code can send checklists [with plain NetworkTables](writing-checklists.md#without-the-library).

## Then

- [Write a first checklist](writing-checklists.md)
- [Example robots](https://github.com/Raptacon/raptaboard-lib/tree/main/examples), which run in the simulator: a small one to start from, and one with everything
- [What the code looks like in each language](https://raptacon.github.io/raptaboard-lib/api.html)
- [Tests for sensors, limit switches and CAN wiring](https://raptacon.github.io/raptaboard-lib/toolbox.html), and the parts to build your own from

Keep the library and raptaboard up to date together. If they don't fit, raptaboard [says which one to update](troubleshooting.md).
