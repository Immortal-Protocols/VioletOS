# The keyboard thinks along

Over the keys stand up to three words. The keyboard completes the word one is writing, mends the one that is finished, and says what may come next: in German and in English at once, on the phone alone, in every field that takes words. Nothing of it ever goes to a network, and no application can read what was typed in another.

## What one sees

- The row lies on the keyboard's tray, between its edge and the first row of keys (46.5 points, the iPhone's 52 of 402 in our width; the tray is 24 higher for it, and every key stands where it stood), its words in the middle of that. No boxes; a short line, 24 high, between its places, which stands still; type of 16. A word that is longer than a third of the row gets a half of it, and there are two words then.
- **At the left** stands what was typed: in quotes if a space would change it. **In the middle** what a space writes then, in all of the ink. The others are paler. Where nothing is to be changed the word that was typed has the ink. After a space all three are what may come next, the likeliest in the middle.
- **A space, a full stop, or the key that sends** writes the middle word in the same picture. **A tap** writes any of the three, and its space; a full stop after that takes the space back.
- **Delete right after** a correction brings back what was typed, and it stays: that correction is not made again. A tap on the word in quotes says the same.
- Letters are never late for it. A key is drawn first; what the word may be is worked out a moment (28 ms) after that picture. Whoever types on sees the row change with the next letter. The words change letter by letter ([said.rs](../apps/lib/violet/src/keyboard/said.rs)): those that are the same from the beginning on stay and glide along as the word gets longer or shorter; new ones come from the left to the right, 30 ms apart, each in 0.2 s from three quarters of its size; those that are no more get pale in 0.15 s, the last one first, and another word begins once the old one is nearly gone. Whoever types on finds every letter where it is. All of it stands within half a second, and at rest it is a line like every other, to the pixel. With less movement it is there at once. (As the iPhone does it, measured picture by picture.)
- With the caret in the middle of a word it keeps still.
- **Liquid words** (`fp.words` = `liquid`, from the OS Store; off as the phone comes): the tray's upper edge sinks round the word a space would write, and what comes down there is the page: it has the colour of what is right over the keyboard, white on white, black on black
  ([liquid.rs](../apps/lib/violet/src/keyboard/liquid.rs)). That is the tone most of a band 2 to 20 pixels over the tray has, so text that scrolls by there does not change it; of a picture it is the average. As the page changes it follows in 0.2 s. One sees
  where it ends by the tray round it and by nothing else (on a page as grey as the tray it is 18 of 255 apart from that). Its word is in the tray's ink, or in black or white where that would be less than 4.5 to 1; a letter half on it has both. Whoever types on
  does not see it: it comes as soon as somebody hesitates, after twice the time a letter takes them (0.20 to 0.40 s). **It comes down in the shape it has, and only its depth grows**, in one movement; it stands there while other words come under it, carried by its
  word as the letters are (0.30 s), and one that is shorter by less than 14 points at each side changes nothing. (In version 27 it spread out as a low wave and drew together again, every time.) It goes when nothing has been meant for nine tenths of that time. A
  finger on another word calls it there at once, and there it runs along the edge as a wave. At the space, or a tap, it goes back into the edge, the word goes up with it, and the next words begin when that is gone. At rest nothing is drawn.

## Languages

The setting `fp.lang` says what is written ([tongue.rs](../apps/lib/violet/src/keyboard/tongue.rs)), `fp.langs` which languages can be chosen (as the phone comes: English and German). The globe under the keys chooses, Settings switches on and off.

| | Keys | Words |
| --- | --- | --- |
| English and Deutsch (as the phone comes) | as they always were | both at once |
| English | the same | only English ones |
| Deutsch | z and y in their German places, and keys for ü, ö and ä | only German ones |
| Français, Español, Italiano, Português, Nederlands, Svenska, Dansk, Norsk | as they are there | none: what is typed stays as it is |

A letter that is held for 0.42 s offers its marked ones, the language's own first ([offers.rs](../apps/lib/violet/src/keyboard/offers.rs)): the finger goes along them and lifts on one. Signs do so too ($ has €). A code, a password or an address has only a to z, and nothing is offered. There is no Polish, Czech or Turkish: the phone's font is cut to the letters of Western Europe.

## The two signs under the keys

