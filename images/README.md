# Images

Images widgets can show (a Boolean Box's image for true or false, and the Driver Station widget's robot
states). raptaboard looks for them in an
`images/` folder where it's started, beside the program, and in `~/.raptaboard/images/`, where the
settings dialog's Import… copies images. PNG, JPEG and SVG.

## Built in

These are built into raptaboard, so they're always offered even with no images folder. The ones
after Test are for FRC robots' mechanisms and modes, made for Stream Deck keys (a Label's icon,
`docs/streamdeck.md` E1), in light colors that read on a key's black and on a light card:

| File | What |
| --- | --- |
| `checkmark.svg` | a white check in a green circle |
| `motor.svg` | a motor from the side |
| `motor-on.svg` | the motor in a green border: on, running (a Boolean Box's true image) |
| `motor-off.svg` | the motor in a red border: off, stopped (its false image) |
| `armed.svg` | an orange target reticle: armed, ready to fire |
| `estop.svg` | a stop sign: the Driver Station widget's E-Stop |
| `disabled.svg` | a little robot with a red X over it: Disabled |
| `auto.svg` | the robot thinking, a brain in a thought bubble: Autonomous |
| `teleop.svg` | a game controller: Teleop |
| `test.svg` | a clipboard with a pencil writing: Test |
| `alliance-blue.svg` | a robot from above in blue bumpers: the blue alliance |
| `alliance-red.svg` | a robot from above in red bumpers: the red alliance |
| `arm.svg` | an arm on its pivot, raised, with a gripper |
| `climber.svg` | a hook over a bar pulling the robot up |
| `elevator.svg` | a carriage between two rails, up and down |
| `field-relative.svg` | the field from above, the arrow downfield whichever way the robot faces |
| `intake.svg` | rollers pulling a game piece into the robot |
| `manual.svg` | a joystick: the driver in control |
| `no-robot.svg` | a faded robot and a question mark: nothing connected |
| `piece-in.svg` | a game piece going into the robot |
| `piece-out.svg` | a game piece leaving the robot |
| `robot-relative.svg` | the robot from above, the arrow out of its front |
| `shooter.svg` | a flywheel launching a game piece |
| `speed-1.svg` | speed 1 of 3: one of three chevrons lit |
| `speed-2.svg` | speed 2 of 3 |
| `speed-3.svg` | speed 3 of 3: all three lit |
| `vision-locked.svg` | an AprilTag in green corner marks: vision has a target |
| `vision-lost.svg` | red corner marks around a question mark: vision lost |
| `wrist.svg` | a joint turning the end of an arm, both ways |
| `elevator-up.svg` | the elevator's carriage at the top, an arrow up |
| `elevator-down.svg` | the elevator's carriage at the bottom, an arrow down |
| `arm-up.svg` | the arm raised, an arrow up |
| `arm-down.svg` | the arm lowered, an arrow down |
| `intake-deploy.svg` | the intake's rollers out past the frame, an arrow out |
| `intake-retract.svg` | the intake's rollers in at the frame, an arrow in |
| `face-happy.svg` | a green happy face: healthy |
| `face-ok.svg` | a yellow straight face: working, watch it |
| `face-worried.svg` | an orange worried face: a warning |
| `face-sad.svg` | a red sad face with a tear: something's wrong |
| `face-broken.svg` | a grey cracked face with crossed-out eyes: broken |
| `auto-speed.svg` | a speedometer with an A: speed chosen automatically |
| `enable.svg` | a green power symbol: enable, on |
| `disable.svg` | a red power symbol struck through: disable, off |
| `drivetrain.svg` | a chassis from above with four wheels |
| `turret.svg` | a barrel on a turning base |
| `indexer.svg` | game pieces in a line in a channel, moving up |
| `hopper.svg` | a bin holding game pieces |
| `leds.svg` | a strip of colored lights |
| `pneumatics.svg` | an air tank with a pressure gauge |
| `gyro.svg` | gimbal rings around a center |
| `beam-break.svg` | a sensor's beam broken by a game piece |
| `battery.svg` | a battery, mostly charged |
| `beam-clear.svg` | a sensor's beam unbroken: nothing in the way |
| `calibrate.svg` | a scale, its pointer on the zero mark: calibrate |
| `calibrating.svg` | the scale's pointer moving, circling arrows: calibrating |
| `calibrated.svg` | the pointer on zero and a green check: calibrated |
| `calibration-failed.svg` | the pointer off zero and a red X: calibration failed |
| `swerve-fl.svg` | a swerve chassis, the front left module lit |
| `swerve-fr.svg` | the front right module lit |
| `swerve-bl.svg` | the back left module lit |
| `swerve-br.svg` | the back right module lit |
| `swerve-aligned.svg` | all four wheels straight ahead: in position |
| `swerve-turning.svg` | the wheels turning to their angles |
| `swerve-locked.svg` | the wheels in an X with a padlock: locked in place |
| `swerve-module.svg` | one swerve module, its wheel turning on its steering axis |
| `swerve-zero.svg` | a module's wheel lined up on its zero mark: calibrating one wheel |
| `heading-locked.svg` | a compass with the heading arrow held, a closed padlock: heading locked |
| `heading-unlocked.svg` | the heading arrow turned free, an open padlock: heading unlocked |

They're examples to show the feature and a starting place for your own. They were drawn by hand
for raptaboard (Team 3200, Raptacon) and are dedicated to the public
domain under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/): copy, change and use
them for anything, without asking or crediting anyone.

## Adding more

Images from elsewhere go here (or in `~/.raptaboard/images/`) with a line in this table saying
where each came from and its license. Public domain (CC0, Unlicense) needs nothing more; a
Creative Commons license that asks for credit (CC BY) gets its attribution here:

| File | Source | License and credit |
| --- | --- | --- |

## Tabler Icons

[Tabler Icons](https://tabler.io/icons) by Paweł Kuna (MIT; the license is in `media/tabler/LICENSE`
and the About window) are built in too, about 5,700 outline icons and 1,400 filled ones, named
`tabler/arrow-up.svg` and `tabler/filled/arrow-up.svg` (no file in an images folder can have a `/`
in its name, so they never collide). They're kept compressed in `media/tabler/tabler-icons.zlib`,
made from the npm package by `python3 scripts/tabler_icons.py` (rerun it for a newer version;
`media/tabler/VERSION` says which is built in). They're drawn white, and a Label's "Icon tint"
colors them.
