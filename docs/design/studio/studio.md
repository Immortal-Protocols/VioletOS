# Studio: the design system of the OS

Round 38 w (8 December 2026). The owner: "Studio is the way to go. Redesign all essential apps in this style and create a new design system, for the agent and for us, to redesign the full OS."

Studio comes from the studio taste: the owner's captures of a vault app and a round-key keyboard, taken apart in `companion/mac/taste/studio` in VioletOS. Its first use was the Missions app's studio layout. This file is the rule book. Read it before you design or build anything for the OS, whether you are a person or the agent writing an app.

- **See it:** `taste/studio-os/index.html` is the canvas. Every part is shown live at its real size.
- **Lift it:** `taste/studio-os/studio.css` holds every part as one stylesheet with the values on top. An app the agent writes takes this file whole.
- **In the OS:** Settings › Design (first in Settings) and the panel's Design section choose Studio or Faceplate and set the spacing. The look **Studio** (`form: studio` and `theme: studio`) dresses the whole system through Faceplate's tokens (`os/looks.css`, the theme in `tokens/themes.json`). The Studio values are in the table below.

## The feel

A white page of soft grey tiles and one black. It is calm and plain, with one size of type. The few big numbers are thin and round.

## Values

| Role | Value | Faceplate token in Studio |
| --- | --- | --- |
| Page | `#ffffff` | `--fp-chassis` (ground step 0) |
| Every surface: rows, keys, fields, the places' container | `#f0f0f0` | `--fp-key` (box step 50) |
| Under a finger | `#e8e8e8` | `--fp-key-pressed` |
| Chosen; a switch that is off | `#e0e0e0` | |
| Ink | `#000000` | `--fp-ink-1` |
| What a figure counts; a soft second line | black 56% | `--fp-ink-2` |
| Group names | black 44% | `--fp-ink-3` |
| The one dark key, and the agent | `#000000` on `#ffffff` text | `--fp-accent` (the accent is black in Studio) |
| Gap between tiles | 3 (the studio's own is 1) | `--fp-seam`, `--fp-seam-tight` |
| Corners | rows 23, keys 19, inner 12 | `--fp-shape-tile`, `--fp-shape-key`, `--fp-shape-inner` |
| Type to read | SF Pro Text 400, 14/20 (swap: Inter) | `--fp-type-body`, `-label`, `-heading`, `-caption` |
| Figures | SF Pro Rounded 300, 64/64, −0.01em (swap: Nunito) | `--fp-type-readout-*`, `--fp-type-display` |
| Movement | 250 ms for colour, 380 ms for a slide, `cubic-bezier(.16, 1, .3, 1)` | |

There is no colour anywhere: no orange, no green lamp, no red except a real fault. There are no hairlines, no shadows and no borders.

## Every page has the same order

1. **Its name**, 17, centred, in ink (round 40: a step over the 14 of everything else): "Missions", "Settings". A page that asks one thing says it as a sentence, such as "Take on File Safety." or "Share Morning loop with Ines."
2. **One figure, only when a number is what the page is about**, rounded 300 at 64 and centred, with what it counts under it in 56%: "1,510" over "points open in 6 missions"; "91" over "per cent, about two days left". Most pages have none: Settings, the Store, Notes, Music and the Arcade begin with their name and their rows (round 38 z, the owner: "not all screens need a big number up top"). Never use two figures.
3. **Rows**, 56 under the figure. When there are groups, the group name is in 44%, 32 in from the edge, 32 above its rows and 12 over them.
4. **At the foot:** the places, or the keys of a page that asks.

A page is 8 in from the screen's edge on both sides. Rows and keys run the full width inside those 8.

## Parts

- **Row.** A `#f0f0f0` tile, 86 high (64 when it has one line), with a 23 corner and its text 32 in. Rows sit 3 apart (the owner, round 39: the studio's own 1 slightly increased).
  - Both lines are in full ink: the name, then the facts as "220 pt · Medium" or "Paired · charging".
  - At the right goes one of these:
    - a line picture: 34, 1.5 stroke, round ends;
    - a person's round picture, 44;
    - a switch;
    - a value in 56%.
  - Nothing goes at the left.
- **Switch.** A 44 × 26 capsule, `#e0e0e0` when off and black when on, with a white 20 knob.
- **Ticks.** A list of what holds, used for permissions or what is built. Each line is 14/32 with a 14 tick at the right, 17 in from the page's edge. It has no tiles.
- **Keys.** Full width, 63 high, with a 19 corner, stacked 3 apart. The key that does it may be the dark one; there is only one dark key per page. Cancel, Not now and the others are grey. A disabled key keeps its tile and its word goes to 44%.
- **Round keys.** Discs with a label at 0.38 of their width, grey or black. The wide key is a capsule. Use them for a keypad or a calculator.
- **Field.** A `#f0f0f0` tile, 52 high, with a 19 corner, its text 20 in and the hint in 56%. While you type, the tile goes to `#e8e8e8`. It has no outline.
- **The places.** When an app has two to five places, they sit in one `#f0f0f0` container at the foot: 56 high, 4 inside, with a 23 corner. The chosen place is a white tile inside it with a 19 corner. That tile slides to the place you touch in 380 ms and follows a finger dragged along the container. Never use separate keys or a tab bar of icons for this.
- **People.** Use a round picture, the person's own; with none, their initial in rounded 300 on a `#f0f0f0` disc. Two who belong together are 136 discs that overlap by a fifth, with a 1 ring of the page between them.
- **The agent.**
  - Its words are the page's text, set 32 in, with no bubble.
  - What you said sits in a `#f0f0f0` tile at the right.
  - The composer is a `#f0f0f0` tile: "Ask Violet" in 56% and one black round key that speaks or sends.
  - What the agent offers to do comes as stacked keys under its words, the dark one first.

## For the agent that writes apps

- Start from `studio.css`. Use its classes (`st-page`, `st-name`, `st-figure`, `st-counts`, `st-group`, `st-rows`, `st-row`, `st-keys`, `st-btn`, `st-disc`, `st-field`, `st-places`, `st-ticks`, `st-said`, `st-you`, `st-composer`; round 40: `st-unit`, `st-row.is-box` with `st-problem` / `st-goal`, `st-row.is-icon` with `st-ic` and `st-num`, `st-row.is-points` with `st-lead`, `st-get`, `st-btn.is-agent` with `<os-ring>`, `st-capsule`, `st-record`, `st-search` with `st-clear`, `st-card`; round 41: `st-unit` as large as its figure, `st-goal` green, `is-tint-problem` / `is-tint-goal`, `st-dot` (Record), `st-person`, `st-shelf`, `st-line-bar` with `st-times`, `st-transport`, `st-choose`, `st-offer`, `st-dark` for the agent's black screen, `st-acts`; `st-capsule` and `st-record` are gone: keys at the foot are full width) and its values. A key that hands work to you is `st-btn is-agent` with the ring (`taste/studio-os/ring.js`).
- **Every part the OS gains goes into `studio.css` and the canvas the day it is built** (the owner, 8 Dec: "keep adding new components for the agent once we build them"), so what you are given is always the whole system. Never write a colour, a size or a corner that is not in it.
- Give every page the order above: name, figure, rows, foot. If you cannot say what the figure counts, leave the figure out.
- One size of type. Emphasis is ink against 56%, never bold and never larger.
- Draw line pictures in the set's stroke (`taste/studio-os/index.html` shows 16; draw new ones the same way: 1.5 on 34, round ends, never filled).
- Use real content: a person's own picture, the real names and the real numbers. Never use placeholder people or invented figures.
- **Never use:**
  - a podium, a race, a hero card, or tiles sized by importance;
  - a dot picture for a person;
  - a second accent, a gradient, a shadow, or a hairline between rows;
  - icons at the left of a row;
  - a centred paragraph longer than one line.

## The applications in Studio (round 38 x)

Every first page has the order above: `head()` in `os/studio.js` puts the name at the top, and the figure with what it counts where there is one. Under them come the search field and the kinds that used to be pinned under the title; the large title is hidden. In the system's own form nothing of this shows.

| Application | Figure |
| --- | --- |
| Settings, Store, Notes, Music, Arcade | none: the name, then the search field and the rows |
| Recorder | the time recorded, in how many recordings |
| Calculator | the result (its keys are the round keys) |
| Compass | the heading, under its dial |
| Missions | the points open |

There are no ornaments. The halo of round 38 x (chrome pills round the figure) was taken out in 38 z: "delete this metal thing from the design system".

## Spacing (round 38 z)

Three sliders, in Settings › Design and in the panel's Design section:
- **Gap between tiles**, for the whole system (`seam`, 0 to 16; Studio 3, Faceplate 4).
- **Gap on Home** between its tiles (`homeGap`, 0 to 24).
- **Padding on Home**, the edge round its tiles (`homePad`, 0 to 32; 12 by default).

Set at the root as `--fp-seam` and `--fp-seam-tight`, `--os-home-gap` and `--os-home-pad`.

## In Faceplate

The look Studio sets `form: studio`, `theme: studio`, typeface Inter, the glyph app icons, line small icons, the soft switch, and Missions in its studio layout. What changes by token is listed above. Where tokens are not enough:
- Every `fp-list` becomes tiles, through `--fp-list-form: tiles` (the list's style query).
- The Calculator's keys become discs and the wide 0 a capsule (`os/looks.css`).
- The agent's screen is the page itself, not its opposite (`os/agent.js`).
- Missions is written in the Studio parts directly (`os/apps/missions.js`).

## Round 40

- **The agent** is the companion's ring of dust (`os/ring.js`): 216 over "What should we make?" (28, the thin round face), 40 beside its newest words, 28 inside a key that hands work to it (`<os-ring>`). A key that hands work to the agent says **Hand to agent** and carries the ring.
- **Figures** carry their unit small at the right in 56%: "630 pt".
- **A page's name** is 17, centred; every page from the right too.
- **A problem** may be named in a quiet red, #b04a3c, the only red outside a fault: the label only, never the words.
- **Search** is a 52 tile with a round clear key; Home's bar is one tile with a black mic disc inside, like the composer.
- **A key that adds** is a black capsule in the middle at its own width, 56 high; Record is a 76 black disc with a white dot.
- **The places** and every segmented choice: the #f0f0f0 container, 56 high, the chosen a white tile.
- **The keyboard** runs straight across: no round top corners to show what is behind them.
- **Type**: ten text faces (Settings › Design › Type) and the figures rounded, in the text face, or mono.

## Round 41

- **Units** are as large as their figure, in 44%: "630pt".
- **A goal** may be named in a quiet green, #3d7a4e, as a problem in red; or both boxes tinted; or only the problem red.
- **Keys at the foot run the full width**, 63 high, black: Add, New note, Generate, Record (a white dot before its word).
- **The ring in a key** turns calmly (mode `hand`: one soft arc every 2.6 s).
- **The agent's screen is black** (`st-dark`), set as ChatGPT sets a conversation: the ring and the question in the middle, suggestions as a shelf over the composer, your words in a tile at the right, its words as text with the ring above them and three small keys under the newest.
- **A picture in a row** stands alone, never in a box of its own.

## Round 42

- **Nothing dotted.** The agent is the ring: talking, dictating, thinking ("Thinking" beside it). Silence in a recording is one line.
- **A fade above the foot**, never a hard edge: what scrolls fades out over its last 40.
- **Search**: a magnifier at the left in 50%, the clear key a 22 grey disc (#b3b3b3) with a white cross (`st-search`, `st-clear`).
- **Menus**: black, a 23 corner, rows 52 with nothing between them (`st-menu`).
- **Work in progress** is a row with the ring turning slowly at its right (`st-going`).
- **Rows** have 18 above and below their words; group names stand 28 in.

## 8 December: an explore page, and you before your GitHub name

- **Music has no Listen page** (built as an explore page on 8 Dec and taken out the same day: "horrible design"): it opens on the genres, two to a row, under the name Music, with Make a mixtape at the end; Genres and Tapes at the foot.
- **The tape line** in the player: 6 high at rest; a touch puts the tape under the finger (a tick), the line thickens to 12, a 22 knob comes up and the time beside it turns to ink; let go, they settle in 220 ms (`interactions.haptics.scrubLine`, `.st-tape`). **The volume** is a key of the page: 63 high, 19 round, its figure in the rounded light face, inset 28.
- **The genres' drawings boil** like the marker icons: their noise moves 8 times a second through 4 seeds, three noises a beat apart so neighbours do not move in step (`interactions.genreSketch`).
- **You on a board before your GitHub name** (the Mac companion's way): the last row has a dash for the place, a field "Your GitHub name" with "To see your place. It stays on this phone." under it, and the person's picture; once something is typed the picture gives way to a small dark Show me. Above the rows the leader's points. Parts `.st-join`, `.st-gh`, `.st-show`.

## 9 December: one line in a pill, and Settings on one rule

- **Words in a pill never wrap** (the owner: "instead of wrapping and the pill getting larger, add … at the end"). A row's name and its second line, a key's word, a place's name: each one line, cut with "…" at its room. The pill keeps its height. (`.st-row` spans; on the phone `fp::parts::one_line`.)
- **Settings in Studio** (the owner: "the containers don't follow consistent padding"): every row a tile 64 high, 86 with its second line; its words 26 in from both ends; 4 apart; no small rows (a choice to pick is a row like every other). A bar's figure and picture 26 in. Words on the page (a group's name, the name of a bar or a choice, a note) 28 in; a name 12 under what is above it and 8 over its tiles. Battery, Power, Storage and Date and time have the page's one figure, centred (`.st-cellfig`), not a readout at the left; no tag with a lamp. Display has no theme to pick in Studio (Studio has no colour). The steps of Updates are 86-high rows too.
- **Every foot** (interactions.foot): keys and places 12 from the screen's sides and 12 from its foot, keys 4 apart, a key's corner 19, the places' container 23.
