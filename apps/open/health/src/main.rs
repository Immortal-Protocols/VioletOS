//! Health (os/apps/health.js): a place on Home and a picture. Opened, it shows its title
//! alone: its screens are not designed.
use violet::{
    faceplate::{self as fp, parts, Typography},
    Canvas, Screen,
};

fn draw(canvas: &mut Canvas, fonts: &Typography) {
    parts::ground(canvas);
    parts::title(canvas, fonts, "Health", false);
    fp::home_indicator(canvas);
}

fn main() {
    let mut screen = Screen::open().expect("display");
    let input = violet::events().expect("input");
    let mut canvas = screen.canvas();
    let fonts = Typography::load();
    draw(&mut canvas, &fonts);
    screen.show_all(&canvas);
    println!("health: ready");
    for event in input {
        if event.focus_gained() {
            // a setting of Appearance may have changed while another application was in front
            if fp::refresh() {
                draw(&mut canvas, &fonts);
            }
            screen.show_all(&canvas);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{settings_from, wear};

    /// The screen is the ground, the title in the first ink of the ground, and nothing else
    /// above the mark at the foot: it follows the look in use, with no colour of its own.
    #[test]
    fn the_title_stands_alone_on_the_ground_of_the_look_in_use() {
        let fonts = Typography::load();
        for pairs in [&[][..], &[("ground", "800"), ("box", "700")][..], &[("typeScale", "large")][..]] {
            wear(settings_from(pairs));
            let mut canvas = Canvas::new(violet::W, violet::H);
            draw(&mut canvas, &fonts);
            let (ground, ink) = (fp::g().chassis | 0xff00_0000, fp::g().ink_1 | 0xff00_0000);
            let foot = fp::px(parts::title_top(false) + fp::t().readout_md.line + fp::t().readout_md.size);
            let rows = |from: i32, to: i32| (from..to).flat_map(|y| (0..violet::W as i32).map(move |x| (x, y)));
            assert!(rows(0, foot).any(|(x, y)| canvas.get(x, y) == ink), "the title is printed");
            let mark = fp::px(fp::tokens::device::HANDSET.height - fp::tokens::device::HANDSET.safe_bottom);
            assert!(rows(foot, mark).all(|(x, y)| canvas.get(x, y) == ground), "nothing under the title");
        }
        wear(settings_from(&[]));
    }
}
