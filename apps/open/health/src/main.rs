//! Round 12 defines the Home icon and the title screen for Health.
use violet::{
    faceplate::{self as fp, palette, tokens::text, Typography},
    Screen,
};

fn main() {
    let mut screen = Screen::open().expect("display");
    let input = violet::events().expect("input");
    let mut canvas = screen.canvas();
    canvas.fill(canvas.bounds(), palette::CHASSIS);
    Typography::load().label(
        &mut canvas,
        text::READOUT_MD,
        "Health",
        24.,
        56.,
        palette::INK_1,
    );
    fp::home_indicator(&mut canvas);
    screen.show_all(&canvas);
    println!("health: ready");
    for event in input {
        if event.focus_gained() {
            screen.show_all(&canvas);
        }
    }
}
