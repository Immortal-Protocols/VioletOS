# The phone's top edge

What the phone has to say runs out of the black of its glass and goes back into it; a finger pulls the edge down. The design is on the canvas `companion/mac/taste/os-store`: numbers 401 to 409 of version 14, 418 to 434 of version 15, 435 to 444 of version 16, 445 to 453 of version 17, 454 to 465 of version 18 and 552 to 559 of version 20. How any application uses it: [docs/top-edge.md](../../../docs/top-edge.md).

`/apps/topedge` is an application of the image that is never in front and on no list. The Open Runtime starts it behind Home and lays what it draws over the app in front ([runtime/open/topedge.rs](../../../runtime/open/topedge.rs)). A finger that pulls the bare glass at the top has it, and one that pulls Home down past its top, wherever it began: Home gives the finger away with `top pull ROW`. At rest it draws nothing: Display paints the drop round the camera from [drop.alpha](../../../system/compositor/drop.alpha), which the test `the_drop_at_rest_is_display_s` writes (`TOPEDGE_DROP=1`) and checks. The drop has the camera's own middle and ends with the band: `CAMERA_Y` in liquid.rs says where the hole is and how it was measured.

| File | What |
| --- | --- |
| [edge.rs](src/edge.rs) | what it says and when, and what a finger does: no screen and no system in it, so all of it is tested on the Mac |
| [liquid.rs](src/liquid.rs) | the shape: one field of distances (the glass's edge with its round corners, the body, the drop beside it), its springs, and which pixels of a row it covers |
| [cloth.rs](src/cloth.rs) | all that is pulled down: a liquid one takes hold of ([belly.rs](../../../system/compositor/belly.rs), the shape and the law of motion of everything that comes out of an edge of the glass), its two stops, how much is seen of what lies in it, and the slim one one can have instead |
| [thumb.rs](src/thumb.rs) | Violet at the thumb, for who has that from the OS Store: a drop at the foot of Home with her ring in it, and what it opens into |
| [card.rs](src/card.rs) | what hangs from it: a word, a message, a question, a work with its steps, the volume; one part in five sizes |
| [panel.rs](src/panel.rs) | what stands in that: the search, four keys, light and sound, what lies there; Violet's ring under them |
| [signs.rs](src/signs.rs) | its signs, drawn as shapes by their distance: sharp at any size, half on while a switch turns |
| [whole.rs](src/whole.rs) | for the tests: the glass as the phone puts it together, the page under it |
| [see.rs](src/see.rs) | what Violet does on the page: where the soft blur is while she looks (the system lays it: [fog.rs](../../../runtime/open/fog.rs)), a soft round mark where she touches |
| [draw.rs](src/draw.rs) | its colours, and how it is laid down |
| [phone.rs](src/phone.rs) | what it asks the phone and has it do, on a thread of its own |
| [glass.rs](src/glass.rs) | its two pictures, the frames, and where they lie |

**As quick as the finger.** A frame has 16.7 ms, and nothing here may take longer on the Moto G Play. All that is pulled down takes 16 to draw, so
it is drawn while nothing moves (`Pictures::ahead`), and drawn anew when something of it changed (`made_of` says what it is made of): the first
frame of a pull finds it ready. The curve of the corners is a table (`Curve`): a row asks at a hundred places. Measured on 25 December: of 514
frames of three pulls the longest took 16 ms, most 3 to 9; before, each pull began with one of 22 to 30.

## Saying something

One of the phone's own applications uses `violet::top` ([top.rs](../../lib/violet/src/top.rs)): `say(KEY, …)` with a word, a message, a question or a timer, `hush(KEY)` to take it back, and `answers()` when the event `device::TOP` came. Any application notifies as always (`notify TEXT`) and gets a message under its own name and sign, unless it is in front. An application that may be heard says what it plays with `top::playing`.

| Comes from | What is said |
| --- | --- |
| the agent | Listening, Thinking, Talking, Working; something is ready; a question; the Mac is asleep |
| Home | what the OS Store changed with its Undo, a new Violet, what came of a system or an app from the Mac (Restart, Keep, Again, Go back): nothing of that stands over Home's tiles any more |
| Bitchat, Music | who wrote; the next song, with pause and next |
| the phone itself | the volume while its keys are pressed, that it charges (once, small, when the cable goes in while the phone can be seen; nothing larger comes of it), 15 and 5 per cent with Dim |
| Home, for the OS Store | what is tried: it shows itself, then asks with Go back and Keep (`Say::tries`), and is there until the phone is locked |

The more urgent comes first: the volume, a question, messages one after the other, then the word of what goes on. A message that leads somewhere lies in what is pulled down until it is touched, thrown to the side, or its application comes to the front.

**Every tile there can be thrown out**, to either side, not only a message (27 December: "swipe the 'listening', 'at your thumb' or whatever container pill there is"), and **the black's own edge keeps it for seven seconds** ("when you
throw something away, it gets saved on the liquid edge, and then to undo that you can click on that and pull it back … across all of these throw-away things"). That is the toolkit's one way for it
([taken.rs](../../lib/violet/src/faceplate/taken.rs)), here once for each side (`panel::under`): the glass's sides, or the slim one's own. The tile goes with the finger, one to one, and keeps its colour; the edge comes to meet it, a hill
a step lighter than the black. Let go 104 points on, or thrown, it goes on under that; what lies under it comes up, and the black's lower edge with it (`Edge::full`). The hill keeps it, with the small arrow: touched, or pulled out again, it
is in its place as it was, to the bit. Its room is still its own meanwhile, so where the last tile was thrown out the black stays as long as it was until that is gone for good.

It means something only then (`Edge::for_good`, `Edge::thrown_out`): seven seconds later, as another one is thrown out, or as the control center goes up. What goes on goes on without its tile until it says something else, and a question is
put away. Only with Violet's "Listening" the talk ends at once, and nothing of it is kept.

**How long.** As long as it is of use: a timer while it runs, music while it plays, Violet's word while she does it. A message stays 4.8 s, what says that something is done ("Copied": a word with a check, or one with a time of its own) 3 s, and goes softly (`edge::done`); nothing of that lies below, and one that nobody could see because of a question is no news afterwards.

## The sliders

They are the toolkit's ([slider.rs](../../lib/violet/src/faceplate/slider.rs)): in what is pulled down light and sound are lines between their sign and their figure (`LINE`), 12 thick, 18 under a finger, 40 apart; how warm
the night light is stands in a box (`CARD`). Each is one soft body with weight (27 December: "I want the brightness and sound slider to have some overshoot and physical to the sliders"):

- The end of the white is where the finger is, one to one. A step of the volume is felt, no closer together than the motor can run down, and either end once.
- Let go with speed it runs on, by 12 % of its way at the most, and settles (0.34 s, damping 0.72): it passes its place once, by 5 points at the most. Its figure counts along and does not go back with it.
- Past an end the whole line gets longer, by a rubber band of 10, and thinner by as much; its sign, or its figure, goes along by half. Let go it swings back once (0.38 s, 0.55).
  The black it stands in never moves with it (but for the volume's own card, under a key that is held at an end).

**A key of the volume moves it as a hand does** (27 December, late: "when holding the volume slider I don't like that it has no overshoot, it doesn't grow smoothly but in increments, no nice feel to it"). One press pushes the end by a step
of the fifteen: it passes that once, by 4 points at the most, and the line is 15 thick for the moment. Held, from 0.28 s on, the line is 18 thick and its end runs on evenly, from half of the way in a second to all of it in 0.6 s
(`Slider::key_runs`; the same law is the audio service's, which gets louder with it: [keys.rs](../../../services/audio/keys.rs)); its figure counts along. Let go, it passes where it stops by its own speed, 8 points at the most, and
springs back once (0.50 s, 0.55). At its loudest, or silent, the line gives to the key as it does to a finger, and swings back once as that is let go of. The runtime says which key is down and for how long
(`volume 9 15 key up 312`), with every picture as long as one is; is that lost, the line stands after 20 s. A press is felt, and the end once; nothing while it runs.

**The volume's keys** bring a low card with that same line in it (27 December: "new version for that since we now have the new design for that also in control center"): 236 wide and 90 deep, 20 from what stands in it to its
sides, to its foot and to the camera over it (`liquid::SLIDER`, `card::ROW_OF_SOUND`). It is there in 0.28 s, its sides ahead of its depth (`Liquid::quickly`), and the end of the white is still on its way then; it stays as long as a key is
down, and goes 1.2 s after that. Held at an end the card gives with its line, by a third of that (`Liquid::leans`). Silent, the waves of the speaker close and it is crossed out, one stroke after the other (`Edge::silent`, signs.rs `mute`); in the control center too.
`TOPEDGE_CHOICE=DIR` draws a calmer one beside it that nobody built: in the line of the time, the speaker left of the camera and the line right of it.

## What it stands on

It is black over every page, as the glass is. Over a dark one (`top ground`, under 56 of 255) a line of one pixel runs along its edge. It asks again when another app comes in front of what stands there, and when the page under the control center has turned dark or light.

What stands on it is lighter by the one scale of the whole system (`faceplate::dark`): #171717 a box, #232323 a key, #303030 one that is pressed. A key answers the finger as every key does (`faceplate::touch`), and words come one by one (`faceplate::words`).

## The control center

A search, four keys (Wi-Fi, Bluetooth, night light, dark pages), light and sound, and under them what goes on and what was said, five at the most. The room in all of it goes by the sheet for the whole system
(docs/design/os-store/v22.md, "Containers"): 26 to its sides; the search and the keys 20 apart, the signs of light and sound 16, and 30 and 32 between those groups; whatever can be touched has 52 by 52 for a finger.
Its lower edge is a calm wide hill, 54 deep, with the page's round corners beside it (437), and in that lies Violet's ring: 34 across, 27 under the
last row and 18 over the edge. The page's edge is 26 from what stands there, all along it, as the glass's sides are. Touched, thrown down or pulled on, all of it is hers: the black goes on over the glass, what
stood in it and the small ring go out, and the agent's talking page opens under it and listens (`set ui.agent talk`, then `open /apps/agent`; `pair` without a Mac). Once all of
the glass is black and the page is in front it comes out of the black in 0.4 s, its large ring where that stands: nothing travels there, and there are never two rings. The search is Home's own
(`home search`): Home comes to the front if it is not there, the black goes up, and its field stands where this one stood. The moon, held, grows into the slider for how warm the night is. There is no
clock in it: the time stands beside the camera again as soon as it is pushed up.

**It lies still, and comes into focus all at once** (591). The search, the keys and the lines are in the black from the first moment on, each in its place, and none of them ever
moves. With how far it is pulled all of it together gets clear: 14 points out of focus and dark at a quarter of the way, sharp and with all its light at 85 % of it (`Cloth::clear`), and it goes the way it came. Nothing of it is ever
cut by the edge (`draw::Rim`). **Violet's ring is never out of focus and never pale**: the edge uncovers it as it is. The page behind goes out of focus in the same measure, and nothing anywhere gets dark. The four pictures it is drawn from,
sharp and out of focus by 2.5, 6.5 and 14 points, are made ahead (main.rs `calm`), and each picture lies between two of them. (27 December, of 590, where only what the edge had just left was out of focus: "seems like the
agent button is in blur, not what I want, but 591 and 590 is good, probably 591 best". In the night before: "I don't think we need the black shadow when scrolling the control center down". And before that it all hung on the edge and came
down with it, and the ring rode in the head, over the keys: "still feels very fast and hectic".)

**It takes its time.** By itself it is there in 0.6 s, up again in 0.5, over all of the glass in 0.7 (`TO_KEYS`, `CLOSES`, `TO_HER`), thrown or not: of a hand that is faster than 700 points a second it takes a third of what is over that. The tongue
that forms under a finger is 92 long instead of 140, hardly leans, and comes and goes in twice the time (`belly::HILL` with a `Pace` of its own; a page that goes up and Violet from the side keep `TOP` and
`SIDE`).

**One liquid.** What comes out of an edge of the glass is something one takes hold of
([belly.rs](../../../system/compositor/belly.rs)): a tongue with a full round head and wide shoulders, never one big arc, never a point. The page of an
application that is swiped up goes on the same liquid ([curtain.rs](../../../runtime/open/curtain.rs)), and so does Violet from the right side
([droplet.rs](../../../system/compositor/droplet.rs)). Two numbers say all of it, how far down its tip is (`Cloth::tip`) and how fast that goes
(`more`). So up is down backwards, from wherever a finger catches it.

- Under a finger its tip is where the finger is, from the first moment and one to one, all the way from the edge to Violet: nothing holds it at the
  keys. However far at the side the finger is, it leans by 24 at the most.
- Let go on its way to the keys its head and its shoulders go to their places, each on a `Glide` of its own, and the tongue is what lies between them.
- By itself it goes on `belly::Glide`: its place, its speed and its push go on without a break, so it sets off as softly as it arrives and never
  swings. Upwards it is aimed past the edge, so that nothing creeps along the glass at the end.
- What hung at the edge before (a message, a word) has drawn itself together into the drop by then, and is part of the same field.
- With each of its frames the runtime lays the page under it again, and an application draws straight into the page that is read: what it draws all
  the time is laid as it was last whole ([stage.rs](../../../runtime/open/stage.rs) `Parts`). On a phone that takes its time a piece of the page was
  missing for a picture.

**The slim one** (596, `fp.control` = `slim`, which the OS Store sets): the same with 31 of the page free at both sides (391: "with more edge space that we liked"). It hangs from the glass's upper edge, 298 wide, and runs
into that with two small rounds. Its lower end is one curve from side to side, a drop that hangs from two straight sides (`cloth::Sheet`): it begins to turn at nothing where a side ends, turns most where that goes over into the belly, a little
more again under her ring, and how much it turns never jumps, at any moment on the way (`its_side_goes_over_into_its_belly_in_one_curve`; `TOPEDGE_CURVES=DIR` writes it down). It was a corner, a flat piece and a hill: "on the slim control the
edges at the bottom are weird looking, not smooth", 27 December. What stands in it is 266 wide. A word of Violet's flows
open from side to side there too. (For a day there was a card, 8 from the glass on every side: 553, "I don't want the card".)

Pulled on to Violet the slim one comes down as a page does (792). Within the first third of the way its sides go out to the glass's, and its lower end gets straight, with the glass's own round corners; under the hand that goes hangs a low
soft tongue, 20 deep at the most and 256 wide, with her ring in it, which sinks as the hand holds still or lets go. Up again it is the same backwards (`pulled_on_it_comes_down_as_a_page`). Its belly had become as wide as the glass: "I
don't like the big arch, it doesn't look neat and smooth", 27 December, late.

(Until version 15 it was a straight line with a bell in it, on four springs, and the ring on a fifth: "fast, rigid, too point".)

## Violet at the thumb

`fp.violet` = `thumb`, from the OS Store (503, 594, 595). **She sits at the foot of Home**, a black drop of 48 with her ring in it, 32 across ("the agent ring is too small inside the icon", 27 December), for as long as Home is there and has room for her (`top foot`, [docs/top-edge.md](../../../docs/top-edge.md)). A
finger on her, and she is one body with four things in it, Talk, Build, Mod, Other, on one arc and with as much black round each of them; they get clear where they stand, once there is black round them, and never move; the page behind goes out of focus (`see::Fog`, as when she looks). The same finger slides on to one of them and lets go, or it only touches her and then one; beside
her or thrown down, she is the drop again. In an application there is no drop: she has gone into the glass, and comes up out of its foot when the side key is held (the runtime says `thumb` instead of calling her page:
[power.rs](../../../runtime/open/power.rs)). What is chosen goes to the agent as `ui.agent talk | build | mod | write` (Other is the talk with the keyboard), and the same black runs over all of the glass, out of which her page comes as from the control center. While she talks already the key does
what it always does. Her ring lives for five seconds when something was done with her, and then rests: a phone that lies there with Home on it draws nothing. It is drawn with the branching liquid of the toolkit (`faceplate::branch`).

(For a day only the side key brought her, and nobody was told: "the at your thumb is not really working, because I don't see the agent there", 27 December.)

`fp.violet` = `below` is the second one (27 December: "create one variant where we have 594, and you can access it by liquid swiping up from the bottom, connecting it to that"). **Nothing sits at the foot; a finger from the lowest 24 points pulls
her up** (`thumb::Pull`). It is known to be a pull 3 points up; the black is under it 34 points on, and from there its tip is 14 over the finger's middle and no picture later. What is pulled is a round of 44, and of 33 as it gets high, that runs out into the
glass's edge as widely as it is high: a flat hill, then a neck, which gets thin from 72 on and lets go at 88. From there it is her body: it opens out of what the finger held (`Thumb::base`), goes to its place, and the finger slides on. It means none of the
four before they can be seen, so a finger that lets go as she parts leaves her open. Thrown up she opens from wherever she is (480 points a second, 16 up); let go before 88 she sinks back, out of focus and all, in a fifth of a second, and can be
caught on the way. The page behind goes out of focus with the way (`Pull::page`), so there is one thing that says how far it all is.

**No glitches between her and the rest** (27 December: "the top edge is producing glitches"). `nothing_glitches_while_she_is_at_the_thumb` puts the glass together as the phone does ([whole.rs](src/whole.rs): the edge's two pictures in turn,
the rows the runtime lays again, the page out of focus, with the runtime's own sources) and looks at every picture while a word comes and goes at the top, Home scrolls under her, an application opens, and one of the four is chosen. It found
four: the page was sharp for eight pictures and then half out of focus at once (it is read in parts first, so it is said that it begins, and it goes from there: main.rs `READ`); the drop's edge changed between two pictures as long as her ring
turned; the black drew back from "Talk" and "Other" as it ran over the glass; and a thin line crept along the foot after she had gone into it.

## No corner

The liquid is a field of distances, joined by smooth minimums, so its shoulders have no corner by themselves. The glass is round at its own
corners, though, and a wide bead that hung from a straight line met that round in a tip. So the edge it hangs from is the glass's outline: `Field::edge`
has its corners wherever something hangs near them. The test `its_edge_has_no_corner` walks along the outline of every size, at rest and under a
finger, and says how sharp its sharpest bend is.

Nor has it a notch: what is asked for at every pixel and what is read from a table say the same. `the_edge_has_no_notches` looks at every picture of a pull and of a card that comes. (Until 27 December the slim one had
some at rest, a pixel large, and Violet's black at the thumb stepped by a quarter of a pixel from one cell of its drawing to the next.)

**Nothing stands nearer to a bend than to a side**, measured at right angles to the bend (`nothing_stands_nearer_to_a_bend_than_to_a_side`): in both control centers and in every card. That is why the slim one bends only where
its last row ends, and why the keys of a question have round ends: 12 round them everywhere, the card's corner less that.

Two things at once are two bodies in the same field: the bead, and a drop as deep as it, 15 beside it (`Liquid::beside`). It begins inside the
bead's end, so that the bead swells, parts, and an arch is left between them.

## When she looks

`Say::looks` lets all of the page go softly out of focus and back, in one breath (428 of the canvas; two others, from the top and from the foot, were
compared and are out). `See::fog` says with every frame how far out of focus the page is and how much milk is in it; `runtime/open/fog.rs` lays it. It
is said a third of a second before it is seen, so that the page is read by then.

A page that goes further out of focus is the dearest thing the edge does: all of the glass is composed again for it, 13 of the 16.7 ms a picture has on the Moto G Play. So
it goes further with every second picture at the most (`Pictures::frame`), whether something is pulled down, she opens at the thumb or she looks; and where nothing sharp of the
page is left, each two rows on end are made once (`Haze::lay`). What is drawn for a movement is drawn before it or once: her four signs at the thumb, the control center and its
three pictures out of focus. `what_drawing_costs` (tests.rs) says what a picture of each movement takes; a phone takes ten to fifteen times as long as a Mac.

**What is drawn before a movement has to have its time, too.** The control center lies ready before anybody pulls (`Pictures::ahead`): all of it, and three times out of focus. A quarter of a second after anything was said it was drawn anew, whatever that was, four
frames' work on end, and the word that was just coming out of the camera stood still meanwhile ("Copied", its 18th to 20th picture, 31 to 34 ms each on the owner's phone, 27 December). Now it is drawn anew only if something in it is another; only once what comes
has come (`Edge::may_be_laid_out`); and a piece at a time, 200 rows of one of the four (`PIECE`), a finger and a ring that turns going before it (`a_word_that_comes_out_has_its_pictures_for_itself`). And to make something soft takes a third of what it took (`draw::Means`).

The same breath runs as she begins to listen over somebody's page. **Once each, and not again in that talk** (`see::Talk`; 27 December: "should only happen when the agent is starting to listen or see the screen, not all the time again"): once as
she begins to listen, once as she looks for the first time. Not with every look, not where one leaves her page while she goes on, not because the page under her is another one; and again only after she has stopped.

## Nothing shifts as it comes to rest

"Before settling, icons and text shift position by a few pixels" (the owner, 27 December, late). What stands in a word, in a card, in the control center and at the thumb gets clear where it stands, and never moves. What goes along with something
(the figure beside a line that gives, a tile that comes up into another's place) is drawn once and carried, between two pixels as well (`draw::carry`), so it neither goes in steps nor is drawn anew at each place. `nothing_shifts_as_it_comes_to_rest`
looks at every picture of all of that: how far each thing that stands there in the end is from there, in each picture in which it can be read.

What stands in the line of the time steps aside before the black is there, or stays all of it (main.rs `Aside`): 6.5 are between them at the least. So beside a word at rest nothing is only half there.

## A word left, its sign right

Beside the camera a word keeps to the left end and its sign to the right one, 18 from the camera, a word 22 from its end and a sign 15 (half and a third of what it stands in), never both on one side (554 to 556; "Copied" with a check beside it: "makes no sense to have both
on one side"). Of a word of Violet's the sign is her ring, 18.5 across, in what she does; how far her work is stands in the word's place. Without a word (a timer, the charge, what plays) the sign stands left and the figure
right. `card::holds` says it for everything that is said. That it charges is a bolt and a figure, once; touched it goes ("the small one with the lightning bolt is enough").

Something that is tried (`Say::tries`, 557) has its name left and Keep right, white, for it is a key: touched, a check is drawn in its place (`Edge::keeps`). A touch on the name asks "Keep Slim?" as every question is asked. The word "Trying" is
nowhere ("just saying trying makes no sense", 27 December).

The two keys of a question come once there is black round them, and go before that closes (`card::answers_yet`). And of a picture only its own rows are seen (`Layer::rows`): as a question closed to a word, the question and its white key flashed up once
more, from what had been drawn there before (`what_goes_does_not_come_back`).

## Violet's word

What Violet says of itself (it opens `/apps/agent`) leads to it: a tap, a tap that slips a little, and a pull. It flows open from where it stands
(`to_violet`): the word and the ring beside it go out as the black runs over them and over all of the glass, and her page comes out of it as above. From the moment it does, and on her own page, nothing of that stands at the top, the page says it itself (`goes_on`); the same holds for every application and its own word. A
question is asked everywhere. Everywhere else, and while Violet is in front, a pull brings the control center.

## Looking at it

`TOPEDGE_PREVIEW=DIR cargo test -p topedge preview` (in `apps/`) writes every state as `NAME.raw`, 720 x 1600 BGRA; `TOPEDGE_PAGE` is a picture of the same kind to lay it over. In the emulator it needs the phone's band: `make phone`, or `VIOLET_PHONE_BAND=1`.
