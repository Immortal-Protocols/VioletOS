# The top edge

The black at the top of the glass is one part of the system, and it moves like water. It rests as a drop over the camera, and grows into
whatever there is to say. The system and every application use the same part: an application says **what** is to be shown, never how it
looks. What it looks like and why is in [docs/design/os-store](design/os-store/README.md) (versions 14 to 21 of the canvas, 390 to 444, 552 to 559 and 590 to 598).

## Five sizes

| Size | When | How large (points) |
| --- | --- | --- |
| drop | nothing to say: it covers the camera | 28 by 36 |
| bead | a word for as long as something goes on, **left** of the camera, and its sign **right** of it; a timer, the charge and music are only their sign (left) and their figure (right) | as wide as its words, 18 of room on both sides of the camera, at its ends 22 beside a word and 15 beside a sign, 44 deep |
| bar | a message: a title, a line, one key, all in one row under the camera | 304 by 106, 20 to each side |
| card | a question with two keys, or a work with up to four steps | 304 wide, as deep as it needs; its keys 12 in and 8 apart |
| sheet | the control center | as wide as the glass, its lower edge one round curve from side to side; or slim, with 31 of the page free at both sides (`fp.control` = `slim`), or its lower edge one wide wave (`wave`), both from the OS Store |

Everything is as wide right of the camera as left of it. A word keeps to the left end and its sign, or a figure, to the right end: the camera is
always between them. In a word of Violet's the sign is her ring, and how far her work is stands in the word's place. The time and the charge keep their place beside a bead of 112 to each side; the signal, and
beside a wide one Wi-Fi too, step aside.

Two things that go on at once: the newer one has the bead, which only then stands off the middle, and the older one parts from it like a drop
and hangs beside it with its sign. A touch on the drop lets them change places; a touch on the bead opens it under the camera.

A light runs through a word of Violet's while something goes on (`faceplate::glint`). A sign stands on the black as it is, without a box round
it. The edge has no corner anywhere: what is wide flows into the glass's own round corners.

What an application says itself does not stand over its own page: its word is there as soon as something else is in front.

It is black on every page, and nothing runs along its edge, on a dark one either.

## Saying something (an application of the phone)

```rust
use violet::top::{self, Say, Step, With};

top::say("agent", &Say::word("Thinking", With::Dots));
top::say("built", &Say::note("Tide Table is ready", "Built in 3 minutes").sign("ring").main_key("Open"));
top::say("gone", &Say::note("Tide Table", "Deleted").undo("Undo", 6));        // for six seconds it can be taken back; nothing counts down
top::say("work", &Say::note("Tide Table", "Violet makes it").share(45, "Tide Table")
    .steps(&[("Reading how tides are told", Step::Done), ("Drawing the curve", Step::Now), ("Trying it", Step::Next)]));
top::say("agent", &Say::looks("Looking"));                                    // the page gets darker and is as light as before, once in that talk
top::say("agent", &Say::taps("Tapping Send", 300, 640));                      // a soft round mark lies there; then "landed" is answered
top::hush("agent");
```

Under one key there is one thing; said again it changes in place. What a person does comes back as an event (`device::TOP`) and is read with
`top::answers()`: `key`, `yes`, `no`, `tap`, `away` (pushed up), `end` (a timer; and of a word of Violet's while she hears or speaks: its tile was thrown out of the control center, and the talk is over), `landed`.

**What lies in the control center can be thrown out to the side**, all of it (27 December). A message is read then. What goes on goes on, only its tile is gone until it says something else: music plays, a timer rings, what is tried stays until the phone is
locked; and it still has its word at the edge. A question is put away, not answered. But Violet does not hear on without a sign: with "Listening" the talk ends. The black's edge keeps what was thrown out for seven seconds, and gives it
back (touched, or pulled out again): so `away` comes only once that is over, or with the control center on its way up. `end` comes at once.

## At the foot

Violet may sit at the foot of Home (`fp.violet` = `thumb`, from the OS Store): a black drop with her ring in it. So she does for whoever has chosen what that button is (`fp.button` other than `plain`; look.rs `violet_stands`). It is the same layer, so the system lays what
the edge draws at the foot of the glass too. Home says whether there is room for her, `top foot 1` or `top foot 0`: with a search open, tiles being moved or a
question over them there is none ([sits.rs](../apps/open/home/src/sits.rs)). Nobody else may say it, and in an application there is nothing at the foot.

Or nothing sits there, and a finger pulls her up (`fp.violet` = `below`, "From below", and no button chosen): on Home the lowest 24 points of the glass are the edge's then, from side to side. The black comes up out of the glass's lower edge with the finger, which is in
its tip all the way; 88 points up it lets go of the glass, and is her body with the four in it. Let go too soon it sinks back. A finger that only touched there was Home's, and the edge gives it back (`top gives X Y`). In an application the
foot stays the way Home, from the moment it is in front: that is the system's to see to, not the edge's (`Place::owns`).

What the edge tells the system with every frame is `top place` and seventeen numbers ([toplayer.rs](../runtime/open/toplayer.rs) `Place`): how many rows it has at the
head, how far the page steps back, where a finger is the edge's, how far out of focus the page is, the first row it has at the foot and where a finger is hers there (on Home), and how much lighter the page is.
Only the rows it has at the head and at the foot are composed again; a drop that rests costs nothing.

**Black over black stays that.** While something black that is larger than a word is out of one of the glass's edges (the control center in all its forms, a card, the island opened, the volume beside its keys, Violet's body at the thumb),
every pixel of the page behind goes a fortieth of its way to white (`toplayer::lighten`): black is #060606 then, which one hardly sees, and white stays white. There is no line. (It was a tenth, #191919, for a day: "a weird grey colour and too
much contrast".) It is one rule for every page, comes and goes with what is out there, and needs to know nothing of the page. A word at the
camera and her drop at the foot change nothing. (Violet's own black from the right side is Display's, and has no part in this yet.)

