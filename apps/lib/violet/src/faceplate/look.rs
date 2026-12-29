//! How the whole system is dressed: the settings of Settings › Look, Colours, Display, Home
//! screen and Sound and touch (the reference's review panel), and what follows
//! from them (colours, type, corners, sizes). One table for every application.
//!
//! The settings are the ones of the Faceplate reference (os/shell.js: `defaults`, `LOOKS`,
//! `colours()`), kept in the runtime's shared settings as `fp.<key>` so that they survive a
//! restart and every application reads the same values. A commit writes `fp.rev` last.
//! Applications check it on Display's change event and again on return to the front.
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

use super::dark;
use super::looks::{self, Style, Type, LOOKS, LOOK_BASE, PRESETS};
use super::themes::{Roles, Theme, RAMP, THEMES};
use super::tokens::{self, radius, size};
use crate::Color;

/// Every choice of the reference's review panel that the handset can make, with its options.
/// The first option is the default, unless `DEFAULTS` names another. (HANDOFF section 0,
/// "Appearance on the handset".)
pub const OPTIONS: &[(&str, &[&str])] = &[
    ("corner", &["system", "round"]),
    // Keep both original named scales and offer exact reading sizes in the same Type control.
    ("typeScale", &["small", "large", "90%", "100%", "125%"]),
    ("keys", &["centre", "split"]),
    ("density", &["regular", "compact"]),
    ("fullIcon", &["small", "large"]),
    ("depth", &["deep", "lifted"]),
    ("tones", &["one", "lead"]),
    ("appearance", &["light", "dark"]),
    // (8 Dec) the design's marker sets: the rough pictures the owner chose (faceplate::marks)
    ("iconTheme", &["dots", "pixel", "rough", "marker", "sketch", "scrawl", "loop", "crayon", "pebble", "thread"]),
    // (8 Dec) the design system: Faceplate as it was, or Studio (white, grey tiles, one black),
    // the owner's choice for the whole phone (faceplate docs/studio.md)
    ("form", &["faceplate", "studio"]),
    ("missionsLook", &["violet", "studio"]),
    // (8 Dec) Studio's spacing, in pt (Settings › Design › Spacing): the gap between tiles
    // everywhere, the gap on Home, and Home's inset from the screen's edges
    ("seam", &["4", "0", "1", "2", "3", "5", "6", "8", "10", "12", "16"]),
    ("homeGap", &["4", "0", "1", "2", "3", "5", "6", "8", "10", "12", "16", "24"]),
    ("homePad", &["12", "0", "4", "8", "10", "16", "20", "24", "32"]),
    ("pixelGrid", &["fine", "coarse"]),
    ("notesIcon", &["nib", "page", "pencil", "caret", "quill"]),
    ("dots", &["round", "bold", "fine", "square", "diamond"]),
    ("join", &["dots", "chosen", "slots", "slats", "strokes", "lines"]),
    ("icons", &["dots", "line"]),
    ("motion", &["always", "once"]),
    ("searchBar", &["pull", "always"]),
    ("searchMove", &["recede", "drop", "cut"]),
    ("home", &["bento", "index"]),
    ("status", &["on", "off"]),
    // The live voice header uses this choice everywhere. Missing values take Edge, while
    // explicit choices saved before Edge joined this list retain their original names.
    ("agentLook", &["edge", "glow", "bars", "wave", "gauge", "lamp"]),
    // Retained for the agent page's older drawings and saved settings. The header's only
    // style selector is agentLook in Settings > Agent.
    ("agentForm", &["edge", "voices", "line", "orb", "ring", "grain"]),
    ("agentShade", &["grey", "warm"]),
    // round 22: what stood in the middle of the top edge while the agent was there. Withdrawn
    // in round 31 (no island; Display draws none): kept only so a stored value still reads, and
    // no page of Settings offers it.
    ("agentIsle", &["word", "tab", "hidden", "line"]),
    // the agent's edge (`interactions::edge_rows`; Settings › Agent › Edge rows): round
    // 32, two rows, or three as a ramp (round 27's "three" is now the ramp)
    ("edgeRows", &["two", "ramp"]),
    // round 34: the black liquid the agent's screen is pulled out of, beside the power key or at
    // the top edge over the front camera (`interactions::droplet::top`)
    ("agentDrop", &["side", "top"]),
    // Home's top edge: free (25 December, the owner: "the top white edge is bad … I want free flow":
    // what scrolls runs sharp to the glass's own edge; the default), or as round 26 had it, glass (a
    // real blur, nothing laid over it) or frost (the same glass with the ground's tone thinly over
    // it); round 24's "blur" is glass
    ("topEdge", &["free", "glass", "frost"]),
    ("switchStyle", &["ink", "tight", "slim", "soft"]),
    ("recKeys", &["words", "icons"]),
    // round 25: the accent key flat, lit from its corner with a grain, or that grain never
    // still (os/os.css, `accentKey`). Withdrawn in round 29 (an accent key is the accent, flat:
    // `parts::grained` is false whatever is stored): kept only so a stored value still reads,
    // and no page of Settings offers it.
    ("accentKey", &["plain", "grain", "live"]),
    // round 25: how the map is drawn (os/apps/maps.js SHEETS, chosen in Maps itself)
    ("mapStyle", &["system", "line", "survey", "chart", "blueprint"]),
    // Settings › Sound and touch › Reduce motion: parts change place without moving, and
    // pictures stay on their rest pose.
    ("reduce", &["off", "on"]),
    // Settings › Sound and touch › Touch signals (os/shell.js `haptics: true`): off, nothing
    // asks the motor for a signal (`crate::haptic`).
    ("haptics", &["on", "off"]),
    // (9 Dec) the picture of the build on Home (faceplate `buildIcon`): the agent's ring drawn by
    // a pen round and round, or a plant that grows (marks `build`, `plant`)
    ("buildIcon", &["ring", "plant"]),
    // (9 Dec) the agent's key at the foot of Home (faceplate `agentKey`, os/agentkey.js): none, a
    // black capsule in the middle, a round key under the right thumb, or a bar the width of Home
    // (Home's key.rs)
    ("agentKey", &["off", "capsule", "thumb", "bar"]),
    // Settings, Agent: how the agent is opened. Off, a hold of the power key is a press like any other (runtime/open/power.rs),
    // and a finger that comes in from the right edge is the app's (Display's `side_pull`).
    ("agentHold", &["on", "off"]),
    ("agentEdge", &["on", "off"]),
    // (26 Dec) what comes with the phone in more than one form and is had in the OS Store (shop/worn.rs), the phone's own first: the
    // control center from side to side, its lower edge a hill or a wide wave (28 Dec), or slim, and Violet out of the side, at one's thumb or pulled up from below. (What grew while she made something, `grows`, was a third one until 27 December: a
    // phone that still has it stored takes no notice of it)
    ("control", &["hill", "slim", "wave"]),
    ("violet", &["side", "thumb", "below"]),
    // (27 Dec) her black at the right side: where she is called there, or as long as she listens (runtime/open/places.rs `Side`)
    ("side", &["called", "stays"]),
    // (27 Dec, late) the menu over what is taken of a text: black, or like smoke (select/draw.rs)
    ("textmenu", &["black", "smoke"]),
    // (28 Dec) the volume as its keys are pressed: beside them at the right side, or in a card at the camera (apps/open/topedge/src/beside.rs, card.rs)
    ("volume", &["side", "card"]),
    // Settings › Agent › Installing › Install apps when ready: on unless turned off (an app or
    // a change to one installs once built and checked). System changes still require approval.
    ("agentAutoApps", &["on", "off"]),
    // (28 Dec, later) the keyboard: the phone's own, or rounder with its keys closer to each other (keyboard.rs `OWN`, `ROUND`)
    // (28 Dec, version 27) letters without a box, or black (`OPEN`, `BLACK`). (Keys close to each other as one slab are gone again, the owner: "makes no sense". Who had them has the plain ones.)
    ("keyboard", &["own", "round", "open", "black"]),
    // (28 Dec, version 26) what one sees while Violet makes an app: her ring, which closes with the work; a hand-drawn flower that grows with it, or a blossom that opens (flower.rs); or her dots, which leave her ring and set down on the
    // outline of the app's tile
    ("work", &["ring", "flower", "dots", "blossom"]),
    // (28 Dec, morning) the light pages: Studio's white, or ivory, which the owner's phone wore from 3 to 25 December. It is said here and worn as a theme, a ground and boxes (`put_on`, `paper`)
    ("pages", &["white", "ivory"]),
    // (28 Dec, morning) the sliders: with weight, or with firm ends and no swing (slider.rs)
    ("sliders", &["weight", "firm"]),
    // (28 Dec, morning) what stands in the battery at the top: its figure (a bolt over the middle while it charges); nothing; or its figure always, and a small bolt beside it (system/compositor/status_band.rs)
    ("battery", &["figure", "plain", "both"]),
    // (28 Dec, version 28) the page behind what comes over it: a shade lies on it (afar.rs), or it goes out of focus under a grey veil (apps/open/topedge/src/see.rs). It is another word than before (`sees`, whose first was the blur), so that
    // nobody has the blur who had only put the phone's own back
    ("behind", &["shade", "focus"]),
    // (28 Dec, morning) her word at the top: before the camera with her ring behind it, or her ring first (apps/open/topedge/src/card.rs)
    ("herword", &["word", "ring"]),
    // (28 Dec, morning) what stands over a finger that moves an end of what is taken: a glass, or the letter (select/letter.rs)
    ("lens", &["glass", "letter"]),
    // (28 Dec, version 28) what is said while one talks to her: up to three lines in the middle and then the next (words/block.rs), or from the column on that her words have everywhere, so that nothing moves. (That was `left`, and the phone's own,
    // until version 27: a phone that has it stored gets what is the phone's own now)
    ("talk", &["middle", "column"]),
    // (28 Dec, later) the OS Store's own front page: all of it two across; three across, only names under them; or the owner's phone first and the rest by what it changes (apps/open/osstore/src/wall.rs)
    ("osfront", &["all", "wall", "parts"]),
    ("storebar", &["grey", "ink", "bare"]),
    // (28 Dec, version 26) the black her ring sits in at the foot of Home (it is there with `violet` = thumb, and with any of these but the plain one: `violet_stands`): plain, or lit by her own light (apps/open/topedge/src/lit.rs)
    // (28 Dec, version 27) and four more ways her light goes there; (version 28) and what the button is: a drop on the glass's edge, only her, one of Home's tiles, a hole in the page. (There was a sixth light, `glow`: "that looks weird", the owner. Whoever
    // wears it has the plain one.)
    ("button", &["plain", "lit", "brim", "turn", "across", "day", "drop", "bare", "tile", "hole"]),
    // (28 Dec, version 26) the word over the keys that a space would write: in all of the ink, or in the keyboard's own liquid out of the tray's edge (keyboard/liquid.rs)
    ("words", &["plain", "liquid"]),
    // (28 Dec, version 27) the language the keyboard writes: English and German at once, or one (keyboard/tongue.rs; which of them are switched on is `fp.langs`)
    ("lang", &["both", "en", "de", "fr", "es", "it", "pt", "nl", "sv", "da", "nb"]),
];

/// The settings whose default is not their first option: the reference lists the options in
/// one order and uses another (`defaults` in os/shell.js). The same on the phone.
pub const DEFAULTS: &[(&str, &str)] = &[("accentKey", "grain")];

