use omk::include_image;
use omk::serial::ERROR_COUNT;
use omk::{Keyboard, PrivateConfig, is_left, progmem};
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
    if is_master() {
        Kb::draw_image(RUST, 0, 0);
    } else {
        Kb::draw_image(FERRIS, 0, 0);
        Kb::draw_text("SURV".chars(), 0, 25);
        Kb::draw_text("SOFLE".chars(), 0, 25 + UserKeyboard::CHAR_HEIGHT);
    }
    Kb::draw_image(GRID, 4, 60);

    // Communication errors
    Kb::draw_text("E:".chars(), 0, 128 - UserKeyboard::CHAR_HEIGHT);

    // Rotary encoders
    Kb::draw_text("R:".chars(), 0, 128 - UserKeyboard::CHAR_HEIGHT * 2);
    rotary_oled_task(0);
}

pub fn oled_task(kb: &mut Kb) {
    let new_layer = kb.layer();
    let user = kb.user_mut();

    if is_master() {
        // Show current layer
        if user.last_layer != new_layer {
            user.last_layer = new_layer;
            Kb::draw_text(
                if new_layer == 0 { "BASE " } else { "NAVIG" }.chars(),
                0,
                36,
            );
        }
    }

    // Communication errors
    if user.last_error_count != unsafe { ERROR_COUNT } {
        Kb::draw_u8(
            unsafe { ERROR_COUNT },
            UserKeyboard::CHAR_WIDTH * 2,
            128 - UserKeyboard::CHAR_HEIGHT,
        );
        user.last_error_count = unsafe { ERROR_COUNT };
    }
}

pub fn rotary_oled_task(state: i8) {
    Kb::clear_char(
        UserKeyboard::CHAR_WIDTH * 3,
        128 - UserKeyboard::CHAR_HEIGHT * 2,
    );
    Kb::clear_char(
        UserKeyboard::CHAR_WIDTH * 4,
        128 - UserKeyboard::CHAR_HEIGHT * 2,
    );
    Kb::draw_u8(
        state as u8,
        UserKeyboard::CHAR_WIDTH * 2,
        128 - UserKeyboard::CHAR_HEIGHT * 2,
    );
}

pub fn draw_key(_keyboard: &mut Kb, mut column: u8, row: u8, pressed: bool) {
    // `column` is a global keymap column (left hand first) and `row` is the
    // row within the hand, so the hand is selected by the column.
    if is_master() {
        if column >= UserKeyboard::COLUMNS_PER_HAND as u8 {
            return;
        }
    } else {
        if column < UserKeyboard::COLUMNS_PER_HAND as u8 {
            return;
        }
        column -= UserKeyboard::COLUMNS_PER_HAND as u8;
        column = 5 - column;
    }

    let mut offset: (i8, u8) = (if is_left() { 5 } else { -2 - 24 }, 61);

    if row == UserKeyboard::MATRIX_ROWS as u8 - 1 {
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
