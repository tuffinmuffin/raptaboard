# Stream Deck support: spec

raptaboard drives an Elgato Stream Deck directly over USB, without Elgato's software. Deck tabs lay
widgets out on the deck's keys. Keys show NetworkTables values with color and icons, and pressing a
key writes values back. Status: v1 and v1.1 built (2026-12-20) on the `streamdeck-support` branch
and merged into `main` 2026-12-21 (#140), see Progress and Phases; the user's guide is the book's
Stream Deck chapter (`book/src/guide/stream-deck.md`).

## Decisions

| Decision | Choice | Date |
| --- | --- | --- |
| How we talk to the deck | `elgato-streamdeck` crate (MPL-2.0, hidapi): the driver behind OpenDeck. Elgato publishes the HID protocol | 2026-12-12 |
| Elgato SDK plugin | rejected: TypeScript/Node, Windows and macOS only, and its configuration lives in Elgato's app, not the layout | 2026-12-12 |
| Models in v1 | Original/V2/Mk2 (5×3), Mini (3×2), XL (8×4), Neo (4×2 keys only). Plus (knobs, touch strip) and Pedal deferred: no hardware to test on | 2026-12-13 |
| Number of decks | one physical deck. A layout can hold many Deck tabs, and one is active at a time | 2026-12-13 |
| Pages | none. Deck tabs take their place ("switch deck tab" action) | 2026-12-13 |
| Robot can change the active Deck tab | yes, through an NT topic, with an operator lock | 2026-12-13 |
| Built-in icons | grow the hand-drawn CC0 set in its current style. General icons come from a free, permissive pack. No paid pack: their licenses forbid redistribution | 2026-12-13 |
| Test hardware | Stream Deck MK.2 (USB 0fd9:0080, 15 keys at 72×72, JPEG) | 2026-12-13 |

## Prior art

| Project | What it does | Lesson |
| --- | --- | --- |
| [Tinkerneering, 2023](https://www.tinkerneering.com/2023/10/27/frc-steamdeck.html) | scoring-grid node picker written to NT. Key types: push/toggle, radio, boolean light, text/value, dial/bar, enum → image/color/text, +/- step | the Python prototype was noticeably laggy. Elgato plugins were "finnicky" and the author gave up on them |
| [StreamDeck2027 (3476)](https://github.com/karlolson5/StreamDeck2027) | XL, NT4, robot or sim target | a simulated deck window stands in for the hardware. One deck only |
| [streamdeckcontroller](https://github.com/dylanrattai/streamdeckcontroller) | each key in a grid writes a target position | target-picker grids are the most common use |
| [FRC-Deck](https://github.com/Snarr/FRC-Deck) | Elgato SDK plugin over WebSockets | the route we rejected |

Common uses: picking a target or position, mode toggles (field/robot relative, auto/manual), value
steppers (drive sensitivity), status lights, and enum values shown as image or color.

## Requirements

### A. Deck tabs

- **A1** A new tab kind, **Deck tab**. Its grid is the key grid of a deck model chosen in the tab's
  settings (default: the connected deck's model, else 5×3). Changing the model keeps the widgets
  that still fit and flags the rest. Built so far (2a): right-clicking the tab bar's "+" offers
  "New Deck tab ▸" with the models; a Deck tab's right-click menu has "Deck model ▸"; Deck tabs are
  marked ⊞ in the tab bar. Their grid is the keys, outlined, and a **parking area** two keys wide past
  them to the right and below, shaded. A widget dragged or dropped into the parking area is
  **parked**: dimmed and labelled "Parked: not on the deck", never shown on the deck or pressed, and
  its topics aren't subscribed for the deck. That keeps widgets for later while setting up or
  reconfiguring a deck. Drags stop at the parking area's edge (`deck::model::keep_on_deck` puts back
  anything an edit leaves past it); widgets added without a place (Add to grid, Duplicate) go on a
  free key. A widget left past the parking area by a model change stays where it was, marked the
  same, until it's dragged back.
- **A2** Widgets are placed, moved and resized as on other tabs, snapped to whole keys. A widget
  may cover several keys (a 2×2 gauge). Its picture is drawn once at the combined size and cut up
  into key images. The gaps between keys are not drawn, so the picture reads straight across them.
- **A3** **Active Deck tab:** the top bar has a `Deck: [tab ▾]` dropdown, shown when the layout has
  a Deck tab or a deck is connected. It chooses which Deck tab the hardware shows. Any tab can be
  viewed on screen while another one is active on the deck.
- **A4** **Robot selection:** raptaboard publishes the active Deck tab's name on a string topic
  (default `/raptaboard/Deck/SelectedTab`, which can be changed in layout settings).
  - Writing a tab name or its index (0-based, counting only Deck tabs) selects that tab. The
    dropdown and a "switch deck tab" key write the topic too. The latest write wins.
  - An unknown name or index changes nothing, and the dropdown shows a warning naming the value.
  - A **Follow robot** checkbox beside the dropdown, on by default, can be turned off to lock the
    choice during a match. Then the topic only reports the operator's choice.
  - The robot-side code is a single `publish` or `set` of a string. Document it in the book with a
    WPILib Java/C++/Python example.
  - Normal tabs have the same mechanism on Elastic's `/Elastic/SelectedTab` (`docs/spec.md`
    "ElasticLib hooks").
- **A5** Deck tabs are stored in the layout file with the other tabs, marked by a `"deck"` object
  holding the model: `{"name": "Driver deck", "deck": {"model": "mk2"}, "grid_layout": …}` (models:
  `mk2` 5×3, `mini` 3×2, `xl` 8×4, `neo` 4×2; an unknown one opens as `mk2`). Elastic ignores the
  object and opens the tab as a normal one. Keys use the same container records as other widgets,
  placed on the key grid, one grid cell a key.
- **A6** **On-screen deck:** a Deck tab is drawn as the deck, with a dark body and rounded keys in
  the hardware's arrangement. It works with no hardware attached: clicking a key presses it (mouse
  down and up map to key down and up, so momentary keys work). It doubles as the editor and as a
  simulated deck for sim testing. It must look the same as the hardware.
  - Done in 2e: the keys area is black, as the deck's body and key faces are, and the tab's widgets
    use the keys' look (`deck::keys::key_visuals`, egui's dark visuals on black), so they look on
    screen as they will on the deck, light themes included. The parking area keeps the app's
    background, so parked widgets still stand apart.
  - Done in 2e: locked, the mouse going down on a key presses it and coming up anywhere lets it go
    (a held key is shaded), with or without a deck plugged in, on whichever Deck tab is open. The
    widgets' own input is left out there (a Toggle Button's click would toggle twice). Unlocked,
    clicks edit as on other tabs.
  - A "Switch deck tab" key clicked on the screen opens its Deck tab in the window too (and on the
    deck, as a press there does), so the screen behaves as the deck does (asked for 2026-12-14).
- **A7** Later (out of scope): several physical decks, each pointed at a Deck tab by serial number,
  with one dropdown per deck.

### B. What keys show

- **B1** Any widget can sit on a Deck tab: built in or from a plugin. Section "Rendering" covers how.
- **B2** New widgets made for keys (72–96 px), usable on normal tabs too:
  - **Key Label:** fixed text, optional icon, bound to no topic (none to pick, never "no data").
    Asked for 2026-12-14, for Radio keys' faces: "Low", "Mid", "High" are all an arm level key
    needs. A Text Display shows the topic's value, the same number on every key of the group, and
    an Enum widget's name changes as the value moves, so neither labels a choice. Useful on normal
    tabs too, as a heading or note. The Radio wizard (C8) makes its keys with it.
    Built 2026-12-15 as the **Label** widget (`widgets/builtin/label.rs`, saved as `"Label"`): its
    text is its title, drawn as large as fits (`fit_text`, on unless set off) or at the text
    style's size, on the card or a `background_color`, with black or white ink to suit. No icon
    yet (E). Right-click an empty key (or any empty grid cell) → "New Label" places one and opens
    its settings to type the text; the settings hide the topic, value and period rows
    (`WidgetType::bound`).
  - **Key Value:** title plus a large value with a format (decimals, unit, a map from value to text).
  - **Icon by value:** maps a value (boolean, enum string, number range) to an icon and a tint.
  - **State light:** a filled key whose color follows rules (D1).
- **B3** A key is redrawn and sent only when its picture changes. All keys share a limit of
  30 frames a second (to be checked by measurement, see "Spike"). Static keys cost nothing.
- **B4** A key whose topic hasn't been published shows the widget's own "no data" state, the same
  as on a normal tab.
- **B5** **Title placement** (asked for 2026-12-13, after seeing one-key widgets on a real deck): a
  common widget setting, so normal tabs get it too, for where the card's title goes.
  - **Top bar:** the default, as now.
  - **Inside, top** or **inside, bottom:** small text over the widget's body, which then gets the
    whole card.
  - **Hidden:** no title at all, for a key whose picture says what it is.
  - It's saved as a widget setting (a key in spec.md's table), and Elastic ignores it.
  - Checked on the deck at 72 px with the sample layout's one-key widgets (3D Pose, Gyro, Battery,
    Enum Toggle).
  - Done 2026-12-13: `title_place` (`widgets/shared/card.rs`), "Title place" in every widget's settings.
    While the layout is unlocked a card keeps its top bar, so it can still be dragged by it; the
    chosen place shows once locked, and always on the keys.
  - Titles up to 48 pt inside the card (the bar stays at most 20 pt), as 20 pt reads small on a key.
    "Preview" in the settings dialog draws the grid as the keys (or the locked layout) show it while the dialog is
    open (titles in their place, no resize handles or pins), to see a change without locking. It
    starts on for Deck tabs (their keys show the locked look) and off for others.
  - One shared setting, no per-widget code: the card draws the title, and the deck draws widgets with
    the same `show`. A widget that wants a different picture on a key gets an optional
    `WidgetType` hook (drawing for a key, the normal `show` by default), added with the first widget
    that needs it (B2's key widgets, C7's enums).
