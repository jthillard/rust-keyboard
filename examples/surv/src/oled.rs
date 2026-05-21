use keyboard_macros::include_image;
use omk::{graphics::OmkImage, is_master};

use crate::Kb;

static FERRIS: OmkImage<32, 17, 68> = include_image!("examples/images/ferris.png");
static RUST: OmkImage<32, 32, 128> = include_image!("examples/images/rust.png");

pub fn init_oled(kb: &Kb) {
    if is_master() {
        Kb::draw_image(RUST, 0, 21);
    } else {
        Kb::draw_image(FERRIS, 0, 0);
        Kb::draw_image(RUST, 0, 21);
    }
}

pub fn oled_task(kb: &Kb) {
    let user = &kb.user;

    if is_master() {
        Kb::draw_text(if kb.layer == 0 { "BASE" } else { "NAVI" }.chars(), 0, 0);
    } else {
    }
    Kb::draw_u8(user.rotary_state as u8, 0, 100);
}
