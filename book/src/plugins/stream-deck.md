# Stream Deck plugins

A plugin can use a [Stream Deck's](../guide/stream-deck.md) keys as its own: it draws on them, and
is told when each goes down and comes up. There are two ways to be on a deck:

| | A widget on a Deck tab | A [tab plugin](tab-plugins.md) on a Deck tab |
|---|---|---|
| Where it is | The keys you place it on, beside other widgets | Every key |
| In `plugin.toml` | `[match]`, as any widget | `tab = "…"`, and the Deck tab has that name |
| Good for | A picker, a small panel, an auto chooser | A game, or a deck laid out in code |
| With no robot | Presses do nothing, as other widgets' | Presses still arrive |

The code is the same for both. This chapter builds the first, then shows what changes for the second.

You may not need a plugin at all: built-in widgets and [key
actions](../guide/stream-deck.md#what-a-key-does-when-pressed) already toggle, set, step and hold
values. Write one when the keys work together, or need drawing of their own.

## Keys count from your own corner

A plugin's keys are numbered from **its own top left**, wherever it's placed. A widget two keys by two
always has these, on any part of any deck:

| | Column 0 | Column 1 |
|---|---|---|
| **Row 0** | 0, 0 (key 0) | 1, 0 (key 1) |
| **Row 1** | 0, 1 (key 2) | 1, 1 (key 3) |

A widget on one key only ever gets 0, 0. A tab plugin has the whole deck: 0, 0 to 4, 2 on an MK.2.

## The example: deck-picker

[`plugins/deck-picker`](https://github.com/tuffinmuffin/raptaboard/tree/main/plugins/deck-picker) in
the raptaboard repository picks a number, such as an arm's level. Each key writes its own number to the
widget's topic, and the key whose number the topic holds is lit, so the driver sees what the robot
really has.

![Three deck-pickers on one deck, all on a topic that holds 1: one three keys wide saying Low, Mid
and High with Mid lit, one two keys by two saying 0 to 3 with 1 lit, and a single key saying Home,
not lit](../images/plugins/deck-picker.png)

If you haven't written a plugin before, read the [tutorial](tutorial.md) first: it covers setting up
Rust and the parts every plugin has.

### Its manifest

```toml
{{#include ../../../plugins/deck-picker/plugin.toml}}
```

Nothing in it is about the Stream Deck: any plugin widget can go on a Deck tab. `publish` lets it write
values. The [plugin.toml reference](manifest.md) has every key.

### Drawing a label on each key

`deck_keys()` lists the keys the plugin covers, and is empty when it isn't on a Deck tab. Each key's
`area(frame.size)` is its part of the picture, as two corners, so the drawing lines up with the keys at
any size. On a Deck tab the picture is the whole of the plugin's keys, with no title bar; the bar
is there only while the layout is unlocked, to drag the widget by:

```rust,noplayground
{{#include ../../../plugins/deck-picker/src/lib.rs:draw}}
```

A key is small, 72 pixels on an MK.2, and is read at a glance: a few large letters, strong colors, and a
gap round the edge.

### Drawing, pressing and sending

```rust,noplayground
{{#include ../../../plugins/deck-picker/src/lib.rs:widget}}
```

- Presses are `KeyDown` and `KeyUp`, like a keyboard's. `deck_key(&key.name)` gives the deck key
  (`column`, `row`, and `index()`, which counts along each row), or `None` for a keyboard key.
- `KeyUp` comes for every `KeyDown`, also when the deck is unplugged with a key held. So "run while
  held" is safe to write: `true` on `KeyDown`, `false` on `KeyUp`.
- `host::publish("", …)` writes the widget's own topic. For a widget on a table, give a key under it. A path
  starting with `/`, such as `"/Arm/Goal"`, writes that topic wherever the widget is.
- Draw what the **robot** says (`host::get`), not what was pressed. If robot code refuses the
  press, the key doesn't light.

## Trying it

On a deck, or on the screen without one:

```sh
rustup target add wasm32-wasip2
(cd plugins && cargo build --release --target wasm32-wasip2)
cargo run -p raptaboard -- --plugin plugins/deck-picker --address sim
```

1. Right-click the tab bar's **+** → **New Deck tab**, and choose your deck.
2. Right-click a number topic in the tree → **Add as** → **deck-picker**, and size it over the keys you want.
3. Press the keys. With no deck, lock the layout and click them on the screen: a click is a press.

Build the plugin again while raptaboard runs, and it's loaded again within a second.

In the widget's settings, **Deck key** → **Key press** is **Send to the plugin**. Choosing another action
there, such as **Toggle**, takes the presses away from the plugin. With a **Long press** set, raptaboard does
the long press itself, and a shorter one reaches the plugin as down and up at once, when the key is
let go. So leave it off for "run while held".

## Testing it

The [harness](tutorial.md#its-tests) needs no deck: `on_deck(2, 2)` puts the plugin on keys, and `press` and `let_go`
take a column and row.

```rust,noplayground
{{#include ../../../plugins/deck-picker/tests/harness.rs:test}}
```

Test more than one size: users will place it on whatever keys they have free.

## Filling the whole deck

To have every key, make it a [tab plugin](tab-plugins.md):

1. In `plugin.toml`, replace `[match]` with the tab's name: `tab = "Arm deck"`.
2. A tab plugin has no topic, so name full paths, in `subscriptions`
   (`Subscription::Key("/Arm/Goal".into())`), `host::get("/Arm/Goal")` and `host::publish("/Arm/Goal", …)`.
3. Users add an empty **Deck tab** named **Arm deck**.

`deck_keys()` then has the keys of the deck model chosen for the tab. Lay the keys out from it, not for
one model: a Mini has 3 by 2 and an XL 8 by 4. Presses arrive with no robot connected too, so check
`frame.connected` in `render` if that matters.

If the plugin can also fill an ordinary tab, `deck_keys()` is empty there: draw for the screen instead.
[Doom](https://github.com/tuffinmuffin/raptaboard-doom) does both.

## Good to know

- **One copy runs** for the window and the deck, so they always agree. While the window shows the
  Deck tab, the deck shows the window's pictures, scaled to its keys.
- The deck is redrawn at most **30 times a second**, and only keys that changed are sent.
- Keys need **raptaboard 0.7.0** or newer. On 0.6.0 the plugin still loads, but gets no presses, and `deck_keys()` is
  empty. In a [content pack](content-packs.md), set `min_app = "0.7.0"`.
