# From light to dark, on all of the glass at once

Light or dark is `fp.appearance`, put on in Settings › Display and with the round key in the control center (`look::dress`: theme, ground and boxes go with it, and `fp.rev` last). Who draws what is the same as ever: each application its own page, the
keyboard on it too; the top edge its black; Display the time and the charge, in the ink that reads on what lies under them.

What happens, in order ([turn.rs](../runtime/open/turn.rs) how, [turning.rs](../runtime/open/turning.rs) when and who):

1. `fp.appearance` is another word than before, and `fp.rev` is set. The runtime keeps the page that is seen, as it is. From here on the glass shows that, whatever is composed (the control center moves meanwhile).
2. The application in front hears of it (`FOCUS_GAINED` with code 3, `Event::look_changed`), unless it changed the look itself. It reads the look (`get-prefix fp.`), draws itself anew, straight into the memory the runtime shows, and hands over a
   whole picture. None of that is seen before. One that does not read the look within 0.25 s has nothing else to show; one that has read it is waited for 1.2 s at the most.
3. If the page is out of focus under the control center, the new one is made soft first (four turns of the loop).
4. The one page goes into the other in 0.3 s, a picture with every refresh, mixed by the runtime. The application may draw on, and that is in it. The time turns to the other ink as the page under it is half way; the top edge asks at the beginning what it
   lies over from now on (`top take` says `ground`), for the fine line round its black on a dark page and the milk in what is out of focus.
5. With the first of these pictures Home hears of it (`CONFIG_CHANGED`) and draws itself behind the application. Once all is over the others do whose pages wear the look (`wears_the_look`). Settings draws itself behind the others; those that do not yet
   (the stores, My Violet, Missions, the Arcade) open on the ground of the new look until they have, never on their old page.

With Settings › Reduce motion there is no way from one to the other: the new page is there, whole, in one picture. A window that opens or closes ends all of it: that is drawn by its own rules.

It costs the memory of one page (4.6 MB, for less than a second; without it the page turns as it can), and for 0.3 s a mix of the whole glass with every picture (`pixels::blend`).

Tests: `tests/integration/scenarios/turn.rs` (the order and the mixing), `light_turns_into_dark_in_one_movement` in Settings (the page Display, picture by picture, with the runtime's own source), `in_another_look_all_of_home_is_handed_over_at_once` in Home.
What joins it to the screen (turning.rs) is only type-checked on the host.
