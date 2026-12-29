# OS Store and App Store: the design

Status: versions 8 to 28 (24 to 29 December 2026) are built for Violet OS; every number in bold is what a phone shows. What versions 24 to 28 (numbers 860 to 1081) are is in [v24](v24.md), [v25](v25.md), [v26](v26.md), [v27](v27.md) and [v28](v28.md), each with a table or list of its numbers; the next free one is 1082. How it works: [docs/os-store.md](../../os-store.md), the
top edge: [apps/open/topedge](../../../apps/open/topedge/README.md), the agent: [docs/agent-protocol.md](../../agent-protocol.md).
What the owner chose and turned down: [settled.md](settled.md).

See it: `node ~/.claude/skills/refine-taste/session.mjs serve companion/mac/taste`, then open `/os-store/`. Two pieces are live phones to tap
through, one for each store; the others are every screen at 360 × 800, each with its number. The look is the base Studio skin, extracted
in `companion/mac/taste/violet-studio` from `docs/design/studio` and the values in `apps/lib/violet/src/faceplate/studio.rs`.

## The rule

**Whatever people make runs on a phone, so every picture is one whole phone.** Never a part of it, never another shape, and nothing
round it; only its size changes. Both stores use the same parts (`violet::shop`).

## The screens, by number

Where two numbers answer the same question, the first is what is built.