/// The one typeface on the handset. The reference offers others; none of them is installed,
/// so the row is left out of Settings (HANDOFF 10: keep the family a single constant).
pub const TYPEFACE: &str = "Inter"; // (8 Dec, the owner: "just start with the Inter we have right now")

#[derive(Clone, PartialEq, Debug)]
pub struct Preset {
    pub name: String,
    pub theme: Option<usize>,
    pub ground: Option<usize>,
    pub boxes: Option<usize>,
    pub fixed: bool,
}

/// The settings as they are stored: names and values are the reference's.
#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub look: String,
    pub theme: usize,
    pub ground: Option<usize>,
    pub boxes: Option<usize>,
    pub own: Vec<Preset>,
    /// Pictures the owner has drawn (the Icons application): an application's id and its
    /// sixteen rows, bit 0 the leftmost place.
    pub own_icons: Vec<(String, [u16; 16])>,
    /// What stands in the control center, and where: one word, which its own part of the phone reads (apps/open/topedge/src/controls.rs). `USUAL`: as the phone comes.
    pub controls: String,
    values: Vec<(&'static str, usize)>,
}

impl Default for Settings {
    fn default() -> Self {
        let mut settings = Self {
            look: LOOKS[0].0.into(),
            theme: 0,
            ground: None,
            boxes: None,
            own: Vec::new(),
            own_icons: Vec::new(),
            controls: USUAL.into(),
            values: OPTIONS.iter().map(|(key, _)| (*key, 0)).collect(),
        };
        for (key, value) in LOOK_BASE.iter().chain(DEFAULTS) {
            settings.put(key, value);
        }
        settings
    }
}

/// The phone's own defaults over the design's (the owner, 3 December): dark, the ground the
/// darkest step of the ramp and the boxes the second darkest, the large keys split, small type.
// (3 December, later: "make the light Elfenbein the default, not the dark mode"; the dark one
// stays the preset the switch to dark takes, ground 950 and boxes 900)
// (and the agent in dots along the edge, with a lamp and a word for an island: "the dotted one
// for the edges that I liked ... is not live and not the default")
// (8 Dec, the owner: "load that exact new design, the Studio design, with the settings I have on the
// localhost") Studio: white page, #f0f0f0 tiles, Inter, the rough marker pictures, gaps 4 and 4, Home
// 12 in, the agent's liquid edge
/// The phone's defaults before Studio (origin/main's PHONE_BASE): QEMU's, for the tests that tap it.
pub const CLASSIC_PHONE_BASE: &[(&str, &str)] = &[("appearance", "light"), ("theme", "ivory"), ("ground", "100"), ("box", "0"), ("keys", "split"), ("typeScale", "small"), ("agentForm", "edge"), ("agentIsle", "word")];
pub const PHONE_BASE: &[(&str, &str)] = &[("look", "Studio"), ("form", "studio"), ("appearance", "light"), ("theme", "studio"), ("ground", "theme"), ("box", "theme"), ("iconTheme", "rough"), ("icons", "line"), ("switchStyle", "soft"), ("missionsLook", "studio"), ("typeScale", "small"), ("keys", "centre"), ("agentForm", "edge"), ("seam", "4"), ("homeGap", "4"), ("homePad", "12")];
/// Mac bundled emulator default (when built with `VIOLET_EMULATOR_STUDIO_DEFAULT=1`): Studio + Scrawl icons.
pub const EMULATOR_STUDIO_BASE: &[(&str, &str)] = &[("look", "Studio"), ("form", "studio"), ("appearance", "light"), ("theme", "studio"), ("ground", "theme"), ("box", "theme"), ("iconTheme", "scrawl"), ("icons", "line"), ("switchStyle", "soft"), ("missionsLook", "studio"), ("typeScale", "small"), ("keys", "centre"), ("agentForm", "edge"), ("seam", "4"), ("homeGap", "4"), ("homePad", "12")];

/// The light preset of the phone, "Elfenbein": the ivory theme on its own ground and boxes, as
/// the owner's picture of the light phone shows it. Switching Appearance to light dresses the
/// phone in it; switching back to dark, in the phone's dark default.
pub fn elfenbein() -> Preset {
    // the owner's picture of it (3 December), measured: ground #E0DFD9 (stone 100), boxes
    // #F3F2ED (stone 0), print #5F5F5A; stated as steps so it is that whatever the theme
    Preset { name: "Elfenbein".into(), theme: THEMES.iter().position(|t| t.name == "ivory"), ground: step("100"), boxes: step("0"), fixed: true }
}

/// The phone's dark default as a preset.
pub fn night() -> Preset {
    Preset { name: "Night".into(), theme: None, ground: step("950"), boxes: step("900"), fixed: true }
}

fn step(value: &str) -> Option<usize> {
    RAMP.iter().position(|s| *s == value)
}

/// The themes that are a field (round 26, `FIELD` in os/shell.js): in light appearance the
/// ground is a mid tone of the theme's ramp and the boxes a step lighter, unless the owner has
/// chosen steps of their own. The theme, its ground and its boxes.
// round 28 (FIELD in os/shell.js at dfeb4b9): the four themes from the owner's pictures
pub const FIELD: &[(&str, &str, &str)] = &[("studio", "0", "50"), ("plan", "400", "300"), ("navy", "300", "200"), ("internet", "500", "600"), ("print", "500", "600")];

/// Stored values of round 25 and earlier that are now another (round 26: the top edge's "blur"
/// is glass; frost stays frost).
const RENAMED: &[(&str, &str, &str)] = &[("topEdge", "blur", "glass"), ("edgeRows", "three", "ramp")];

/// The control center as the phone comes, in the setting `controls`.
pub const USUAL: &str = "usual";
/// What stands in it now. It is no look: nobody is told when somebody has put it together another way, so whoever asks has it from where it is stored.
pub fn controls() -> String {
    Some(stored("controls")).filter(|now| is_controls(now)).unwrap_or_else(|| look().settings.controls.clone())
}
/// Whether that can be what stands in it: a letter for each, `+`, a point and `-` between two rows.
pub fn is_controls(value: &str) -> bool {
    (1..=64).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_alphabetic() || matches!(b, b'+' | b'.' | b'-'))
}

fn step_name(step: Option<usize>) -> &'static str {
    step.map_or("theme", |i| RAMP[i])
}

/// (8 Dec) Studio's one plain size for everything read and thin figures for the few big numbers
/// (os/looks.css, `:root[data-form="studio"]` in the design): names 17/22, text 14/20, figures light.
pub const STUDIO_TYPE: Type = {
    let s = looks::SMALL;
    const fn plain(size: f32, line: f32, tracking_em: f32) -> Style { Style { mono: false, size, line, weight: 400, tracking_em, uppercase: false } }
    const fn thin(size: f32, line: f32, tracking_em: f32) -> Style { Style { mono: false, size, line, weight: 300, tracking_em, uppercase: false } }
    Type {
        display: thin(96.0, 88.0, s.display.tracking_em),
        readout_xl: thin(64.0, 64.0, s.readout_xl.tracking_em),
        readout_lg: thin(50.0, 52.0, s.readout_lg.tracking_em),
        readout_md: thin(34.0, 38.0, s.readout_md.tracking_em),
        readout_sm: thin(26.0, 30.0, s.readout_sm.tracking_em),
        title: plain(17.0, 22.0, s.title.tracking_em),
        heading: plain(14.0, 20.0, 0.0),
        body: plain(14.0, 20.0, s.body.tracking_em),
        label: plain(14.0, 20.0, s.label.tracking_em),
        caption: plain(14.0, 20.0, 0.0),
        ..s
    }
};

/// (8 Dec) Studio's corners: rows 23, keys 19, inner parts 12; Home's tiles 20. (28 December, the owner: "slightly reduce the rounded corners on the widgets on the home screen"; they were 23.)
pub const STUDIO_CORNERS: Corners = Corners { key: 19.0, tile: 20.0, plate: 23.0, inner: 12.0 };

impl Settings {
    /// Studio (the design system the owner chose, 8 Dec) rather than Faceplate as it was.
    pub fn studio(&self) -> bool {
        self.is("form", "studio")
    }

    /// A spacing of Studio in pt (Settings › Design › Spacing): `seam`, `homeGap`, `homePad`.
    pub fn spacing(&self, key: &str) -> f32 {
        self.get(key).parse().unwrap_or(4.0)
    }

    /// The chosen option of a setting that is one of several.
    pub fn get(&self, key: &str) -> &'static str {
        let at = OPTIONS.iter().position(|(k, _)| *k == key).expect("a setting of Appearance");
        OPTIONS[at].1[self.values[at].1]
    }

    pub fn is(&self, key: &str, value: &str) -> bool {
        self.get(key) == value
    }

    /// Any setting as text, as it is stored.
    pub fn text(&self, key: &str) -> String {
        match key {
            "look" => self.look.clone(),
            "theme" => THEMES[self.theme].name.into(),
            "ground" => step_name(self.ground).into(),
            "box" => step_name(self.boxes).into(),
            "controls" => self.controls.clone(),
            _ => self.get(key).into(),
        }
    }

    /// Take a stored value. One that names nothing the system has falls back to what was there.
    fn put(&mut self, key: &str, value: &str) -> bool {
        match key {
            "look" => self.look = value.replace('_', " "),
            "theme" => match THEMES.iter().position(|t| t.name == value) {
                Some(i) => self.theme = i,
                None => return false,
            },
            "ground" => self.ground = step(value),
            "box" => self.boxes = step(value),
            "controls" if is_controls(value) => self.controls = value.into(),
            // The reference keeps the face with the look; the handset has one.
            "typeface" => return false,
            _ => {
                let value = RENAMED.iter().find(|(k, old, _)| *k == key && *old == value).map_or(value, |(_, _, new)| *new);
                let Some(at) = OPTIONS.iter().position(|(k, _)| *k == key) else { return false };
                let Some(choice) = OPTIONS[at].1.iter().position(|o| *o == value) else { return false };
                self.values[at].1 = choice;
            }
        }
        true
    }

    pub fn dark_appearance(&self) -> bool {
        self.is("appearance", "dark")
    }

    /// The ground and the boxes the system is dressed in (`chosen()` in os/shell.js): the
    /// owner's own steps, else, for a theme that is a field and in light appearance, the
    /// field's; else none (the theme as it is).
    pub fn chosen(&self) -> (Option<usize>, Option<usize>) {
        let field = (!self.dark_appearance()).then(|| FIELD.iter().find(|(name, _, _)| *name == THEMES[self.theme].name)).flatten();
        (self.ground.or_else(|| field.and_then(|f| step(f.1))), self.boxes.or_else(|| field.and_then(|f| step(f.2))))
    }

    /// Violet stands at the foot of Home: for whoever has her there ("At your thumb"), and for whoever has chosen what her button is. (On a new phone nothing was to be seen of a button one had just got until she was at the thumb as well.) How she comes when the
    /// side key is held is `violet` alone; and with the look the button goes again, if she was not there before.
    pub fn violet_stands(&self) -> bool {
        self.is("violet", "thumb") || !self.is("button", "plain")
    }

    /// Is the system dressed in a ground or boxes of the ramp (`data-colours` in os/shell.js):
    /// steps the owner chose, or a field's. Ask this, not `ground`/`boxes` alone, where a part
    /// changes with a chosen dress, so a field theme counts as one.
    pub fn dressed(&self) -> bool {
        let (ground, boxes) = self.chosen();
        ground.is_some() || boxes.is_some()
    }

    /// A ground or boxes chosen step by step, whatever the theme says.
    fn dressed_by_hand(&self) -> bool {
        self.ground.is_some() || self.boxes.is_some()
    }

    /// The looks the handset can wear: those of the reference whose typeface is installed.
    pub fn looks() -> impl Iterator<Item = &'static str> {
        LOOKS.iter().filter(|(_, parts)| parts.iter().all(|(k, v)| *k != "typeface" || *v == TYPEFACE)).map(|(name, _)| *name)
    }

    /// The settings a look consists of, by name: the base with the look's own on top.
    fn look_parts(name: &str) -> Option<Vec<(&'static str, &'static str)>> {
        let (_, own) = LOOKS.iter().find(|(n, _)| *n == name)?;
        Some(LOOK_BASE.iter().map(|(k, v)| (*k, own.iter().find(|(o, _)| o == k).map_or(*v, |(_, v)| *v))).collect())
    }

    /// The system's presets and then the owner's own.
    pub fn presets(&self) -> Vec<Preset> {
        let fixed = PRESETS.iter().map(|(name, ground, boxes)| Preset {
            name: (*name).into(),
            theme: None,
            ground: step(ground),
            boxes: step(boxes),
            fixed: true,
        });
        // on the phone its two first: its light (Elfenbein) and its dark default (the Mac build
        // keeps the reference's list, which its scenes are compared with)
        let phone: Vec<Preset> = if cfg!(not(target_env = "musl")) { Vec::new() } else { vec![elfenbein(), night()] };
        phone.into_iter().chain(fixed).chain(self.own.iter().cloned()).collect()
    }

    /// Is the system dressed in this preset now (`isPreset` in os/shell.js).
    pub fn wears(&self, preset: &Preset) -> bool {
        preset.ground == self.ground && preset.boxes == self.boxes && preset.theme.is_none_or(|t| t == self.theme)
    }
}

