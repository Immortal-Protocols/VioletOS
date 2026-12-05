//! The map drawn five ways (HANDOFF round 25, "The map drawn five ways"; `SHEETS` in
//! os/apps/maps.js). The first is the system's own: the greys of the look in use, nothing
//! else. The others are sheets: paper and inks of their own, the same in light and dark and in
//! every theme, laid on the screen like a printed map. The markers over them, the tray and the
//! names' type stay the system's. Each sheet is one entry of data over the same shapes; what
//! differs between them is here and nowhere else.
use violet::Color;

/// One way of drawing the map, as data (the fields of a `SHEETS` entry).
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    /// The ground, and the water.
    pub paper: Color,
    pub sea: Color,
    /// Names and lines, strongest first.
    pub ink: [Color; 3],
    /// What growing things are filled with, in the order of `ground::LAND` (farm, grass,
    /// orchard, park, wood, pitch); none: the sheet is line alone.
    pub fills: Option<[Color; 6]>,
    /// Growing things ruled with slanting lines in this ink, this many px apart.
    pub hatch: Option<(Color, f32)>,
    /// The shore is drawn in this ink, and `rings` lines in `ring_ink` follow it inside the water.
    pub water_line: Color,
    pub rings: u8,
    pub ring_ink: Option<Color>,
    /// A building's fill and its outline.
    pub building: Option<Color>,
    pub building_line: Option<Color>,
    /// Roads as single lines in this ink, by rank this wide (no fill, no edge) …
    pub mono: Option<(Color, [f32; 6])>,
    /// … or a road's fill and its edge, and the ink of roads too narrow to have an edge.
    pub road: Option<Color>,
    pub casing: Option<Color>,
    pub minor: Option<Color>,
    pub rail: Color,
    /// The names of places, where they are not the second ink.
    pub label: Option<Color>,
}

/// One of the five: what the setting keeps, what the list says, and the sheet (none: System).
pub struct Style {
    pub id: &'static str,
    pub name: &'static str,
    pub sheet: Option<Sheet>,
}

const fn hex(rgb: u32) -> Color {
    0xff00_0000 | rgb
}

/// The five, in the order of the list under the pen.
pub static STYLES: [Style; 5] = [
    Style { id: "system", name: "System", sheet: None },
    Style {
        id: "line",
        name: "Line",
        sheet: Some(Sheet {
            paper: hex(0xFBFAF6),
            sea: hex(0xFBFAF6),
            ink: [hex(0x141413), hex(0x3B3A37), hex(0x8D8B84)],
            fills: None,
            hatch: Some((hex(0x8D8B84), 5.0)),
            water_line: hex(0x141413),
            rings: 5,
            ring_ink: Some(hex(0x9C9A93)),
            building: None,
            building_line: Some(hex(0x55534F)),
            mono: Some((hex(0x141413), [0.45, 0.6, 0.8, 1.1, 1.6, 2.2])),
            road: None,
            casing: None,
            minor: None,
            rail: hex(0x141413),
            label: None,
        }),
    },
    Style {
        id: "survey",
        name: "Survey",
        sheet: Some(Sheet {
            paper: hex(0xEAF2E6),
            sea: hex(0xC3D3F0),
            ink: [hex(0x1C1C1A), hex(0x8C2F22), hex(0x5B6B57)],
            // farm, grass, orchard, park, wood, pitch
            fills: Some([hex(0xEEF3E2), hex(0xDCEBD3), hex(0xD3E6C8), hex(0xD3E6C8), hex(0xC4DDB9), hex(0xDCEBD3)]),
            hatch: None,
            water_line: hex(0x3157B5),
            rings: 0,
            ring_ink: None,
            building: Some(hex(0xE6C6BF)),
            building_line: Some(hex(0x9A4A3C)),
            mono: None,
            road: Some(hex(0xFFFFFF)),
            casing: Some(hex(0x1C1C1A)),
            minor: Some(hex(0x1C1C1A)),
            rail: hex(0x1C1C1A),
            label: Some(hex(0x8C2F22)),
        }),
    },
    Style {
        id: "chart",
        name: "Sea chart",
        sheet: Some(Sheet {
            paper: hex(0xF4EEE3),
            sea: hex(0xBFE4D5),
            ink: [hex(0x2A2A27), hex(0xB5553A), hex(0x7E8C84)],
            // farm, grass, orchard, park, wood, pitch
            fills: Some([hex(0xF1EBDD), hex(0xE9E6D2), hex(0xE4E3CC), hex(0xE1E4CC), hex(0xD8DFC4), hex(0xE9E6D2)]),
            hatch: None,
            water_line: hex(0xC0603F),
            rings: 2,
            ring_ink: Some(hex(0x8FC9B5)),
            building: Some(hex(0xE6DCCB)),
            building_line: None,
            mono: None,
            road: Some(hex(0xFFFDF8)),
            casing: Some(hex(0xD2B8A4)),
            minor: Some(hex(0xD8C9B8)),
            rail: hex(0xB5553A),
            label: Some(hex(0xB5553A)),
        }),
    },
    Style {
        id: "blueprint",
        name: "Blueprint",
        sheet: Some(Sheet {
            paper: hex(0xF2F4FC),
            sea: hex(0x18B4F2),
            ink: [hex(0x2637C9), hex(0x2F46D8), hex(0x8A96E0)],
            fills: None,
            hatch: Some((hex(0xB9C2F0), 6.0)),
            water_line: hex(0x2637C9),
            rings: 4,
            ring_ink: Some(hex(0xD7F2FF)),
            building: None,
            building_line: Some(hex(0x8A96E0)),
            mono: Some((hex(0x2F46D8), [0.45, 0.6, 0.8, 1.1, 1.5, 2.0])),
            road: None,
            casing: None,
            minor: None,
            rail: hex(0x2637C9),
            label: None,
        }),
    },
];

