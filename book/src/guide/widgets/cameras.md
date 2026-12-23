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
that list their streams there, as WPILib's camera server does, work the same way.

**A camera uses the network only while you can see it.** On a hidden tab, in a minimized window or
scrolled out of sight, its stream closes about a second later, and opens again when you come back.
The same camera shown twice with the same settings is one stream.

**If the picture stops**, it's dimmed, with a red border and how long ago the last one came, so an
old picture never looks live. raptaboard keeps trying, and the picture comes back by itself. Hover
over it for the reason.

## Using less of the network

The field limits how much a robot may send, and a camera is most of it. The settings ask the camera
for less:

| Setting | What it does |
| --- | --- |
| **Frame rate** | Pictures a second. Half the pictures is about half the traffic. |
| **Quality** | How much each picture is squeezed: 1 is the smallest and blurriest, 100 the best. |
| **Resolution** | The picture's size: the camera's own sizes, some common ones, or type one. |
| **Rotation** | Turns the picture, for a camera mounted sideways. It doesn't change the traffic. |
| **Low rate (fps)** | The frame rate while **Low rate** is on (below): 5 unless set. |
| **Show frame rate and traffic** | Writes both in the picture's corner. |

**Camera's own** leaves a setting to the camera.

- **Lower the frame rate first.** The robot just sends fewer pictures. Another size or quality can
  mean the robot has to make each picture again, which is work for its processor.
- Turn on **Show frame rate and traffic** to see what a change does. The simulator's 640 × 480
  camera takes 4.8 Mbit/s at 30 pictures a second, 1.6 at 10 and 0.9 at 5.
- **Low rate**, a button over the picture while the pointer is on it (with the layout locked), turns
  the camera down for now. It isn't saved in the layout.

![Two cameras, one asked for 10 pictures a second, one small and turned, and one that isn't there](../../images/tabs/cameras.png)

## When there's no picture

- **no camera**: the server doesn't list one under that name. Is robot code running, and the camera
  plugged in?
- **can't find** a name, or **no answer**: the camera is listed, but this computer can't reach its
  address. raptaboard also tries the address it reached the robot by. A firewall may be blocking the
  camera's port: WPILib's cameras use 1181 and up.
- **no MJPEG stream**: the camera only sends WebRTC, which raptaboard can't show yet.