/// Corner radii in logical pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Corners {
    pub key: f32,
    pub tile: f32,
    pub plate: f32,
    pub inner: f32,
}

/// Everything a screen needs to draw itself, worked out once per change of a setting.
pub struct Look {
    pub settings: Settings,
    /// The roles of what stands on the ground: the casing, print on it, wells cut into it.
    pub ground: Roles,
    /// The roles of every box set into the ground and of what stands in a box.
    pub boxes: Roles,
    /// The agent's window, the island and a notice: the other appearance.
    pub opposite: Roles,
    /// The same appearance without the grey dress's casing and keys: a part set into the
    /// agent's window (its keyboard) keeps its own plain key on its own recess.
    pub opposite_part: Roles,
    /// Is the screen dark, as it is dressed now.
    pub dark: bool,
    pub theme: &'static Theme,
    pub text: Type,
    pub corner: Corners,
    /// Inside applications (never on Home): a large key, a large control, a row.
    pub key: f32,
    pub control_lg: f32,
    pub row: f32,
    /// The share of its size at which a large key's icon is drawn.
    pub key_icon_scale: f32,
}

fn with_alpha(color: Color, share: f32) -> Color {
    (color & 0x00ff_ffff) | (((share * 255.0).round() as u32) << 24)
}

/// Is a step of a theme's ramp dark (does it take light print)? Measured, not read from a
/// line between 500 and 600 (os/colours.js: in Anthracite 500 is dark).
pub fn is_dark(theme: &Theme, step: usize) -> bool {
    super::colours::Ramp::of(&theme.stone).is_dark(step)
}

/// `colours()` in os/shell.js with `dress` of os/colours.js: given a ground and a box (each a
/// step of the theme's grey ramp, or as the theme has it) the roles of the ground, the roles
/// of the boxes, and whether the screen is dark. Print is computed against every surface it
/// can stand on, so no pair of ground and box leaves a word in the tone of what it stands on.
pub fn colours(theme: &Theme, dark_appearance: bool, lifted: bool, ground: Option<usize>, boxes: Option<usize>) -> (Roles, Roles, bool) {
    let ramp = super::colours::Ramp::of(&theme.stone);
    let (g_dark, b_dark, gd, bd) = super::colours::dress(&ramp, ground, boxes, dark_appearance);
    let mut screen = if g_dark { theme.dark } else { theme.light };
    // A dark that is stone, not night (os/looks.css): the casing takes the tone of a well.
    if lifted && dark_appearance {
        screen.chassis = screen.key_well;
    }
    if ground.is_none() && boxes.is_none() {
        return (screen, screen, g_dark);
    }
    let tone = |at: usize| ramp.colour(at);
    let print = |roles: &mut Roles, inks: [usize; 4]| {
        roles.ink_1 = tone(inks[0]);
        roles.ink_2 = tone(inks[1]);
        roles.ink_3 = tone(inks[2]);
        roles.ink_4 = tone(inks[3]);
        roles.line = with_alpha(tone(inks[0]), 0.13);
        roles.line_strong = with_alpha(tone(inks[0]), 0.30);
        roles.focus = tone(inks[0]);
    };
    let mut g = screen;
    if let Some(d) = gd {
        if !(lifted && dark_appearance) {
            g.chassis = tone(d.base);
        }
        g.recess = tone(d.recess);
        g.level_soft = tone(d.level_soft);
        g.level = tone(d.level);
        g.on_level = tone(d.on_level);
        print(&mut g, d.inks);
    }
    // A box on the other side of the line between light and dark takes every role of the
    // other appearance first.
    let mut b = if b_dark != g_dark {
        if b_dark { theme.dark } else { theme.light }
    } else {
        g
    };
    b.key = tone(bd.base);
    b.key_pressed = tone(bd.pressed);
    b.key_well = tone(bd.well);
    // shift, delete and the layer key (Round 22, key-quiet): the well's step under light boxes,
    // the pressed step under dark ones
    b.key_quiet = if b_dark { tone(bd.pressed) } else { tone(bd.well) };
    // the search field (round 23, key-field in os/colours.js): a step off the boxes beside it,
    // the well's step under dark boxes, the pressed step under light ones; never the ground's
    // own step (round 26)
    b.key_field = tone(bd.field);
    b.recess = tone(bd.recess);
    b.level_soft = tone(bd.level_soft);
    b.level = tone(bd.level);
    b.on_level = tone(bd.on_level);
    print(&mut b, bd.inks);
    (g, b, g_dark)
}

/// The agent's window and the island: the opposite appearance. `grey` (the default) is a
/// neutral grey one step lighter than the system's dark: the dark values of `ash`, its
/// key-well as the casing, its level-soft as key, its level as the pressed key (HANDOFF 6).
/// `warm` is the theme's own. On a dark screen it is the theme's light appearance.
fn opposite_part(theme: &Theme, dark: bool, grey: bool) -> Roles {
    if !grey {
        return if dark { theme.light } else { theme.dark };
    }
    let ash = THEMES.iter().find(|t| t.name == "ash").unwrap_or(theme);
    if dark { ash.light } else { ash.dark }
}

fn opposite(theme: &Theme, dark: bool, grey: bool) -> Roles {
    if !grey {
        return if dark { theme.light } else { theme.dark };
    }
    // on a dark screen too the agent's window is ash in grey, light (os/agent.js: theme ash,
    // shade grey, appearance the opposite; os.css: key-well the casing, level-soft the key)
    let ash = THEMES.iter().find(|t| t.name == "ash").unwrap_or(theme);
    let ash = if dark { ash.light } else { ash.dark };
    Roles { chassis: ash.key_well, key: ash.level_soft, key_pressed: ash.level, ..ash }
}

/// Studio in the dark as `dress` puts it on, boxes on black, is the system's one scale (dark.rs): the ramp of the theme has its boxes a
/// step lighter, and other inks on them.
fn on_the_scale(ground: &mut Roles, boxes: &mut Roles) {
    for roles in [&mut *ground, &mut *boxes] {
        (roles.ink_1, roles.ink_2, roles.ink_3) = (dark::WORDS, dark::SECOND, dark::HINT);
    }
    (boxes.key, boxes.key_pressed, boxes.key_quiet) = (dark::BOX, dark::KEY, dark::KEY);
}

/// Scale reading text within the existing control line boxes. The large figures
/// (clocks, counters and readouts) have their own fixed geometry.
fn type_for(settings: &Settings) -> Type {
    let mut text = if settings.studio() { STUDIO_TYPE } else if settings.is("typeScale", "large") { looks::LARGE } else { looks::SMALL };
    let factor = match settings.get("typeScale") {
        "90%" => 0.9,
        "125%" => 1.25,
        "large" if settings.studio() => 1.25,
        _ => return text,
    };
    for style in [
        &mut text.title, &mut text.heading, &mut text.body, &mut text.label, &mut text.caption,
        &mut text.micro, &mut text.fine, &mut text.data, &mut text.data_lg, &mut text.stamp,
    ] {
        style.size *= factor;
        style.line = style.line.max(style.size.ceil());
    }
    text
}

impl Look {
    pub fn of(settings: Settings) -> Self {
        let theme = &THEMES[settings.theme];
        let (chosen_ground, chosen_boxes) = settings.chosen();
        let (mut ground, mut boxes, dark) = colours(theme, settings.dark_appearance(), settings.is("depth", "lifted"), chosen_ground, chosen_boxes);
        if settings.studio() && dark && (chosen_ground, chosen_boxes) == (step("950"), step("850")) {
            on_the_scale(&mut ground, &mut boxes);
        }
        let round = settings.is("corner", "round");
        let compact = settings.is("density", "compact");
        Self {
            ground,
            boxes,
            opposite: opposite(theme, dark, settings.is("agentShade", "grey")),
            opposite_part: opposite_part(theme, dark, settings.is("agentShade", "grey")),
            dark,
            theme,
            text: type_for(&settings),
            corner: if settings.studio() {
                STUDIO_CORNERS
            } else if round {
                Corners { key: looks::ROUND_KEY, tile: looks::ROUND_TILE, plate: looks::ROUND_PLATE, inner: looks::ROUND_INNER }
            } else {
                Corners { key: radius::BOX, tile: radius::BOX, plate: radius::BOX, inner: radius::INNER }
            },
            key: if compact { looks::COMPACT_KEY } else { tokens::module(tokens::device::HANDSET.width, tokens::layout::COLS_COMPACT) },
            control_lg: if compact { looks::COMPACT_CONTROL_LG } else { size::CONTROL_LG },
            row: if settings.studio() { 64.0 } else if compact { looks::COMPACT_ROW_MD } else { size::ROW_MD },
            key_icon_scale: if settings.is("keys", "split") { looks::SPLIT_ICON_SCALE } else { 1.0 },
            settings,
        }
    }

    /// The picture the owner has drawn for an application, if there is one.
    pub fn own_icon(&self, id: &str) -> Option<&[u16; 16]> {
        self.settings.own_icons.iter().find(|(name, _)| name == id).map(|(_, rows)| rows)
    }

    /// The word of a large key: `heading` when keys are compact, else `title`.
    pub fn key_text(&self) -> Style {
        if self.settings.is("density", "compact") { self.text.heading } else { self.text.title }
    }