| Number | Screen |
| --- | --- |
| **1**, 2 | OS Store, first page: New as names, the categories as tiles, full systems as phones. 2 has Sound as a category |
| **3**, **4** | Looks, two phones across and three. The key top right switches |
| 5 to 8 | Animations, Gestures, Fun, Other: the boxes of New |
| **9**, **10** | Full systems, two across and three |
| 11, 12 | A change: one phone in the middle; its forks, and Mod |
| **13**, 14 | Installing: a flower grows in the phone, or on a page of its own |
| 15 to 18 | One restart; it is on, with Undo; installed; a fork |
| 19, **20**, 21 | A full system: the same page. Its parts as names, or as phones |
| 22 to 24 | Mod: Violet opens with the link and the request written; it works; before and after |
| **25**, 26 | Adding yours: the newest first, or all of yours |
| 27 to 30 | Getting it ready; your page; change the words; it is in |
| **31**, 32, 33, 34 | Time Machine, the phone in the middle: a ruler under it, a dial, days, dates on the phones |
| 35 | Go back |
| **36**, 37, 38 | Time Machine in Installed: three phones, depth, a tile |
| 39 to 45 | App Store: first page, Games three and two across, an app, Installed, adding yours, it is in |
| 46 to 50 | Search, nobody made it yet, the leaderboard, a person, a phone touched |
| 51 to 55 | Whole pages, from top to foot |
| 60 to 89 | Version 7: the top edge is a liquid. At rest, pulled down, what it says while Violet works, twelve messages |
| 90 to 95 | Version 7: five first pages for the App Store, and the OS Store with the same names |
| 96 to 102 | Version 7: stars that are given; Edit; Installed |
| 103 to 107 | Version 7: Mod in the tree of forks |
| 108 to 113 | Version 7: Time Machine without fades; Go back; the corner |
| 114 to 139 | Version 7: the agent, from pairing to the finished change |
| **140**, 145 to **158** | Version 8: the top edge, live, and what it says: a timer, the volume, charging, little left, music, a person, it is on, a new Violet, a question, ready, installing, the Mac asleep, Listening, Thinking |
| **141**, 142 to 144 | Pulled down, with four kinds of sliders. The system's own is built; Violet's ring stands where the torch is drawn, until a phone has one |
| **160**, 159, 161 to 163 | App Store: 91 with the signs of 95; at the thumb; the signs for apps; the OS Store; Installed |
| 164 to 166, **167**, 168 | The page of one thing; Mod under the forks as before, or as one of them |
| 169 to 172 | Yours; Edit at the top: pictures, name, line, category, text |
| **173**, 174, 175 | Time Machine: the phones of 108 with the wheel of 111; Go back floats; a corner before and now |
| 176 to 201 | The agent: live, pairing, the Mac, who answers, first page, typing, talking, thinking, building, what it did, a question |
| 202 to 212 | Version 9, the App Store: what is behind the phone key, how the search opens, words without signs, two in a row. None is chosen yet |
| **213** | Version 9: the volume with weight, to be dragged |
| 214 to 216 | Version 10, Settings: three first pages with its eight places, as boxes, as names, or your phone first. None is chosen yet |
| 217 | Version 10: all of Settings, to tap through |
| 218 to 229 | Version 10: Connections, Look, Sound, Violet, Apps, one app, Lock, Battery, This phone, Time and city, not built yet, Look in the dark |
| 230 to 232 | Version 10: the search brings the control itself; nothing found |
| **233** to **235**, 236 | Version 10: pages flow free to the glass: the App Store, Made by you, a long page of Settings; beside it a free foot |
| 237 to 313 | Version 11: the OS Store and the App Store free at the top, icons, the control center with a night light, the agent talking, dark pages, the greys, keys that answer |
| 314 to 357 | Version 12: installing without Remove, the agent's field, keys that answer, the control center as wide as the glass, the liquid in five sizes, My Violet, opening and closing, four sets of icons |
| 360 to 363 | Version 13, the control center: keys first with Violet in the drop, as wide as the glass or hanging; Violet first |
| 364 to 366 | A slider under the finger: all of it a little larger; a line that gets thick; only its end |
| 367, 368 | Talking to Violet: one bar at the foot, smaller words in the middle; the last words large |
| 369 to 379 | The top edge, as wide right of the camera as left of it: a word, under the camera, one on each side, looking, tapping, Undo, an app that comes, timer and music, charging, two at once, deleting |
| 380, **381**, 382, 383 | My Violet: your phone in the middle; Violet, then rows; tiles; your apps |
| **384**, 385 | The versions of an app: whole phones side by side; one behind the other |
| **386**, 387 | Violet and the Mac: one band, no dots; battery and storage: one figure, strokes under it |
| **388**, 389 | Opening and closing an app; swiped home (that the tiles give way and flow back is out since version 15) |
| **390**, 391, 392 | Version 14, the control center without anything at the glass's sides: as wide as the glass, hanging, hanging without the drop |
| **393** | A slider, calmer: one point larger, three past its end |
| **394**, 395 | A key under the finger: it gives in a little; or it comes up a little |
| **396**, 397 | A key of the keyboard: its letter over the finger in one soft shape; or only the key |
| **398** to **400** | Talking with more room round the ring; dictating without a cursor and without a ring round the microphone; the list of models goes into its key at once |
| **401**, 402, **403** | The top edge with more room: Violet with her word; one on each side; a timer and music as sign and figure |
| **404**, **405** | An app says something; a word flows open into Violet's page |
| 406, 407, **408** | Violet looks: the page gets darker once, as in a breath (softer: 428); or only the word. She touches: a soft round mark |
| **409** | Deleting an app: nothing flies anywhere |
| **410** to **412**, 413 | My Violet: your apps as rows; battery; storage; one figure over all of the page |
| **414**, **415**, **416**, 417 | Version 15, the way back: Violet up into the top edge, or back into the side; an app into its tile while Home stands still; the same, Home a little closer |
| **418**, 419, **420** to **425** | The top: a light through her word, or her voice lifts the letters; two things at once; a sign and a figure; undo; a question; Violet works; a message |
| 426, 427, **428** | Violet looks: a soft blur from the top, from below, or one breath, which was chosen |
| **429** | Deleting an app, its sign without a box |
| **430**, 431, 432, 433 | An app is fetched: its picture comes into focus; it clears from its foot up; a shade moves through the key; one fine line round the picture |
| 434 | The control center as wide as the glass, its lower edge a straight line with a bell in it (now 437) |
| 435, 436, **437** | Version 16, the control center's lower edge: one round curve from side to side; a wide wave; a wide hill with round corners beside it, which was chosen |
| **438**, **439** | The same pulled far at the side; and with something going on |
| 440, 441, 442 | Violet comes and goes, always the same round body: from the top and back up; her word flows open; from the right side and back (now 445, 453, 448) |
| **443**, **444** | Violet's ring, the real one: in keys, and on her page |
| **445**, 446, 447 | Version 17, Violet from the top is a liquid one takes hold of: with a full head; longer; soft and wide |
| **448**, 449, 450 | The same from the right side, wherever the finger is |
| **451**, **452**, **453** | The control center with the edge of 437; the same pulled at the side; her word flows open |

