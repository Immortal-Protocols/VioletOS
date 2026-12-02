//! Round 12 defines the Home icon and the title screen for Health.
use violet::{
    faceplate::{self as fp, Typography},
    Screen,
};

fn main() {
    let mut screen = Screen::open().expect("display");
    let input = violet::events().expect("input");
    let mut canvas = screen.canvas();
    canvas.fill(canvas.bounds(), fp::g().chassis);
    Typography::load().label(
        &mut canvas,
        fp::t().readout_md,
        "Health",
        24.,
        56.,
        fp::g().ink_1,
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