    pub fn is(&self, key: &str, value: &str) -> bool {
        self.settings.is(key, value)
    }
}

// ---------------------------------------------------------------- the one look in use

static CURRENT: AtomicPtr<Look> = AtomicPtr::new(std::ptr::null_mut());
static REVISION: AtomicU32 = AtomicU32::new(0);

static SNAPSHOTS: std::sync::Mutex<Vec<&'static Look>> = std::sync::Mutex::new(Vec::new());

/// Shown from now on, and the number it was read at. The public getters return static references: a look that was worn before is the same one again
/// (a few hundred bytes each, however often the revision changes), so that a reference taken before a change stays good.
fn worn_from_now(snapshots: &mut Vec<&'static Look>, rev: u32, look: Look) -> &'static Look {
    crate::dusk::by_day(BY_DAY.load(Ordering::Relaxed).then(|| day_parts(&look)).flatten().as_ref());
    if current().is_some_and(|old| old.text.body != look.text.body || old.text.heading != look.text.heading) {
        crate::text::clear_sizes();
    }
    let fresh = match snapshots.iter().copied().find(|prior| prior.settings == look.settings) {
        Some(existing) => existing,
        None => {
            let fresh: &'static Look = Box::leak(Box::new(look));
            snapshots.push(fresh);
            fresh
        }
    };
    CURRENT.store(std::ptr::from_ref(fresh).cast_mut(), Ordering::Release);
    REVISION.store(rev, Ordering::Release);
    fresh
}

fn install(rev: u32, look: Look) -> &'static Look {
    worn_from_now(&mut SNAPSHOTS.lock().unwrap_or_else(|e| e.into_inner()), rev, look)
}

/// The same for the first one of all, which is read when somebody asks for it: reading takes a moment, and a look that another thread
/// put on meanwhile is newer and stays.
fn install_first(rev: u32, look: Look) -> &'static Look {
    let mut snapshots = SNAPSHOTS.lock().unwrap_or_else(|e| e.into_inner());
    current().unwrap_or_else(|| worn_from_now(&mut snapshots, rev, look))
}

fn current() -> Option<&'static Look> {
    let at = CURRENT.load(Ordering::Acquire);
    (!at.is_null()).then(|| unsafe { &*at })
}

/// What is kept beside the look, one word for each: which languages are switched on, which keyboards are on this phone. Whoever shows it asks for it then, and nobody is told when it is another.
pub fn kept(key: &str) -> String {
    stored(key)
}
pub fn keep(key: &str, word: &str) {
    store(key, word);
}
fn stored(key: &str) -> String {
    let value = crate::sys(&format!("get fp.{key}"));
    if value.starts_with("error") { String::new() } else { value }
}

fn revision() -> u32 {
    stored("rev").parse().unwrap_or(0)
}

/// (9 Dec) Whether this is the phone (the runtime says "Moto …"): there the keyboard and the other
/// parts the owner wants alike everywhere follow Studio whatever an app has read.
pub fn on_phone() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| cfg!(target_env = "musl") && crate::sys("device").starts_with("Moto"))
}

fn read_prefixed_with(prefix: &str, sys_fn: &mut impl FnMut(&str) -> String) -> Option<std::collections::HashMap<String, String>> {
    let raw = sys_fn(&format!("get-prefix {prefix}"));
    if raw == "empty" || raw.is_empty() {
        return Some(std::collections::HashMap::new());
    }
    if raw.starts_with("error") || raw.len() >= 3900 {
        return None;
    }
    let mut map = std::collections::HashMap::new();
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (k, v) = line.split_once('=')?;
        let key = k.strip_prefix(prefix).unwrap_or(k);
        map.insert(key.to_string(), v.trim().to_string());
    }
    Some(map)
}

/// Read every setting from the shared settings.
pub fn read() -> Settings {
    read_with(&mut crate::sys)
}

fn stored_in(
    bulk: &Option<std::collections::HashMap<String, String>>,
    key: &str,
    sys_fn: &mut impl FnMut(&str) -> String,
) -> String {
    if let Some(map) = bulk {
        map.get(key).cloned().unwrap_or_default()
    } else {
        let value = sys_fn(&format!("get fp.{key}"));
        if value.starts_with("error") { String::new() } else { value }
    }
}

fn store_in(key: &str, value: &str, sys_fn: &mut impl FnMut(&str) -> String) {
    let _ = sys_fn(&format!("set fp.{key} {value}"));
}

fn is_qemu_cached(cache: &mut Option<bool>, sys_fn: &mut impl FnMut(&str) -> String) -> bool {
    *cache.get_or_insert_with(|| {
        cfg!(target_env = "musl") && {
            let device = sys_fn("device");
            device.is_empty() || device.starts_with("QEMU")
        }
    })
}

/// Studio's own white and grey, now, or in the light if it is dark now. `keep`: what is stored for it.
fn in_white(settings: &mut Settings, keep: &mut impl FnMut(&str, &str)) {
    if !settings.studio() {
        return;
    }
    if settings.dark_appearance() {
        return keep("day", "studio_theme_theme");
    }
    for (key, value) in [("theme", "studio"), ("ground", "theme"), ("box", "theme")] {
        settings.put(key, value);
        keep(key, value);
    }
}

fn studio_preview_is_fresh(schema: u32, has_choices: bool) -> bool {
    schema == 0 && !has_choices
}

/// What the OS Store had once and has no more. A phone on which it is still stored wears its own instead, and has that stored from then on.
/// The text menu as a liquid: 28 December, the owner: "not a fan of, don't want these". (Nothing draws that any more. The flower was in here for a day, until it was drawn anew: who had it on and did not start the phone in between has it on.)
const WITHDRAWN: &[(&str, &str)] = &[("textmenu", "liquid")];

fn read_with(sys_fn: &mut impl FnMut(&str) -> String) -> Settings {
    read_with_profile(sys_fn, option_env!("VIOLET_EMULATOR_STUDIO_DEFAULT") == Some("1"), None)
}

fn read_with_profile(sys_fn: &mut impl FnMut(&str) -> String, emulator_studio: bool, qemu: Option<bool>) -> Settings {
    let bulk = read_prefixed_with("fp.", sys_fn);
    let mut settings = Settings::default();
    for key in ["look", "theme", "ground", "box"] {
        let value = stored_in(&bulk, key, sys_fn);
        if !value.is_empty() {
            settings.put(key, &value);
        }
    }
    for (key, all) in OPTIONS {
        let value = stored_in(&bulk, key, sys_fn);
        if WITHDRAWN.contains(&(*key, value.as_str())) {
            store_in(key, all[0], sys_fn);
        } else if !value.is_empty() {
            settings.put(key, &value);
        }
    }
    settings.put("controls", &stored_in(&bulk, "controls", sys_fn));
    let mut schema_v = stored_in(&bulk, "v", sys_fn).parse::<u32>().unwrap_or(0);
    // A new bundled Preview takes Studio; upgrading an existing Preview keeps its
    // choices, including classic QEMU preferences and paired phone preferences.
    let mut qemu_cached = qemu;
    if emulator_studio && is_qemu_cached(&mut qemu_cached, sys_fn) && schema_v < 20 {
        let has_choices = bulk.as_ref().map_or_else(
            || ["look", "theme", "ground", "box"].into_iter()
                .chain(OPTIONS.iter().map(|(key, _)| *key))
                .any(|key| !stored_in(&bulk, key, sys_fn).is_empty()),
            |map| map.iter().any(|(key, value)| key != "v" && key != "rev" && !value.is_empty()),
        );
        if studio_preview_is_fresh(schema_v, has_choices) {
            for (key, value) in EMULATOR_STUDIO_BASE {
                settings.put(key, value);
                store_in(key, value, sys_fn);
            }
        }
        store_in("v", "20", sys_fn);
        schema_v = 20;
    }
    // settings version 12 (round 20): everyone is moved to the edge once (shell.js); a stored
    // choice of motes no longer names a form and reads as the default, edge
    if schema_v < 12 {
        settings.put("agentForm", "edge");
        store_in("agentForm", "edge", sys_fn);
        store_in("v", "12", sys_fn);
        schema_v = 12;
    }
    // version 15 (3 December): a new phone, and every phone once, takes the phone's defaults
    // (PHONE_BASE: Elfenbein, light, the agent's edge; version 13 was the dark one, 14 had no
    // edge). The Mac build, which draws the reference's scenes, keeps the design's.
    // (9 Dec) QEMU takes the phone's defaults as they were before Studio (CI's tests tap that look); the phone
    // takes Studio's
    // (no runtime answers on a test machine: `sys` is empty there, as main's tests had it, the classic defaults)
    if cfg!(target_env = "musl") && schema_v < 15 {
        let qemu = is_qemu_cached(&mut qemu_cached, sys_fn);
        let base = if qemu && !emulator_studio {
            CLASSIC_PHONE_BASE
        } else if qemu && emulator_studio {
            EMULATOR_STUDIO_BASE
        } else {
            PHONE_BASE
        };
        for (key, value) in base {
            settings.put(key, value);
            store_in(key, value, sys_fn);
        }
        store_in("v", "15", sys_fn);
        schema_v = 15;
    }
    // version 18 (8 December): every phone once takes Studio, the owner's design (PHONE_BASE)
    // (9 Dec) only on the phone itself: QEMU (the runtime says "QEMU" for `device`) keeps the look the CI's tests
    // are written for, as it was before Studio
    if cfg!(target_env = "musl") && schema_v < 18 && !is_qemu_cached(&mut qemu_cached, sys_fn) {
        for (key, value) in PHONE_BASE {
            settings.put(key, value);
            store_in(key, value, sys_fn);
        }
        store_in("v", "18", sys_fn);
        schema_v = 18;
    }
    // version 19 (9 December, evening): Studio's own colours back on a phone whose theme an unseen
    // list in Settings › Display had changed (Ivory under Studio's parts); a phone not in Studio keeps
    // what it has
    if cfg!(target_env = "musl") && schema_v < 19 && !is_qemu_cached(&mut qemu_cached, sys_fn) {
        if settings.get("form") == "studio" {
            for (key, value) in [("theme", "studio"), ("ground", "theme"), ("box", "theme")] {
                settings.put(key, value);
                store_in(key, value, sys_fn);
            }
        }
        store_in("v", "19", sys_fn);
        schema_v = 19;
    }
    // version 21 (25 December, late): white pages with grey boxes, as in every drawing, on a phone that still wore Elfenbein from the
    // beginning of the month ("why is the background on my Moto G not white? It should be white, and the boxes grey, like in the mockups")
    if cfg!(target_env = "musl") && schema_v < 21 && !is_qemu_cached(&mut qemu_cached, sys_fn) {
        in_white(&mut settings, &mut |key, value| store_in(key, value, sys_fn));
        store_in("v", "21", sys_fn);
    }
    for slot in 1..=OWN_PRESETS {
        let value = stored_in(&bulk, &format!("preset{slot}"), sys_fn);
        let mut parts = value.split('.');
        if let (Some(theme), Some(ground), Some(boxes)) = (parts.next(), parts.next(), parts.next()) {
            settings.own.push(Preset {
                name: format!("Preset {slot}"),
                theme: THEMES.iter().position(|t| t.name == theme),
                ground: step(ground),
                boxes: step(boxes),
                fixed: false,
            });
        }
    }
    for slot in 1..=OWN_ICONS {
        let id = stored_in(&bulk, &format!("icon{slot}"), sys_fn);
        if id.is_empty() || id == "-" {
            continue;
        }
        if let Some(rows) = icon_rows(&stored_in(&bulk, &format!("iconpic{slot}"), sys_fn)) {
            settings.own_icons.push((id, rows));
        }
    }
    settings
}

