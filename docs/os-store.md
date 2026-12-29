# The OS Store

People change Violet with their agent: how the volume looks, the keyboard, an animation, a whole look. The OS Store is where such a
change goes, and where others get it. This page says how that works. What it looks like and why is in
[docs/design/os-store](design/os-store/README.md); what its owner chose, in [settled.md](design/os-store/settled.md).

## The one idea

**A phone is one VioletOS and a list of changes.** Each change is a GitHub repository at one commit. Installing, removing and going
back are the same act: build the system for another list, whole, from its sources, and restart into it. Nothing on a phone is ever
patched in place, so

- everything can be taken out again, and what was there before is there again;
- Time Machine is a list of lists: any earlier one can be built again;
- two changes either fit, or the store says which two do not, before anything reaches the phone.

A system says itself what it is made of: `/etc/violet-changes.json`, put there by the builder. The store reads that and nothing else,
so it is right after a restart, a removal or a way back, whoever did it.

## A change

A repository with four small files and the topic `violetos-change`:

| File | What it is |
| --- | --- |
| `violet.json` | its name (24 letters), one line (28), a text, its category, which part of the phone it changes, its sign, what it was modded from |
| `change.patch` | the change itself, against the VioletOS it was made for |
| `phone.png` | a whole phone with it, 360 by 800, taken by the builder; up to two more beside it (`phone-2.png`, `phone-3.png`), which its page shows by a swipe |
| `README.md` | the same words, for who comes by on GitHub |

A **whole system** is the same with `"kind": "system"` and the changes it is made of in `with`. Its parts can be had one by one.

Each **part** of the phone holds one change: look, animations, gestures, volume, keyboard, home, lock, notifications, sounds. A second
one for the same part takes the place of the first. `other` is no part; any number of those fit side by side.

A change may touch the applications, the shared library and the parts of the runtime that show and move things. It may not touch
what lets a phone go back, its keys, its lock, its permissions, or anything that runs on the Mac (`may_touch` in
[tools/os_store.py](../tools/os_store.py)).

## No server

Everything is on GitHub, and every phone reads it there itself ([hub.rs](../apps/open/osstore/src/hub.rs)):

| What the store shows | Where it is |
| --- | --- |
| The list | GitHub's search for the topic, one question. For what is new since: the newest commit, and `violet.json` at it |
| Pictures | `phone.png` at that commit |
| Stars, forks | GitHub's stars; forks by what a change says it was modded from |
| Installs | How often the file of its release was fetched. A phone fetches it once, when it first runs the change |
| Checked or not | [docs/os-store.json](os-store.json) in this repository |

**Being checked.** A change to the system runs with the system's rights, so a new one is first seen by its maker alone. Who looks after
the store reads its patch, then runs

    python3 tools/os_store.py take OWNER/REPO

which builds it, starts it on a test phone and writes its commit into `docs/os-store.json`. Merged, every phone offers it, at exactly
that commit. A newer commit is offered when it was taken too.

[tools/os-store/worker.mjs](../tools/os-store/worker.mjs) is a service that does the reading once for all phones and adds ratings from
one to five. It is not needed and not online. A phone uses one when `osstore.url` names it; the emulator uses
[host.mjs](../tools/os-store/host.mjs) when it runs, which is how all of this is tried without putting anything on GitHub.

## What happens on a tap

**Install** — the store asks the paired Mac for a list with one change more. The Mac builds it (about 40 seconds, 2 when it was built
before, about two minutes the very first time), starts it once on a test phone without a window, and gives it to the phone. Restart, and Home says it is on, with Undo.

**Remove** — a list with one less. It stands on the page of the change, and in the list of all that is on the phone, behind the round key in
Time Machine's corner. The store has no place of its own for what is installed.

**Time Machine** — the list of another day. Home writes down every system that starts ([changed.rs](../apps/open/home/src/changed.rs)), so
none is missing when the store was closed for a while.

**Mod** — opens Violet's agent with the repository and the request already written. The agent copies the change into a checkout of its
own, edits it there and saves it as yours ([tools/agent-workspace/AGENTS.md](../tools/agent-workspace/AGENTS.md)).

**＋** — what you made with the agent is there already. Install puts it on your phone, in the store or not. Add to the store builds it,
tries it, takes its picture and shows you its page. One more tap and it is on GitHub under your name. Until then it stands in the store
for you alone, in its category and with a page of its own. The agent has the same key under what it has just built,
and it leads to that very page.

**Edit** — in the corner of your own page. Five things are yours, and only those are there: up to three pictures, the name, the line under
it, the category and one text. The one you touch stays, the others step back. The plus asks what the next picture should show: Home, or
one of the applications on the phone; the Mac starts the change on a test phone, opens it there and takes the picture (`shoot`). The Mac
has all of it before anything is published.

