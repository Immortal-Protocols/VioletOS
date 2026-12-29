# Settings: what is in it, and why

The owner, 27 December 2026: "Then also I want to refine all setting screens and make sure we only have settings in the settings that make sense. Design all of
them." This is the sorting behind it (version 22): every page and every row Settings had, what each of them is, and what became of it. How a page looks is version 23's (below). The pages are drawn as
670 (the first page), 692 and 850 to 856 of the canvas and built in [apps/open/settings](../../../apps/open/settings/README.md).

A row is one of four things. A **setting** is something somebody would change. A **fact** is something somebody comes to read. An **act** does something once.
What is none of these for somebody who only has a phone, but helps somebody who repairs one, stands on one page of its own: **For developers**, behind a long
press on the version under System.

## How a page looks (version 23)

The owner, 27 December, late: "Twelve rows, what matters first: not bad, but inside Wi-Fi the big Wi-Fi at the top: spacing is weird and just doesn't look neat and good … Please don't overcomplicate that, the settings
can be very straightforward." So a page is rows under quiet words, and nothing else where rows do:

- **A row** is 64 high: a name at the left, at the right one short thing (a value, a switch, how well something is received, or one short word that does it: "Pair", "Put on Home"). A second line only where one line does not say it.
- **No box has a large name, a sign and keys in it.** What stood in one is a row, and what one reads or does about it is a page of its own behind that row, with its name at the head. **A small arrow** says that there is one.
  Where a switch ends the row the arrow stands behind the name, and all of the row left of the switch opens the page (the night light).
- **Nothing opens in place**, so nothing pushes the rest of a page about. A network, her Mac, the model, the night light, an application, what applications may use, the Shield, a finger and a Bluetooth device have pages.
- **Signs** stand on the first page, where they help to find a row, and where they are the thing itself: applications, what these may use, Bluetooth devices. They move on the first page only.
- **Two boxes side by side** are left where they show what they are: light and dark, Home as tiles or as a list. **A slider** is left where there is more or less of something: brightness, volume, warmth, and how long she
  thinks (the owner: "what happened to my requested model thinking level slider that we need?"), which has a stop for each level and says it by its word.
- **How it moves**: what is new gets its light where it will stand, what is gone gets pale where it stood, what stays is carried to its new place between the pixels. A network that is joined goes up from the networks to
  "Connected", over the others, with a small ring at its end; what the ring stood for takes its place there. Nothing is drawn a second time at the end of a way, so nothing shifts.

## The order

Twenty rows were on the first page; there are twelve, in five groups, each a thing people have in their head. What matters now stands over all of them by itself, two
things at the most, and is gone when it is settled.

