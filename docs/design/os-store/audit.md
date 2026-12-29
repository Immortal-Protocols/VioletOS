# The whole phone, looked through (27 December, version 22)

"Run a comprehensive audit across the entire OS to identify anything that still doesn't work, feels off, or has visual inconsistencies, pixel shifts, interaction issues, etc."

How it was looked at: the old build in the emulator, page by page; then every application of the list drawn on the Mac in its states (at rest, scrolled, empty, too much, with the keyboard, with a question over
it), light and dark. **What is called fixed here was seen in those pictures.** With this build Home, Notes, Music, Compass, the Recorder and Settings were opened once in the emulator, light only, and stand
there as in the pictures. **Nothing of it was seen on the phone, and no movement was filmed**: that is for the round that tests it as a whole.

How bad: **broken** (does not work), **wrong** (looks wrong), **better** (could be better).

## In more than one place

| What | How bad | Now |
| --- | --- | --- |
| Rows in three heights (62, 72, 86), words in them 20, 24 or 32 in; page names at three heights, large figures at two, back keys 32 and 44 wide, group names in two greys | wrong | Fixed: one set of distances, `faceplate/studio.rs` and `kit.rs`; every application reads it |
| Pages that stayed white on a dark phone: Missions, Music, Recorder, Messages, Calculator, Compass, Health, Community, Icons, Violet 3D, Chess, Arcade, Meld, and the system's own questions | wrong | Fixed: all of them are dark |
| Black over a page when a box came | wrong | Fixed in Recorder, Chess, Meld and the stores' box: the page goes out of focus. The browser still has it |
| A shadow on one side of a box, from a black key behind it | wrong | Fixed for every box (`faceplate/afar.rs`) |
| A sign and its word in a key, two keys beside each other: 10 and 4 apart | better | 8 and 8 (`shop/parts.rs`) |
| The line at the foot that says "swipe up", in some applications and not in others | wrong | Drawn nowhere now |
| "62 %" and "62%" | wrong | "62%" on Home and in My Violet as in the stores; Settings was told |
| A picture that somebody drew for an application was shown nowhere while the drawn signs are on | broken | Fixed: it comes before every set of signs |
| Two whites and two greys for words in the dark (`faceplate/dark.rs` and the exchange in `dusk.rs`): #ECECEC and #F2F2F2 | better | Open |

## Home, the lock screen, the system

| What | Where | How bad | Now |
| --- | --- | --- | --- |
| An application that does not start said nothing: one touched its tile, and nothing happened. The reason was kept for a line that nothing draws any more | Home, search, the key at the foot | broken | Fixed: the top edge says it, and why |
| A sign began 6 to 12 points further in than the name over it, each by another amount | Home, Arcade | wrong | Fixed: under its name, as far from the foot, in all five sets of signs (test) |
| The field was 52 high with a grey disc round its cross, rows had other distances and another arrow than every list | Home, search | wrong | Fixed: the field and the rows of the phone |
| The tiles were cut off over the first-run key within 16 points | Home, before Wi-Fi and the Mac are there | better | 40 points, as at every foot |
| Name, line and field stood at places of their own, the field in a corner no other field has | Home, Rename | wrong | Fixed |
| The signs beside what is new ended each somewhere else | What's new | better | Fixed |
| A question left one word alone in a line ("… use where you / are?"), was white on a dark phone, and said "the paired agent" | the system's questions | wrong | Fixed |
| The ring round the camera while the system asks is purple | the system's questions | none | On purpose: only the system can draw it, by that one knows a true question. Its edge is jagged: open |
| A tile stays pressed for as long as its application takes to start (seconds in an emulator on a busy Mac) | Home | none | As it is meant: its window comes out of it |
| A tap that fell into a moment in which Home stood still for half a second was taken for a hold: the menu came, or its edit mode, instead of the application | Home, seen in the 32-bit machine | broken | Fixed: a hold counts only if nothing waits unread that says the finger has let go |
| Black runs together with Home's thumb at the foot while the system asks | Home | wrong | Open: seen once in the emulator |
| The cards for an update and for a system from the Mac are of an earlier design (dashed line, capitals, "Personal build") | Home, only where there is no top edge | better | Open; no phone of ours shows them |

## Applications