| **454** to 467 | Version 18: the control center lies still and the edge uncovers it, coming as in **460**; a card (458); a word left of the camera and its sign right (**463**, **465**); an app opens softly (**466**) |
| **470** to 479 | Version 18, the agent: first the model, then the effort; Mod an app as rows (**472**); a flower while an app is built (**475**); keys that answer (**478**) |
| 480 to 484, **485**, 486, 487, **488**, 489 | Version 18, My Violet: an app's page; storage; adding an app |
| **490** to 499 | Version 18: text one takes hold of, its menu, the letter over the finger (**495**), the space bar leads the caret (**497**) |
| 500 to 551 | Version 19, a liquid that branches: Violet as one body with four things (**503**), a plant (**513**), a line between the phone as it is and with a change (**530**), until you lock it (**531**), a row that was taken away (**546**) |
| 552 to **583** | Version 20: those picks, drawn again as they are built |
| **590**, 591 | Version 21: the control center into focus, no shade anywhere, four keys; all of it at once |
| **592**, **593**, **596** | The slim one, with room at both sides: hanging; with wide keys; on its page in the store |
| **594**, **595**, **597** | Violet at the thumb: always there; over an app; on her page in the store |
| **598** | The swipe back: a page as a card with the glass's corners |
| **600**, 601, 602 | Version 22: what scrolls goes softly out of sight at both ends, out of focus and paler; as lightly as iOS has it; only paler |
| **603**, 604, 605 | The line at the top: lines with round ends; her dots; drops |
| 610, 611, 616 | Violet's new ring: a liquid; a scribble; a drop that writes. Every state of each side by side: 612, 613, 617; where it lives, small: 614, 615, 618. All turned down: the ring she always had stays |
| **630**, 631, 632, 633 | Text one takes hold of, as glass: a menu like smoke; clear; black; over pictures |
| **634**, 635, 636 | What stands over the finger: a lens for one line; a round one for three; the line itself rises |
| **637**, 638, **639**, 640, **641** to 643, 644, **645** | Copied (a light runs through; the words lift), pasted (they get clear; poured out of the caret), cut; a password; at the sides; hold, slide, let go; all of it, line after line |
| **650**, 651, 652 | App Store, its head: one box that folds; one row; a black drop |
| **656**, 657, **660**, 661 | Time Machine: a black key at the foot of the OS Store, or a tile; going in through the dark; on a thread |
| **670**, 671, 672 | Settings, the first page: twelve rows, what matters first; five that open; the phone tells |
| **673** to **699** | Every page of Settings |
| 700 to 712 (turned down) | Violet woven into the phone: the four moves (pull, join, pour, keep), point and say, circle it, two become one, keep an answer, give it to her, three drafts, take it back, melted, when and then, pull it shorter, carry it over, come back later |
| 720 to 735 (turned down) | Her page: one field, how hard, held it offers, answers that are things, while she works, all talks in a pile, what she knows, one body, as long as you pull it, put right, what goes with it |
| **740** to **756** | Films of what was built out of version 22, drawn by the phone's own code or filmed in the running system |
| **760**, 761, 762 | Version 23, what scrolls: half as far and lighter; only under what stands there; only paler |
| **763**, 764 | What lies behind a box: softly out of focus; only a shade |
| **765**, 766, 767 | The line at the top: the charge with its figure in it; without a figure; only its outline |
| **770**, 771, 772, **773** | An app that is held: the tile lets Edit, Delete and Open source out over itself; on the tile; round the finger. All tiles move, trash and open source at the foot. Since version 24 a held tile leads straight to 773, and the trash says Remove; the other three are out |
| **780**, **781**, **782**, **783** | Text: the black menu, the lens and a light through what is copied, on white and in the dark; pasted, cut, all of it; Smoke, a change in the OS Store |
| **790**, 791, **792**, **793** | The volume's keys held: its line in the card; or upright, where the keys are. The slim control center pulled on to Violet; her ring at the thumb |
| **800** to **805** | Violet's ring is a system: every state, large; small, where it lives; she makes an app; a new version; how hard she thinks; the letters of our marker |
| 810, **811**, **812**, **813** | How hard she thinks: the key is a slider; or, built since version 24, in the list of models. The key at the right turns its lines; the code for a Mac |
| **820**, **821**, 822, **823** | What is thrown away goes under the edge and comes back out of it: a note, pulled back; a chat, touched; only a low hill without an arrow; several, one after the other |
| **830** to **833**, 834 | App Store: all of its head stands; the page of an app, from My Violet too; Update in the place of Open; its versions, one opens; or as phones |
| **840** to **843**, 844 | Time Machine: phones and a wheel; its key in the OS Store; a clock turned back, drawn with our marker; Smoke, for the text menu; only the phones |
| **850** to **856** | Settings as rows: Wi-Fi, a network, Violet, Display, Night light, Date and time; the other pages |
| 860, 861, 862, 863 | Version 24, a plan in the talk while it is built: the list ticks itself off, the flower under it; side by side; one line that opens; the flower large |
| 864, 865, 868, 870 to 872 (turned down) | What one can do with a plan: push a step aside, say something about it, move it. The first island with Building |
| 866, 867 | Done, the flower is the app; what she reads and writes, as pages |
| **873**, **874** | The flower: how it grows; as a sign |
| 880, 881, 882, **883** | While it charges: a plain bolt before the charge; behind it; no bolt; inside, right of the figure ("like on iOS") |
| **885** | Home: held, all of them move; a smaller foot, Remove, no edge round the tile in the hand |
| **890**, **891**, **892** | The island at the top: Building in balance; from one word to the next; pulled, all of the edge, and back |
| **893** | A plan that is built, as one line with her ring |
| **894**, 895 | Her field: larger, the sign pops in; or one round line at rest |
| 896, **897**, 898 | The keyboard: one tone; rounder and closer; only letters |