**A star** — is one on GitHub, given and taken back there in your name by the Mac (`star`, `star --off`). If GitHub refuses, the star goes
back and one line says so. A star you gave on the web the phone does not know of: its key starts empty.

**After a new VioletOS** — an update brings no changes with it. Home says so once ("Violet is new, without Night"), and its key leads
to the store's first page, which says what is missing and puts it back with one more. In the emulator a newer Violet Agent is such an update.

**When a maker has a newer one** — the store's first page says so right under its search, with Update, and so does the change's own page, with
what is new. How far the Mac is with something, and that one restart is missing, stand there as well; mostly nothing does.

A change has one key, and nothing on its page changes its place while it does its work: Install, then Installing with how much of it is
done, then Restart, then On your phone. Meanwhile the picture over it is out of focus and comes back into it ([below](#something-comes)).
One line under the key says where it is. Remove is another key, under it, and never where a finger has just installed something.

## What comes with the phone

Some parts of the phone come in more than one form, and the store has them beside what people made ([ships.rs](../apps/open/osstore/src/ships.rs)).
Of each part one form is on:

| Part | Forms | Setting | Who draws it |
| --- | --- | --- | --- |
| Icons | Violet's own; **Loop**, **Crayon**, **Pebble**, **Thread** | `fp.iconTheme` | every sign of the phone ([sets.rs](../apps/lib/violet/src/faceplate/sets.rs)) |
| Control center | **Hill** (from side to side, as the phone comes), **Slim** (room at both sides), **Wave** (from side to side, its lower edge one wide wave) | `fp.control`: `hill`, `slim`, `wave` | [topedge](../apps/open/topedge/README.md) |
| How Violet comes | out of the side, as the phone comes; **At your thumb** (she sits at the foot of Home; touched, four things to choose); **From below** (nothing sits there: a finger pulls her up out of the glass's lower edge) | `fp.violet`: `side`, `thumb`, `below` | [topedge](../apps/open/topedge/README.md) |
| The button she sits in | a plain black round, as the phone comes. Lit by her: **Her own light** (round her, and a rim where it passes), **Black inside** (all outside her ring is lit), **Far side** (the light lands on the edge across from it), **Once round** (it runs along the edge), **Grey by day** (on light pages the button is grey, her ring black and her light white). Something else: **A drop** (it stands on the glass's lower edge, one liquid with it), **Only Violet** (her dust on the page itself, no button), **A small tile** (as Home's, with their gap), **A hole** (the page is cut open, and she is deep in it). Each of them brings the button: she stands at the foot of Home as soon as one is tried or put on, with At your thumb or without, and is gone again with it if she was not there before. (How she comes when the side key is held is only what the row above says. With From below it is this button that a finger from below finds.) | `fp.button`: `plain`, `lit`, `brim`, `across`, `turn`, `day`, `drop`, `bare`, `tile`, `hole` | [topedge](../apps/open/topedge/README.md) ([lit.rs](../apps/open/topedge/src/lit.rs), [thumb.rs](../apps/open/topedge/src/thumb.rs)) |
| Her black at the side | only where she is called there, by the side key or a pull, as the phone comes; **At the side** (it stays there while she listens, wherever she was called) | `fp.side`: `called`, `stays` | Display ([Violet from the right side](../system/compositor/README.md#violet-from-the-right-side)) |
| The menu over a word | black, as the phone comes; **Smoke** (like dark glass: what lies under it shows through) | `fp.textmenu`: `black`, `smoke` | every application, with the toolkit's own words ([select](../apps/lib/violet/src/select/mod.rs)) |
| The volume | beside its keys, as the phone comes; **Volume card** (in a card at the camera) | `fp.volume`: `side`, `card` | [topedge](../apps/open/topedge/README.md) |
| The keyboard | the phone's own; **Round keys** (rounder, a little larger, closer to each other, in the same room); **Open letters** (no box round a letter); **Black keys** (white letters on black, by day too) | `fp.keyboard`: `own`, `round`, `open`, `black` | every application, with the toolkit's keyboard ([keyboard.rs](../apps/lib/violet/src/keyboard.rs)) |
| The word a space writes, over the keys | in all of the ink, as the phone comes; **Liquid words** (the tray's upper edge sinks round it, in the colour of the page over the keyboard; it follows a finger along the row, and goes up with the word at the space) | `fp.words`: `plain`, `liquid` | every application, with the toolkit's keyboard ([liquid.rs](../apps/lib/violet/src/keyboard/liquid.rs)) |
| The light pages | white, as the phone comes; **Ivory** (the owner's own light until version 14: `look::elfenbein`) | `fp.pages`: `white`, `ivory`; putting it on also sets `fp.theme`, `fp.ground` and `fp.box`, or at night `fp.day`, so that the next morning has it | every application, with the look's own tones (`look::by_day`) |
| The sliders | with weight, as the phone comes: they pass their place once and give at their ends; **Firm sliders** (nothing passes, nothing gives) | `fp.sliders`: `weight`, `firm` | every application, with the toolkit's slider ([slider.rs](../apps/lib/violet/src/faceplate/slider.rs)) |
| The battery at the top | its number in it, and a bolt over its middle while it charges, as the phone comes; **Plain battery** (no number); **Small bolt** (the number stays while it charges, a small bolt beside it) | `fp.battery`: `figure`, `plain`, `both`; the runtime tells Display with the minute (`BAND_PLAIN`, `BAND_BOTH`) | Display ([status_band.rs](../system/compositor/status_band.rs)) |
| The page behind what comes over it | a shade darker, all of it alike, as the phone comes: behind the control center, Violet at the thumb, the island opened, a question of the system, and for a breath as she begins to listen or looks; **Out of focus** (behind the control center blurred under a grey veil, as far as one pulls; and as she listens or looks blurred for that breath) | `fp.behind`: `shade`, `focus` | [topedge](../apps/open/topedge/README.md) |
| Her word at the top | the word, then her ring, as the phone comes; **Ring first** | `fp.herword`: `word`, `ring` | [topedge](../apps/open/topedge/README.md) |
| An app while Violet makes it | her ring, which closes as far as the work is, as the phone comes; **Flower** (hand-drawn, it grows out of a seed as far as the work is) and **Blossom** (a bud that opens), both a film of lines ([flower.rs](../apps/lib/violet/src/faceplate/flower.rs)); **Dots** (they leave her ring and set down as the outline of the app) | `fp.work`: `ring`, `flower`, `blossom`, `dots` | whoever shows an app that is made asks one place ([made.rs](../apps/lib/violet/src/faceplate/made.rs)) |
| What stands over a finger that pulls an end of marked text | a glass, as the phone comes; **Plain lens** (the words large on plain grey) | `fp.lens`: `glass`, `letter` | every application, with the toolkit's words ([letter.rs](../apps/lib/violet/src/select/letter.rs)) |
| The words of a talk | up to three lines in the middle, then the next, as the phone comes; **At the left** (every line begins at the left and stays where it is, up to nine of them) | `fp.talk`: `middle`, `column` | [Violet](../apps/open/agent), with the toolkit's words ([words.rs](../apps/lib/violet/src/faceplate/words.rs), [block.rs](../apps/lib/violet/src/faceplate/words/block.rs)) |
| The first page of the OS Store | all of it, two across, as the phone comes; **Wall** (three across, only names under them, a check before what is on the phone); **By part** (your phone as it is now, then what can be changed, part by part, under small words) | `fp.osfront`: `all`, `wall`, `parts` | the store itself ([wall.rs](../apps/open/osstore/src/wall.rs)): only how the looks stand; the foot, the search and every page behind are the same. Tried, the store goes back to its first page by itself |

They are by Leanderlorenzo, made in this repository, which not everybody can read, so there is nothing to star, fork or count, and their pages
show none of that. The store never asks GitHub about them. Hill is "On your phone" from the start: it is there whenever no other control center
is, and it is no change (Time Machine does not count it).

**What stands in the control center** is a change like these, though nobody has it from the store: whoever has the phone puts it together there ([topedge](../apps/open/topedge/README.md), "The control center"). It is one setting, `fp.controls`, and its
address says all of it (`own.controls/w+nd-L-S`). It is among what is installed as "Your controls", where Remove makes it what the phone comes with, and is a step of Time Machine, which puts back what stood there. The store notices it when it is opened: what was changed twice
between two visits is one step.

Install puts one on **at once**, for the whole phone: no Mac, no restart. Everything else is as with any other change:

- Putting one on takes the other of its part off. Remove stands where Try stood, and brings back what was there without it: for icons those that were there
  before the first set (`/data/osstore.icons`), for the others the form the phone comes with.
- Each is a step of Time Machine, with its picture. Where nothing but these differs, Go back is at once as well. With an older system what was on
  that day comes on at the restart. None of them is ever in a list the Mac builds.
- The top edge says "Slim, On your phone" with Go back for 8 seconds. Home says that and does it ([changed.rs](../apps/open/home/src/changed.rs)):
  the store may not speak there, nor change the look from behind another application.

A new form needs a value in `look::OPTIONS`, a line in ships.rs and in `worn::PARTS`, two pictures, and whoever draws it to read the setting. A test in ships.rs
puts each of them on and off, by day and at night, and starts the phone again in between.

They are what the owner liked at some time and the phone is not (28 December: "all variations we liked, put them in the OS Store so we have more variations there").

### Try it first

What can be put on at once can be tried: a second key, Try, beside Install. It is on, Home comes to the front, and **what is tried shows itself**: the
control center comes down, or Violet opens at the foot. When that has gone again (icons: once one has looked at them) the top edge asks, Go back or Keep,
and has its name there until the phone is locked. What is not to be seen on Home leads to where it is (`seen_in` in ships.rs): Smoke to Notes.

- **Go back**, at the top edge or on its page, or **locking the phone**, puts back exactly what was there.
- **Install**, in the same two places, lets it stay, as if it had been installed in the store: it is a step of Time Machine from
  then on.
- A **restart** in the middle of it puts back what was there: Home wrote that down first (`/data/home.trying`) and looks there before it draws
  anything.
- One thing is tried at a time. A second one begins when the first has gone back.
- Whoever chooses something else for that part of the phone meanwhile (in the store, in Settings) has chosen: then nothing is put back.

Until it stays it is not installed: Time Machine says what was there before, and so does the left side of the phone on its page.

The store and Home say this to each other in files that a restart takes away ([worn.rs](../apps/lib/violet/src/shop/worn.rs)): `/tmp/.osstore.worn`
is what the store wants, `/tmp/.osstore.tried` what is only tried now, `/tmp/.osstore.turned` when Home last changed something for good. That the
phone was put away is said by the runtime, which answers `("try", "lock")` to whoever let something be tried
([toplayer.rs](../runtime/open/toplayer.rs)).

### As it is, and with it

The phone at the head of a change's page shows both: on the left the phone as it is now, on the right with the change, and between them a straight
line with a drop in it that a finger pushes sideways ([seam.rs](../apps/open/osstore/src/seam.rs)). At the ends of its way the line runs into the
phone's body and only half of the drop still looks out. A finger has it within 28 of the line; anywhere else a finger to the right is the way back,
and a touch fills the screen with the picture that was touched. No words say which is which.

The line never stands on what matters. It waits in the middle, but where the middle is what one came to see (Violet at the thumb) it waits at the left
end, all of the new one is seen, and its drop looks out at a height where nothing is (`One::cut` in ships.rs).

What is on the left:

| The change | On the left |
| --- | --- |
| an icon set | Home as it looks now: with the icons, or the look, that came last |
| a control center, how Violet comes | the form that is on |
| something people made whose picture shows Home (`show` of its `violet.json` leads nowhere else; of an older list: a look, or Home) | Home as it looks now |

It is not there when the change is on the phone already, when its picture shows an application, and when it has more than one picture: those a finger
turns. When it is installed the line goes out at the left.

### Their pictures

    tools/osstore_pictures.py --all DIR                                                  # all of them anew, once anything on the phone looks another way, packed; and DIR/sheet.png, each beside the old one

That is these, one after the other:

    cd apps && HOME_ICONS=DIR cargo test --release -p home home_with_each_icon_set       # Home, with each of the icons
    cd apps && TOPEDGE_STORE=DIR cargo test --release -p topedge what_the_os_store_shows # both control centers, Violet from both sides
    cd apps && NOTES_STORE=DIR cargo test --release -p faceplate-notes what_the_os_store_shows # the menu over a word, black and like smoke; both keyboards; the words over the keys
    tools/osstore_pictures.py DIR                                                        # the store's pictures of all that is in DIR
    tools/osstore_pictures.py --line                                                     # the phone's line at the top anew, on all of them

The applications draw them themselves; none is a photograph of a screen. What an application cannot draw yet is a stand-in from the canvas
(`apps/open/osstore/src/ships/stand-in`), and the tool says which are left.

### The icon sets

They are drawn in [companion/mac/taste/os-store/sets](../companion/mac/taste/os-store/sets), one file each with every sign as lines and
shapes. A new sign has to be drawn in all four; a test of the toolkit names the one that is missing.

    node tools/build_sets.mjs sheet DIR      # all signs of each set on one page, to look at
    node tools/build_sets.mjs                # apps/lib/violet/marks/set-*.bin, about 38 KB for the four

## The first page

Its head stands: the name, the two round keys and under them the search, 52 high, as in the App Store; what scrolls goes softly out of sight under it. New stands first, as four whole
phones, two in a row, so one sees at once what each of them changes; the arrow leads to all that is new. Then the categories. What comes with the phone is there before the store's list has
come, and without a network. At the foot stands one black key, Time Machine.

Its sign, a clock that is turned back, is drawn with the marker as Home's signs are (`time` in [scribbles.js](../companion/mac/taste/os-store/scribbles.js), made by `node tools/render_signs.mjs add
time`), at its own size for that key (`signs-56.bin`), and draws itself once as the store comes. My Violet and the top edge have the same one.

## Between the phone and the Mac

The store never talks to the Mac itself. It writes what it wants to `/tmp/.osstore.ask` and rings the Agent
([apps/open/agent/src/store.rs](../apps/open/agent/src/store.rs)), which carries it over its encrypted link as `{"t":"store","ask":…}`:
`build`, `restart`, `cancel`, `undo`, `mine`, `prepare`, `words`, `publish`, `star`. The Mac
([OSStoreHost.swift](../companion/mac/VioletAgent/OSStoreHost.swift)) runs the builder and answers with `store_job` (how far it is, or why it
ended), `store_mine` (what was made there) and pictures. The Agent keeps the job across a restart.

Another application says what the store opens at in `/tmp/.osstore.show`: `installed` (Home, after a new Violet), `time` or `time/N` (Time
Machine, N steps back; My Violet), `made/ID` or `publish/ID<TAB>NAME` (the agent). The App Store reads the name of an app from the setting `ui.store`: `ID` is
its page, `ID@NUMBER` that release of it, which the store fetches at once and puts in the place of the one that is here.

In the emulator the Mac starts the finished system itself. A real phone takes it only the way every system of its owner's goes
([agent-protocol.md](agent-protocol.md)): signed with the owner's key, into the other slot, read back and checked, after the phone's own
question with the passcode. If it does not start, the phone goes back by itself.

## The builder

[tools/os_store.py](../tools/os_store.py) works in a clone of its own under `build/os-store`. It puts the changes in one after the other
(`git apply --3way`), and runs the compilers in a sandbox without a network and without a view of the home folder. Violet Agent brings
everything it needs but VioletOS's source.

    python3 tools/os_store.py mod OWNER/REPO --into DIR      # VioletOS with that change in it, to change further
    python3 tools/os_store.py save --from DIR --made MADE …  # the edits as a change, with its words
    python3 tools/os_store.py prepare MADE/ID                # read, build, start, photograph
    python3 tools/os_store.py shoot MADE/ID --open Music     # one more picture, with an application open
    python3 tools/os_store.py words MADE/ID …                # other words, another category, the pictures in another order
    python3 tools/os_store.py publish MADE/ID --owner YOU    # to GitHub
    python3 tools/os_store.py system --with OWNER/REPO@COMMIT … # a whole system of changes

## The two stores are one design

The App Store ([apps/open/store](../apps/open/store/src/front.rs)) and the OS Store ([apps/open/osstore](../apps/open/osstore/src/app.rs))
draw with the same parts, `violet::shop`: whole phones, tiles, keys, a page that opens out of what was touched. The App Store lists the
repositories with the topic `violetos` and installs their releases. An application's picture is `phone.png` in its repository, else the
first phone its README shows, else one of the pictures in the image (`tools/app_looks.py`).

What draws waits for nothing. Questions to the phone, lists, receipts and pictures are read on threads of their own, and files are written
on another ([apart.rs](../apps/lib/violet/src/shop/apart.rs)). When one turn of the loop takes longer than two frames, the log says which
part of it did ([meter.rs](../apps/lib/violet/src/shop/meter.rs)): "store: the loop stood 49 ms (worker 20, learn 17, ...)".

### The way back

A finger that goes clearly across a page swipes it back, from anywhere on it, one to one, over the page it lies on: in both stores and in My Violet, as
everywhere on the phone ([back.rs](../apps/lib/violet/src/faceplate/back.rs) says when a finger is one). What scrolls scrolls and what is touched is
touched. Only what is really pushed sideways keeps a finger, and not one from the glass's left edge: phones side by side where there are several, the
categories, the line between two phones, a field that is written into, the keyboard.

Nothing is drawn at the touch. The page in front is copied from the glass, and the one under it was drawn before, in eight parts while nothing
moved ([ready.rs](../apps/lib/violet/src/shop/ready.rs), [pages.rs](../apps/lib/violet/src/shop/pages.rs)). In the App Store a page that came out of
a phone goes back into it by its key; under a finger it slides like every other.

How it goes was measured on iOS 27, picture by picture, against ours (27 December; the owner: "still not butter"):

- **As even as the pictures come.** The panel and the finger have clocks of their own, 60 pictures and about 120 touches a second. Where the last touch was,
  a page that goes at an even speed went on by 4 points once and by 12 the next time. Now a picture looks for the finger at its own moment
  (`back::Follow`, `spring::Tracker::at`), and one is drawn when it is due and not for every touch: two steps that follow each other differ by a third
  of a point. It is behind the finger by no more than 3 points at 500 a second.
- **A card.** On its way a page has the glass's round corners and one wide, very soft shadow (`back::lay`); the page under it comes along by a third
  and is a tenth darker at the most.
- **In step with the panel.** What is drawn is counted from the moment the panel took the picture before (`crate::frame`), so none waits a turn.
- **Let go it goes on from the picture it was seen in last**, so no step is shorter than the one before it.
- **The same swipe always does the same.** Whether a page goes is decided by where it is and how fast the finger lifts, iOS's rule; but the speed is that of a line
  through the last touches (`Tracker::lifts_at`). From the last three, as iOS has it, four of ten swipes at 400 points a second came back by chance. A finger that
  rests before it lifts leaves the page to where it is: short of half it comes back.
- **A finger that goes clearly across presses nothing**, also on a page that lies on no other: one swipe back too many opened the row the finger was on (`back::across`).

Every application has the same. Missions (in Studio) and Community keep their pages with pages.rs as the stores do; those that keep them themselves
(Settings, the agent, Notes, Recorder, Music, the Mission Board, Pixels) have the finger from [swipe.rs](../apps/lib/violet/src/faceplate/swipe.rs). What is
pushed sideways itself, or written into, keeps a finger there too: a recording's waveform and the bar of its trim, Pixels' board, words with the caret in them,
the keyboard; and Music's player, which is pulled down. The tests of all of them ask the same of a page (`faceplate::swiped`: `goes_back`, `comes_back`,
`from_anywhere`, `but_not_from`).

### A list under a finger

A list goes by the same clock ([scroll.rs](../apps/lib/violet/src/faceplate/scroll.rs)): while a finger scrolls, `step` puts it where the finger was at the picture's
own moment, not where its last touch was. At 1200 points a second two steps that followed each other differed by 6 to 12 points (unless the touches came exactly
twice as often as the pictures), now by half of one. How it is thrown, bounces and is caught is as it was; only that a list let go goes on from the picture it was seen in last. So an application steps its list just before it
draws, for the instant of that picture (`frame::time`), draws when one is due (`frame::due`, asked once) and not for every touch, and goes on while the list is
`moving()`: under a finger that is until it rests.

### In the look the phone wears

The stores, Settings, My Violet, Missions and Arcade are drawn on white, in Violet's own greys. On a phone whose light is not white (the
owner's wears Elfenbein: ground #e0dfd8, boxes #f3f2ed) each of those greys comes in the tone that has its part in that look: the page is
Home's ground, a box is Home's box, a name is Home's ink. Black stays black, and pictures stay as they are. An application says so once,
first thing in `main`: `look::by_day()`; which grey is what is in `day_parts` ([look.rs](../apps/lib/violet/src/faceplate/look.rs)), and
the exchange happens where a colour comes onto a canvas ([dusk.rs](../apps/lib/violet/src/dusk.rs)). Home, which draws with the look's own
roles, asks for the few greys it has beside them (`look::of_day`).

Turned dark and light again (`look::dress`), the phone wears what it wore before: it is kept in `fp.day`, as one word.

### Dark pages

Both stores are drawn once, on white, in Violet's own greys. With dark pages on (`fp.appearance`), each of those greys is exchanged
for the one that has its part in the one scale of dark (`faceplate/dark.rs`): the page is black, a tile #171717, the key that does it
white. That happens where a colour comes onto a canvas ([dusk.rs](../apps/lib/violet/src/dusk.rs), `Canvas::in_the_dark`), so edges
and fades are right by themselves. Pictures stay as they are, and Time Machine is black on every phone. An application drawn in those
greys alone needs one line for it, `look::dark_by_exchange()`, and `in_the_dark(look::exchanged())` before it draws; the others stay
light (`look.rs`, `as_drawn`).

## The App Store

The first page is one of four categories, whole phones two in a row. A finger pushes it sideways to the next one, and the white tile
among the four words goes along (`strip.rs`); each keeps its place, and the one that was open last comes back (`/data/store.kind`). The
search and the four words stand at the head, one body (`head.rs`): a box of two lines while the page is at its top. As the page goes up
the body goes with it, one to one, and its two lines become one, the glass and beside it the words, which stays where the round keys
stood; the name and the round keys go on with the page. A page is never left with that half done (`Scroller::folds`). Touched, the search
becomes the field, the category goes up under it, and the keyboard comes from below. Behind the phone key lie My apps and the leaderboard,
and the same body is their two words beside the way back.

**An app's page has one key**: Install, then Downloading with how much of it has come, then Open. Installing is said only when that part
takes longer than 0.7 seconds, and without a figure: nobody knows how long the phone takes for it. When there is a newer release the key
says Update. What went wrong stands on it for 2.6 seconds, in a few words, and then it says Install again.

**Adding an app** begins at the plus. What is only on this phone stands there by its sign, a row each. The page comes out of the key and
goes back into it, and the plus stays on its pixel all the while: the window begins as the round key itself (`Window::key` in
[turn.rs](../apps/lib/violet/src/shop/turn.rs)), and the sign is drawn over it where it always is. Under a finger the sign of any round key
gives in about its middle (`parts::icon_about`).

### The page of what somebody made, in My Violet and in the App Store

It is one page, laid out and drawn by [product.rs](../apps/lib/violet/src/shop/product.rs) in both, and begins as the page of a product: the sign in a
tile, beside it the name and one line, under both the key that opens it and a round one. Then come its figures, its versions with what is new in each and
the way back to it, what it has saved (My Violet alone knows that), and once, small, how it looks. Violet's key, Mod, stands at the foot. Behind the round key
is the box the whole phone asks with, as a list ([ask.rs](../apps/lib/violet/src/faceplate/ask.rs), `Ask::list`): Rename, On Home, Permissions, its place in the
App Store and Delete in My Violet; its page as everybody sees it, its link and Delete in the App Store. A row that has to be asked about becomes the question
in that box (`turns`). An app is renamed where its name stands, at the head.

**What an app has saved** My Violet asks the phone (`storage ID`: the bytes of its files, or nothing where there are more than 600 of them) as a finger comes
down on what leads to its page. Clear asks first, then `install-app .clear ID` closes the app and takes its files away; it stays, with what it was allowed.
Both are for an app somebody put on the phone, never for one of the system ([manifest.rs](../runtime/open/manifest.rs), `keeps` and `clear_data`).

My Violet has no network. The App Store leaves it what it knows in `/tmp/.faceplate-mine.known` (`made.rs`, `known`), and My Violet keeps a copy in
`/data/myviolet/known`:

    app<TAB>ID<TAB>2026-12-22<TAB>What it is                         since when it is in the store, and its line there
    late<TAB>20812<TAB>98 downloads in the last 7 days               what came lately, true of that day (days since 1970)
    release<TAB>0.5<TAB>1798203720<TAB>803<TAB>1<TAB>What is new     its number, when, downloads, 1: this phone can have it, its maker's words

The words are the first sentences of the release's notes on GitHub, without headings, code and what GitHub writes there by itself. The store asks
GitHub for all this while My apps is open, and wherever else one is in it for those apps on this phone of which nothing is known yet, whose code
changed since, or that were asked for a day ago. Which of the releases the phone has is `fp.mine.ID.is` (`0.5+` is a build that came after 0.5). An app that is not in the store has the versions the phone's own
diary knows, counted: Version 3, Version 2, Version 1.

**How a version looked** is kept when it is seen: `/data/myviolet/looks/ID@WORD.png`, at most four of one app and 36 in all. WORD is the number in the
store, or `t` and the second since which that build is here. The row of a version somebody saw leads to a page with its picture. **Go back to this**
fetches what is in the store: from My Violet through `ui.store`, in the App Store in the row itself, which says how far it is. What Violet made she takes
back herself, on the Mac, and then one reads first what she is asked. Where neither can, there is no key.

### Time Machine

Every list this phone has had is a phone: the one that is meant whole and in front, those before it close behind, each a little smaller and darker and only its head to be seen (20, 18 and 16
points of three of them), and under them a wheel with a line for each, what it is called and when it began ([time/view.rs](../apps/open/osstore/src/time/view.rs)). One value moves all of it. A line is called by
what came with it, or "Without Slim" where something only went; what one took off is put back in the list behind the round key at the right.

- **Under a finger** the phone in front goes down as far as that goes and out at the foot of its field, and the next one comes to its place (388 points are one state); on the wheel one line is 48. In every
  picture it is where the finger was at the picture's own moment, as in a list. Past the newest and the oldest it gives, never by more than 36.
- **Let go** it comes to rest where a list would run on to in 0.26 s at that speed, on a state, and a flick goes on by one at least. It never passes its place by more than three points, and each state that goes by is
  felt.
- **Coming in** the page goes into the black (within the first 0.1 s of 0.4) and Time Machine comes out of it, its phones rising by 14 points. The key back is the same backwards. A finger that goes across swipes it back
  as every other page.
- **Go back to this** asks once, says what goes and what comes back, and where nothing has to be built the phone in front grows to the glass in 0.6 s, what was on then is put on, and Home stands there with it.

The phones are drawn by [depth.rs](../apps/lib/violet/src/shop/depth.rs) from pictures that are made once in every size they rest at, on a thread of its own, while one is still in the store; the words of the
wheel are written once and carried ([carried.rs](../apps/lib/violet/src/faceplate/carried.rs)). So the last picture of a movement is the one at rest. `TIME_FILM=DIR cargo test -p osstore the_way_through_time`
writes all of its movements as pictures, and with `CLOCK=1` in release it says what each frame takes.

### Something comes

Both stores show it the same way ([arrival.rs](../apps/lib/violet/src/shop/arrival.rs)).

- **The picture on the page's phone comes into focus.** Touched, it is 16 points out of focus within 0.45 seconds; every quarter of what
  comes takes about half of that away. When all has come one point is left, and that goes when it is in its place: then it is the picture,
  dot for dot. An app without a picture does it with its sign. While nothing new is known it goes on by itself, slower and slower and never
  to the end; it never goes back, and an error brings it back at once. In Time Machine it is the phone one goes back to.
- **The key keeps its place, its size and its black.** Its word is quiet, and a light runs through it
  ([glint.rs](../apps/lib/violet/src/faceplate/glint.rs)); at its right end stands the figure, which says what is known and nothing else.
- **In a row** the small key says how much is there, with the same light.
- With less movement (`fp.reduce`) all of it stands as it is, and the words in full.

A page draws only where something is another than in the frame before. The picture is softened from seven copies of it, half its size and
smaller, that are made once while nothing moves ([lens.rs](../apps/lib/violet/src/shop/lens.rs)); a frame of it takes about 0.3 ms on a Mac.

**An app is deleted** in My apps, on Home, or behind the round key on the page of one's own, not on its page in the store. The box that asks is the one the whole phone has
([ask.rs](../apps/lib/violet/src/faceplate/ask.rs)). After that the top edge offers Undo for 8 seconds, and the app comes back with what was
saved in it.

What one made stands under My apps by its signs, each with its newest version, the day of that and how often it was fetched
([own.rs](../apps/open/store/src/own.rs)). It has a page of its own (`Scr::Mine`), and every figure on it is somebody's:

| What it shows | Where it is from |
| --- | --- |
| who "you" is | the setting `fp.missionsGithub`, as in the OS Store and Missions |
| what you made | the repositories with the topic `violetos` of that account; an app on the phone that came through no store and has none is "Only on this phone" |
| downloads, by version | GitHub's count of the programs in each release (`.elf`, `.vbdl`), up to 100 releases |
| stars | the list the store reads anyway |
| "98 downloads in the last 7 days" | one count a day, kept by the phone (`/data/store.made`); said once there is an earlier day to compare with |
| Publish, in the row of the build on this phone | that is not the one the store installed, and came after the newest release |

GitHub answers 60 questions an hour without an account. The store asks for one app at a time: the one whose page is open when what is
known is older than 5 minutes, the others behind the phone key when it is older than 6 hours, and it leaves the last 12 questions for
installing. Without a connection, or with the questions used up, the last figures stay and the page says from when they are and why;
an app without a release says so and shows no figures of any. (`made.rs`; nothing of it needs the Mac.)

Two things in the design are not there yet, because nothing on the Mac does them: taking an app out of the store (`gh repo edit REPO
--remove-topic violetos`), and changing its words and its picture. The agent's own way into the store
([share.py](../companion/mac/scripts/share.py)) makes no release, so an app that went in that way has no downloads to count.

## Trying it

    node tools/os-store/host.mjs --port 8787 --github DIR --all-checked   # DIR holds bare repositories OWNER/NAME
    VIOLET_OS_STORE_SERVICE=http://127.0.0.1:8787 VIOLET_OS_STORE_GITHUB=DIR  # in Violet Agent's environment

With `VIOLET_OS_STORE_GITHUB` set, publishing goes into that folder and nobody is told anything.

Tests: `tools/test_os_store.py` (the builder), `tools/os-store/test.mjs` (the service), `cargo test -p osstore -p store` and
`-p agent store::` (the phone), `OSStoreHostTest` (the Mac). Every page as a picture: `OSSTORE_PREVIEW=DIR cargo test -p osstore preview`,
`STORE_PREVIEW=DIR cargo test -p store preview` (that one also films every movement, frame for frame).

A Mac with a VioletOS checkout builds from what is checked out there. Which one: `VIOLET_OS_STORE_CHECKOUT`, else
`defaults write com.immortal.violet.agent osStoreCheckout PATH`, else the checkout Violet Agent itself was built in. A Mac without one
fetches VioletOS's source once (`~/Library/Caches/VioletOS`) and builds from the version the phone runs.

## Limits

- A real phone's image needs the phone's own firmware files on the Mac
  ([factory ZIP and extracted firmware](../targets/moto-g-play-2024/README.md#factory-zip-and-extracted-firmware)). They are Motorola's and not part of
  VioletOS. Where a build can do without one, the store says before the restart what the phone will lack.
- A phone needs its Mac to change its system: the compilers do not run on the phone.
- A new VioletOS brings no changes with it. The store then says so first of all and puts them back with one key; one that no longer fits is named.
- The other slot holds one earlier system. An older one is built again from its list, which takes as long as an install.
- The phone refuses a system older than the one it runs, so Time Machine goes back through changes, not to an earlier VioletOS.