/// How many applications can carry a picture of the owner's (the reference keeps them as
/// `ownIcons`; here each is two shared settings, an id and sixty-four hex digits).
pub const OWN_ICONS: usize = 12;

fn icon_rows(text: &str) -> Option<[u16; 16]> {
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut rows = [0u16; 16];
    for (i, row) in rows.iter_mut().enumerate() {
        *row = u16::from_str_radix(&text[i * 4..i * 4 + 4], 16).ok()?;
    }
    Some(rows)
}

fn icon_text(rows: &[u16; 16]) -> String {
    rows.iter().map(|r| format!("{r:04x}")).collect()
}

/// Give an application the owner's picture, or (`None`) the system's again. It holds at once
/// and everywhere: Home, search, the Store, the face while it opens and closes. False when
/// every place for a picture is taken.
pub fn set_own_icon(id: &str, rows: Option<[u16; 16]>) -> bool {
    let slots: Vec<String> = (1..=OWN_ICONS).map(|slot| stored(&format!("icon{slot}"))).collect();
    let mine = slots.iter().position(|s| s == id);
    match (rows, mine) {
        (None, Some(i)) => store(&format!("icon{}", i + 1), "-"),
        (None, None) => return true,
        (Some(rows), at) => {
            let Some(i) = at.or_else(|| slots.iter().position(|s| s.is_empty() || s == "-")) else { return false };
            store(&format!("iconpic{}", i + 1), &icon_text(&rows));
            store(&format!("icon{}", i + 1), id);
        }
    }
    commit(read());
    true
}

/// How many colour presets of their own an owner can keep.
pub const OWN_PRESETS: usize = 6;

/// The look in use. The first call reads the settings.
pub fn look() -> &'static Look {
    match current() {
        Some(look) => look,
        None => {
            crate::frame::start_mark("look begin");
            let look = install_first(revision(), Look::of(worn()));
            crate::frame::start_mark("look");
            look
        }
    }
}

/// The number the settings had when the look in use was read (`fp.rev`); None before the first.
pub fn number() -> Option<u32> {
    current().map(|_| REVISION.load(Ordering::Acquire))
}

/// Check a config event or return to the front against this process's last revision.
pub fn refresh() -> bool {
    refresh_with(revision(), worn)
}

fn refresh_with(rev: u32, read_settings: impl FnOnce() -> Settings) -> bool {
    if REVISION.load(Ordering::Acquire) == rev && current().is_some() {
        return false;
    }
    install(rev, Look::of(read_settings()));
    true
}

static DARK_TOO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Said first thing in `main` by an application whose pages are drawn for the dark too.
pub fn dark_too() {
    DARK_TOO.store(true, Ordering::Relaxed);
}

static EXCHANGES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static EXCHANGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Said first thing in `main` by an application that is drawn on white, in Violet's own greys and in nothing else of the look: in the
/// dark it draws as it does in the light, and its canvases exchange each grey for the dark's (dusk.rs).
pub fn dark_by_exchange() {
    EXCHANGES.store(true, Ordering::Relaxed);
}
/// Whether they do so now: what `Canvas::in_the_dark` is told before a page is drawn.
pub fn exchanged() -> bool {
    EXCHANGED.load(Ordering::Relaxed)
}
/// The pages of this application are dark now, in tones of their own or by exchange.
pub fn dark() -> bool {
    look().settings.dark_appearance() || exchanged()
}
/// For a test or a picture of a page: as if the phone had dark pages on, or not.
pub fn exchange(on: bool) {
    EXCHANGED.store(on, Ordering::Relaxed);
}

static BY_DAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Said first thing in `main` by an application that is drawn on white, in Violet's own greys: in the light it wears them in the tones of the
/// look that is chosen (its page the ground of that look, its boxes the boxes). Home does, and a page that stayed white beside an ivory
/// Home looked like another phone's.
pub fn by_day() {
    BY_DAY.store(true, Ordering::Relaxed);
}
/// Which of Studio's greys is what of this look, the darkest first; None: they are the look's own, or it is dark.
fn day_parts(look: &Look) -> Option<[(u8, Color); 11]> {
    let s = &look.settings;
    if !s.studio() || s.dark_appearance() || look.dark || s.text("theme") == "studio" && !s.dressed_by_hand() {
        return None;
    }
    let (g, b) = (&look.ground, &look.boxes);
    // words and keys stay black, as what runs out of the glass's top is
    let black = 0xFF00_0000;
    Some([
        (0x00, black),
        (0x26, crate::mix(black, b.ink_1, 0.9)),
        (0x5C, b.ink_2),
        (0x7A, b.ink_3),
        (0xA6, b.ink_4),
        (0xC8, b.recess),
        (0xDF, g.chassis),
        (0xE8, b.key_pressed),
        (0xF0, b.key),
        (0xF4, crate::mix(b.key, g.chassis, 0.3)),
        (0xFF, g.chassis),
    ])
}

/// One of Studio's greys in the tone of the look that is worn; any other colour, and all of them in Studio's own white and in the dark, as it is.
pub fn of_day(c: Color) -> Color {
    let grey = c & 255;
    if c >> 8 & 255 != grey || c >> 16 & 255 != grey {
        return c;
    }
    let Some(parts) = day_parts(look()) else { return c };
    let at = parts.partition_point(|p| u32::from(p.0) < grey).max(1);
    let ((a, x), (b, y)) = (parts[at - 1], parts[at]);
    c & 0xFF00_0000 | (if grey == u32::from(b) { y } else { crate::canvas::mix_w(x, y, (grey - u32::from(a)) * 256 / u32::from(b - a)) }) & 0xFF_FFFF
}

/// The settings as they are stored, as this application wears them.
fn worn() -> Settings {
    let all = read();
    exchange(EXCHANGES.load(Ordering::Relaxed) && all.studio() && all.dark_appearance());
    as_drawn(all, DARK_TOO.load(Ordering::Relaxed))
}

/// The settings as an application wears them. In Studio most applications are drawn on white, in colours of their own: in the
/// dark they had half of each, white words on light boxes (25 December: the Recorder, the Compass). They stay light, all of
/// them, until they are drawn for it and say so (`dark_too`).
fn as_drawn(mut settings: Settings, dark_too: bool) -> Settings {
    if settings.studio() && settings.dark_appearance() && !dark_too {
        settings.put("appearance", "light");
        (settings.ground, settings.boxes) = (None, None);
    }
    settings
}

fn store(key: &str, value: &str) {
    let _ = crate::sys(&format!("set fp.{key} {value}"));
}

fn commit(settings: Settings) {
    let rev = revision().wrapping_add(1);
    store("rev", &rev.to_string());
    install(rev, Look::of(settings));
}

/// Change one setting. It holds here at once and notifies other applications on commit.
/// A look is "own" once one of its parts is changed.
pub fn set(key: &str, value: &str) {
    let mut settings = look().settings.clone();
    if key == "look" {
        let Some(parts) = Settings::look_parts(value) else { return };
        for (part, to) in parts {
            if settings.put(part, to) {
                store(part, to);
            }
        }
        settings.look = value.into();
        store("look", &value.replace(' ', "_"));
    } else {
        if !settings.put(key, value) || look().settings.text(key) == value {
            return;
        }
        store(key, value);
        if LOOK_BASE.iter().any(|(k, _)| *k == key) && settings.look != "own" {
            settings.look = "own".into();
            store("look", "own");
        }
    }
    commit(settings);
    // light dresses the phone in Elfenbein, dark in its dark default; Studio is white with grey boxes, and has a dark of its own (`dress`)
    if key == "appearance" && !look().settings.studio() {
        use_preset(&if value == "light" { elfenbein() } else { night() });
    }
}

/// Light pages or dark ones, as Settings and the control center put them on: in the dark Studio's black ground and its boxes, in the light
/// what was worn before it got dark (`fp.day`: theme, ground, boxes). (On the owner's phone, which wears Elfenbein, one evening of dark
/// pages had left it plain white.) All of it as one change, so that what is in front turns once.
pub fn dress(to: &str) {
    let mut settings = look().settings.clone();
    if (to == "dark") == settings.dark_appearance() {
        return;
    }
    if to == "dark" {
        store("day", &day(&settings));
    }
    let [theme, ground, boxes] = dress_of(to, &stored("day"));
    for (key, value) in [("appearance", to), ("theme", &theme), ("ground", &ground), ("box", &boxes)] {
        if settings.text(key) != value && settings.put(key, value) {
            store(key, value);
        }
    }
    if settings.look != "own" {
        settings.look = "own".into();
        store("look", "own");
    }
    commit(settings);
}
/// What is worn in the light. (One word: the phone keeps the first word of a setting and no more.)
fn day(settings: &Settings) -> String {
    ["theme", "ground", "box"].map(|key| settings.text(key)).join("_")
}
/// The theme, the ground and the boxes that light or dark pages put on. `day` was worn before it got dark; what of it nobody knows is Studio's.
fn dress_of(to: &str, day: &str) -> [String; 3] {
    if to == "dark" {
        return ["studio", "950", "850"].map(String::from);
    }
    let words: Vec<&str> = day.split('_').collect();
    match words[..] {
        [theme, ground, boxes] if THEMES.iter().any(|t| t.name == theme) => [theme, ground, boxes].map(String::from),
        _ => ["studio", "theme", "theme"].map(String::from),
    }
}

/// Put an icon set on, or the icons that were there before it (the OS Store does): it goes on top of the look that is worn, which stays
/// the look it is.
pub fn icons(theme: &str) {
    put_on("iconTheme", theme);
}
/// The same for anything that comes with the phone in more than one form (shop/worn.rs).
pub fn put_on(key: &str, value: &str) {
    let worn = Settings { controls: controls(), ..look().settings.clone() };
    if let Some(settings) = put_on_by(worn, key, value, &mut |c| crate::sys(c)) {
        commit(settings);
    }
}
/// What is worn with that on, once it is stored; None: it is on already, or there is no such thing. (Told apart from `put_on` so that a test can keep what is stored, and read it as a phone does that starts again.)
#[doc(hidden)]
pub fn put_on_by(mut settings: Settings, key: &str, value: &str, sys: &mut impl FnMut(&str) -> String) -> Option<Settings> {
    if settings.text(key) == value || !settings.put(key, value) {
        return None;
    }
    store_in(key, value, sys);
    if key == "pages" && settings.studio() {
        let paper = paper(value);
        // (an application that exchanges its greys at night has the light in its own settings: what is stored says it)
        if settings.dark_appearance() || sys("get fp.appearance").trim() == "dark" {
            // (the dark stays the dark: these are the pages of the next morning, `dress`)
            store_in("day", &paper.join("_"), sys);
        } else {
            for (key, value) in ["theme", "ground", "box"].into_iter().zip(paper) {
                settings.put(key, value);
                store_in(key, value, sys);
            }
        }
    }
    Some(settings)
}
/// The theme, the ground and the boxes of light pages. (Ivory: `elfenbein`, the owner's picture of it.)
fn paper(pages: &str) -> [&'static str; 3] {
    if pages == "ivory" { ["ivory", "100", "0"] } else { ["studio", "theme", "theme"] }
}
/// The settings as `sys` has them stored: what a phone reads that starts again.
#[doc(hidden)]
pub fn read_by(sys: &mut impl FnMut(&str) -> String) -> Settings {
    read_with(sys)
}
/// Nothing of the look is another, but whoever wears it is to look again: Home, and the application in front, hear of it as of a change.
pub fn again() {
    commit(look().settings.clone());
}

