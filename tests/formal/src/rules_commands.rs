//! G2 of docs/open-runtime-provable.md for /dev/violet/sys commands: who may
//! give which command. The shipped rules, by `#[path]`, not copies:
//!
//! - `sysui`: runtime/open/sysui.rs (`Command`, `parse`, `may`, `Permit`,
//!   `Caller`, `UNLISTED`, `NO_WORD`, `direct_usb_blocked`).
//! - `policy`: runtime/open/policy.rs (`sys_cap_of`). On a host it is joined
//!   to the real Sentinel engine in memory (system/sentinel/hostlink.rs), so
//!   its answers are decide.rs `sys_cap`'s.
//!
//! The enumerated proofs are plain tests over these two modules, in
//! tests/formal/tests/open_commands.rs: every verb in the tables, every kind
//! of caller, representative words after the verb, lines of arbitrary
//! bytes. Kani is weak on string matching (`split_whitespace`, the table
//! rows of `may`), so the harnesses below fix the words of a command and
//! leave the caller symbolic: all 2^31 of them, where the plain tests take
//! every flag and 12 values of `own`. Their bounds are written above each.

#[path = "../../../runtime/open/sysui.rs"]
pub mod sysui;

#[path = "../../../runtime/open/policy.rs"]
pub mod policy;

#[cfg(kani)]
mod proofs {
    use super::sysui::{may, Caller, Command, NO_WORD};

    /// Any caller at all: every flag free and all 65536 values of `own`,
    /// also the combinations trusted_ui.rs never builds.
    fn any_caller() -> Caller {
        Caller {
            front: kani::any(),
            system: kani::any(),
            opener: kani::any(),
            settings: kani::any(),
            home: kani::any(),
            store: kani::any(),
            edge: kani::any(),
            usb: kani::any(),
            own: kani::any(),
            locked: kani::any(),
            covered: kani::any(),
            sys: kani::any(),
            power: kani::any(),
            bare: kani::any(),
            vpn: kani::any(),
            data: kani::any(),
        }
    }

    /// Is this caller an app that somebody installed, writing its own line?
    /// No identity from the boot image, and not the cable. It holds no
    /// `system` (the Sentinel gives an installed app none), and it does not
    /// run as Home or Settings.
    fn installed(c: &Caller) -> bool {
        !c.system && !c.opener && !c.settings && !c.home && !c.store && !c.edge && !c.usb && c.own == 0 && !c.sys && !c.power && !c.bare && !c.vpn
    }

    /// `Caller::own` of Home, Settings, the Agent, the App Store and My
    /// Violet (sysui.rs, the last two by their values there).
    const REMOVERS: u16 = 2 | 4 | 8 | 32 | 64;

