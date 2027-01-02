# raptaboard privacy policy

Last updated: January 1, 2027

raptaboard is a driver dashboard for FIRST Robotics Competition robots, made by Team 3200
(Raptacon). This policy covers the raptaboard app, from the Microsoft Store or from GitHub. It's
online at <https://github.com/tuffinmuffin/raptaboard/blob/main/PRIVACY.md>, and in the app under
⚙ Settings → About and licenses → Privacy.

## We collect no data

raptaboard doesn't collect, store or share any personal information. It has no accounts, no
analytics and no advertising, and it sends nothing to us, crash reports included.

## What it connects to

raptaboard connects to services on your local network for your robot: the robot or simulator you
choose (robot code's NetworkTables server, and on the same address SystemCore's own server, port
6810, to read the robot's alerts), the cameras that robot lists, while you show them (their pictures
are shown, never saved), and the FRC Driver Station on the same computer.

It also downloads content packs (extra sounds and plugins) from GitHub, or from other sources you
add: the list of packs when it checks for updates (which you can turn off in ⚙ Settings), and a
pack only when you choose it. A pack can hold a file that comes from its maker's own server, such as
Cisco's for its video decoder: the pack's entry names the server before you install it. These
requests send nothing about you, and those to GitHub are covered by the
[GitHub Privacy Statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement).

## What it keeps on your computer

Its settings, the content packs you install and what plugins save, in a `.raptaboard` folder in
your home folder, and the layouts you save, where you save them. None of it is sent anywhere. To
remove it, delete the `.raptaboard` folder.

If your robot has checklists, a copy of them and the results of each run are kept there too, in
`.raptaboard/checklists`: what passed or didn't, the event, match and notes typed in, and the names
of the people who did it, if they gave one. The last names used and the event are kept to offer
them the next time. **Open as web page** and **Export** make files with
the same things in that folder, to print or send if you choose. The results, with the names and
what's typed in a step, are also sent to your robot, which may keep them in its own logs. The event, match
and notes entered before a run aren't sent to it. To remove the ones on this computer, use
**Delete** in **Past runs**. To remove the names and the copy of the lists too, delete that folder.

raptaboard also keeps a log of its last 20 or so runs, in `.raptaboard/logs`, to help find out what went
wrong after a problem: its version, your system and graphics, where it connected, the names of the
tabs opened, the messages it showed, what plugins logged, and what a crash said. Your home folder's
name is left out. If you choose **Save a problem report…**, it puts the last few logs, the list of
content packs, the version of your robot's raptaboard library, what you type, and, unless you untick
them, the open layout and the settings in a file where you say. It has no checklist results. That file
isn't sent anywhere either: who gets it is up to you. To remove the logs, delete that folder.

## Microsoft Store

Installs and updates from the Microsoft Store are covered by the
[Microsoft Privacy Statement](https://privacy.microsoft.com/privacystatement). We receive no
personal information about you from Microsoft.

## Contact

Questions about this policy: open an issue at
<https://github.com/tuffinmuffin/raptaboard/issues>.