| What | Where | How bad | Now |
| --- | --- | --- | --- |
| "Change your GitHub name" did nothing; keys only to go back | Missions | broken | Fixed: one types the name; the round key and a swipe go back |
| Its signs moved eight times a second for as long as Music was open; its volume looked like no other | Music | wrong | Fixed: they rest after two seconds; the volume is as heavy as the control center's |
| The keyboard came over every note one only wanted to read | Notes | wrong | Fixed: it comes when one touches the words |
| The first handle that cuts a recording could not be taken: a swipe back took it | Recorder | broken | Fixed |
| Notices lay over the name of the page, the agent was offered for an empty search, boxes stood loose | Recorder | wrong | Fixed |
| Pictures off the column, pills of three heights | Arcade | wrong | Fixed |
| Type sizes of its own; a grey key to send although nothing was written | Messages | wrong | Fixed: the key is there when there is something to send |
| Signs of the operations stood 2 points low; two greys and a second black nobody else has | Calculator | wrong | Fixed |
| It said "facing north" although nothing in the phone feels north; the dial turned half a degree for each point sideways; arrows to places without knowing where one is | Compass | broken | "Set by hand", the dial follows the finger, no arrows without a place. A true compass needs a sensor that no phone of ours reads |
| A sentence where the name belongs; its film never stopped | Health | wrong | Fixed |
| A tile that looked as if one could touch it | Community | wrong | Fixed |
| Words for Violet about a picture that never came back; with thirty applications not all could be reached when a picture asks whose it is | Icons | broken | The words are gone, and all can be reached. Violet cannot give a picture back to Icons: open |
| Capitals and technical words, five colours, a Home key of its own | Violet 3D | wrong | Fixed |
| Both lamps for whose move it is were black; black pieces not to be seen in the dark; the list of moves came without a movement and could not be swiped away; "Export PGN", "/data/chess.pgn" | Chess | wrong | Fixed |
| The end of a run was a box of an older design | Meld | wrong | Fixed |
| Home and Pause stood under the time and the charge; "HULL BREACHED", "SAFE LANDING: V < 48 H < 28" | Moon Lander | wrong | Fixed: the phone's box, one key, plain words |
| It could not be paused, and went on under fire the moment one came back | Hypernova | broken | Fixed: a key, and it waits when one leaves |
| **The browser never got the phone's look.** Its start page and bar were drawn for it on 9 December; a later change put another set round it, and the drawing is in no build (`ladybird/src/studio.rs` is used by nothing). Capitals, five colours, "0-JS", "Mac WKWebView", black over the page, no soft edges, white in the dark | Ladybird | wrong | **Open.** The largest thing on this list. It is not in the phone's image; who takes it from the store sees it |
| The same for Maps: rows of 44, an older menu, a card with a line round it, "©" over the map, no dark | Maps | wrong | **Open.** Not in the phone's image either |

## Parts that others work on: only seen

| What | Where | How bad |
| --- | --- | --- |
| The page that pairs a Mac cannot be swiped back | Violet | none: it is the first page there, and from a first page a swipe leads nowhere in any application |
| It stood empty and white for more than three seconds at its first opening | OS Store, emulator | wrong |
| "21,556pt": no room before the unit | App Store and OS Store, leaderboard | better: fixed |
| The sign in the row "Rounds" stands about 8 further left than those over it | App Store, Add an app | wrong: fixed |
| Signs in both stores and in My Violet are the phone's, not the picture somebody drew for an application | App Store, OS Store, My Violet | better |

## Still open, the most important first

1. The browser in the phone's look: its start page, the bar, tabs, bookmarks, history, the page for an error, the player; soft edges and dark pages with it. It can be built and tested on this Mac beside the
   repository, with the Rust that is there: Ladybird's parser without the header it writes for C++ (`cbindgen` is not on this Mac), and with two features of the compiler switched on (`RUSTC_BOOTSTRAP=1`).
2. Maps in the phone's look.
3. Everything above seen on the phone, and the rest of it in the emulator: how pages come and go, the pull to search with the higher field, the box of a game, a question in the dark.
4. One scale for words in the dark instead of two.
5. The small things in the two stores and My Violet above.
6. A picture from Violet for Icons.
7. The black at Home's foot, and the jagged ring, while the system asks.
8. Not looked at: the lock screen with a passcode and with notices, the keyboard's own pages, what is seen when an application crashes, a phone without a network for a longer time, very large type.
