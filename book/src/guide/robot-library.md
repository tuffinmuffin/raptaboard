# The robot code library

[raptaboard-lib](https://github.com/Raptacon/raptaboard-lib) is raptaboard's library for robot code, in **Python, Java and C++**, for WPILib 2027. With it, a robot can bring:

- [checklists](checklists.md), where the robot checks its own sensors
- [pages](checklists.md#pages-from-the-robot): tabs with their own Stream Deck keys, and buttons that run motors for a test
- [menus and labels](checklists.md#menus-and-labels-from-the-robot) at the top of the window

You don't need it to show values. raptaboard shows whatever robot code puts on NetworkTables.

## Install it

The library's first release isn't out yet. **Python can be used today** by copying a folder. Java and C++ come after it, and the steps marked *from the first release* don't work until then.

### Python

**Today:** copy the `python/raptaboardlib` folder from [raptaboard-lib](https://github.com/Raptacon/raptaboard-lib) into your robot project, beside `robot.py`. Some names will still
change before the first release, so keep your copy until you have time to update.

**From the first release:** delete that folder, and add the library to `pyproject.toml`:

```toml
[tool.robotpy]
requires = ["raptaboardlib"]
```

Then run `python -m robotpy sync`, and deploy as usual.

Check that it's there:

```sh
python -c "import raptaboardlib"
```

### Java and C++

**From the first release:** in WPILib's VS Code, open **Manage Vendor Libraries**, pick **Install new libraries (online)**, and paste:

```text
https://raptacon.github.io/raptaboard-lib/RaptaboardLib.json
```

Then build once while you're online, so Gradle can download it.

**Today:** robot code can send checklists with plain NetworkTables: see [without the library](writing-checklists.md#without-the-library).

## Then

- [Write a first checklist](writing-checklists.md)
- [What the code looks like in each language](https://raptacon.github.io/raptaboard-lib/api.html) (a plan, until each is released)

Keep the library and raptaboard up to date together. If they don't fit, raptaboard [says which one to update](troubleshooting.md).
