//! Faceplate desk calculator, including the calculation tape and repeated equals.
use violet::{
    device,
    faceplate::{
        self as fp,
        tokens::{device::HANDSET, layout},
        Typography,
    },
    Canvas, Rect, Screen,
};

const KEYS: [&str; 19] = [
    "AC", "±", "%", "÷", "7", "8", "9", "×", "4", "5", "6", "−", "1", "2", "3", "+", "0", ".", "=",
];
const GAP: f32 = 2.0;
const SIDE: f32 = (HANDSET.width - 2.0 * layout::MARGIN - 3.0 * GAP) / 4.0;
const TOP: f32 = HANDSET.height - HANDSET.safe_bottom - 5.0 * SIDE - 4.0 * GAP;

fn key_rect(i: usize) -> Rect {
    let row = i / 4;
    let col = if i > 16 { i % 4 + 1 } else { i % 4 };
    fp::bounds(
        layout::MARGIN + col as f32 * (SIDE + GAP),
        TOP + row as f32 * (SIDE + GAP),
        if i == 16 { SIDE * 2.0 + GAP } else { SIDE },
        SIDE,
    )
}
fn group(raw: &str) -> String {
    if raw.contains('e') || raw == "Error" {
        return raw.to_owned();
    }
    let unsigned = raw.trim_start_matches('-');
    let (whole, decimal) = unsigned
        .split_once('.')
        .map_or((unsigned, None), |(w, d)| (w, Some(d)));
    let mut s = String::new();
    if raw.starts_with('-') {
        s.push('−')
    }
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            s.push(',')
        }
        s.push(ch);
    }
    if let Some(d) = decimal {
        s.push('.');
        s.push_str(d);
    }
    s
}
fn number(n: f64) -> String {
    if !n.is_finite() {
        return "Error".into();
    }
    if n == 0.0 {
        return "0".into();
    }
    let scale = 10.0f64.powf(9.0 - n.abs().log10().floor());
    let rounded = if scale.is_finite() && scale > 0.0 {
        (n * scale).round() / scale
    } else {
        n
    };
    if rounded.abs() >= 1e21 || rounded.abs() < 1e-6 {
        format!("{rounded:e}")
    } else {
        rounded.to_string()
    }
}
fn compute(a: f64, op: &str, b: f64) -> f64 {
    match op {
        "+" => a + b,
        "−" => a - b,
        "×" => a * b,
        "÷" => a / b,
        _ => b,
    }
}

