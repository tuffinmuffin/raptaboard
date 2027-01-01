# Checklist versions, for robot code

This page is for whoever writes a team's [checklists](checklists.md) in robot code. It says how a report shows which version of a checklist
was used, and what your code has to send for that.

A report can say three things about it:

| | Example | Who sets it | When it changes |
| --- | --- | --- | --- |
| **Version** | `v1` | You, in robot code | When you change it |
| **Fingerprint** | `3f2a1b` | raptaboard, by itself | When the checklist that robot code sends changes |
| **Robot code** | `main @ 4a40603` | Robot code | With every commit |

They have different jobs. The version is for people: "use v3 from now on" is easy to say and to check on the screen. You can forget to change it, though.
The fingerprint and the commit can't be forgotten, but they don't say anything to a person.

In a report they look like this. The lists inside the checklist have their own:

```text
Checklist version: 1 (3f2a1b), Feeder 0 (9c01de), Intake 0 (07b4aa)
Robot code: main @ 4a40603
```

- **Same version, other fingerprint:** someone changed the checklist and didn't change its version.
- **Same fingerprint, other commit:** the robot's code changed, but not what it sent of the checklist.

## When the robot comes back with something else

A run can start with the robot off, from the lists raptaboard saved. When the robot connects, raptaboard compares. If the version, the
fingerprint or the robot code is different, the run ends as **Aborted** and says what changed. So a report is always about one version.

### Text that changes

Some teams may put text in a checklist that's different each time, such as the time or which battery was in last. The fingerprint then changes too, so a run ends
when the robot restarts, or even while it's on. There are two ways round that:

- **Better: keep it out of the list.** Publish it as a topic of its own, and show it on the step with `live=["/Pit/LastBattery"]` or a widget. Those values aren't
  part of the fingerprint.
- **Or turn the check off:** ⚙ Settings → Robot code → **End a run when the checklist's fingerprint changes**. It's a setting of that computer, so do it on each one.
  A run still ends when the version or the robot code changes, and reports still show the fingerprint.

## Set the version

With the Python library, `raptaboardlib` from [raptaboard-lib](https://github.com/Raptacon/raptaboard-lib):

```python
after_match = Checklist("after-match", "After match", version="3")
```

It's text of up to 40 letters, so `"3"` and `"2027-01-09"` both work. raptaboard puts a `v` in front: **After match (v3)**. Without one, only the name is shown.

- **Change it when an operator should know:** a step was added or taken out, or a limit is different. A spelling fix doesn't need one.
- **A list inside another has its own.** If you change Feeder, change Feeder's version. Change the outer list's too if you want people to see it in the
  name at the top, as only that one is there.

## Say which robot code it is

**The Python library does this by itself.** It asks git in the simulator, and on the robot it reads what `robotpy deploy` saved. The code has to be in a git repository.

- **Uncommitted code** is shown in orange, such as `main @ 4a40603 (uncommitted code 3f2a1b)`. The last part changes with each edit.
- **A new file** doesn't count in the simulator until you `git add` it.
- **To send something else,** pass it: `Checkout(code="practice robot, build 12")`. `Checkout(code="")` sends nothing.

**Commit before you deploy for an event.** Then anyone can look up exactly what the robot checked.

## What the fingerprint doesn't see

It's made from what robot code sends: the steps, their wording and order, the numbers an operator may type, time limits and reasons to skip. A step's widgets don't count, as they're only how it looks.
Some things stay in robot code and are never sent:

- the target and tolerance of a sensor's check, such as `within(volts, 12.5, tolerance=0.7)`
- what a motor step's command does

Only the commit changes with those. To have operators see such a limit, and the fingerprint change with it, put it in the step's text:

```python
TARGET, TOLERANCE = 12.5, 0.7
after_match.watch(
    "battery", "Battery voltage",
    text=f"It should be within {TOLERANCE} of {TARGET} V.",
    check=within(volts, TARGET, tolerance=TOLERANCE, unit="V"),
)
```

## Without the Python library

Robot code in any language can send the same. Each list is JSON on `/Raptaboard/Checklists/Lists/<id>`, and two of its keys are for this:

```json
{
  "id": "after-match",
  "title": "After match",
  "version": "3",
  "code": "main @ 4a40603",
  "steps": []
}
```

- **`version`**: your version, up to 40 letters. Leave it out if you have none.
- **`code`**: any short text that says which code it is. Give all your lists the same one. Leave it out if you don't know it.
- **Uncommitted code:** end `code` with `(uncommitted code …)`, and raptaboard shows it in orange. Put something in place of the `…` that's
  different for each build. Otherwise two builds of one commit look the same.
- **The fingerprint** isn't sent. raptaboard makes it.
- **The same code must send the same text** each time it starts. A time of day in it would end every run when the robot restarts.

The rest of the format is in [docs/checklists.md](https://github.com/tuffinmuffin/raptaboard/blob/main/docs/checklists.md), and
[list.schema.json](https://github.com/tuffinmuffin/raptaboard/blob/main/schemas/checkout/list.schema.json) lists every key.

### In Java

The Gradle plugin [gversion](https://github.com/lessthanoptimal/gversion-plugin) writes a class with git's details each time you build. In `build.gradle`:

```gradle
plugins {
  id "com.peterabeles.gversion" version "1.11.0"
}

project.compileJava.dependsOn(createVersionFile)
gversion {
  srcDir       = "src/main/java/"
  classPackage = "frc.robot"
  className    = "BuildInfo"
}
```

Then make the text from it:

```java
String code = BuildInfo.GIT_BRANCH + " @ " + BuildInfo.GIT_SHA.substring(0, 7);
if (BuildInfo.DIRTY == 1) {
  // The time it was built: different for each build, the same after a restart.
  code += " (uncommitted code " + Long.toHexString(BuildInfo.BUILD_UNIX_TIME) + ")";
}
```

Add `BuildInfo.java` to `.gitignore`, or it counts as an uncommitted change itself. We haven't tried this on a robot: tell us if something in it is wrong.