/// Dress the system in a preset: its ground and box, and its theme if it keeps one.
pub fn use_preset(preset: &Preset) {
    if let Some(theme) = preset.theme {
        set("theme", THEMES[theme].name);
    }
    set("ground", step_name(preset.ground));
    set("box", step_name(preset.boxes));
}

/// Keep the colours worn now as a preset of the owner's. False when there is no room left.
pub fn save_preset() -> bool {
    let settings = &look().settings;
    let Some(slot) = (1..=OWN_PRESETS).find(|slot| stored(&format!("preset{slot}")).split('.').count() != 3) else { return false };
    store(&format!("preset{slot}"), &format!("{}.{}.{}", THEMES[settings.theme].name, step_name(settings.ground), step_name(settings.boxes)));
    commit(read());
    true
}

/// Remove one of the owner's presets, by its name.
pub fn drop_preset(name: &str) {
    if let Some(slot) = name.strip_prefix("Preset ").and_then(|n| n.parse::<usize>().ok()) {
        store(&format!("preset{slot}"), "-");
        commit(read());
    }
}

/// The look is one for the whole process: a test that wears one (or reads it) holds this
/// meanwhile, so a test in another module, or another crate's test of the library, does not
/// change it under it. For tests only.
#[doc(hidden)]
pub fn hold_worn() -> std::sync::MutexGuard<'static, ()> {
    static LOOK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOOK.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
pub(crate) fn hold_look() -> std::sync::MutexGuard<'static, ()> {
    hold_worn()
}

/// For tests and tools: put a look in place without the shared settings.
pub fn wear(settings: Settings) -> &'static Look {
    install(REVISION.load(Ordering::Acquire), Look::of(settings))
}

/// For tests and tools: the settings in use with one application's picture drawn by the owner.
pub fn with_own_icon(mut settings: Settings, id: &str, rows: [u16; 16]) -> Settings {
    settings.own_icons.retain(|(name, _)| name != id);
    settings.own_icons.push((id.into(), rows));
    settings
}

/// Settings from pairs of key and value, for tests and tools.
pub fn settings_from(pairs: &[(&str, &str)]) -> Settings {
    let mut settings = Settings::default();
    for (key, value) in pairs {
        settings.put(key, value);
    }
    settings
}

#[cfg(test)]
mod tests {

    #[test]
    fn an_application_drawn_on_white_stays_light_in_the_dark() {
        let dark = settings_from(&[("form", "studio"), ("theme", "studio"), ("appearance", "dark"), ("ground", "950"), ("box", "900")]);
        assert!(Look::of(as_drawn(dark.clone(), true)).dark);
        let light = Look::of(as_drawn(dark, false));
        let white = Look::of(settings_from(&[("form", "studio"), ("theme", "studio"), ("appearance", "light")]));
        assert!(!light.dark && light.ground.chassis == white.ground.chassis && light.boxes.key == white.boxes.key && light.boxes.ink_1 == white.boxes.ink_1);
        // (the looks before Studio have a dark of their own in every application)
        assert!(Look::of(as_drawn(settings_from(&[("appearance", "dark")]), false)).dark);
    }

    #[test]
    fn the_edge_is_the_agents_form_and_motes_are_gone() {
        let mut s = Settings::default();
        assert_eq!(s.get("agentForm"), "edge");
        assert!(!s.put("agentForm", "motes"), "motes name no form any more");
        assert!(s.put("agentForm", "voices") && s.get("agentForm") == "voices");
    }

    use super::*;

    #[test]
    fn a_text_size_commit_refreshes_once_and_reuses_previous_tokens() {
        let _held = hold_look();
        let rev = REVISION.load(Ordering::Acquire);
        let initial = wear(Settings::default());
        let next = rev.wrapping_add(1);
        assert!(refresh_with(next, || settings_from(&[("typeScale", "125%")])));
        let changed = look();
        assert_eq!(changed.theme.name, initial.theme.name);
        assert_eq!(changed.ground, initial.ground);
        assert_eq!(changed.boxes, initial.boxes);
        assert_eq!(changed.text.body.size, 1.25 * initial.text.body.size);
        assert!(!refresh_with(next, || panic!("duplicate event reread settings")));
        assert!(refresh_with(rev, Settings::default));
        assert!(std::ptr::eq(look(), initial));
    }

    #[test]
    fn scale_is_independent_of_the_design_and_invalid_preferences_keep_the_defaults() {
        for form in ["faceplate", "studio"] {
            let make = |factor| Look::of(settings_from(&[("form", form), ("typeScale", factor)]));
            let normal = make("100%");
            for (name, factor) in [("90%", 0.9), ("125%", 1.25), ("invalid", 1.0)] {
                let sized = make(name);
                assert_eq!(sized.text.heading.size, normal.text.heading.size * factor);
                assert!(sized.text.heading.line >= sized.text.heading.size);
                assert_eq!(sized.text.display, normal.text.display);
            }
        }
    }

    #[test]
    fn the_accent_key_is_grained_unless_chosen_otherwise() {
        // round 25: plain · grain · live, in that order, grain in use
        let mut s = Settings::default();
        assert_eq!(s.get("accentKey"), "grain");
        assert_eq!(OPTIONS.iter().find(|(k, _)| *k == "accentKey").unwrap().1, &["plain", "grain", "live"]);
        assert!(s.put("accentKey", "live") && s.is("accentKey", "live"));
        assert!(!s.put("accentKey", "noise") && s.is("accentKey", "live"));
        // the other defaults are untouched: the first option of each
        let d = Settings::default();
        assert!(OPTIONS.iter().filter(|(k, _)| *k != "accentKey" && !LOOK_BASE.iter().any(|(b, _)| b == k)).all(|(k, o)| d.get(k) == o[0]));
    }

    fn hex(c: Color) -> u32 {
        c & 0x00ff_ffff
    }

    #[test]
    fn the_default_is_the_theme_as_it_is() {
        let look = Look::of(Settings::default());
        assert_eq!(look.theme.name, "ivory");
        assert_eq!(hex(look.ground.chassis), 0xE0DFD8);
        assert_eq!(hex(look.boxes.key), 0xF3F2ED);
        assert_eq!(look.text.heading.size, 17.0);
        assert_eq!(look.corner.key, 8.0);
        assert!(!look.dark);
    }

    /// handoff/screens/home-greys.json: ground 300, box 100 on ivory.
    #[test]
    fn stone_is_a_ground_of_300_with_boxes_of_100() {
        let look = Look::of(settings_from(&[("ground", "300"), ("box", "100")]));
        assert_eq!(hex(look.ground.chassis), 0xBEBDB4);
        assert_eq!(hex(look.boxes.key), 0xE0DFD8);
        // print is computed (2 December; the same values as os/colours.js `dress` gives for
        // ivory, 300 and 100): on 300 950 / 800, the second ink also reading on its recess of
        // 400; on 100 900 / 700, also reading on its well of 300 (home-greys.json at e268069
        // measures the tile names in 4B4A46)
        assert_eq!(hex(look.ground.ink_1), 0x131211);
        assert_eq!(hex(look.ground.ink_2), 0x353431);
        assert_eq!(hex(look.boxes.ink_1), 0x1F1D1C);
        assert_eq!(hex(look.boxes.ink_2), 0x4B4A46);
        assert_eq!(hex(look.boxes.key_pressed), 0xD3D2CA);
        assert_eq!(hex(look.ground.recess), 0xA5A49B);
    }

    #[test]
    fn a_dark_ground_makes_the_screen_dark_and_a_light_box_keeps_dark_print() {
        let look = Look::of(settings_from(&[("ground", "850"), ("box", "100")]));
        assert!(look.dark);
        assert_eq!(hex(look.ground.chassis), 0x2A2826);
        assert_eq!(hex(look.ground.ink_1), 0xF3F2ED);
        assert_eq!(hex(look.boxes.key), 0xE0DFD8);
        assert_eq!(hex(look.boxes.ink_1), 0x1F1D1C);
        // the box is light on a dark ground: its black key is the light appearance's
        assert_eq!(hex(look.boxes.strong), 0x2A2826);
        assert_eq!(hex(look.ground.strong), 0xBEBDB4);
    }

    #[test]
    fn with_only_a_ground_the_boxes_are_two_steps_lighter() {
        let look = Look::of(settings_from(&[("ground", "300")]));
        assert_eq!(hex(look.boxes.key), 0xE0DFD8);
        let look = Look::of(settings_from(&[("ground", "50")]));
        assert_eq!(hex(look.boxes.key), 0xD3D2CA);
    }

    #[test]
    fn a_look_is_its_base_with_its_own_parts() {
        let parts = Settings::look_parts("Ash").unwrap();
        assert!(parts.contains(&("theme", "ash")) && parts.contains(&("ground", "300")) && parts.contains(&("corner", "system")));
        // Mono and Pixel need faces the handset does not carry
        let names: Vec<_> = Settings::looks().collect();
        assert!(names.contains(&"Anthracite") && !names.contains(&"Mono") && !names.contains(&"Pixel"));
    }

    #[test]
    fn a_picture_of_the_owners_is_kept_as_sixty_four_hex_digits() {
        let mut rows = [0u16; 16];
        rows[0] = 0x8001;
        rows[7] = 0x0180;
        rows[15] = 0xffff;
        let text = icon_text(&rows);
        assert_eq!((text.len(), &text[..4], &text[60..]), (64, "8001", "ffff"));
        assert_eq!(icon_rows(&text), Some(rows));
        assert_eq!(icon_rows("-"), None);
        assert_eq!(icon_rows(&"g".repeat(64)), None);
        let look = Look::of(with_own_icon(Settings::default(), "notes", rows));
        assert_eq!((look.own_icon("notes"), look.own_icon("maps")), (Some(&rows), None));
    }

    #[test]
    fn a_stored_value_that_names_nothing_is_ignored() {
        let mut s = Settings::default();
        assert!(!s.put("corner", "sharp"));
        assert_eq!(s.get("corner"), "system");
        assert!(s.put("theme", "anthracite") && s.put("appearance", "dark") && s.put("depth", "lifted"));
        let look = Look::of(s);
        assert_eq!(look.ground.chassis, look.theme.dark.key_well);
    }
}

#[cfg(test)]
mod round26_tests {
    use super::*;

    fn hex(c: Color) -> u32 {
        c & 0x00ff_ffff
    }

