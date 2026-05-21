use keyboard_macros::{include_image, progmem};
use omk::{PrivateConfig, is_left, progmem};
use omk::{graphics::OmkImage, is_master};

use crate::{Kb, UserKeyboard};

#[progmem]
static FERRIS: OmkImage<32, 17, 68> = include_image!("examples/images/ferris.png");
#[progmem]
static RUST: OmkImage<32, 32, 128> = include_image!("examples/images/rust.png");
#[progmem]
static GRID: OmkImage<24, 17, 51> = const {
    if is_left() {
        include_image!("examples/images/grid.png")
    } else {
        include_image!("examples/images/grid_right.png")
    }
};

pub fn init_oled(_kb: &Kb) {
    if !is_master() {
        Kb::draw_image(FERRIS, 0, 0);
        Kb::draw_image(RUST, 0, 25);
    }
    Kb::draw_image(GRID, 4, 70);
}

pub fn oled_task(kb: &mut Kb) {
    let user = &mut kb.user;

    if is_master() {
        // Show current layer
        if user.last_layer != kb.layer {
            user.last_layer = kb.layer;
            Kb::draw_text(if kb.layer == 0 { "BASE " } else { "NAVIG" }.chars(), 0, 0);
        }
    }
    Kb::draw_u8(user.rotary_state as u8, 0, 100);
}

pub fn draw_key(_keyboard: &mut Kb, mut column: u8, mut row: u8, pressed: bool) {
    if is_master() {
        if row >= UserKeyboard::ROWS_PER_HAND as u8 {
            return;
        }
    } else {
        if row < UserKeyboard::ROWS_PER_HAND as u8 {
            return;
        }
        row -= UserKeyboard::ROWS_PER_HAND as u8;
        column = 5 - column;
    }

    let mut offset: (i8, u8) = if is_left() { (5, 71) } else { (-2 - 24, 71) };

    if row == UserKeyboard::ROWS_PER_HAND as u8 - 1 {
        offset.0 += 6;
        if column == 4 {
            offset.1 += 1;
        } else if column == 5 {
            offset.0 -= 1;
            offset.1 -= 4;
        }
    } else {
        if column < 2 {
            offset.1 += 2;
        }
    }

    for i in 0..2 {
        for j in 0..2 {
            Kb::write_pixel(
                ((column * 3 + i) as i8 + offset.0).unsigned_abs(),
                row * 3 + j + offset.1,
                pressed,
            );
        }
    }
}