Both open the same card ([menu.rs](../apps/lib/violet/src/faceplate/menu.rs), what stands in it: [choose.rs](../apps/lib/violet/src/keyboard/choose.rs)). A finger rests on the sign, slides to a row and lets go there; or it taps the sign, and then a row. The globe has the languages, the emoji and the way to Settings' page "Languages"; the keyboard sign has the keyboards on this phone and the way to "Keyboard".

The card comes out of its sign as a drop and goes back into it ([pours.rs](../apps/lib/violet/src/faceplate/pours.rs)): place, size and corner on one spring, what is written carried on it, so it can be turned round anywhere on its way. The sign stands still in every picture. Every menu that comes out of a key uses that (the OS Store's foot, Recorder's "…"). The card ends where the keys end. A key of which less than a letter's width would look out beside it goes as the card gets over it; one that looks out by more stays and is covered (`Menu::spares`).

`fp.boards` says which keyboards were got ([boards.rs](../apps/lib/violet/src/keyboard/boards.rs)): the OS Store writes one down when it puts it on, and strikes it out when it takes it off or the change is taken back. One that rests has "Use" and "Remove" on its page in the store. A new keyboard is a `Board` in [keyboard.rs](../apps/lib/violet/src/keyboard.rs), a value of `keyboard` in [look.rs](../apps/lib/violet/src/faceplate/look.rs), a line in `boards::KEYS`, and an entry with its picture in [ships.rs](../apps/open/osstore/src/ships.rs); tests ask for all four.

## The held space bar

After 0.35 s the letters are gone from the keys and the finger leads the caret: one to one for the first 36 points, then 1.8 times as far, over lines too. Between two letters it stands where the finger has it; a pale one stands at the letter it would fall to, the magnifier over it, and each letter is felt. Let go, it falls there. Nothing is typed.

The law is in [take.rs](../apps/lib/violet/src/select/take.rs), the magnifier in [loupe.rs](../apps/lib/violet/src/faceplate/loupe.rs). An application gets all of it with a keyboard that is `leading()` and a [`Field`](../apps/lib/violet/src/select/field.rs) that it steps in its loop (`step`), waits for (`wait`) and draws around what it writes (`around`). A loop that leaves one of them out has a space bar that does nothing: until 28 December that was Notes. The browser has no caret one can move yet.

## Where it does what

| Field | Words | A space mends |
| --- | --- | --- |
| Talking to Violet, Messages, a note, Missions' notes | yes | all: mistakes, capitals, umlauts, ß, apostrophes, a missing space |
| Searches (Home, App Store, OS Store, Settings, Notes, Music, Recorder, Maps, chats), names of things, a page's field in the browser | yes | only a plain mistake, and only if it is very sure; nothing gets a capital or an accent |
| Passwords, Wi-Fi, web and GitHub addresses, a page's field for a name, an address, a number or a code | no | nothing |

A field says so with `Keyboard::without_words()` (or `exact`, `address()`); what is written in it otherwise follows from the word on its last key: `send` and `return` are talk. A number, a link, an address, code, a name with an @ and a word with a capital inside are left alone everywhere.

## How it finds what was meant

`apps/lib/violet/src/keyboard/`: `lexicon.rs` (the words), `guess.rs` (the engine), `learned.rs` (what it learned), `row.rs` (the row and what a key does to it), `said.rs` (how a word changes), `liquid.rs` (what the likely one lies in, if that is on), `bench.rs` (how good it is).

A word is as likely as it is to be written here, times how likely it is that whoever means it touches the glass just so.

- **The fingers.** The keyboard keeps where each finger came down, not only which key that was. A finger lies around the middle of the key it means, one in three farther than 11 points beside it. Letters left out, typed twice, too many or in the wrong order cost as much as they are rare; so does a missing space, or a finger on a letter over the space bar. The best 48 ways through the tree of all words are kept, and each letter adds one step to them.
- **What is written here.** How frequent the word is in German and in English; which of the two is being written, by the last six words; what usually comes after the word before; and which kind of word goes there ("den" is followed by a noun of its kind, "du" by "gehst", "sehr" by "schön" and not by "schon").
- **A word nobody knows** is as likely as its letters are to follow each other. So a name typed with care stays, and "hajsd" does not. A German word made of two that are known is known: "Schreibtischschublade".
- It has to be clearly better than what was typed (by e² for a word nobody knows, e³·² for one that is a word itself).

## The words