    #[test]
    fn the_six_themes_of_round_25_are_gone_and_a_stored_one_falls_back_to_the_default() {
        for gone in ["chart", "lagoon", "blueprint", "glacier", "blush", "phosphor"] {
            let mut s = Settings::default();
            assert!(!s.put("theme", gone), "{gone}");
            assert_eq!(THEMES[s.theme].name, THEMES[Settings::default().theme].name);
        }
        // round 28: the eight of round 26 are gone too, four from the owner's pictures stand
        for gone in ["honey", "leaf", "et66", "lichen", "lilac", "mauve", "crate", "poster"] {
            let mut s = Settings::default();
            assert!(!s.put("theme", gone), "{gone}");
        }
        for new in ["plan", "navy", "internet", "print"] {
            let s = settings_from(&[("theme", new)]);
            assert_eq!(THEMES[s.theme].name, new);
            assert_eq!(s.text("theme"), new);
        }
    }

    #[test]
    fn the_top_edge_is_free_glass_or_frost_and_round_24s_blur_reads_as_glass() {
        let mut s = Settings::default();
        assert_eq!(s.get("topEdge"), "free");
        assert!(s.put("topEdge", "frost") && s.is("topEdge", "frost"));
        assert!(s.put("topEdge", "blur") && s.is("topEdge", "glass"));
        assert!(!s.put("topEdge", "fog") && s.is("topEdge", "glass"));
    }

    #[test]
    fn the_edge_has_two_rows_unless_three_are_chosen() {
        let mut s = Settings::default();
        assert_eq!(s.get("edgeRows"), "two");
        assert!(s.put("edgeRows", "ramp") && s.is("edgeRows", "ramp"));
        // round 27's three rows, stored before round 32, are the ramp
        assert!(s.put("edgeRows", "three") && s.is("edgeRows", "ramp"));
        assert!(!s.put("edgeRows", "four") && s.is("edgeRows", "ramp"));
        assert_eq!(s.get("agentDrop"), "side");
        assert!(s.put("agentDrop", "top") && s.is("agentDrop", "top"));
        // the two others of round 25 are kept
        assert!(s.put("mapStyle", "survey") && s.put("accentKey", "plain"));
    }

    #[test]
    fn the_voice_header_defaults_to_edge_and_accepts_every_style() {
        let mut s = Settings::default();
        assert_eq!(s.get("agentLook"), "edge");
        assert_eq!(s.get("edgeRows"), "two");
        assert!(s.put("edgeRows", "ramp"));
        for style in ["edge", "glow", "bars", "wave", "gauge", "lamp"] {
            assert!(s.put("agentLook", style));
            assert_eq!(s.get("agentLook"), style);
            assert_eq!(s.get("edgeRows"), "ramp");
        }
        assert!(!s.put("agentLook", "orb"));
        assert_eq!(s.get("agentLook"), "lamp", "an invalid choice leaves the selected style intact");
    }

    #[test]
    fn a_field_is_its_ramps_steps_in_light_appearance() {
        for &(name, g, b) in FIELD {
            let look = Look::of(settings_from(&[("theme", name)]));
            let ramp = super::super::colours::Ramp::of(&look.theme.stone);
            let at = |s: &str| ramp.colour(super::super::colours::place(RAMP.iter().position(|r| *r == s).unwrap()));
            assert_eq!(hex(look.ground.chassis), hex(at(g)), "{name}");
            assert_eq!(hex(look.boxes.key), hex(at(b)), "{name}");
            // the same engine as a chosen pair: the print reads on both
            let chosen = Look::of(settings_from(&[("theme", name), ("ground", g), ("box", b)]));
            assert_eq!((look.ground.ink_1, look.boxes.ink_1, look.boxes.key_field), (chosen.ground.ink_1, chosen.boxes.ink_1, chosen.boxes.key_field));
            // the search field is never the ground's own tone (os/colours.js, round 26)
            assert_ne!(hex(look.boxes.key_field), hex(look.ground.chassis), "{name}");
            // an owner's own steps override it
            let own = Look::of(settings_from(&[("theme", name), ("ground", "100"), ("box", "0")]));
            assert_eq!(hex(own.ground.chassis), hex(at("100")));
            // in dark appearance it is the theme as it is
            let dark = Look::of(settings_from(&[("theme", name), ("appearance", "dark")]));
            assert!(dark.dark && dark.ground.chassis == dark.theme.dark.chassis);
        }
        // a theme that is not a field keeps its own ground
        let paper = Look::of(settings_from(&[("theme", "paper")]));
        assert_eq!(paper.ground.chassis, paper.theme.light.chassis);
        assert_eq!(settings_from(&[("theme", "paper")]).chosen(), (None, None));
        // a field counts as a chosen dress (`data-colours`), in light appearance only; an
        // owner's own steps always do
        assert!(settings_from(&[("theme", "navy")]).dressed());
        assert!(!settings_from(&[("theme", "navy"), ("appearance", "dark")]).dressed());
        assert!(!settings_from(&[("theme", "paper")]).dressed());
        assert!(settings_from(&[("theme", "paper"), ("box", "100")]).dressed());
        // a chosen ground alone keeps the field's boxes (chosen() in os/shell.js, key by key)
        assert_eq!(settings_from(&[("theme", "navy"), ("ground", "400")]).chosen(), (step("400"), step("200")));
    }

    #[test]
    fn a_search_field_one_step_off_light_boxes_takes_the_other_side_when_that_step_is_the_ground() {
        // ivory, ground 100 and boxes 50: the pressed step under light boxes is 100, the
        // ground's own, so the field is the step on the box's other side (0)
        let theme = THEMES.iter().find(|t| t.name == "ivory").unwrap();
        let at = |s: &str| RAMP.iter().position(|r| *r == s);
        let (ground, boxes, _) = colours(theme, false, false, at("100"), at("50"));
        assert_ne!(boxes.key_field, ground.chassis);
        assert_eq!(hex(boxes.key_field), hex(colours(theme, false, false, None, at("0")).1.key));
        // where the pressed step is not the ground's, it is the pressed step, as before
        let (_, boxes, _) = colours(theme, false, false, at("300"), at("100"));
        assert_eq!(boxes.key_field, boxes.key_pressed);
    }
}

#[cfg(test)]
mod elfenbein_tests {
    use super::*;

    #[test]
    fn light_and_dark_pages_are_worn_whole() {
        let _one = hold_worn();
        let was = look().settings.clone();
        wear(settings_from(PHONE_BASE));
        dress("dark");
        let s = &look().settings;
        assert_eq!((s.dark_appearance(), s.text("theme").as_str(), s.text("ground").as_str(), s.text("box").as_str(), s.look.as_str()), (true, "studio", "950", "850", "own"));
        let l = look();
        assert_eq!([l.ground.chassis, l.boxes.key, l.boxes.key_pressed, l.boxes.ink_1, l.ground.ink_2], [dark::BLACK, dark::BOX, dark::KEY, dark::WORDS, dark::SECOND], "the one scale of dark");
        dress("light");
        let s = &look().settings;
        assert_eq!((s.dark_appearance(), s.text("theme").as_str(), s.text("ground").as_str(), s.text("box").as_str()), (false, "studio", "theme", "theme"));
        wear(was);
    }

    /// What is drawn on white, in Violet's own greys, stands beside an ivory Home in ivory: its page is Home's ground, its boxes are Home's.
    #[test]
    fn studios_greys_are_worn_in_the_tones_of_the_look() {
        let look_now = || look().settings.clone();
        let look = |theme: &str, ground: &str, boxes: &str, appearance: &str| {
            let mut s = settings_from(PHONE_BASE);
            for (key, value) in [("theme", theme), ("ground", ground), ("box", boxes), ("appearance", appearance)] {
                assert!(s.put(key, value));
            }
            Look::of(s)
        };
        let ivory = look("ivory", "100", "0", "light");
        let parts = day_parts(&ivory).expect("ivory is worn");
        let of = |grey: u8| parts.iter().find(|p| p.0 == grey).unwrap().1 & 0xFF_FFFF;
        assert_eq!([of(0xFF), of(0xF0), of(0xE8), of(0xDF), of(0x5C), of(0)], [0xE0DFD8, 0xF3F2ED, 0xEBEAE4, 0xE0DFD8, 0x5F5F59, 0]);
        assert!(parts.windows(2).all(|w| w[0].0 < w[1].0) && parts[0].0 == 0 && parts[10].0 == 0xFF, "from the darkest to the page");
        // asked for one by one they are the same
        let _one = hold_worn();
        let was = look_now();
        wear(ivory.settings.clone());
        assert_eq!([0xFFFF_FFFF, 0xFFF0_F0F0, 0xFF5C_5C5C, 0x8F00_0000, 0xFFA0_D4E7].map(of_day), [0xFFE0_DFD8, 0xFFF3_F2ED, 0xFF5F_5F59, 0x8F00_0000, 0xFFA0_D4E7]);
        wear(settings_from(PHONE_BASE));
        assert_eq!([0xFFFF_FFFF, 0xFFF0_F0F0].map(of_day), [0xFFFF_FFFF, 0xFFF0_F0F0]);
        wear(was);
        // Studio's own white needs nothing, and in the dark the dark has its own scale
        assert!(day_parts(&look("studio", "theme", "theme", "light")).is_none());
        assert!(day_parts(&look("studio", "950", "850", "dark")).is_none());
        assert!(day_parts(&look("ivory", "100", "0", "dark")).is_none());
        // on any ground a name can be read, and a box can be told from the page
        for theme in ["sand", "grey", "navy", "print", "internet", "plan"] {
            let l = look(theme, "theme", "theme", "light");
            if let Some(parts) = day_parts(&l) {
                let light = |grey: u8| parts.iter().find(|p| p.0 == grey).map(|p| (p.1 >> 8 & 255) as i32).unwrap();
                assert!(light(0xF0) - light(0) > 90 && light(0xF0) != light(0xFF), "{theme}");
            }
        }
    }

    /// One evening of dark pages left the owner's phone, which wears Elfenbein, plain white.
    #[test]
    fn after_the_dark_the_light_is_the_one_that_was_worn_before() {
        let mut worn = settings_from(PHONE_BASE);
        assert_eq!(day(&worn), "studio_theme_theme");
        for (key, value) in [("theme", "ivory"), ("ground", "100"), ("box", "0")] {
            assert!(worn.put(key, value));
        }
        assert_eq!(day(&worn), "ivory_100_0", "Elfenbein");
        // (kept as three words only the first came back, and the phone was white again)
        assert!(THEMES.iter().all(|t| !t.name.contains(['_', ' '])) && RAMP.iter().all(|s| !s.contains(['_', ' '])), "one word, and it comes apart where it was put together");
        assert_eq!(dress_of("dark", &day(&worn)), ["studio", "950", "850"]);
        assert_eq!(dress_of("light", &day(&worn)), ["ivory", "100", "0"]);
        // nobody ever turned it dark here, or a later Violet did and calls it otherwise
        for unknown in ["", "ivory", "nobody_100_0", "ivory_100_0_more"] {
            assert_eq!(dress_of("light", unknown), ["studio", "theme", "theme"], "{unknown:?}");
        }
    }