/// The setting that keeps the choice (the reference keeps it with the system's settings).
pub const KEY: &str = "mapStyle";

/// The style a stored value names; anything else is System.
pub fn named(value: &str) -> usize {
    STYLES.iter().position(|s| s.id == value.trim()).unwrap_or(0)
}

/// Whether the system's settings know the choice as one of theirs.
fn known() -> bool {
    violet::faceplate::look::OPTIONS.iter().any(|(key, _)| *key == KEY)
}

/// The style chosen, as the shared settings keep it.
pub fn chosen() -> usize {
    if known() {
        return named(&violet::faceplate::look().settings.text(KEY));
    }
    let value = violet::sys(&format!("get fp.{KEY}"));
    if value.starts_with("error") { 0 } else { named(&value) }
}

/// Keep a choice with the shared settings: the next time Maps opens it is drawn so again.
pub fn keep(style: usize) {
    let id = STYLES[style.min(STYLES.len() - 1)].id;
    if known() {
        violet::faceplate::look::set(KEY, id);
    } else {
        let _ = violet::sys(&format!("set fp.{KEY} {id}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_ways_system_first_in_the_order_of_the_list() {
        let names: Vec<&str> = STYLES.iter().map(|s| s.name).collect();
        assert_eq!(names, ["System", "Line", "Survey", "Sea chart", "Blueprint"]);
        assert!(STYLES[0].sheet.is_none(), "System is the map as it was");
        assert!(STYLES[1..].iter().all(|s| s.sheet.is_some()));
        assert_eq!((named("line"), named("blueprint"), named(""), named("atlas"), named("chart\n")), (1, 4, 0, 0, 3));
    }

    #[test]
    fn every_sheet_draws_its_roads_one_way_or_the_other() {
        for style in &STYLES[1..] {
            let sheet = style.sheet.as_ref().unwrap();
            // single lines by rank, or a fill with its edge
            assert!(sheet.mono.is_some() != (sheet.road.is_some() && sheet.casing.is_some()), "{}", style.id);
            // lines that follow the shore have an ink
            assert!(sheet.rings == 0 || sheet.ring_ink.is_some(), "{}", style.id);
            // a sheet without fills is ruled
            assert!(sheet.fills.is_some() || sheet.hatch.is_some(), "{}", style.id);
            if let Some((_, widths)) = sheet.mono {
                assert!(widths.windows(2).all(|w| w[0] < w[1]), "wider by rank");
            }
        }
        // the table of the handoff: paper · water
        let paper: Vec<(u32, u32)> = STYLES[1..].iter().map(|s| s.sheet.as_ref().map(|s| (s.paper & 0xff_ffff, s.sea & 0xff_ffff)).unwrap()).collect();
        assert_eq!(paper, [(0xFBFAF6, 0xFBFAF6), (0xEAF2E6, 0xC3D3F0), (0xF4EEE3, 0xBFE4D5), (0xF2F4FC, 0x18B4F2)]);
    }
}