struct Calc {
    current: String,
    accumulator: f64,
    op: Option<&'static str>,
    last: Option<(&'static str, f64)>,
    tape: String,
    fresh: bool,
}
impl Calc {
    fn new() -> Self {
        Self {
            current: "0".into(),
            accumulator: 0.0,
            op: None,
            last: None,
            tape: String::new(),
            fresh: true,
        }
    }
    fn press(&mut self, k: &'static str) {
        let digit = k.len() == 1 && k.as_bytes()[0].is_ascii_digit();
        if self.current == "Error" && !(digit || k == "AC") {
            return;
        }
        if k != "=" {
            self.tape.clear()
        }
        let value = self.current.parse::<f64>().unwrap_or(0.0);
        match k {
            _ if digit => {
                if self.fresh || self.current == "0" {
                    self.current = k.into()
                } else if self.current.bytes().filter(u8::is_ascii_digit).count() < 9 {
                    self.current.push_str(k)
                }
                self.fresh = false;
            }
            "." => {
                if self.fresh {
                    self.current = "0.".into()
                } else if !self.current.contains('.') {
                    self.current.push('.')
                }
                self.fresh = false;
            }
            "AC" => {
                if self.current != "0" && !self.fresh {
                    self.current = "0".into();
                    self.fresh = true;
                } else {
                    *self = Self::new()
                }
            }
            "±" => {
                if self.current.starts_with('-') {
                    self.current.remove(0);
                } else if self.current != "0" {
                    self.current.insert(0, '-')
                }
            }
            "%" => {
                self.current = number(value / 100.0);
                self.fresh = true;
            }
            "=" => {
                let run = if let Some(op) = self.op.take() {
                    self.last = Some((op, value));
                    Some((self.accumulator, op, value))
                } else {
                    self.last.map(|(op, b)| (value, op, b))
                };
                if let Some((a, op, b)) = run {
                    self.tape = format!("{} {op} {} =", group(&number(a)), group(&number(b)));
                    self.current = number(compute(a, op, b));
                }
                self.fresh = true;
            }
            "+" | "−" | "×" | "÷" => {
                self.accumulator = if let Some(op) = self.op.filter(|_| !self.fresh) {
                    let n = compute(self.accumulator, op, value);
                    self.current = number(n);
                    n
                } else {
                    value
                };
                self.op = Some(k);
                self.last = None;
                self.fresh = true;
            }
            _ => {}
        }
    }
    fn backspace(&mut self) {
        if !self.fresh && self.current != "Error" {
            self.current.pop();
            if self.current.is_empty() || self.current == "-" {
                self.current = "0".into()
            }
        }
    }
    fn draw(&self, canvas: &mut Canvas, fonts: &Typography, down: Option<usize>, area: Rect) {
        canvas.set_clip(area);
        canvas.fill(area, fp::g().chassis);
        let value = group(&self.current);
        let right = HANDSET.width - layout::INSET;
        let mut style = fp::t().display;
        let scale =
            ((right - layout::INSET) / fonts.width(fp::t().display, &value).max(1.0)).min(1.0);
        style.size *= scale;
        style.line *= scale;
        let bottom = TOP - layout::INSET - fp::tokens::space::S4;
        let value_x = right - fonts.width(fp::t().display, &value) * scale;
        let value_y = bottom - style.line;
        fonts.label(canvas, style, &value, value_x, value_y, fp::g().ink_1);
        let tape = self.op.map_or_else(
            || self.tape.clone(),
            |op| format!("{} {op}", group(&number(self.accumulator))),
        );
        fonts.label(
            canvas,
            fp::t().data,
            &tape,
            right - fonts.width(fp::t().data, &tape),
            bottom - fp::t().display.line - fp::tokens::space::S8 - fp::t().data.line,
            fp::g().ink_2,
        );
        for (i, k) in KEYS.iter().enumerate() {
            let r = key_rect(i);
            if !r.touches(area) {
                continue;
            }
            let (mut bg, ink) = match *k {
                "AC" | "±" | "%" => (fp::g().recess, fp::g().ink_1),
                "=" => (fp::g().accent, fp::g().on_accent),
                "+" | "−" | "×" | "÷" if self.op != Some(*k) || !self.fresh => {
                    (fp::g().strong, fp::g().on_strong)
                }
                _ => (fp::b().key, fp::g().ink_1),
            };
            let pressed = down == Some(i);
            if pressed {
                bg = if bg == fp::g().strong {
                    fp::g().strong_pressed
                } else if bg == fp::g().accent {
                    fp::g().accent_pressed
                } else {
                    fp::b().key_pressed
                }
            }
            fp::plate(
                canvas,
                if pressed {
                    r.inset(fp::px(fp::tokens::press::TRAVEL))
                } else {
                    r
                },
                bg,
            );
            let label = if i == 0 && self.current != "0" && !self.fresh {
                "C"
            } else {
                k
            };
            fonts.label(
                canvas,
                fp::t().title,
                label,
                (r.x0 + r.x1) as f32 / (2.0 * fp::SCALE) - fonts.width(fp::t().title, label) / 2.0,
                (r.y0 + r.y1) as f32 / (2.0 * fp::SCALE) - fp::t().title.line / 2.0,
                ink,
            );
        }
        fp::home_indicator(canvas);
        canvas.reset_clip();
    }
}
fn main() {
    let mut screen = Screen::open().expect("display");
    let input = violet::events().expect("input");
    let mut canvas = screen.canvas();
    let fonts = Typography::load();
    let mut calc = Calc::new();
    let mut held = None;
    let mut start = None;
    let full = canvas.bounds();
    calc.draw(&mut canvas, &fonts, None, full);
    screen.show_all(&canvas);
    println!("calculator: ready");
    for e in input {
        let hit = (0..KEYS.len()).find(|&i| key_rect(i).contains(e.x, e.y));
        let before = held;
        let area = if e.focus_gained() {
            held = None;
            start = None;
            full
        } else if e.kind == device::TOUCH_DOWN {
            held = hit;
            start = Some((e.x, e.y, hit));
            hit.map(key_rect).unwrap_or(Rect::new(0, 0, 0, 0))
        } else if e.kind == device::TOUCH_MOVE {
            held = start.and_then(|(_, _, i)| i).filter(|i| Some(*i) == hit);
            if before == held {
                continue;
            }
            before
                .or(held)
                .map(key_rect)
                .unwrap_or(Rect::new(0, 0, 0, 0))
        } else if e.kind == device::TOUCH_UP {
            let s = start.take();
            held = None;
            if let Some(i) = before.filter(|i| Some(*i) == hit) {
                calc.press(KEYS[i]);
                full
            } else if s.is_some_and(|(x, y, i)| {
                i.is_none() && y < fp::px(TOP) && (e.x - x).abs() > fp::px(24.0)
            }) {
                calc.backspace();
                full
            } else {
                before.map(key_rect).unwrap_or(Rect::new(0, 0, 0, 0))
            }
        } else if let Some(key) = violet::keyboard::from_event(&e) {
            use violet::keyboard::Key;
            let k = match key {
                Key::Char(ch) | Key::Typed(ch) => KEYS
                    .iter()
                    .copied()
                    .find(|k| k.chars().next() == Some(ch))
                    .or(match ch {
                        '-' => Some("−"),
                        '*' => Some("×"),
                        '/' => Some("÷"),
                        ',' => Some("."),
                        _ => None,
                    }),
                Key::Go => Some("="),
                Key::Back => {
                    calc.backspace();
                    calc.draw(&mut canvas, &fonts, None, full);
                    screen.show_all(&canvas);
                    continue;
                }
                _ => None,
            };
            let Some(k) = k else { continue };
            calc.press(k);
            full
        } else {
            continue;
        };
        if !area.is_empty() {
            calc.draw(&mut canvas, &fonts, held, area);
            screen.show(&canvas, area);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tape_and_repeated_equals() {
        let mut c = Calc::new();
        for k in ["1", "2", "6", "×", "7", ".", "5", "="] {
            c.press(k)
        }
        assert_eq!(c.current, "945");
        assert_eq!(c.tape, "126 × 7.5 =");
        c.press("=");
        assert_eq!(c.current, "7087.5");
    }
    #[test]
    fn zero_division_and_recovery() {
        let mut c = Calc::new();
        for k in ["1", "÷", "0", "="] {
            c.press(k)
        }
        assert_eq!(c.current, "Error");
        c.press("4");
        assert_eq!(c.current, "4");
    }
}