    /// (The owner, 28 December, of the text menu as a liquid: "not a fan of, don't want these".) The OS Store has it no more, and a phone on which somebody had put it on has its own again when it next starts, for good. The flower, which was
    /// out for a day, is there again: whoever has it stored has it.
    #[test]
    fn what_the_store_has_no_more_is_the_phones_own_again() {
        let mut kv: std::collections::BTreeMap<String, String> = [("fp.v", "20"), ("fp.work", "flower"), ("fp.textmenu", "liquid"), ("fp.keyboard", "round")].map(|(k, v)| (k.into(), v.into())).into();
        for _ in 0..2 {
            let read = read_by(&mut |c: &str| match c.split_whitespace().collect::<Vec<_>>()[..] {
                ["set", key, value] => { kv.insert(key.into(), value.into()); "ok".into() }
                ["get", key] => kv.get(key).cloned().unwrap_or_else(|| "error".into()),
                ["get-prefix", with] => kv.iter().filter(|(k, _)| k.starts_with(with)).map(|(k, v)| format!("{k}={v}\n")).collect(),
                _ => String::new(),
            });
            assert_eq!((read.get("work"), read.get("keyboard"), kv["fp.work"].as_str()), ("flower", "round", "flower"));
            assert_eq!((read.get("textmenu"), kv["fp.textmenu"].as_str()), ("black", "black"));
        }
    }

    /// Ivory out of the OS Store: the pages are what `elfenbein` says, in the light at once; put on or taken off at night the dark stays as it is, and the next morning has it.
    #[test]
    fn ivory_pages_are_put_on_by_day_and_wait_at_night() {
        let mut kept = std::collections::BTreeMap::<String, String>::new();
        let mut sys = |c: &str| {
            if let Some((k, v)) = c.strip_prefix("set fp.").and_then(|c| c.split_once(' ')) {
                kept.insert(k.into(), v.into());
            }
            String::new()
        };
        let white = settings_from(PHONE_BASE);
        let ivory = put_on_by(white.clone(), "pages", "ivory", &mut sys).unwrap();
        assert!(ivory.wears(&elfenbein()) && !ivory.dark_appearance() && ivory.look == "Studio");
        assert!(put_on_by(ivory.clone(), "pages", "ivory", &mut sys).is_none() && put_on_by(white.clone(), "pages", "blue", &mut sys).is_none());
        assert_eq!(put_on_by(ivory, "pages", "white", &mut sys).unwrap(), white, "and off again nothing of it is left");
        let mut night = white.clone();
        for (key, value) in [("appearance", "dark"), ("ground", "950"), ("box", "850")] {
            assert!(night.put(key, value));
        }
        let worn = put_on_by(night.clone(), "pages", "ivory", &mut sys).unwrap();
        assert_eq!(["appearance", "theme", "ground", "box", "pages"].map(|k| worn.text(k)), ["dark", "studio", "950", "850", "ivory"]);
        assert_eq!(put_on_by(worn, "pages", "white", &mut sys).unwrap(), night);
        put_on_by(night, "pages", "ivory", &mut sys);
        assert_eq!(dress_of("light", &kept["day"]), ["ivory", "100", "0"], "the next morning");
        // the OS Store draws in the light's greys and exchanges them: in what it knows of the look it is day
        let mut said = Vec::new();
        let store = put_on_by(as_drawn(settings_from(&[PHONE_BASE, &[("appearance", "dark")]].concat()), false), "pages", "ivory", &mut |c| {
            said.push(c.to_string());
            if c == "get fp.appearance" { "dark\n".into() } else { String::new() }
        });
        assert_eq!((store.unwrap().text("theme").as_str(), &said[..]), ("studio", &["set fp.pages ivory", "get fp.appearance", "set fp.day ivory_100_0"].map(String::from)[..]));
    }

    #[test]
    fn elfenbein_is_the_owners_picture() {
        let p = elfenbein();
        let theme = &THEMES[p.theme.unwrap()];
        let (ground, boxes, _) = colours(theme, false, false, p.ground, p.boxes);
        eprintln!("ground {:08x} key {:08x} ink1 {:08x} ink2 {:08x} | box ink1 {:08x} ink2 {:08x}", ground.chassis, boxes.key, ground.ink_1, ground.ink_2, boxes.ink_1, boxes.ink_2);
        assert_eq!(ground.chassis & 0xffffff, 0xe0dfd8);
        assert_eq!(boxes.key & 0xffffff, 0xf3f2ed);
    }
}

#[cfg(test)]
mod bulk_read_tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn studio_preview_defaults_only_a_fresh_profile() {
        assert!(studio_preview_is_fresh(0, false));
        assert!(!studio_preview_is_fresh(0, true));
        for schema in [12, 15, 19, 20] {
            assert!(!studio_preview_is_fresh(schema, false));
            assert!(!studio_preview_is_fresh(schema, true));
        }
        let mut settings = Settings::default();
        for (key, value) in EMULATOR_STUDIO_BASE { settings.put(key, value); }
        assert!(settings.studio());
        assert_eq!(settings.get("iconTheme"), "scrawl");
        assert_eq!(settings.theme, THEMES.iter().position(|t| t.name == "studio").unwrap());
    }

    #[test]
    fn preview_fresh_reset_restart_and_paired_preferences() {
        fn read(kv: &mut BTreeMap<String, String>) -> Settings {
            read_with_profile(&mut |cmd| {
                if let Some(rest) = cmd.strip_prefix("set ") {
                    let (key, value) = rest.split_once(' ').unwrap();
                    kv.insert(key.into(), value.into());
                    String::new()
                } else if cmd == "get-prefix fp." {
                    kv.iter().map(|(k, v)| format!("{k}={v}\n")).collect()
                } else {
                    per_key_sys(kv, cmd, &mut Vec::new())
                }
            }, true, Some(true))
        }
        let mut kv = BTreeMap::new();
        let fresh = read(&mut kv);
        assert!(fresh.studio());
        assert_eq!(fresh.get("iconTheme"), "scrawl");
        assert_eq!(read(&mut kv), fresh); // ordinary restart
        for schema in ["0", "12", "15", "19", "20"] {
            kv = BTreeMap::from([
                ("fp.v".into(), schema.into()),
                ("fp.theme".into(), "ivory".into()),
                ("fp.iconTheme".into(), "pixel".into()),
                ("fp.appearance".into(), "dark".into()),
            ]);
            let saved = read(&mut kv);
            assert_eq!(saved.get("iconTheme"), "pixel");
            assert_eq!(saved.get("appearance"), "dark");
            assert_eq!(THEMES[saved.theme].name, "ivory");
            assert_eq!(read(&mut kv), saved);
        }
        kv.clear(); // stock reset/unlink clears mirrored preferences
        assert_eq!(read(&mut kv), fresh);
    }

    fn sample_kv() -> BTreeMap<String, String> {
        let mut kv = BTreeMap::new();
        kv.insert("fp.v".into(), "20".into());
        kv.insert("fp.look".into(), "studio".into());
        kv.insert("fp.theme".into(), "studio".into());
        kv.insert("fp.form".into(), "studio".into());
        kv.insert("fp.iconTheme".into(), "scrawl".into());
        kv.insert("fp.agentForm".into(), "edge".into());
        kv.insert("fp.appearance".into(), "dark".into());
        kv.insert("fp.preset1".into(), "ivory.100.50".into());
        kv.insert("fp.icon1".into(), "notes".into());
        kv.insert("fp.iconpic1".into(), "800100000000000000000000000001800000000000000000000000000000ffff".into());
        kv.insert("fp.names.home".into(), "Start".into());
        kv
    }

    fn per_key_sys(kv: &BTreeMap<String, String>, cmd: &str, calls: &mut Vec<String>) -> String {
        calls.push(cmd.to_string());
        if cmd == "get-prefix fp." {
            return "error unknown command".into();
        }
        if let Some(k) = cmd.strip_prefix("get ") {
            return kv.get(k).cloned().unwrap_or_else(|| "error missing".into());
        }
        if cmd == "device" {
            return "QEMU".into();
        }
        "ok".into()
    }

    #[test]
    fn voice_header_reads_preserve_explicit_choices_and_default_missing_or_invalid_values() {
        for bulk in [false, true] {
            for saved in [None, Some(""), Some("unknown"), Some("edge"), Some("glow"), Some("bars"), Some("wave"), Some("gauge"), Some("lamp")] {
                let mut kv = sample_kv();
                // An older agentForm value remains independent of the system header.
                kv.insert("fp.agentForm".into(), "orb".into());
                kv.insert("fp.edgeRows".into(), "three".into());
                if let Some(value) = saved {
                    kv.insert("fp.agentLook".into(), value.into());
                }
                let mut calls = Vec::new();
                let s = read_with(&mut |cmd| {
                    if bulk && cmd == "get-prefix fp." {
                        calls.push(cmd.into());
                        kv.iter().map(|(k, v)| format!("{k}={v}\n")).collect()
                    } else {
                        per_key_sys(&kv, cmd, &mut calls)
                    }
                });
                let expected = match saved {
                    Some("edge" | "glow" | "bars" | "wave" | "gauge" | "lamp") => saved.unwrap(),
                    _ => "edge",
                };
                assert_eq!(s.get("agentLook"), expected, "{saved:?}, bulk={bulk}");
                assert_eq!(s.get("edgeRows"), "ramp", "the legacy three-row choice survives");
                assert_eq!(s.get("agentForm"), "orb");
                assert!(!calls.iter().any(|c| c.starts_with("set fp.agentLook ") || c.starts_with("set fp.edgeRows ")), "reading preferences never overwrites them");
            }
        }
    }

    #[test]
    fn get_prefix_fp_matches_per_key_gets_and_cuts_ipcs() {
        let kv = sample_kv();
        let mut bulk_calls = Vec::new();
        let mut bulk_sys = |cmd: &str| -> String {
            bulk_calls.push(cmd.to_string());
            if cmd == "get-prefix fp." {
                return kv.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("\n");
            }
            if cmd == "device" {
                return "QEMU".into();
            }
            "ok".into()
        };
        let got_bulk = read_with(&mut bulk_sys);
        assert_eq!(bulk_calls, vec!["get-prefix fp."]);

        let mut fallback_calls = Vec::new();
        let mut fallback_sys = |cmd: &str| per_key_sys(&kv, cmd, &mut fallback_calls);
        let got_fallback = read_with(&mut fallback_sys);
        assert_eq!(got_bulk, got_fallback);
        assert!(fallback_calls.len() > 40, "expected many per-key fallback calls, got {}", fallback_calls.len());
    }

    #[test]
    fn empty_and_truncated_get_prefix_behave_safely() {
        let mut calls = Vec::new();
        let s_empty = read_with(&mut |cmd| {
            calls.push(cmd.to_string());
            if cmd == "get-prefix fp." { "empty".into() }
            else if cmd == "device" { "QEMU".into() }
            else { "ok".into() }
        });
        assert_eq!(s_empty.get("agentForm"), "edge");

        let kv = sample_kv();
        let mut trunc_calls = Vec::new();
        let got_trunc = read_with(&mut |cmd| {
            trunc_calls.push(cmd.to_string());
            if cmd == "get-prefix fp." {
                let mut big = String::from("fp.theme=navy\n");
                while big.len() < 3950 {
                    big.push_str("fp.names.app=App\n");
                }
                return big;
            }
            if let Some(k) = cmd.strip_prefix("get ") {
                return kv.get(k).cloned().unwrap_or_else(|| "error missing".into());
            }
            if cmd == "device" { "QEMU".into() } else { "ok".into() }
        });
        assert_eq!(got_trunc, read_with(&mut |c| per_key_sys(&kv, c, &mut Vec::new())));
        assert!(trunc_calls.iter().any(|c| c == "get fp.iconpic1"), "truncated prefix response must fall back to per-key gets");
    }
}