## Any other application

`top::live(Some(&say))` shows how far something of its own is: a download, a delivery, a game that is on. It may use a word, a message with
steps, a share or an Undo, and a timer. `top::live(None)` ends it.

- There is one for each application, and it ends with the application.
- It stands there with the application's own sign, and a touch leads to it. Neither can be another one's.
- It cannot ask (only the phone asks), it can neither look nor touch as Violet does, and a title with "Violet" in it becomes the application's name.

**Something is tried.** `top::say("try", &Say::tries("Loop", "look"))` shows its name for as long as it is on, and Keep, which is a key. (Until 27 December it said "Trying", with a sign: "makes no sense, don't understand that".) Once Home is
there it asks by itself, "Keep Loop?", with Go back and Keep, for nobody would know that it can be touched; a control center (its sign is `pill`) comes down first, and Violet at the thumb (`thumb`) opens at the foot, and it asks when that has gone
again. So does a touch on the name. `answers()` has ("try", "no") or ("try", "yes"); what stays says so itself, with a check, for a second. Let alone the question is the name again after six seconds. Whoever said it puts back or keeps what was
tried, also when the phone is locked: the edge knows nothing of that. The sign says what it is, and is not drawn.

That something was copied is one word of the phone's own, and whichever application is on screen may let it be said: `top::copied()`, or
`top copied` to the system. `violet::clip::copy` and what is taken of a text do it by themselves. No word of the application's comes along,
and twice in half a second is once.

An application in another language writes the same line to the system: `top live {"w":"Lander","p":60}` (`Say::wire` in
[top.rs](../apps/lib/violet/src/top.rs) says how a line is written).

## Where it is

| What | Where |
| --- | --- |
| what is said, and by whom it may be | [apps/lib/violet/src/top.rs](../apps/lib/violet/src/top.rs), [runtime/open/topedge.rs](../runtime/open/topedge.rs), `may` in [sysui.rs](../runtime/open/sysui.rs) |
| the shape: one field of distance, so that parts melt into each other; what is pulled down is one line from side to side, a full head between wide shoulders | [liquid.rs](../apps/open/topedge/src/liquid.rs), [cloth.rs](../apps/open/topedge/src/cloth.rs) |
| bead, bar, card | [card.rs](../apps/open/topedge/src/card.rs); signs in [signs.rs](../apps/open/topedge/src/signs.rs) |
| the control center | [panel.rs](../apps/open/topedge/src/panel.rs) |
| what can stand in it, and that one puts it together another way (`fp.controls`) | [controls.rs](../apps/open/topedge/src/controls.rs), [arrange.rs](../apps/open/topedge/src/arrange.rs), [gallery.rs](../apps/open/topedge/src/gallery.rs) |
| the phone is switched off, or starts again (`power off`, `power reboot`) | [power.rs](../apps/open/topedge/src/power.rs) |
| the page behind: darker by one shade for whatever somebody opens over it and for a question that has to be answered first (what comes by itself changes nothing of it), or out of focus under a grey veil (`fp.behind`); looking, and a soft round mark where she touches | [afar.rs](../apps/lib/violet/src/faceplate/afar.rs) says how dark, [see.rs](../apps/open/topedge/src/see.rs) how far out of focus, [fog.rs](../runtime/open/fog.rs) lays that |
| the greys, how a key answers the finger, words that come one by one | `dark`, `touch` and `words` in [apps/lib/violet/src/faceplate](../apps/lib/violet/src/faceplate) |

Pictures of every case, over a light and a dark page, come out of its own tests:

```bash
TOPEDGE_PREVIEW=/tmp/edge cargo test --release -p topedge preview -- --nocapture
```
