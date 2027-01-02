# RFC: only the paired companion app may answer the phone's prompts

**Status: proposal. Nothing here is built.** The owner wants a computer to be able to answer the phone's prompts, and perhaps only the Violet companion app, not every program on that computer ([#561](https://github.com/Immortal-Protocols/VioletOS/pull/561), M5).

## Today

With USB access on and the phone unlocked, whatever is on the other end of the cable can see an ordinary prompt and tap Allow. The lock screen, the passcode pad, the USB access question and the screen-access sheets are private to the phone ([usb_access.h](../targets/moto-g-play-2024/usb_access.h), `usb_private_now` in [server.rs](../system/compositor/server.rs)).

- **The phone cannot tell programs apart.** A tap is vendor request 0x54 with a position. Any program that can open the USB device can send it.
- **The companion app does not do this yet.** It talks to the phone over an encrypted link to the Agent app. Its tap tools reach the emulator only. The programs that tap a real phone over USB are the command line tools (`fogona-host`, `moto-package` and the scripts that use them).

So "companion only" means two changes: raw USB taps stop working on prompts, and the companion gains a way to answer them.

## How the phone would know the companion

A signature, checked per answer. Not a program name, a USB serial or a secret sent once: another program can copy those.

1. **Enrol.** The companion makes a P-256 key in the Mac's Secure Enclave. The phone takes its public half once, on a sheet Display draws, with the passcode. Storage keeps it in the sealed key block, beside what the person already allowed there.
2. **Ask.** When a prompt is up, Display publishes a fresh random number and what is being asked: the app, the permission and the prompt's number.
3. **Answer.** The companion shows the same question. On Allow it signs the random number, the question and the answer. The answer may travel over USB or the existing link: the signature is what counts.
4. **Check.** The signature is verified on the phone in a component Display trusts, for the prompt that is on the glass now. The number is used once and dies with the prompt.

The private screens above stay private. Raw USB taps go on working in apps, Home and Settings.

**The pairing key of today will not do.** Its seed is a software key the companion app reads from the login keychain, and the phone's half of that trust is with the Agent app and the Open Runtime, which Display must not depend on.

## Does it hold up against other software on the same Mac?

| Who | Raw taps today | With signed answers |
|---|---|---|
| A program that opens the USB device | Can answer | Cannot |
| A program that copies the companion's files or messages | Can answer | Cannot: the key does not leave the Secure Enclave, and an answer works once |
| A program that asks the keychain for the companion's key | Can answer | Cannot, if the key is limited to our signed app (a keychain access group) |
| A program allowed to control the screen (Accessibility), clicking Allow in the companion | Can answer | **Can**, unless each answer needs Touch ID |
| Violet's own agent, through the companion's tools or local API | Can answer | Only if we let it. Approval must not be one of its tools |
| Someone with administrator control of the Mac | Can answer | Can wait for, or trick, a real approval |

So it stops ordinary programs and copied keys, and does not stop a program that can already click for the user. Touch ID on each answer closes most of that gap, but is then about as much work as touching the phone. A middle way is Touch ID only for lasting or powerful answers: installs, system updates, pairing.

## What it costs

- **Developers:** command line tools can no longer answer prompts on a normal image. Test images (`VIOLET_TEST_USB_PROMPTS=1`) still can. Scripted runs on a daily phone would go through the companion.
- **Phone:** enrolment on Display, a prompt challenge page, one more sealed value in Storage, and P-256 checking. The Sentinel's pairing module ([pairing.rs](../services/sentinel/pairing.rs)) specifies such a check but the phone does not use it yet. Display and the Open Runtime have limited room on the Moto G Pure.
- **Mac:** the Secure Enclave key, its access group in the signed app, a prompt window, and replacing the key when the Mac is replaced. Preview and development builds are signed differently and would need enrolling separately.
- **Both boards** need the same rule in their USB gates.

## Recommendation

Build it, in this order, so nothing the owner uses stops working in between:

1. Enrolment and signed answers, beside today's raw taps.
2. The companion's prompt window.
3. Then refuse raw taps on prompts.

## To decide

1. Is it acceptable that command line tools lose this on normal images?
2. Touch ID: never, for the powerful answers only, or always? This proposal suggests the powerful ones only.
3. May Violet's agent ever answer a prompt? This proposal says no.