- **B6** Later (asked for 2026-12-13): a **splash on the deck**. raptaboard's logo, or a short
  animation across all the keys, shown when the deck is found, before the Deck tab is drawn on it
  (while the window starts, the layout loads and the first values arrive). It can also be picked
  as the deck's tab (A3's choice), to show it at any time.
  - Drawn by the deck code from the icon (`media/icon/`), not from a layout, so it needs no
    widgets. Sized for each model's key grid.
  - Short (about a second) and never in the way: a press, or the Deck tab being ready, ends it.
  - Built 2026-12-20, as the user asked: raptaboard's icon, its gear turning (the raptor still)
    and popping up, for 2 s each time a deck is found; then a circle growing from the middle
    dissolves it into the Deck tab (0.5 s). A press during it ends it at once and does nothing
    else. With no Deck tab picked the splash stays (still). Not yet pickable as the deck's tab.
    While NetworkTables is disconnected, a red circle with an X across the whole deck fades in and
    gently in and out over the dimmed keys (it replaced C5's "no robot" mark on each key).
- **B7** (asked for 2026-12-14; done in 2d): **which tab is on the deck, at a glance**. Deck tabs'
  mark in the tab bar (⊞) is green on the one the deck is showing (A3's choice) and plain on the
  others, so the driver sees which tab is on the keys without opening the `Deck:` dropdown. No mark
  on normal tabs. Its hover text adds "On the Stream Deck". Green whether or not a deck is plugged
  in: it's the tab chosen for the deck.

### C. Press actions

- **C1** A widget on a Deck tab can have one press action, set in its settings dialog. The action
  can write to the widget's own topic or to **any other topic**, chosen from the tree or typed in.
- **C2** Action kinds:

  | Action | On press | Notes |
  | --- | --- | --- |
  | Toggle | write `!current` | boolean |
  | Set | write a fixed value | any type, including string |
  | Cycle | write the value after the current one in a list | e.g. sensitivity `[1, 0.5, 0.25]`. If the current value isn't in the list, write the first. Wraps, or ping-pongs if set to. Doubles compare within 1e-9 relative |
  | Step | write `current ± step`, clamped to min..max | number |
  | Momentary | write `true` on key down and `false` on key up | "hold to intake" |
  | Radio | write this key's value to a topic shared by its group | the key lights when the topic equals its value. For target grids |
  | Switch deck tab | make a named Deck tab active | writes the A4 topic |

- **C3** Values are written with the topic's NT type. If the topic doesn't exist, it's published
  with the type set in the action (`NtConnection::write_or_publish`).
- **C4** **Keys show what the robot reports.** After a press, the key keeps showing the NT value
  until the robot's value changes. If the written value doesn't come back within 500 ms (a robot
  that overwrites it, or a topic another client publishes), the key flashes a thin outline once so
  the operator knows the press didn't take.
  - As built (2d): the server never sends a client's own write back, and nt4 shows it locally at
    once, so "came back" can't be seen directly. Instead, 500 ms after the press the topic must
    still hold what the key wrote; if robot code or another client replaced it by then, the key
    flashes an amber outline for 0.4 s, on the deck and on screen. A later press to the same
    topic replaces the check; a momentary key's release isn't checked (its press was); checks
    waiting when the connection drops are dropped (C5).
- **C5** **Dropped connection:**
  - While NT is disconnected, every key on the deck is dimmed, with a red circle and X across the
    whole deck fading in and out (the user, 2026-12-20, replacing a small "no robot" mark on each
    key: B6's `deck::splash::disconnected`), and presses are ignored and never queued.
  - When the connection drops, writes the robot hasn't confirmed yet are thrown away, never
    replayed. After reconnecting, each key shows the robot's value as it now is.
  - **Momentary:** after reconnecting, if the key is no longer held and the robot still reports
    `true`, raptaboard writes `false` once. If the value is anything else (a reboot, robot code
    reset it), raptaboard leaves it alone.
  - Check whether nt4-rs keeps unsent writes across a reconnect. If it does, clear them when the
    connection drops.
- **C6** Done: a separate long-press action (held > 500 ms). Built 2026-12-20 (see Progress).
  Decided with the user: the long press happens once the key has been held its hold time, while
  still down; the hold time is per key (500 ms unless set); a ring fills round the key while it's
  held. A key with a long press does its press when let go sooner; keys without one still act on
  the way down. A momentary key has no long press (holding is its press).
- **C7** Done (asked for 2026-12-13; enums are a common thing to control): **enum widgets as
  outputs on keys.**
  - **Cycle its values:** Enum Toggle and Enum Dropdown keys get a press action that steps through
    the enum's own names, from wherever the widget gets them (`enum_source`: its list, a string[]
    topic, or a chooser's options). It follows the robot's list as it changes, with no values
    copied into the action. A "Fill from the enum" button can also copy them into a plain Cycle,
    to be trimmed or reordered.
  - **Picking among several values**, beyond one key stepping forward. Ideas to try on the deck:
    - long-press (C6) steps backward;
    - a widget covering several keys gives each key one value to pick directly, lit when it's
      the current one (Radio, C2, made from the enum's names);
    - the key shows the next value small under the current one, so a press is predictable.
  - Enum Toggle is the first widget to get a default press action this way, as Toggle Button and
    Toggle Switch toggle by default.
  - Built 2026-12-20 (see Progress). Decided with the user: both Enum Toggle and Enum Dropdown keys
    step to the next name by default; picking among several is the Radio wizard filled from the
    enum (a key menu item) and "Fill from the enum" for a plain Cycle; no backward step on a
    long-press, and no next name shown on the key, for now.
- **C8** Later (asked for 2026-12-14, after building one by hand): a **Radio wizard**. Making a
  Radio group now means one widget per key, each set up the same way in its settings with only the
  value and title changed: hard to get right. The wizard asks once for:
  - the topic (picked from the tree or typed) and its type, if raptaboard is to publish it;
  - the choices, each a value and its label (typed, or filled from an enum's names or a chooser's
    options);
  - where the keys go: a row or column from the key clicked, on free keys.
  It then makes one Key Label (B2) per choice, each with its Radio action. Started from a Deck
  tab's right-click menu on a key ("New radio group…") or from the tree's menu on a topic. Editing
  the group again (adding a choice, renaming one) could open the wizard on the keys it made.
  Built 2026-12-17 (see Progress): from a Deck tab key's menu and the tree's menu on a topic, the
  choices filled from an enum's names or a chooser's options.
  Planned (decided with the user 2026-12-18), in this order:
  1. Groups on keys (done 2026-12-18, see Progress): a Group on a Deck tab has a key for each inner
     cell, so its widgets are drawn and pressed on their own keys; the group shows on screen as
     an outline joining its keys, never on the deck (no title there: no clean way to show one).
  2. The wizard puts the keys it makes in a Group (on unless unticked), so they move as one (done
     2026-12-18, see Progress).
  3. A radio group's **tint**: a color for all the keys writing one topic, a low-cost cue that they
     belong together. Saved once per topic on the Deck tab (so a group can't have two tints),
     shown and changed in each key's Radio settings, with an opt-out per key. Loose keys and keys
     in a Group alike; the lit key keeps its green frame over it (done 2026-12-18, see Progress).
  4. Editing a group again: "Edit radio group…" on a Group of Radio keys, or on any Radio key,
     opens the wizard on its choices; saving replaces the keys in one undo step (done 2026-12-18,
     see Progress).

### D. Colored borders (conditional style)

- **D1** A widget can have a **border rule list**: rules checked in order, each a condition and a
  color. The first one that matches wins, and there's a default color (none = no border).
  Conditions: `true`, `false`, `== value`, `!= value`, number in `[a, b)`, string equals.
- **D2** The rules read **the widget's own value** or **any other topic** (picked in the rule
  editor). Example: the sensitivity key's border is green at 1, yellow at 0.5, and red whenever
  `/Drive/FieldRelative` is false.
- **D3** Border width is in key pixels (default 6 at 72 px, scaled for other models). A rule may
  blink (2 Hz) to get attention.
- **D4** The rule list is part of the common widget settings, so normal tabs get it too. The same
  engine later drives background color and icon tint (B2 already uses it).
- Built 2026-12-18 (see Progress). Decided with the user: Radio keys keep their lit frame and get
  rules too, the lit frame (the selection) outside and the rule's border inside it, tried first
  the other way round and swapped at the user's request (an option later if wanted); "color by value" stays apart
  (it colors a value or background, not the border). Uses: a key turning a subsystem on, outlined
  green once the subsystem says it's on; a position key outlined when the PID reports it's there.
- D4's background and tint rules built 2026-12-20 (see Progress).

### E. Icon library

- **E1** The hand-drawn CC0 set (`images/`) grows in the same style with about 20 FRC icons:
  intake, shooter, arm, elevator, climber, wrist; game piece in, game piece out; vision locked,
  vision lost; field relative, robot relative; auto, manual; speed 1/2/3; red alliance, blue
  alliance; and a "no robot" mark.
- Built 2026-12-19 (see Progress): the 19 above (auto was there), and the Label's `icon`.
- **E2** General icons: bundle [Tabler Icons](https://tabler.io/icons) (MIT, about 5,900 SVG). Its
  even stroke reads well at 72 px. Bundle the whole pack or a curated subset, depending on binary
  size (check against 0.6.0's size work). Record its source and license in `images/README.md`
  and the credits screen.
- **E3** Icon picker: search by name, preview, tint. (Preview and search built 2026-12-20 with E1:
  the picker is a grid of pictures with a "Filter pictures" box; tint still to do.) SVGs are tinted by replacing `currentColor`
  (Tabler icons use it).
- **E4** Built-in names stay stable (layouts save file names). Pack icons are namespaced, for
  example `tabler/arrow-up.svg`, so they can't collide with user images.
- E2–E4 built 2026-12-20 (see Progress). Decided with the user: all of Tabler built in, outline
  and filled (about +0.5 MB); a fixed tint per icon now, rules changing the tint and background
  (D4) next.

### F. Device handling

- **F1** A deck thread owns the USB device. The UI thread sends it key images (already encoded)
  and receives key-down and key-up events. The USB work stays off the egui frame.
- **F2** Plugging in and unplugging: the deck is picked up within 2 s of being connected, and
  losing it is shown in the top bar. raptaboard must never crash or stall when the deck goes away
  (unplug it during a press to test).
- **F3** Elgato's Stream Deck app and raptaboard must not drive the deck at the same time. On
  Windows both can open it (see Spike results), so look for Elgato's process rather than waiting
  for opening to fail. While it runs, leave the deck alone and tell the user to quit Elgato's app.
- **F4** Linux: ship a udev rule (`40-streamdeck.rules`, vendor 0fd9) in `install.sh`. Windows and
  macOS need no driver. macOS might ask for Input Monitoring permission: check on the test
  machine.
- **F5** Deck brightness in settings. On exit, the splash's last picture stays on the deck (the user,
  2026-12-22): a deck keeps what it was last sent, and icons left there look live. `Deck::set_goodbye`,
  sent when the `Deck` is dropped, and on Ctrl+C, `kill` or a shutdown (`quit.rs`, `Deck::stopper`),
  which end the program without dropping it.
- **F6** Debug: `raptaboard-cli deck` lists connected decks (model, serial number, firmware).
- Built 2026-12-19 (see Progress), F4–F6. Checked 2026-12-20: `raptaboard-cli deck` on the test Mac
  with the MK.2 (with raptaboard closed and running), and the udev rule on Ubuntu 26.04 (Parallels,
  the deck passed through; see Progress). Still open: whether macOS ever asks for Input Monitoring
  (it hasn't on the test Mac so far).

### G. Doom on the deck (Easter egg)

- **G1** General feature: **a tab plugin can be shown on the deck.** Its picture (shapes, or
  `pixels` frames) is drawn at the deck's full size and cut into keys, the same way as a
  multi-key widget (A2).
  - 5×3 at 72 px gives 360×216, close to Doom's 320×200.
  - The XL gives 768×384.
- **G2** Input comes from the keyboard and mouse, as it does now. A deck key reaches the plugin as
  `key-down` and `key-up` with a name of its own, "Deck 5x3 key 7" (the deck's size, and the key
  counted from the top left), whether or not the plugin has the keyboard, so a plugin can lay out
  controls for each deck. (Changed 2026-12-22 from pointer presses at the key's center, which a
  game can't tell from the mouse's buttons. A table in plugin.toml was considered too: older
  raptaboards refuse a manifest with a key they don't know, so it would have broken the pack for
  them.)
- **G3** An empty Deck tab named "Doom" becomes the game, as an ordinary tab does (the user,
  2026-12-22, in place of a key sequence on the deck). Without the pack it stays a plain Deck
  tab, with no hint.
- **G4** A frame rate of 10–20 fps is fine. Measure what the MK.2 allows with all 15 keys changing
  every frame.
- G1 and G2 built 2026-12-22 for any tab plugin: `DashboardApp::plugin_picture` (`ui/deck_out.rs`)
  and `KeyRenderer::draw_plugin` (`deck/keys.rs`). The deck and the window show one running plugin.
  While the window shows its tab, the deck shows the same pictures scaled down; otherwise the deck
  asks for them at its own size. On screen, a Deck tab's plugin area has the deck's shape, so what
  it draws lines up with the keys. No disconnected sign over it. Doom's deck controls are in raptaboard-doom.
- Tried by the user on a real deck 2026-12-22: it works. The controls are hard to follow with
  nothing on the keys saying what they do; a tinted overlay with icons was considered and left out, as
  not worth it for an Easter egg.
- **G5** A plugin **widget** on a Deck tab gets its keys' presses too (the user, 2026-12-22),
  counted from the widget's own top left: one two keys by two gets 0,0 to 1,1 ("Deck 2x2 key 0" to
  "key 3") wherever it is, and one on a single key only 0,0. Built 2026-12-22:
  - The press action `Kind::Plugin` ("Send to the plugin") is a plugin widget's default; another
    action takes its place. With a long press (C6) set, a shorter press is sent as down and up at once.
    Ignored with no robot, as other widgets' keys; a tab plugin's always go.
  - A plugin knows its keys from the setting `deck_keys` ("2x2"), which raptaboard keeps right
    (`deck::model::tell_plugins_their_keys`, before undo looks for edits) and takes off elsewhere.
    The SDK's `deck_keys()` and `DeckKey::area` are for drawing a label on each.
  - Its picture is the whole of its keys, with no title bar once locked (`card::title_place`), so each
    key's part of the picture is that key. "Inside" titles are drawn over it.
  - One copy of the plugin runs for the window and the deck (`plugins::share_workers`). While the
    window shows the Deck tab the deck shows its pictures, scaled; otherwise the deck asks for them
    and carries out what the plugin asks (publishing, sounds).
  - The example is `plugins/deck-picker`, and the guide the book's `plugins/stream-deck.md`.

## Rendering

The open question is how widgets get from egui to key images. The two ways:

1. **Offscreen egui (preferred):** run an egui pass for the active Deck tab at the deck's pixel
   size, using the same widget `show` code as on screen, then rasterize the result and cut it into
   key images.
   - Rasterize with **wgpu**: render to a texture and read it back, the way `egui_kittest` makes
     the book's screenshots (already a dev dependency), or
   - on the **CPU**: draw egui's triangle meshes with tiny-skia (resvg brings it in already).
   - This gives B1 and plugin widgets with no code per widget, and the on-screen deck (A6) is the
     same picture. Plugins get custom keys for free, since their shapes already go through
     `draw::shapes`.
2. **Separate key renderers** with resvg and tiny-skia. Simpler for B2's fixed widgets, but every
   other widget would need its own key version, and plugins get nothing.

Picked in the spike: the CPU route (see Results). Keys are encoded to JPEG (or BMP for the Mini) on the deck thread.

## Spike (first, before building the rest)

On the MK.2:

1. Open the deck, read key events, and send a solid color to one key. Time from press to an NT
   write echoing back on a local sim server.
2. The time to send one key and all 15 keys (a full frame, for B3 and G4).
3. Offscreen egui: one Boolean Box drawn at 72×72 on a key, by both rasterizing routes. Compare
   cost and how well text reads.
4. Check hot-plug and Elgato-app detection on macOS. Check Windows in the Windows 11 VM via USB
   passthrough.

Write the numbers here, then choose the renderer.

### Results so far (2026-12-13, macOS, Stream Deck MK.2 firmware 1.02.000)

Measured with `cargo run -p raptaboard-deck --release --example probe` (`crates/deck/examples/probe.rs`):

| What | Plain color | Busy picture (checker + gradient) |
| --- | --- | --- |
| JPEG encode, one 72 px key | 0.03 ms, 772 bytes | 0.17 ms, 4.1 KB |
| One key, encode + send | 0.4 ms | 3.6 ms |
| All 15 keys, encode + send | 22.8 ms = 44 frames/s | 28.9 ms = 35 frames/s |

- Steps 1 and 2 are done. A full frame runs above B3's 30 frames/s limit, and Doom (G4) can
  get about 35 frames/s.
- Presses: key down and key up both arrive. Several keys held at once each report on their own.
  Reports come every 10 ms, so a press waits at most 10 ms before raptaboard sees it. Changing a
  key's picture after a press took 0.4–0.8 ms.
- Keys count from 0 at the top left, along each row. The MK.2's pictures are mirrored on both
  axes, which the crate handles.
- Nothing extra was needed on macOS: no driver and no permission prompt, with Elgato's app not
  running.
- Step 3 (offscreen egui), measured with `cargo run -p raptaboard --release --example deck_render`
  (`crates/app/examples/deck_render.rs`):
  - The test deck has 11 real widgets drawn with their own `draw` code on a 360×216 px deck:
    Boolean Boxes, Text Displays, Match Time, a Number Bar, a 2-key Voltage View and a 2×2 Radial
    Gauge. Values change every frame.
  - It uses an egui `Context` of its own, apart from the window's.

  | Per frame | Time |
  | --- | --- |
  | egui frame (widgets draw) | 0.03 ms |
  | tessellate | 0.02 ms |
  | CPU raster (`deck/raster.rs`, ours, about 200 lines) | 2.6 ms |
  | GPU render + read back (wgpu, as egui_kittest does) | 1.0 ms |

  - The two pictures match: an average difference of 0.13 per channel (out of 255), and a
    largest difference of 100 at a few edge pixels.
  - Sending only the keys that changed, the real deck ran at 118 frames/s, about 5 keys a frame.
    Widgets made for 128 px cells are readable at 72 px, including the card titles.
- **Renderer chosen: the CPU route (2026-12-13).**
  - It can run on the deck thread, so the UI thread never waits for the GPU to hand back pixels.
  - It needs no GPU, so deck rendering is tested in CI.
  - It works the same where the GPU is software, as in VMs.
  - At 30 frames/s, 2.6 ms is under 8% of one core, and less when few keys change.
  - The deck gets its own egui `Context` (its own font atlas), kept in step with the window's
    fonts and theme.
- Widgets that span keys are cut at the gaps between keys, so the picture skips the bezel. That
  looks fine for a gauge. A future option could leave the gaps out.
- Step 1 (a press reaching NT), measured with `cargo run -p raptaboard --release --example
  deck_press` (`crates/app/examples/deck_press.rs`):
  - Each key writes its own topic through the dashboard's `NtConnection::write`. An in-process
    NT server stands in for the robot and logs every value it gets, in order. `--auto` writes
    press-and-release pairs held 1–50 ms, with no deck.
  - **Found a bug, and fixed it for every widget.** `write` published with nt4's defaults:
    - values were sent only on the 0.1 s period, so presses took about 100 ms;
    - only the newest value each period was sent, so a quick press and release could be lost;
    - with `--auto`, only 61 of 240 values arrived.

    Now each publisher sends every value (`send_all`), and `write` flushes at once.
    `nt::tests::quick_writes_all_reach_the_server_at_once` keeps it that way.
  - After the fix: `--auto` delivered 240 of 240, averaging 0.9 ms, slowest 5.8 ms (nt4's 5 ms
    minimum gap between sends). On the real deck, 309 of 309 presses and releases arrived in
    order: 1.5 ms average, 7.5 ms slowest, with several keys held at once.
  - Press to robot, all told: up to 10 ms for the deck's report, about 2 ms to the server, and up
    to one robot loop (20 ms) before robot code reads it.
  - nt4 skips writing a value equal to the topic's current one (`keep_duplicates` off). That's
    right for one key on its own topic, but keys sharing one topic must not count on each press
    arriving. Radio groups (C2) are fine, since each key writes a different value.
- Step 4, unplugging on macOS, measured with `cargo run -p raptaboard-deck --release --example
  watch` (`crates/deck/examples/watch.rs`):
  - Unplugging shows up at once as a read error (`hid_read_timeout: error waiting for more
    data`). The watch also checks USB's device list each second, in case a platform doesn't
    report an error.
  - Plugging back in: found on the next look (every 0.5 s), opened in about 11 ms, and every key
    lit in about 7 ms. Keys work straight after.
  - Over two unplug and replug cycles, nothing crashed or stalled.
  - F2 holds: the deck thread looks twice a second while no deck is open, and treats a read
    error as unplugged.
- Step 4 on Windows (2026-12-13, the Windows 11 ARM64 VM, with the deck passed through by
  Parallels):
  - The crate builds natively on ARM64 Windows with Visual Studio 2022 in 13 s. No driver was
    needed.
  - All 15 plain keys: 21.7 ms (46 frames/s), the same as on the Mac. All 15 busy keys:
    99–104 ms (10 frames/s), 3.5 times the Mac's, and one busy key 6.5 ms. That's most likely
    the VM's USB passthrough. Check on a real Windows PC before trusting it; Doom (G4) cares.
  - Unplugging is a read error at once (`GetOverlappedResult: (0x0000048F) The device is not
    connected.`). Replugging: found within 0.5 s, opened in 29 ms, lit in 21 ms, and keys work.
- **Elgato's app (Stream Deck 8.0, installed with winget) does not lock the deck on Windows.**
  - With `StreamDeck.exe` running, the probe opened the deck and drew on it with no error,
    because Windows lets several programs open the same HID device. Both programs then draw on
    the keys, and both probably get the presses, so an operator's press could also fire
    Elgato's actions.
  - So F3 can't rely on opening failing. Instead, raptaboard checks for Elgato's process when it
    opens the deck and every few seconds after (`StreamDeck.exe` on Windows, `Stream Deck` on
    macOS). If it's running, raptaboard leaves the deck alone and shows "Quit Elgato's Stream
    Deck app to use the deck here".
  - The installer adds a `streamdeck-mcp` process and probably starts the app with Windows.
  - On macOS hidapi opens devices exclusively by default, so there opening would probably fail
    instead. Not checked: Elgato's app isn't installed on the Mac.
  - The app was left installed in the VM (quit), for testing F3 later.
- `StreamDeck` is not `Sync`: a single thread must own it (F1).
- `hidapi` needs `libudev-dev` to build on Linux: in CI, and in `release.yml` since the app
  depends on `raptaboard-deck` (2b).

## Progress

- **Deck thread (F1–F3, F5), done 2026-12-13:** `crates/deck/src/thread.rs`.
  - Behind traits, so its tests use a fake deck: plugging in, unplugging by read error and by USB's
    list, a picture asked for before a deck appears, sending only changed keys, presses in order,
    failures while sending, brightness, Elgato's app starting, quitting and already running,
    clearing on stop.
  - Coverage: `lib.rs` 100%, `thread.rs` 97%. `hid.rs`, the real USB, is only partly covered in
    CI (opening USB and scanning); the rest needs a deck, through an ignored test and the examples.
  - F6 (`raptaboard-cli deck`): done 2026-12-19, see Device handling.
- **Deck tabs (A1, A2, A5), done 2026-12-13:** `crates/app/src/deck/model.rs`, the tab bar's menus
  and the grid view (A1 above has what's built, the parking area included).
  - Tests: the models, clamping and `keep_on_deck`, the tab actions, the layout format, and UI tests
    for the menus, a model change, parking and a tree drop.
  - Coverage: `model.rs` 99.7%, `tabs.rs` 98.9%, `grid_view.rs` 95%.
- **Keys on the deck (B1, B3, F1–F3), done 2026-12-13 (2b):** `deck/keys.rs` (`KeyRenderer`: a
  Deck tab drawn on an egui context of its own, one grid cell a key, scaled to the keys' pixels,
  rasterized on the CPU, black behind) and `ui/deck_out.rs` (the deck thread started with the
  window; the active Deck tab, the layout's first until A3's choice, drawn at most 30 times a
  second and sent only when its picture changed; its widgets' topics subscribed and graphs
  recorded while another tab is open; Elgato's app running said in the status line).
  - Tried on a real MK.2 on macOS with the sim (2026-12-13, by the user): "Deck: driver" draws
    correctly on the keys.
  - Parked widgets, and widgets past a smaller deck's keys, aren't drawn or subscribed.
  - Widgets' tones and other effects on the deck are dropped (the screen's copies make them).
  - The pretend deck moved to `raptaboard-deck`'s `fake` module (feature `fake`) for the app's
    tests: `ui/tests/deck_keys.rs` runs the window with it plugged in.
  - Coverage: `deck/keys.rs` 92%, `ui/deck_out.rs` 83% (`start_deck` needs real USB).
  - Not yet: presses (C), the top bar's choice (A3, A4), the on-screen deck (A6), brightness in
    settings (F5), the udev rule (F4) and `raptaboard-cli deck` (F6). Found on the hardware: the deck
    stopped while the window was hidden (it was drawn from the window's frame); fixed in C part 1.
  - Sample Deck tabs for manual testing are in `layouts/robot2027_sim.json` ("Deck: driver",
    "Deck: XL gauges", "Deck: mini"; see `docs/code-map.md`).

- **Key presses (C1–C3, C5), done 2026-12-13:** `deck/action.rs` (`KeyAction`: Toggle, Set, Cycle
  with wrap or ping-pong, Step and Momentary, on the widget's own topic or another, saved as
  `deck_action`), presses in `ui/deck_out.rs`, and the "Deck key" rows of a Deck tab widget's
  settings (`ui/deck_settings.rs`).
  - A Toggle Switch or Toggle Button with no action toggles its topic; "Nothing" turns that off.
  - A topic that doesn't exist is published only if the action names a type (C3); otherwise the
    status line says why and the alert tone plays.
  - The topics keys write are subscribed every 20 ms, so a quick second press reads the first's
    value.
  - C5: with no connection every key is dimmed under the deck's circle-and-X sign, and presses are ignored,
    never queued. After reconnecting, a momentary topic left `true` whose key isn't held is set
    `false` once its value arrives, only if it's still `true`. A momentary key held when the deck
    is unplugged is let go. Presses while disconnected never reach nt4 (`NtConnection::write`
    refuses them); whether nt4 replays a write queued at the moment the link drops is still to
    check.
  - The deck works with the window hidden (minimized or behind others): its presses, values and
    pictures run from eframe's `App::logic` (`DashboardApp::deck_tick`), which runs before each frame
    and, with the window hidden, whenever a repaint is asked for: the deck thread asks on each
    press, and the deck at least every `deck_refresh_ms` while connected (a setting, 250 ms by
    default, 33 to 1000; ⚙ Settings → Stream Deck → "Refresh at least every"). Hidden, `deck_tick` records the
    deck's graphs too.
  - Not yet: Radio and Switch deck tab (C2, with A3/A4), the missed-press outline (C4), clicking
    keys on the on-screen deck (A6), and lists' and groups' children on keys (presses act on single
    widgets).
- **Active Deck tab and robot selection (A3, A4, C2's Switch deck tab), done 2026-12-13 (2c):**
  `deck/choice.rs` (the rules: `DeckChoice`, kept in the layout's top-level `"stream_deck"` object,
  `{"active_tab", "topic", "follow_robot"}`, each left out at its default; changed as a setting, so
  undo leaves it alone) and `ui/deck_select.rs` (the top bar's `Deck: [tab ▾]` and "Follow robot",
  the topic, ⚙ Settings → Stream Deck → "Deck tab topic").
  - The active Deck tab is kept by name; a renamed one stays active, a removed one falls back to
    the first Deck tab.
  - Changing it isn't an unsaved change (no • in the title, no "Save changes?" on closing): robot code
    and keys change it while driving. It's written whenever the file is saved, so the deck starts
    on it next time (fixed 2026-12-14; `DashboardApp::unsaved`).
  - Its name is published on the topic (a string, `/raptaboard/Deck/SelectedTab` by default) once
    connected and whenever it changes. A robot's write of a name or a number (Deck tabs counted
    from 0; text that's a whole number and no tab's name counts too) chooses the tab while "Follow
    robot" is on. Any write that isn't the name shown is answered with it, so the topic always ends
    up saying what the deck shows: an unknown value changes nothing and puts a ⚠ naming it beside
    the dropdown (cleared by the next good choice), and with "Follow robot" off every robot write
    is answered that way.
  - A robot that publishes the topic as a number gets no answer (the topic's type is the robot's);
    its writes still choose.
  - A robot write naming the tab already shown isn't answered (nothing to say). NetworkTables
    keeps the newest value by timestamp, each side stamping with its estimate of the server's clock,
    so a robot write within a few milliseconds of raptaboard's answer can be dropped as older: write
    when the choice changes, not twice in a row. (Found as a flaky test on CI, 2026-12-14.)
    raptaboard's answers are stamped just after the robot write they answer (`NtConnection::answer`,
    from the value's time on the client's clock), so a busy computer's lagging clock estimate can't
    make the server drop an answer as older (seen on macOS CI 2026-12-18: the topic was left on the
    robot's unknown name).
  - "Switch deck tab" keys (`{"kind": "switch_tab", "tab": "…"}`, picked from the layout's Deck
    tabs in the key's settings) work with no robot too, unlike other presses: they change nothing on
    the robot.
  - Sample layout: "→ Driver" on "Deck: mini" (and, from 2d, "→ Radio" and "→ Driver" on the same
    key of "Deck: driver" and "Deck: radio", so it flips between them).
  - Robot code (for the book): Java `NetworkTableInstance.getDefault().getStringTopic("/raptaboard/Deck/SelectedTab").publish().set("Deck: XL gauges");`,
    Python `ntcore.NetworkTableInstance.getDefault().getStringTopic("/raptaboard/Deck/SelectedTab").publish().set("Deck: XL gauges")`.
    Keep the publisher, rather than publishing again each time.
  - Tests: `deck::choice` (names, indexes, fallback, renames), `ui/tests/deck_keys.rs` (published,
    the robot choosing, unknown values, not following, the switch key with no robot) and
    `ui/tests/deck_tabs.rs` (the dropdown, Follow robot, renaming, the key's settings, the topic setting, the warning).
  - Coverage: `deck/choice.rs` 99%, `ui/deck_select.rs` 98%.
  - Not yet: Radio (C2), the missed-press outline (C4), A6's on-screen deck.
- **Radio keys, missed presses and the deck's tab marked (C2's Radio, C4, B7), done 2026-12-14
  (2d):** `deck/action.rs` (`Kind::Radio`, saved `{"kind": "radio", "value": …}`: a press writes
  its value, `KeyAction::lit` while the topic holds it), `deck/keys.rs` (`is_lit`, `draw_lit`: a
  green frame on the key; `draw_missed`: the amber outline, `KeyRenderer::missed`),
  `ui/deck_out.rs` (`Written`, `missed_writes`, `check_presses`: C4 as above), the screen's Deck tab
  drawing the same marks (`grid_view/deck.rs` `mark_deck_keys`; the open Deck tab's action topics are
  subscribed for it, so lit keys show with no deck), and the tab bar (`panels.rs`
  `deck_tab_label`).
  - A Radio group is simply the keys writing to the same topic: no group setting.
  - Sample layout (arranged by the user to match their MK.2): "Deck: radio": Low, Mid and High on
    `/DashTest/ArmLevel` (Labels from 2026-12-15, the action naming the topic; at first an Enum
    Toggle and Text Displays), its Enum Toggle, "Rejected
    Write Key" (a Set of 0 the sim overwrites at once: the outline), and "→ Driver" at the bottom
    right, the key "→ Radio" is on in "Deck: driver".
  - Tests: `deck::action` (Radio), `deck::keys` (lit and outlined pixels), `ui/deck_out.rs`
    (`missed_writes`), `ui/tests/deck_keys.rs` (Radio keys lit on the pretend deck, a press robot
    code puts back outlined then cleared, checks dropped with the connection) and
    `ui/tests/deck_tabs.rs` (the Radio setting, the green mark).
  - Not yet: A6's on-screen deck (black keys area, clicking keys), lists' and groups' children on
    keys.
- **On-screen deck (A6), done 2026-12-14 (2e):** `ui/grid_view/deck.rs` (`draw_keys` black,
  `screen_key_input`; the Deck tab drawn with `deck::keys::key_visuals`) and `ui/deck_out.rs`
  (`KeySource`: presses from the deck or the screen, held keys kept apart; `press_key` acts on the
  deck's tab or the open one).
  - Tests: `ui/tests/deck_tabs.rs` (a momentary key held and let go with the mouse, a Toggle
    Button's key toggling once, no presses unlocked; the keys area black in a light theme).
  - Not yet: lists' and groups' children on keys (presses act on single widgets; a Group's
    children are drawn on a layer of their own and keep the app's look). Groups' done 2026-12-18
    (see "Groups on keys").
- **Key Label (B2's first widget), done 2026-12-15:** `widgets/builtin/label.rs` (see B2), the
  grid's "New Label" menu item (`grid::add_label`), and `WidgetType::bound` (false for a widget
  bound to no topic: no topic, "Shows", value or period rows in its settings, nothing to drop on it).
  - Tests: `label` (no topic, hidden title unless placed), `deck::keys` (its text and background on
    a key with no topic), `ui/tests/deck_tabs.rs` (New Label on a key, its settings, the text
    typed), and `every_widget_layout` holds one.
  - Not yet: an icon (E), and the Radio wizard (C8) that makes Labels with Radio actions.
- **Radio wizard (C8), done 2026-12-17:** `deck/radio.rs` (the rules: `free_keys`, `off_deck`,
  `RadioGroup::widgets` and `problem`), `widgets/shared/choice_table.rs` (the choices table) and
  `ui/radio_wizard.rs` (the window). Right-click a key on a Deck tab (unlocked) → "New radio
  group…":
  - the topic (typed or picked) and the type to publish it as if nobody has;
  - how the keys go from the key clicked: along the row, down the column, or a block some keys
    wide (filled row by row), skipping taken keys;
  - the choices, a table of name and value with "+ Add choice" and a × per row (asked for
    2026-12-17: typed `name = value` lines weren't clear for students). A new row's value is filled
    in, its name on a string topic or one more than the row above, and kept in step until typed
    over.
  - A picture of the deck and its parking area shows where the keys land; clicking or dragging in
    it moves where they start, on the deck or in the parking area (asked for 2026-12-17). Keys that
    don't fit on the deck carry on the same way past its edge, to drag on later: rows below it
    along the row or for a block (which keeps its width), columns to its right down the column.
    The window says how many are off the deck; only running out of parking stops it. What's
    missing is said in place of "Make keys". Each key is a Label (B2) with its Radio action naming
    the topic. One undo step takes the group away.
  - Tests: `deck::radio` (free keys across, down, in a block and past the deck; the widgets made;
    the problems), `choice_table` (values filled in and kept in step, blank rows) and
    `ui/tests/deck_tabs.rs` (made from the menu around a taken key; a block with one below the deck;
    a row removed; the start moved by clicking the picture; a repeated value and Cancel; no item off the keys).
  - From the tree (2026-12-18): a topic's right-click menu has "New radio group…" while a Deck tab
    is open, starting the wizard on it from the tab's first free key.
  - Names filled in (2026-12-18): "Use the N names from …" fills the choices, from the first of: an
    Enum Dropdown or Toggle in the layout listing the topic's states
    (`enums::listed_states_on`), a string[] topic of names beside it (`modeOptions` for `mode`, the
    Enum widgets' guess; subscribed while the wizard is open, `radio::names_topics`), or, for a
    chooser table, its options, the keys then writing its `selected` as a string (`radio::named`).
  - The Enum widgets' states use the same table (#156).
  - In a Group (2026-12-18, plan step 2): "Put the keys in a Group" (on unless unticked) makes one
    Group on the keys (`RadioGroup::in_group`), named after the topic's last part and selected, so
    it can be dragged at once. Its keys are one rectangle (`radio::group_keys`): a row or column as
    long as the choices, or a block, from the start, reaching into the parking area but not past
    it, with no taken key inside; else the wizard says why (`NO_ROOM_IN_ONE_PIECE`,
    `KEYS_IN_THE_WAY`). The picture outlines it. From the tree (no key clicked), the start is the
    first place it fits, on the deck if it can (`radio::first_fit`), until a key is clicked in the
    picture. Unticked, the keys are loose and skip taken keys as before.
  - Sample layout: "Deck: radio"'s Low, Mid and High are in a Group, "ArmLevel".
  - Tint (2026-12-18, plan step 3): `deck/tint.rs`. A Deck tab's `"deck"` object keeps
    `"radio_tints": {topic: ARGB}`, one per topic, so a group can't have two. Every Radio key
    writing that topic, loose or in a Group, is drawn with the color over it at `TINT_ALPHA`
    (80 of 255: the key still reads through) on the deck and the screen, under the lit frame and
    the missed-press outline. A key opts out with its widget setting `deck_tint: false`. A Radio
    key's Deck key settings have "Group tint" (Tint, and its color, for the whole group) and,
    while there is one, "This key" ("Tinted with its group"); Cancel puts the tints back as they
    were (`DashboardApp::keep_tints`). The wizard's "Tint the keys" (on unless unticked) gives a
    new group the first `PALETTE` color no group on the tab has, shown in its picture.
  - Sample layout: the "ArmLevel" group is tinted blue.
  - Editing a group again (2026-12-18, plan step 4): "Edit radio group…" in the menu of a Radio
    key (on the tab or in a Group), or of a Group whose widgets are all one topic's Radio keys,
    opens "Edit radio group" on every key writing that topic (`radio::existing`: their choices in
    key order, along each row from the top, the first key as the start, the layout read back,
    "In a Group" if a Group holds only them, and the tint). The keys are placed on the tab without
    the old ones (`radio::without`), so they can go back where they were. "Save keys" replaces them
    in one undo step: a key keeping its value keeps its widget type and settings (a background,
    a font: `radio::reuse_old`), the Group keeps its title, and a new topic takes the tint along.
- **Groups on keys (C8 plan step 1), done 2026-12-18:** `widgets/group.rs` (`KEYS`, `on_keys`,
  `grid_rect`, `child_on_tab`, `draw_key_group`), `deck/model.rs` (`fit_key_groups`, run after
  each grid edit on a Deck tab, and `fit_layout_groups` as a file opens), `deck/keys.rs`
  (`KeyWidget`, `key_widgets`, `KeyRenderer::key_widgets_on`) and `ui/deck_out.rs` (presses,
  checked writes and outlines by `KeyWidget`).
  - Every Group on a Deck tab is saved with `"keys": true` and `rows` its height in keys: its inner
    grid is the keys under it, a key a cell, with no title or card. Groups elsewhere lose the flag
    as a file opens.
  - On the deck only its widgets are drawn, each on its keys as a widget on the tab is (lit,
    outlined, dimmed with no robot); a press on one of its keys acts on the widget there, from the
    deck or the screen. Its widgets' settings have the "Deck key" rows. Lists' children still
    aren't on keys of their own (a list is drawn whole and not pressed).
  - On screen the group is an outline round its keys, with the gaps between them tinted; dragging
    the group moves its widgets together. Its settings say "N keys by M" in place of Rows and Grid
    lines.
  - Tests: `group` (the mapping), `deck::model` (on keys on Deck tabs only, rows kept),
    `deck::keys` (drawn on their keys, lit and outlined, dimmed), `ui/deck_out.rs` (the key
    pressed), `ui/tests/deck_keys.rs` (a group's Radio keys pressed, lit and outlined on the pretend
    deck) and `ui/tests/deck_tabs.rs` (New Group on a Deck tab, the settings, a click on the screen).
- **FRC icons (E1), done 2026-12-19:** 19 new built-in SVGs in `images/` (CC0, drawn for
  raptaboard, 64 by 64 like the others): `intake`, `shooter`, `arm`, `elevator`, `climber`,
  `wrist`, `piece-in`, `piece-out`, `vision-locked`, `vision-lost`, `field-relative`,
  `robot-relative`, `manual`, `speed-1` to `speed-3`, `alliance-red`, `alliance-blue`, `no-robot`
  (`auto.svg` was there already). Drawn in light greys and bright accents, as the first set's
  dark greys hardly show on a key's black; checked at 72 and 144 px on black.
  - In `images::BUILT_IN`, the credits' MEDIA list and `images/README.md`; offered by every image
    picker (the Boolean Box's pictures too).
  - The Label's `icon` (B2's "optional icon"): fills the card with no text, or takes its top two
    thirds above the text. `widgets/shared/image_pick.rs` now holds drawing an image, the Import…
    button and the picture picker (`picker`: a button with the picked picture, opening a grid of
    tiles, each picture on a dark square as on a key, in sections "Built in" and "Your images"),
    shared with the Boolean Box, whose drawn icons are tiles too.
  - 23 more (2026-12-20, asked for by the user): `elevator-up`/`-down`, `arm-up`/`-down`,
    `intake-deploy`/`-retract` (up and out arrows green, down and in cyan); health faces
    `face-happy`, `face-ok`, `face-worried`, `face-sad`, `face-broken`; `auto-speed`; `enable`,
    `disable`; and subsystems: `drivetrain`, `turret`, `indexer`, `hopper`, `leds`, `pneumatics`,
    `gyro`, `beam-break`, `battery`.
  - 14 more (2026-12-20): `beam-clear`; calibration states `calibrate`, `calibrating`,
    `calibrated`, `calibration-failed` (for the calibration helpers to come); swerve:
    `swerve-fl`/`-fr`/`-bl`/`-br` (one module lit, for calibrating each wheel), `swerve-aligned`,
    `swerve-turning`, `swerve-locked` (X stance), `swerve-module`, `swerve-zero`; and
    `heading-locked`, `heading-unlocked` (a compass and a padlock). 68 built in.
  - The picker's "Filter pictures" box (by name, as the topic lists; Enter picks the first), with
    "(none)" beside it; it opens scrolled to the picked picture.
  - A file in an images folder that's the same as a built-in one (raptaboard's own `images/`,
    when it's started in its repo) stays under "Built in" (`images::built_in_and_external`).
  - Tests: `images` (every built-in icon decodes square, with see-through corners; the lists follow
    `BUILT_IN`, a built-in's copy in a folder stays built in), `label` (picking an icon and none),
    `boolean_box` (the picker's tiles: drawn icons and every built-in, picking each kind, the filter), `deck::keys` (an icon on a key, filling it
    alone and above text, through the CPU renderer).
- **Device handling (F4–F6), done 2026-12-19:**
  - F4: `packaging/linux/40-streamdeck.rules` (vendor 0fd9, `TAG+="uaccess"`: the person at the
    computer, no group to join), in the Linux `.tar.gz` (`scripts/package.py`). `install.sh` stays
    per-user and asks before adding it with sudo (`/etc/udev/rules.d/`, then reloads udev); with no
    terminal, or a "no", it prints the command instead; `--uninstall` asks to remove it.
    `raptaboard-cli deck` mentions the rule on Linux when no deck is found.
  - Checked 2026-12-20 on Ubuntu 26.04 (ARM64 in Parallels, the MK.2 passed through):
    - systemd 259 already gives Stream Decks to the person at the computer: its
      `70-av-production.hwdb` names ten Elgato models (the MK.2, Original, Mini, XL, Neo, Plus and
      Pedal, by product ID) and `70-uaccess.rules` tags them `uaccess`. So on a current distro the
      rule isn't needed for those; it covers older systemd and models not on that list (it matches
      the whole vendor).
    - With that list hidden (an empty `/etc/udev/hwdb.d/70-av-production.hwdb`, as an older
      distro), the replugged deck's hidraw node was root-only (`crw-------`); `install.sh`, answered
      "y" at a terminal, added the rule with sudo and the node got the logged-in user's ACL with no
      replug; `install.sh --uninstall` asked and removed it.
    - Found and fixed: `install.sh` re-ran udev only on the USB device (`--attr-match=idVendor`),
      which doesn't reach its hidraw node, so the rule waited for a replug; it now also triggers
      `--subsystem-match=hidraw`.
    - udev keeps a device's old tags (`TAGS`) until it's unplugged, and logind's ACL with them:
      testing a rule's removal needs a replug.
  - F5: `deck_brightness` (percent, default `raptaboard_deck::DEFAULT_BRIGHTNESS`, 70) in
    settings.toml (the computer's, like `deck_refresh_ms`), a "Brightness" slider in ⚙ Settings'
    Stream Deck section, sent at start and on each change (`DashboardApp::set_deck_brightness`;
    `use_deck` sends it to a new deck thread, which keeps it for decks plugged in later). The keys
    were already cleared on exit (the deck thread's drop).
  - The Stream Deck section's rows (refresh, brightness, the deck tab topic) each on a row of their
    own: side by side, egui squeezed the topic to 36 points on a small screen. The topic's "…"
    lists the server's string topics with the filter box (`props::topic_menu`).
  - F6: `raptaboard-deck`'s `list.rs` (`list`, `Listing::report`, `model_name`): each deck's model,
    keys, serial number and firmware (opened for a moment to read it; not while Elgato's app runs),
    and whether Elgato's app runs. `raptaboard deck` and `raptaboard-cli deck` (`cli::run_deck`).
    A deck raptaboard has open may not open a second time, depending on the system (not tried yet
    with a deck): its firmware then says why.
  - Tests: `list::tests` (on the fake: listed, Elgato's app, refused open, none), `cli` (the
    command), and `ui/tests/deck_keys.rs` (the saved brightness reaching a deck plugged in later, and
    the slider's change reaching the deck and the settings). The rule and installer were tried by
    hand: `install.sh` with no terminal in a scratch home (no deck or Linux here).
- **Border rules (D), done 2026-12-18:** `widgets/shared/border.rs` (`Rule`, `Test`, `rules`,
  `set_rules`, `border`, `draw`, `settings`), drawn by `card::show` for every widget (on the screen,
  in groups and on the deck's keys), the rules' topics subscribed with the tab's (`ui/live.rs`
  `tab_topics`, Labels too).
  - Saved as `border_rules`, a list of `{"when": "true" | "false" | "equals" | "not_equals" |
    "less_than" | "at_most" | "greater_than" | "at_least" | "between", "value", "min", "max",
    "topic", "color", "blink"}` (no `topic`: the widget's own value), and `border_default`, the
    color when none passes. The first passing rule wins; a missing value passes nothing; numbers
    of any type compare as numbers (equals within a billionth, `action::same`). The comparisons
    (added at the user's request, for floats and ints: a PID's error under a tolerance, a
    temperature over a limit) pass numbers only.
  - Width `border::WIDTH`, 6 px on a 72 px key (10.7 grid pixels), inside the card; a blinking
    rule shows for the first half of each half second (`BLINK_HZ` 2), asking for repaints.
  - On a Radio key the border goes inside the lit frame's place, lit or not, so the selection
    is the outer ring and the notice the inner one (`keys::border_rect`).
  - Settings: a "Border" section under every widget's settings (open when it has any): each rule's
    "its value" or a topic (typed or picked), its test and values, color, "blinks" and ×; "+ Add
    rule"; "Otherwise a border of". Reset settings clears them.
  - Sample layout: "Deck: driver"'s "Toggle (button)" is outlined green while
    `/DashTest/ToggleEcho` is true (robot code's read-back).
  - Tests: `border` (saving and reading, tests, the first passing rule, empty topics, blinking),
    `deck::keys` (the border inside a Radio key's lit frame, blinking) and `ui/tests/deck_tabs.rs` (rules
    made in the settings, a Label's rule topic subscribed).
- **Splash and disconnected sign (B6), done 2026-12-20:** `deck/splash.rs` (no egui, drawn with
  `resvg` on the whole deck's picture): `splash` (the icon split at its first circle into the
  gear, turned by up to 120° easing to a stop over `SPLASH_S` 2 s, and the still middle and raptor;
  popping up over 0.35 s), `reveal` (the tab inside a soft-edged circle growing from the middle
  over the splash, `REVEAL_S` 0.5 s), `disconnected` and `disconnected_strength` (a red circle and
  X as tall as the deck, fading in over 1 s, then between a third and all of it every `FADE_S`
  2 s). `ui/deck_out.rs`: `DeckOut::splash_for` (2 s; tests that aren't about it set none),
  `found_at` set on each `Connected`, `splashing`, a press during it swallowed (its release too,
  `swallowed`), the sign while `nt_connected` is false (`disconnected_since`), redrawn every
  `FADE_FRAME` 66 ms. `deck/keys.rs` no longer writes "no robot" on each key (still dimmed). Tests:
  `deck::splash` (the icon splits, every model's size, the gear turns, the pop, the reveal, the
  fade, the sign's place) and `ui/tests/deck_keys.rs` (the splash then the tab, a press ending it,
  no Deck tab keeping it, the sign with no robot).
- **Tabler Icons and tint (E2–E4), done 2026-12-20:** `crates/app/src/tabler.rs`: Tabler Icons
  3.60.0 (MIT), 5,701 outline and 1,376 filled, packed by `scripts/tabler_icons.py` from the npm
  package into `media/tabler/tabler-icons.zlib` (530 KB: each icon's shapes and its category and
  tags, one per line; `miniz_oxide`, already built for `png`, unpacks it the first time one is
  wanted, `tabler::icons`) with `LICENSE` (the About window's credit) and `VERSION`. Named
  `tabler/arrow-up.svg` and `tabler/filled/arrow-up.svg`; `images::find` gives them as
  `Source::Tabler` (no file takes their place), drawn white (`Icon::svg`, `currentColor` and the
  stroke white).
  - Picker (`widgets/shared/image_pick.rs`): "Tabler" and "Tabler, filled" sections after "Built in",
    in the Label's icon and the Boolean Box's pictures (`tabler_choices`); the filter box matches
    each word in the name or Tabler's words (`choice_matches`: "north arrow"); rows out of view only
    take their room, so thousands of tiles stay quick; tiles show the short name. Each section folds
    away (its heading with its count, `egui::CollapsingHeader`), one past `FOLDED_PAST` (200,
    Tabler's) starting folded unless it holds the picture picked; while filtering, every match shows
    unfolded (asked for by the user).
  - Tint: the Label's `icon_tint` ("Icon tint", shown with an icon) and the Boolean Box's
    `true_image_tint`/`false_image_tint` ("Tint when true/false", shown with that state's image;
    asked for by the user): the image's colors multiplied by it (`image_pick::draw_tinted`), so a
    white icon takes it; white unless set. Elastic's drawn icons keep black or white to suit the
    color. Rules for the tint came with D4.
  - Tests: `tabler` (both styles, found by name, every 13th draws white), `images` (found, no file in
    its place, no path out), `label` (found by a tag and picked, the tint row, drawn green on a key),
    `boolean_box` (sections folding, Tabler's folded unless picked from, each state's tint) and
    `credits`.
- **Background and tint rules (D4), done 2026-12-20:** `widgets/shared/border.rs` now holds three
  `RuleSet`s with the same rules and editor: `BORDER` (`border_rules`/`border_default`), `BACKGROUND`
  (`background_rules`/`background_default`) and `TINT` (`tint_rules`/`tint_default`); `color_in` gives
  a set's color now and `shown_now` handles blinking, `topics` subscribes all three sets' topics.
  - `card::show` works out the background and tint before drawing the widget and lends them to the
    drawing as `card::RuleColors` (`card::rule_colors`, egui temp data, put back after): `draw_card`
    fills the card with the background, the text is drawn black or white to suit
    (`override_text_color`, `props::text_color_on`), a Label's own `background_color` gives way to it,
    and `image_pick::draw_tinted` takes the tint over the widget's own (`icon_tint`,
    `*_image_tint`). The border is still drawn last, over them.
  - Settings: "Background rules" under every widget's settings, and "Picture tint rules" for widgets
    that draw pictures (`WidgetType::tints_pictures`: the Label and the Boolean Box) or already have
    tint rules; controls named "Background rule 1 test", "Tint rule 1 topic", "+ Add background rule",
    "Otherwise a tint of". Reset settings clears them (`border::KEYS`). The settings dialog was
    split into pages after this (General, Colors with these sections, Deck key; `ui/dialogs.rs`),
    as it had grown taller than the screen.
  - Sample layout: "Deck: driver"'s "Setpoint 0/50/100" is red over 75 and blue under 25, and
    "Hold: toggle"'s picture is tinted amber while `/DashTest/Blink` is true.
  - Tests: `border` (each set apart, their topics, defaults), `label` (a tint rule and a background
    rule over the Label's own colors on a key, its own tint back once the rule stops passing, dark
    text on a light background) and `ui/tests/deck_tabs.rs` (both sections set from the settings, the
    tint rule's topic subscribed, no tint section for a Text Display).
- **Long press (C6), done 2026-12-20:** `deck/action.rs` `DECK_LONG_ACTION` (`deck_long_action`,
  saved as `deck_action` is, any kind but momentary), `DECK_HOLD_MS` (`deck_hold_ms`, 200 to 5000,
  `HOLD_MS` 500 unless set: `hold_time`), `KeyAction::long_of` (none on a momentary key).
  `ui/deck_out.rs`: a key with a long press going down starts a `Hold` (by source and key) instead
  of acting; `fire_holds` (each frame, from the deck's events and the screen's key input) does the
  long press once its time is up, and a release before then does the press (`do_action`, shared by
  both, with a ping-pong direction of its own for each); an unplug drops the deck's holds.
  `hold_progress` gives each held key's ring, drawn by `deck/keys.rs` `draw_hold` (`hold_ring`: a
  white line from the top middle, clockwise over a faint whole ring) on the deck and the screen.
  - Settings: a "Long press" box under the key's press rows, the same choices but momentary, with
    that kind's rows and "Hold for" (ms); back to nothing removes both settings. Not offered on a
    momentary key.
  - Sample layout: "Deck: driver"'s "Setpoint 0/50/100" sets 0 on a long press, and "Toggle echo"
    (no press of its own) toggles `/DashTest/Toggle` on one: a key a tap can't set off.
  - Tests: `deck::action` (reading it, momentary keys, the hold's range), `deck::keys` (the ring
    filling), `ui/tests/deck_keys.rs` (a tap doing the press on release, a hold doing the long press
    while down and nothing on release, an unplug while held) and `ui/tests/deck_tabs.rs` (the
    settings; on the screen's Deck tab, a Mac touchscreen's one-frame tap doing the press, a
    held button the long press, a right-click the long press at once).
  - Touchscreens: the Mac's touchscreen (tried by the user 2026-12-20, `RAPTABOARD_LOG_INPUT`)
    sends a tap as a left click on lift, and a long touch as a right button, down while the
    finger is (its own delay) and up when it lifts: never a left button held. So on the screen's
    Deck tab a right-click is the long press at once (`DeckOut::long_press_key`), for that
    touchscreen and as a mouse shortcut; a key with no long press goes down as for a press (a
    momentary key held till it comes up). Tried on the Mac by the user 2026-12-20: works, with no
    ring (raptaboard hears of the touch only once the touchscreen has decided it's long). Windows touchscreens send the touch as it starts, so a
    held finger should time the hold itself (not tried yet).
- **Enums on keys (C7), done 2026-12-20:** `deck/action.rs` `Kind::CycleEnum` (saved as
  `"cycle_enum"`, with no topic or values of its own), the default for Enum Toggle and Enum Dropdown
  (`has_enum`, beside `TOGGLES`); `enum_step` (where it writes and what: the next state as a click
  on the widget picks it, or for an Enum Toggle switching between two, the other; a chooser's
  `selected` as text) and `enum_choices` (the states now), over `widgets/builtin/enums.rs`'s
  `states_now`, `states_topics`, `sends_to` and `next_on_key`. `ui/deck_out.rs`: a press on such a
  key writes through `enum_step` (watched for being replaced, `write_pending`), and the topics the
  names come from are subscribed with the key's (`action_topics`).
  - Settings (`ui/deck_settings.rs`): "Next name (from its enum)" in "Key press", offered on enum
    widgets only, showing the names it steps through now; a Cycle on an enum widget has "Fill from
    the enum" (its names' values now, and for a chooser its `selected` as text). The dialog gets the
    names through `DeckKey`/`EnumStates` (`ui/dialogs.rs` `enum_states`).
  - Radio keys: an enum widget's key menu on a Deck tab has "Radio keys from its names…"
    (`grid_view/input.rs` `enum_radio_button`), opening the Radio wizard on its topic, filled with its
    names as soon as they're known (`RadioWizard::fill_names`). `radio::named` and `names_topics`
    now read an enum widget's names from wherever it gets them (`enums::widgets_on`, replacing
    `listed_states_on`), not only a list.
  - Unlocked, an Enum Toggle's body takes clicks as the widget's own (as a toggle's does): its menu
    opens from its title bar.
  - Tests: `deck::action` (the default, saving, a list, a names topic growing, a chooser, switching
    between two, watch-only), `deck::radio` (naming from a names topic), `ui/tests/deck_keys.rs`
    (presses on the fake deck stepping a names topic round and a chooser's `selected`) and
    `ui/tests/deck_tabs.rs` (the settings' names, Fill, back to the default; offered only on enums;
    the menu's Radio keys from a chooser's options).
- **Title placement (B5), done 2026-12-13:** see B5 above. Tests: the card's body for each place,
  editing keeping the bar, a hidden title giving the key to the widget, reset clearing it.

## Phases

1. **Spike** (above).
2. **v1:** A1–A6, B1–B5, B7, C1–C5, D1–D2, F1–F6, about 20 FRC icons (E1). Done.
3. **v1.1:** Tabler pack and icon picker (E2–E4), long-press (C6), enums on keys (C7), the Radio wizard's tree start and enum choices (C8), the splash (B6), blink (D3), rules for
   background and tint on all widgets (D4). The splash (B6), enums on keys (C7), long press (C6), Tabler with tint (E2–E4) and
   background and tint rules (D4) done 2026-12-20; blink (D3) came with the border rules.
   Then the book chapter (with robot-side code for A4), once all the deck features are done so it
   isn't written twice (the user, 2026-12-20): written 2026-12-20, `book/src/guide/stream-deck.md`,
   its pictures from `record_docs_screenshots` (the Deck tabs, the Deck key page, the Radio
   wizard). `streamdeck-support` merged into `main` 2026-12-21 (#140).
4. **Fun:** tab plugins on the deck (G1–G2), then the Doom Easter egg (G3).

## Not in scope

Plus knobs and touch strip, Pedal, several decks at once, Elgato's software or plugin SDK, and
Robot enable/disable or E-stop from the deck. Driver Station keeps those, and the Team Station
E-stop is the one that counts on the field.