| Group | Rows | Behind it |
| --- | --- | --- |
| (what matters now) | an app was stopped; hardly any room; not online; the VPN is on; a new version | the page that settles it, or it is settled right there. (Not that the phone has no passcode: that is somebody's choice, and Lock says it) |
| Connections | Wi-Fi, Bluetooth, Mobile data | the iPhone's internet and the VPN are ways to be online, so they stand under the networks |
| Display and sound | Display, Sound, Home screen | the night light is on Display |
| Violet | Violet | her Mac, what she may do, how one calls her, the model and how long it thinks |
| Lock and privacy | Lock, Apps | passcode, fingers and the cable are three ways into the phone; what may be used is a thing of the apps. Apps says how many there are and how many are not on Home |
| Phone | Battery, Storage, System | the version and its update, the time, restart and off |

## What was found out

- **Home screen › Spacing and Padding did nothing.** They were kept (`fp.homeGap`, `fp.homePad`), and no application reads them since Home is laid out anew. Taken out.
- **Violet Shield › Strict** said that "an app your Mac has not checked does not start". The Shield does no such thing: Strict only means that apps which came with the
  phone can be stopped as well ([shield.rs](../../../runtime/open/shield.rs) `Mode::Strict`). The three words are three sentences now, and true.
- **Mobile data** said that the SIM card asks for its PIN, and had nowhere to type it, though the system takes one (`cellular pin`). It is typed on figures now.
- **A permission that is turned on again** went away with its switch and stood there as "Asks first". The switch stays on now and says so under its name; one that was
  never asked for can be turned off before it is.
- **Show on Home** was an act that left Settings, whether the app was on Home or not, and it was four touches deep: the owner had taken Notes and the Recorder off Home and did not find
  the way back. Every app has a switch for it now, those that are not on Home stand first on Apps, each with one word that puts it there, and Home screen and the search lead there too.
  An app that does not stand on Home by itself (Maps, Icons) could not be put there at all: Home heard it and changed nothing. It does now.
- **An app had two names**: "Bitchat" here, "Messages" on Home. It has the one Home shows, also one its owner gave it.
- **What used the battery** the system does know (My Violet shows it), but not Settings: what somebody uses all day is kept from every app that can go online
  ([diary.rs](../../../runtime/open/diary.rs)), and Settings fetches the updates. So the page leads to My Violet.

## Every row

"Kept" is on the same page, "joined" on another one.

| Was on | Row | It is | Now | Why |
| --- | --- | --- | --- | --- |
| First page | twenty rows | doors | twelve, in five groups | nobody reads twenty |
| Wi-Fi | Wi-Fi | setting | kept, the first row; off, it is the only one (the iPhone's internet and the VPN stay while they are on) | |
| | Networks | setting | kept, each with how well it is received | that is how one chooses |
| | Scan again | act | taken out: it looks by itself while the page is open | nobody should have to ask |
| Wi-Fi › a network | Status, Signal, Security | facts | Signal is a row of its page, a word ("Good"); that one is in it "Connected" says, a lock that it is secured | |
| | IP address, Router, DNS, Wi-Fi address | facts | kept, on its page; a touch copies one | somebody asks for them once a year |
| | Signal strength (dBm), channel, access point, key exchange, link mode | for repair | For developers | |
| | Forget this network | act | kept, last on its page, apart; asks | |
| Bluetooth | Bluetooth, On | neither | taken out; it says so only when it is off | it cannot be switched, so it was no row |
| | (28 December, with the main project's headphones) Play sound on | setting | the first row once there are headphones; a box over the page has the phone and them, and Music opens it | it is what one comes for with headphones |
| | (the same) Connect, Disconnect | act | one word at the end of the row; on the headphones' page | |
| | My devices, Pair | setting | kept; a device has its page, with "Forget this device" | |
| | Status "Paired", Kind | facts nobody needs | taken out: what it is, its sign says | |
| | Address | for repair | For developers | |
| Mobile data | Mobile data | setting | kept, the first row | |
| | Carrier, Network, Signal | facts | one row under "Connected" | |
| | Signal in dBm, SIM card "Ready, …1234" | for repair | For developers | |
| | Roaming | fact | said only abroad, where data costs more | "No" helps nobody |
| | Access point | setting, for few | there when the phone cannot get online with its SIM card, and For developers | "Automatic" is right for everybody else |
| | Meter | setting | kept, as a sentence | |
| | Test connection | act | kept, a row here and on the page of the network one is in; it answers at its end ("84 Mbps, 21 ms", "No internet") | |
| Access point | IP version, Address | for repair | For developers | |
| iPhone internet | all of it | setting | joined: under Wi-Fi, one page | it is one more way to be online |
| VPN | Status, Open WireGuard | door | joined: under Wi-Fi | |
| | Disconnect | act | on the first page while it is on | then it matters |
| Display | Light, Dark | setting | kept: two boxes that are what they say, and the page turns from there | |
| | Brightness | setting | kept | |
| | Reduce motion | setting | kept | |
| Night light | all of it | setting | its switch on Display; warmth, when, and the way of the night on its own page | most only turn it on |
| Home screen | Tiles or List | setting | kept, drawn as what they are | |
| | (new) Apps on Home | door | how many are not there, and the way to them | one looks for a missing app here as well |
| | Search field | setting | kept, seen in the drawing | |
| | Spacing, Padding | did nothing | taken out | |
| | Spacing in apps, Reset | belongs to a look | For developers; the search finds it | how a phone looks is had in the OS Store |
| Sound | Volume | setting | kept; let go, it is heard | |
| | Vibration | setting | kept; turned on, it is felt | |
| Agent | the Mac, Pair, Unpair | setting | a row with its name; pair another and unpair on its page | |
| | Screen access | setting | kept, as a sentence, with what else she may do | |
| | Hold the power key, Swipe from the right edge | setting | kept | |
| | Try it now | act | taken out: the key at the foot of the first page is hers | |
| | Button on Home | setting | joined: Home screen, seen in the drawing | |
| | Relay | for repair | For developers | |
| Model | the list, Thinking | setting | a row on Violet with the one that is chosen; its page has the list, and Thinking as a slider | |
| | Bro, "Not paired" | nothing one can choose | not there until it can be had | |
| Passcode | Passcode, Change passcode | setting | joined: Lock | |
| | Lock now | act | taken out: the side key does it | |
| Fingerprint | the switch, the fingers | setting | joined: Lock; each finger is a row that gets dark when it is recognised, with a page: rename, remove | |
| | Stored "2 of 5, 1 KB", Sensor 0x1520, Secure storage | for repair | For developers | |
| App permissions | by what is used | setting | joined: Apps, over the apps | one page for "who can hear me" and "what may this one do" |
| Violet Shield | the switch | setting | a page behind Apps | it watches the apps |
| | Monitor, Enforce, Strict | setting | three sentences | nobody could choose between three words |
| | Frozen apps, Release | act | kept, and on the first page as long as there is one | |
| | Mac "Connected", Rules 3 | for repair | For developers | |
| USB access | USB access | setting | joined: Lock | a cable is a way into the phone |
| Apps | the apps, their sizes | setting | kept, each says what it may use | |
| An app | Permissions | setting | kept, as sentences | |
| | Show on Home | act | a switch, on or off, first on the app's page | |
| | Size, Delete app | fact, act | kept | |
| Battery | Charge, how long it lasts | fact | kept | |
| | Charging | fact | said under the figure | |
| | Power source, Current, Temperature | for repair | For developers; the warmth is said when it stops the charging | |
| Storage | used, of how much, free | fact | kept | |
| | Files, System, Apps | fact | kept, a row each; behind Apps are their sizes, and there they are deleted; Files opens My Violet | a bar that is not to scale explains nothing |
| Software update | all of it | act | kept, behind System; a new one stands on the first page | |
| Date and time | the time, 24-hour time | fact, setting | kept, behind System | |
| | twenty cities | setting | one row with the city; its page has them all, 212 with their lands, and one types | nobody looks through a list of cities; and most people were in none of the twenty |
| About | Model | fact | kept | |
| | Kernel seL4, USB start | for repair | For developers | |
| | Restart, Power off | act | kept, side by side | |
| Not built yet | Hotspot, Flight mode | what the phone cannot do | only the search finds them, as before | |

## What was not drawn, and why

The owner had turned these down before, so they are neither on the canvas nor in the phone: light and dark as two phones (219), water in the battery (225), a phone at the
head of a page of Settings (216, 226), the battery or the storage as strokes (387), a shape like the battery's for the storage (412), tiles as large as what they hold
(486), a choice between icon sets in Settings.

## Still open (27 December, late)

- **The first page on its way** costs about 1 ms a picture on the Mac while all of its rows move at once (0.55 at rest), more than the 0.7 it is to cost; half way down 0.8. About 0.5 of it are the soft edges at both ends
  (`faceplate::edges`), which are the same in every application. The other pages take 0.1 to 0.6.
- **"What used it"** (Battery) and **"Files"** (Storage) open My Violet at its first page, not at its battery and its storage.
- Not tried on a phone: the PIN of a SIM card, pairing, fingers, Wi-Fi's 20 seconds and what is asked for during them, "On Home" together with Home, the model's slider with her list.
