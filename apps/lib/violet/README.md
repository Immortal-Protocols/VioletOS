# violet, the library of the phone's applications

Every application of VioletOS that is written in Rust is built on this crate, those one builds with the agent as well
([its guide](../../../tools/agent-workspace/AGENTS.md)). It draws on a canvas of 720 × 1600 pixels; places and sizes in it are points, two
pixels each.

| What | Where |
| --- | --- |
| The screen, touches, the system's devices | [device.rs](src/device.rs), [frame.rs](src/frame.rs) |
| Drawing, letters, corners | [canvas.rs](src/canvas.rs), [faceplate](src/faceplate) (`Typography`), [corner.rs](src/corner.rs) |
| The keyboard | [keyboard.rs](src/keyboard.rs) |
| **Text one can take hold of**: caret, words, Copy, Cut, Paste | [select](src/select) |
| The caret, whoever draws the words | [caret.rs](src/select/caret.rs) |
| What was copied last | [clip.rs](src/clip.rs) |
| Lists, sliders, keys, how things move | [faceplate](src/faceplate) (`scroll`, `slider`, `touch`, `spring`) |
| The pages of the stores, and of an app one made ([product.rs](src/shop/product.rs)) | [shop](src/shop) |
| The box that asks, or that lists what can be done | [ask.rs](src/faceplate/ask.rs) |
| What lies over words: a menu, black or like smoke, and the lens over a finger | [glass.rs](src/faceplate/glass.rs) |
| What stands in the top edge | [top.rs](src/top.rs) |

## Text in an application

How it looks and moves is on the canvas (version 23, 780 to 783); what was measured on an iPhone for it, and what is ours, stands in
[text-selection.md](../../../docs/design/os-store/text-selection.md). An application never draws a caret, a selection or its menu itself. One whose text is not a `Field`
yet has a `select::Caret` and draws that with `select::caret`: its size, its ink and how it goes and comes are the same for everything.

**What one writes in** (a search, a name, a password, a few lines) is a `select::Field` beside the text and the keyboard. Its module begins
with a whole application that has one, which is compiled with the tests: [field.rs](src/select/field.rs). In an application that has a field already
it is five places:

1. `field.around(cv, f, &text, |cv| …)` round what draws the page, in parts too; the drawing of the field asks `select::here(…)` which part
   of its words to draw, and draws no caret. What stands there while it is empty is drawn with `select::hint(…)`, at the same place as the words.
2. `field.touch(&mut text, kind, x, y)` before all else a touch could be. `Some`: it is the text's, and the page lets go of the finger.
3. `field.press(&mut keys, key, &mut text, most)` in the place of `keys.press(…)`, and `field.before(&text)` as what the keyboard weighs a touch by.
4. `field.step(&text, &keys)` once a turn (true: draw), then `field.took()` (true: the page lets go of the finger).
5. `field.wait()` among what the loop waits for, and `field.lives(&text)` among what moves while all else rests: the caret, as it goes and comes.

An application that draws only what changes draws `field.covers(&text)` again while it moves, and where that was in the frame before.
One of several lines is broken with `select::wrap` and says `select::here_in_lines(…)` in the place of `here`.
`Keyboard::…leading()` lets the held space bar lead the caret. A letter, a space there and the key at the foot are done as the finger lifts; the
loop hears everything that has happened (`try_recv`) before it calls `keys.tick()`, or a key seems to be held that was let go of long ago. A password is `Field::…password(dots)`: it takes Paste and nothing goes out of it.
A test calls `clip::own("…")` first and shares no clipboard with another.

**Text that is read** is a `select::Text` for a `select::Take` ([mod.rs](src/select/mod.rs) has the whole of it): one for a page, however many
texts are on it, and what one writes there as well. The agent does that ([hold.rs](../../open/agent/src/pages/hold.rs)): an answer is one text
again there, whatever it was broken into.

**What the manifest needs:** `.clip` in its `tmp:` line for the phone's clipboard, and `.faceplate-ask .faceplate-open` for Violet's ring, which
brings what is taken into her field. An application without `.clip`, and every one that was built for the phone with the agent, keeps what is copied
to itself; one without the others is made `without_ring()` (`Take::violet`). What was copied from the menu says so itself (a light runs through it, and a soft
tick is felt); the top edge is silent then. A key that copies what nobody sees, a link or a whole answer, calls `clip::copy`, and there the top edge says it.
The menu is black, dark grey on a dark page, or like smoke for whoever has that from the OS Store (`fp.textmenu`): no application has to know.

What it costs: a finger that moves measures the one line it is in, once; no line is set again for it (`cargo test -p violet select`). All that is laid over a page takes
0.03 to 0.2 ms a picture on a Mac while it moves, 10 to 15 times that on a phone (`how_long_a_picture_takes`).
