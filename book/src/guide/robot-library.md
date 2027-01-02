# The robot code library

[raptaboard-lib](https://github.com/Raptacon/raptaboard-lib) is raptaboard's library for robot code, in **Python, Java and C++**, for WPILib 2027. With it, a robot can bring:

- [checklists](checklists.md), where the robot checks its own sensors
- [pages](checklists.md#pages-from-the-robot): tabs with their own Stream Deck keys, and buttons that run motors for a test
- [menus and labels](checklists.md#menus-and-labels-from-the-robot) at the top of the window

You don't need it to show values. raptaboard shows whatever robot code puts on NetworkTables.

## Install it

**It's an early preview,** in all three languages. It works, but some names may still change before 0.1.0, so use the newest one. It needs raptaboard 0.8.1 or
newer: see [which versions work together](https://raptacon.github.io/raptaboard-lib/versions.html).

### Python

Add the library to `pyproject.toml`, with the newest version [on PyPI](https://pypi.org/project/raptaboardlib/#history). Keep the exact one, so a newer one can't change your code's names until you choose it:

```toml
[tool.robotpy]
requires = ["raptaboardlib[commands]==0.1.0a5"]
```

If you already have a `requires` list, add it to that. `[commands]` adds commands2, for steps and buttons that run motors.

While you're online, run `python -m robotpy sync`. Then deploy as usual. If you copied the `raptaboardlib` folder into your project
before, delete it, as it would be used instead.

Check that it's there:

```sh
python -c "import raptaboardlib"
```

### Java and C++

In WPILib's VS Code, open **Manage Vendor Libraries**, pick **Install new libraries (online)**, and paste:

```text
https://raptacon.github.io/raptaboard-lib/RaptaboardLib.json
```

Then build once while you're online, so Gradle can download it. **Check for updates (online)** in the same menu gets a newer one.

If you'd rather not use a library, robot code can send checklists [with plain NetworkTables](writing-checklists.md#without-the-library).

## Then

- [Write a first checklist](writing-checklists.md)
- [Example robots](https://github.com/Raptacon/raptaboard-lib/tree/main/examples), which run in the simulator: a small one to start from, and one with everything
- [What the code looks like in each language](https://raptacon.github.io/raptaboard-lib/api.html)
- [Tests for sensors, limit switches and CAN wiring](https://raptacon.github.io/raptaboard-lib/toolbox.html), and the parts to build your own from

Keep the library and raptaboard up to date together. If they don't fit, raptaboard [says which one to update](troubleshooting.md).
