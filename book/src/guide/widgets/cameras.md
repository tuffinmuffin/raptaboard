# Cameras

## Camera Stream

![A camera's picture, with its frame rate and network traffic in the corner](../../images/widgets/camera-stream.png)

The live picture of a camera on the robot. Robot code starts a camera with WPILib's
`CameraServer`, such as this in Python for WPILib 2027 (in 2026 it's `startAutomaticCapture`, as in
Java):

```python
from cscore import CameraServer

CameraServer.start_automatic_capture()
```

Then drag the camera's table, under `CameraPublisher` in the tree, onto the grid. Vision programs
that list their streams there, as WPILib's camera server does, work the same way. PhotonVision is
one: its processed picture is the camera ending in `Output_MJPEG_Server`, and it takes all the
settings below.

**A camera uses the network only while you can see it.** On a hidden tab, in a minimized window or
scrolled out of sight, its stream closes about a second later, and opens again when you come back.
The same camera shown twice with the same settings is one stream, except in a popped-out tab, which
opens its own.

**If the picture stops**, it's dimmed, with a red border and how long ago the last one came, so an
old picture never looks live. raptaboard keeps trying, and the picture comes back by itself. Hover
over it for the reason.

## Several views in one widget

One widget can switch between views: another camera, the same one at a lower rate, or **Off**. The
driver switches with a tap, and robot code can switch by itself, for example to the intake camera
while the intake runs, or to a low rate for a camera nobody needs in teleop.

In the settings, **Add view** adds one. Each has a name, its own frame rate, quality, resolution and
rotation, and **Shows**:

- **The same camera**, or another one the server lists.
- **An address**, for a stream the server doesn't list. PhotonVision's raw picture can be one: its
  first camera's is `http://` and the coprocessor's address, then `:1181/?action=stream`.
- **Off**: no picture, and nothing sent.

Locked, **tap the picture** to step to the next view. Its name is in the top right corner. Only the
view shown is streamed.

**From robot code**, write a view's name to a string topic, and pick that topic as **Robot picks by**:

```python
from ntcore import NetworkTableInstance

topic = NetworkTableInstance.get_default().get_string_topic("/Robot/CameraView")
self.camera_view = topic.publish()  # once, keeping it
self.camera_view.set("Intake")      # whenever it should change
```

- The first view shows until robot code picks one, and when it asks for a name there isn't (hover
  over the picture to see which).
- A tap holds until robot code asks for a *different* view, so writing the same name every loop
  doesn't undo it.

## Using less of the network

The field limits how much a robot may send, and a camera is most of it. The settings ask the camera
for less:

| Setting | What it does |
| --- | --- |
| **Frame rate** | Pictures a second. Half the pictures is about half the traffic. |
| **Quality** | How much each picture is squeezed: 1 is the smallest and blurriest, 100 the best. |
| **Resolution** | The picture's size: the camera's own sizes, some common ones, or type one. |
| **Rotation** | Turns the picture, for a camera mounted sideways. It doesn't change the traffic. |
| **Low rate** | Lets the driver switch between the full rate and a low one (below). **Low rate (fps)** is how low: 5 unless set. |
| **Show frame rate and traffic** | Writes both in the picture's corner. |

**Camera's own** leaves a setting to the camera.

- **Lower the frame rate first.** The robot just sends fewer pictures. Another size or quality can
  mean the robot has to make each picture again, which is work for its processor.
- Turn on **Show frame rate and traffic** to see what a change does. The simulator's 640 × 480
  camera takes 4.8 Mbit/s at 30 pictures a second, 1.6 at 10 and 0.9 at 5.
- With **Low rate** on, a button in the bottom right corner says **Full rate** or **Low rate**. With
  the layout locked, tap it to turn the camera down, and again to go back. In a widget with only one
  view, a tap anywhere on the picture does the same. It switches every widget of that camera in the window that has it turned on, and starts at
  the full rate each time raptaboard does.

![Two cameras, the front one also with the tags found marked and over WebRTC; the back one asked for 10 pictures a second; the front one small and turned; and one that isn't there](../../images/tabs/cameras.png)

## WebRTC cameras

A camera can send its picture in two ways. **MJPEG** is a whole JPEG for each picture; WPILib's
`CameraServer` and PhotonVision send it. **WebRTC** (H.264 video) sends mostly what changed, for
about an eighth of the traffic at the same quality. SystemCore's built-in vision and Limelight's
2027 firmware send it.

> raptaboard's WebRTC has only been tried with a test server, not yet with a real SystemCore or
> Limelight. If yours doesn't work, please
> [tell us](https://github.com/tuffinmuffin/raptaboard/issues), with what the widget says.

WebRTC needs a video decoder, which isn't built into raptaboard. Install it once, with internet, **before
an event**: ⚙ Settings → **Content packs** → **Content packs…** → **WebRTC camera decoder (OpenH264)**. It's downloaded from
Cisco, which makes it. **Use it for WebRTC cameras**, in the same window, turns it off and on.

**Stream**, in the widget's settings, picks the kind:

- **Auto** shows the first one the camera lists that works. With no decoder, or while WebRTC
  doesn't work, that's MJPEG if the camera has it.
- **MJPEG** or **WebRTC** shows only that one.

What's different with WebRTC:

- Frame rate, quality and resolution are set on the camera (Limelight's own web page, for example), not in the
  widget, and there's no **Low rate** button.
- On a poor connection the picture can freeze for a moment, where MJPEG only slows down.
- For a stream the server doesn't list, type its address in a view with `whep:` in front, such as
  `whep:http://10.32.0.11:8889/front/whep`.

## When there's no picture

- **no camera**: the server doesn't list one under that name. Is robot code running, and the camera
  plugged in?
- **can't find** a name, or **no answer**: the camera is listed, but this computer can't reach its
  address. raptaboard also tries the address it reached the robot by. A firewall may be blocking the
  camera's port: WPILib's cameras use 1181 and up.
- **WebRTC video needs a decoder**: the camera only sends WebRTC. Install the decoder (above).
- **no MJPEG stream** or **no WebRTC stream**: the camera doesn't send the kind picked in
  **Stream**. Pick **Auto**.