    /// The command of these words, as `parse` would give it.
    fn cmd<'a>(line: &'a str, verb: &'a str, arg: Option<&'a str>) -> Command<'a> {
        Command { verb, arg, third: None, line }
    }

    fn ok(line: &str, verb: &str, arg: Option<&str>, c: &Caller) -> bool {
        may(&cmd(line, verb, arg), c).is_ok()
    }

    // Bound: 12 fixed commands, the arms of `may` that answer by themselves
    // (they never reach the tables). The caller is fully symbolic: every
    // flag and every `own`, 2^31 callers, where the plain tests take 12
    // values of `own`.
    // Covers: for each of these commands the permit is given exactly under
    // the condition written here, and so never to an installed app.
    // Does not cover: other commands, other words after the verb, lines as
    // bytes (the plain tests in tests/open_commands.rs enumerate those).
    #[kani::proof]
    #[kani::unwind(20)]
    fn kani_commands_guarded_arms_permit_exactly_their_caller() {
        let c = any_caller();
        let open = !c.locked && !c.covered;
        let settings_front = c.settings && c.front;

        assert!(ok("radios", "radios", None, &c) == (c.edge && !c.usb && open));
        assert!(ok("incident", "incident", None, &c) == (settings_front && open && !c.usb));
        assert!(ok("agent-unpair", "agent-unpair", None, &c) == (settings_front && open));
        assert!(ok("usb on", "usb", Some("on"), &c) == (settings_front && !c.usb));
        assert!(ok("passcode set", "passcode", Some("set"), &c) == settings_front);
        assert!(ok("shield-link on", "shield-link", Some("on"), &c) == settings_front);
        assert!(ok("screen-access on", "screen-access", Some("on"), &c) == (settings_front && !c.locked));
        assert!(ok("top take", "top", Some("take"), &c) == c.edge);
        assert!(ok("set agent.prefs", "set", Some("agent.prefs"), &c) == ((settings_front && open) || (c.opener && !c.home && !c.edge && !c.usb)));
        assert!(ok("set agent.offer", "set", Some("agent.offer"), &c) == (c.opener && !c.home && !c.usb));
        assert!(ok("set fp.unlock", "set", Some("fp.unlock"), &c) == ((settings_front && !c.locked) || c.usb));
        assert!(ok("set fp.nightAuto", "set", Some("fp.nightAuto"), &c) == (settings_front && !c.usb && open));

        if installed(&c) {
            assert!(!ok("radios", "radios", None, &c));
            assert!(!ok("incident", "incident", None, &c));
            assert!(!ok("agent-unpair", "agent-unpair", None, &c));
            assert!(!ok("usb on", "usb", Some("on"), &c));
            assert!(!ok("passcode set", "passcode", Some("set"), &c));
            assert!(!ok("shield-link on", "shield-link", Some("on"), &c));
            assert!(!ok("screen-access on", "screen-access", Some("on"), &c));
            assert!(!ok("top take", "top", Some("take"), &c));
            assert!(!ok("set agent.prefs", "set", Some("agent.prefs"), &c));
            assert!(!ok("set agent.offer", "set", Some("agent.offer"), &c));
            assert!(!ok("set fp.unlock", "set", Some("fp.unlock"), &c));
            assert!(!ok("set fp.nightAuto", "set", Some("fp.nightAuto"), &c));
        }
    }

    // Bound: 6 fixed commands, the arms of `may` that name who may give the
    // command and leave the answer to the end of `may` (the lock, the cover,
    // then who). The caller is fully symbolic, as above.
    // Covers: the end of `may` for every caller: a rule with NOT_LOCKED
    // refuses a locked phone, one with NOT_COVERED a covered one, and
    // otherwise the permit is given exactly to the callers the rule names.
    // An installed app gets the four `system` ones never.
    // Does not cover: commands that reach the tables (RULES, ANYONE, KEYS) or
    // a word list (`app-api call` was tried here: `among` splits a 38 byte
    // string, and the harness did not finish in 200 s). The plain tests
    // enumerate those.
    #[kani::proof]
    #[kani::unwind(20)]
    fn kani_commands_rule_arms_permit_exactly_whom_they_name() {
        let c = any_caller();
        let open = !c.locked && !c.covered;

        // SYSTEM | USB
        assert!(ok("set relay", "set", Some("relay"), &c) == (c.system || c.usb));
        assert!(ok("power suspend", "power", Some("suspend"), &c) == (c.system || c.usb));
        assert!(ok("screen-share status", "screen-share", Some("status"), &c) == (c.system || c.usb));
        // SYSTEM
        assert!(ok("screenshot display", "screenshot", Some("display"), &c) == c.system);
        // FRONT | NOT_LOCKED | NOT_COVERED
        assert!(ok("location", "location", None, &c) == (c.front && open));
        // FRONT | SYSTEM | USB
        assert!(ok("screen-share stop", "screen-share", Some("stop"), &c) == (c.front || c.system || c.usb));

        if installed(&c) {
            assert!(!ok("set relay", "set", Some("relay"), &c));
            assert!(!ok("power suspend", "power", Some("suspend"), &c));
            assert!(!ok("screen-share status", "screen-share", Some("status"), &c));
            assert!(!ok("screenshot display", "screenshot", Some("display"), &c));
        }
    }

    // Bound: the commands `power off` and `shield-link` with no word, every
    // caller.
    // Covers: the property G2 wants of them over `may` alone, exactly.
    // Powering the phone off is for who runs as Home or Settings or is the
    // top edge (`Caller::power`, as power.rs `power_command` asks): from the
    // top edge as a system app on an open phone, from the others in front
    // and unlocked. `shield-link` is for who holds `system`. An installed
    // app gets neither.
    #[kani::proof]
    #[kani::unwind(20)]
    fn kani_commands_installed_app_no_permit_for_power_off() {
        let c = any_caller();
        let open = !c.locked && !c.covered;
        let off = ok("power off", "power", Some("off"), &c);
        assert!(off == (c.power && if c.edge { c.system && open } else { c.front && !c.locked }));
        assert!(ok("shield-link", "shield-link", None, &c) == c.sys);
        if installed(&c) {
            assert!(!off);
            assert!(!ok("shield-link", "shield-link", None, &c));
        }
    }

    // Bound: the one command `install-app .undo`, every caller.
    // Covers: the property G2 wants of it over `may` alone, exactly. Taking
    // back a removal is My Violet's and the trusted installers' (device.rs
    // `sys_remove_app`), on an unlocked phone. An installed app gets no
    // permit for it.
    #[kani::proof]
    #[kani::unwind(20)]
    fn kani_commands_installed_app_no_permit_for_install_app_undo() {
        let c = any_caller();
        let undo = ok("install-app .undo", "install-app", Some(".undo"), &c);
        assert!(undo == (!c.locked && c.own & REMOVERS != 0));
        if installed(&c) {
            assert!(!undo);
        }
    }

    // Bound: a line of exactly 1 symbolic ASCII byte: all 128 of them.
    // Covers: `parse` returns for each without a panic; it gives no command
    // exactly when the byte is a blank; else the verb is the byte.
    // Does not cover: anything longer. With 2 symbolic bytes (ASCII, or any
    // text through `from_utf8`) the harness did not finish in 200 s: Kani
    // does not get through `split_whitespace` on symbolic text in its time.
    // Nor `may` on what was parsed: its tables are long strings. The plain
    // tests take every line of up to 6 letters from an alphabet of 7, and
    // every 1 and 2 byte text through `may`.
    #[kani::proof]
    #[kani::unwind(4)]
    fn kani_commands_parse_gives_a_verb_or_nothing() {
        let bytes: [u8; 1] = kani::any();
        kani::assume(bytes[0] < 0x80);
        // ASCII is text: no check of it is needed (or affordable here).
        let text = unsafe { core::str::from_utf8_unchecked(&bytes) };
        let blank = bytes[0] == b' ' || (bytes[0] >= 9 && bytes[0] <= 13);
        match Command::parse(text) {
            None => {
                assert!(blank);
                assert!(NO_WORD.len() == 22);
            }
            Some(cmd) => {
                assert!(!blank);
                assert!(cmd.verb.len() == 1 && cmd.verb.as_bytes()[0] == bytes[0]);
                assert!(cmd.arg.is_none() && cmd.third.is_none());
                assert!(cmd.line.len() == 1);
            }
        }
    }
}