`tools/words/*.txt`, packed by `python3 tools/build_words.py` into `apps/lib/violet/words/words.bin` (0.51 MB; `--check` says whether it is what the lists make). The image has it once, at `/etc/words/words.bin`; the runtime gives every application the same pages of it, and only those that are looked at. Nothing is unpacked: a node of the tree stands before its children, a word is known by how many stand before it, and how it is written follows from the way to it and at most one byte.

- **German**: about 43,700 forms, made by rule out of some 7,000 stems with their classes, written for Violet OS. `de-not.txt` takes out forms that are right by the rules and never written. The frequencies are by ear.
- **English**: about 21,000 forms. The frequencies and most words come from the lists of [zxcvbn](https://github.com/dropbox/zxcvbn) (MIT, `apps/lib/violet/words/LICENSE-zxcvbn`), of which only what is in `/usr/share/dict/web2` (public domain) or made of that was taken; 3,000 are ours.
- **Pairs**: about 6,000. **Names**: 1,400 first and family names, places, and names of things.
- `never.txt`: words that are known, and never proposed or written for another one.

Nothing else in it is by anybody else: that one list, open under the MIT licence, and what was written here.

## What it keeps

Every application keeps its own, in `/data/NAME.kb`, where no other application can read it (`runtime/open/README.md`, Policy). At most 500 words and 900 pairs, under 60 KB; the rarest and oldest goes first. A word nobody knows is one after it was written twice, or once on purpose. It is learned when it stays: whoever deletes into it again takes that back. Also kept: which corrections were taken back, and how much German one writes. Fields without words teach it nothing.

**Settings, System, "Forget learned words"** puts up a number (`fp.forgot`). An application whose words were learned under another number deletes them, file and all, the next time its keyboard comes, goes, or is used for the first time. One that is not opened again keeps its file until then, unread.

What the applications of the phone are called is known everywhere (`/apps/.home`), and Messages knows who is near; nothing of that is kept.

## How good it is

`tools/words/bench.txt` has 308 lines: 28 with mistakes in them, and 280 in German, English, both mixed, with names, and with words nobody knows. A model of two thumbs types them: each finger lands around the middle of its key (8.2 points across, 9.2 down, two too low), now and then two letters change places, one is left out or comes twice. Every second line was never used to set a number; these are counted:

| 2,823 words (941 different places, each typed three times) | typed right | right letters after the space | right to the last accent and capital | typed right and made wrong | keys saved |
| --- | --- | --- | --- | --- | --- |
| Two fast thumbs | 77.2 % | 96.5 % | 94.8 % | 2 of 2,180 (0.09 %) | 44.5 % |
| Typed with care | 100 % | 99.9 % | 97.9 % | 3 of 2,823 (0.11 %) | |
| Of these, words nobody knows (fast) | 72.0 % | 88.6 % | 76.5 % | 0 of 95 | 18.1 % |

Before anything was tuned it was 95.2 % and 93.1 %, with 0.23 % made wrong; with the same words in a file four times as large, 96.5 %, 94.9 % and 0.14 %.

**What these numbers are not.** The lines, the word lists and the thumbs were made by the same hand, and the thumbs miss in the way the engine expects; after each word the line goes on as it was meant. Real typing will be worse. Only the first of the 28 lines with mistakes was typed by the owner on the phone ("leandef geht navh hajsd", which comes out right); the others were made up in its manner. "Keys saved" counts a tap as soon as the word stands in the row, which nobody does all the time.

What it gets wrong by nature: words that differ only by an accent and both fit ("schon", "schön"; "hatte", "hätte"), and nouns that are also something else ("sie", "Sie").

One letter takes about 0.08 ms on the Mac (one in a hundred 0.25), so about 1 ms on the phone. Count it anew: `KEYBOARD_BENCH=FILE cargo test --profile host-test -p violet keyboard::bench`.

## What it costs

| | |
| --- | --- |
| In the image | the words once, 509 KB; and about 135 KB of code in each of the 14 applications that have a keyboard |
| In memory | the pages of the word file that are looked at, once for all applications (509 KB at most); in an application whose keyboard is up about 45 KB, up to 220 KB for the moment a letter is thought about, and up to 115 KB of what it learned |
| On the way to the glass | nothing before a key's own picture; a letter is thought about in the turn after it. The space that writes a word is the one that thinks in its own picture: one step, and all of the word only if somebody types faster than the pictures come |