Built and in no screen of the canvas: two changes that do not fit, with the way round it; putting changes back after a new Violet;
what a phone's image will lack; older versions of an application; an application by its address on GitHub.

## Different from the canvas

- **Stars.** The store reads GitHub itself, without a server, so a star is a star there and is given with one key. Rating from one to
  five, as drawn, comes with the service (`tools/os-store/worker.mjs`), which is written and tested and not online.
- **App Store.** Everything in it is real: the applications under the topic `violetos`, with their makers, downloads and forks. One
  without a picture shows a phone with a sign on it until its maker adds `phone.png`.
- **Made by you** is what stands under your name on GitHub, and what you made with Violet and have not put there yet.

## The liquid (version 7)

`companion/mac/taste/os-store/liquid.js` is all of it and stands alone. One field of distances: the inside of the phone's frame, the body
that hangs from it, drops that leave it, and the bell a finger pulls, joined by a smooth minimum. The outline is traced from that field in
each frame, and what stands in the liquid is cut by the same outline. So necks, arches and splitting are never drawn. To build it natively:
the same field in a shader or on the CPU over the top 200 lines, the same springs, the same numbers (`G7` in `v7/top.js`).

## Sample content

On the canvas only: stars, installs, downloads, forks and the makers other than those on the leaderboard are examples, and so are the texts.
