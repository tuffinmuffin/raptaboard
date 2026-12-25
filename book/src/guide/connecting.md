# Connecting to the robot

raptaboard talks to the robot over NetworkTables 4, as a client: the robot code (or the
simulator) runs the server, on port 5810.

Open **⚙ Settings** in the top bar. Under **Robot connection**:

![The Settings window: team 3200, Server set to Team Number, port 5810, while connecting](../images/window/settings.png)

- **Team**: your FRC team number.
- **Server**: how to find the robot (below).
- **Port**: 5810, robot code's NetworkTables port. Change it only for a server on another port.
- **SystemCore alerts**: **Read them too**, on by default. A 2027 robot's alerts are on SystemCore's
  own server, not robot code's, so raptaboard makes a second, read-only connection to the same
  address for them (see [Alerts](widgets/match-and-alerts.md#alerts)). A 2026 robot doesn't need it.
- **Alerts port**: 6810, SystemCore's own server's port.

The changes take effect at once and are saved.

## Where the robot is

| Server | Connects to | When |
| --- | --- | --- |
| Team Number (10.TE.AM.2) | `10.TE.AM.2`: team 3200 is `10.32.0.2` | A roboRIO on the robot's network, at home or on the field. The default. |
| SystemCore mDNS | `robot.local` | A SystemCore on the robot's network. |
| SystemCore WiFi | `172.30.0.1` | Joined to a SystemCore's own WiFi. |
| localhost (sim) | `127.0.0.1` | Robot code in simulation on this computer. |
| Custom | the address you type | Anything else: a host name or IP address. |
| Driver Station | the address the Driver Station on this computer gives | The Driver Station running here: the 2027 one or the NI one, as in Elastic. Until it gives an address, the status says "Waiting for Driver Station". Not yet tried with a real Driver Station: if it doesn't connect, use Team Number. |

## The status

The top bar shows how the connection is going, with a colored dot:

- ⚪ **Set a team number**: the Server is Team Number, and there's no team.
- ⚪ **Waiting for Driver Station**: the Server is Driver Station, and it hasn't given the robot's
  address yet (or isn't running).
- 🟠 **Connecting to 10.32.0.2:5810…**: trying. It keeps trying, and reconnects by itself if the
  robot reboots or the radio drops.
- 🟢 **Connected to 10.32.0.2:5810, 342 topics**: connected, with how many topics the server has.
  **+ SystemCore alerts** is added while the alerts connection is up too. Settings can shorten this
  to only the dot (**Top bar**).

If it stays on Connecting: check the team number, that this computer is on the robot's network
(its WiFi or Ethernet), and that robot code is running. A firewall can block port 5810.

The window's border can show the robot's state too: cyan with no robot, green in teleop, and so
on, set under **Robot state** in the same window. See [The window](window.md).

## From the command line

The same choices, for one run, without changing the saved settings:

```sh
raptaboard --team 3200                 # by team number
raptaboard --address sim               # the simulator on this computer
raptaboard --address mdns              # SystemCore by mDNS (wifi: its WiFi)
raptaboard --address 10.0.0.5 --port 5811
raptaboard --address sim --alerts-port 6811  # SystemCore's alerts on another port
```

`--address` takes `team`, `mdns`, `wifi`, `sim`, `ds`, or a host name or IP. In `settings.toml`
they're `team = 3200`, `address = "team"` and `port = 5810`, and for the alerts
`systemcore_alerts = true` and `alerts_port = 6810`.
