# A liquid that branches

Canvas version 19 (`companion/mac/taste/os-store/v19/`, numbers 500 to 551) explores what Violet's black liquid can do when it does not only hang on an edge but branches, joins and parts. Nothing of it is decided or built yet; what the owner chooses goes into [settled.md](settled.md).

## What iOS 27 does

Measured on 26 December 2026 in the simulator with a small app of our own (two drops that come towards each other evenly; one key that becomes four). A study: nothing is copied.

| | iOS 27 | Violet, on the canvas |
| --- | --- | --- |
| Two drops of 70 | lean towards each other from a gap of 26, touch at 16, one body with a waist from 13 on | the same reach, `REACH: 40` |
| A key becomes four | 0.27 s to grow, 0.2 s to flow back; signs come out of focus | 0.42 s along its own way, the next one 0.05 s later; back all together in 0.27 s |
| Between them | straight, evenly spaced, the necks stay | a way that bends as if it had grown: root 13 (20 at an edge), 6.4 at its thinnest, a full head of 64 |

## How it is drawn

`liquid19.js` knows the distance from any point to every shape (a drop, a box, an edge, a limb along a curve) and lets the shapes flow into each other with a cubic soft minimum. The outline is traced where that distance is zero, on a grid of 3 points, only near the outline, and laid exactly on it: one path, sharp at every size, about 3 ms for a body with four branches. On the phone the same distances can run in the compositor, as `system/compositor/belly.rs` already does for the edge.

- A branch leaves its body wide, is thinnest in its middle and ends in a full head; how softly it runs into its body depends on how near the body is, so heads that stand side by side do not melt.
- Parting: the neck gets thin in its middle first, then both ends flow away from each other. Joining is the same backwards.
- A phone can be a head: its black frame is the liquid itself.
- What the liquid runs over is clipped with its outline, so words turn white exactly where the black is.

## The kinds of branching

| | Numbers |
| --- | --- |
| Out of a key: a flower, a stem with leaves, a string, one body, drops that let go | 500 to 505, 518, 519 |
| A wish that branches: three ways, a tree of versions, parts of a sentence, a plant while it is made, two that make a third, back down the stem | 506 to 508, 513, 515, 516 |
| Violet and the hand: one stroke through three levels, leaning to an answer, holding what is meant, giving, pointing, dividing, offering | 509 to 512, 514, 517, 533, 534 |
| The OS Store: trying on, the phone as a map, names that act, one a day, a stem of phones, asking first, one drop of what is on, a drop to look through, a system pulled over | 520 to 527, 532 |
| A change: pulling a branch out of it, all its forks, yours and theirs, until the phone is locked | 528 to 531 |
| Everywhere: a timer, the volume, a key, the side key, messages, two applications, what was taken away, the end of a page, words, a bar, sharing, gathering | 540 to 551 |
