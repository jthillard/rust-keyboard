#![no_std]
#![allow(incomplete_features)]
#![feature(
    abi_avr_interrupt,
    const_default,
    const_trait_impl,
    sync_unsafe_cell,
    stmt_expr_attributes,
    proc_macro_hygiene,
    min_generic_const_args,
    inherent_associated_types
)]
#![warn(clippy::nursery)]
#![no_main]

use avr_base::pins::{B1, B2, B3, B4, B5, B6, C6, D2, D5, D7, E6, F4, F5, F6, F7, Pin};
use omk::{
    Keyboard, OmkKeyboard, entry, image_dimension, include_font_plate, is_left, is_master, keymap,
    keymap::Keymap,
    progmem,
    progmem::ProgmemRef,
    usb::{set_horizontal_wheel_delta, set_vertical_wheel_delta},
};

mod oled;

#[cfg(surv_private)]
mod private;

#[cfg(not(surv_private))]
mod private {
    use omk::keys::DummyKey;

    pub const PRIVK1: &DummyKey = &DummyKey;
}

use crate::private::PRIVK1;

type Kb = OmkKeyboard<UserKeyboard>;

#[entry(UserKeyboard)]
fn main(kb: &mut Kb) {
    oled::init_oled(kb);
    loop {
        kb.task();
    }
}

struct UserKeyboard {
    rotary_state: i8,
    last_layer: u8,
    last_error_count: u8,
}

#[progmem]
static USER_FONTPLATE: [u8; const { UserKeyboard::FONT_DIM.2 }] =
    include_font_plate!("examples/images/fontplate.png");

impl Keyboard for UserKeyboard {
    type const LAYER_COUNT: usize = 2;
    type const MATRIX_ROWS: usize = 5;
    type const MATRIX_COLUMNS: usize = 12;

    const ROW_PINS: [Pin; Self::MATRIX_ROWS] = [C6, D7, E6, B4, B5];
    const COL_PINS: [Pin; Self::COLUMNS_PER_HAND] = [F6, F7, B1, B3, B2, B6];
    const RED_LED_PIN: Pin = D5;
    const SOFT_SERIAL_PIN: Pin = D2;
    const LEFT_ENCODER_PIN1: Pin = F5;
    const LEFT_ENCODER_PIN2: Pin = F4;
    const RIGHT_ENCODER_PIN1: Pin = F4;
    const RIGHT_ENCODER_PIN2: Pin = F5;
    const ROTARY_ENCODER_RESOLUTION: i8 = 4;

    const FONT_DIM: (u8, u8, usize) = image_dimension!("examples/images/fontplate.png");
    type const CHAR_WIDTH: u8 = 6;
    type const CHAR_HEIGHT: u8 = 13;

    const USER_FONTPLATE: ProgmemRef<[u8; Self::FONT_SIZE]> = USER_FONTPLATE;

    const KEYMAP: ProgmemRef<Keymap<Self>> = KEYMAP;

    fn rotary_encoder_handler(keyboard: &mut OmkKeyboard<Self>, rotary: (i8, i8)) {
        if is_left() {
            keyboard.user_mut().rotary_state += rotary.0;
        } else {
            keyboard.user_mut().rotary_state += rotary.1;
        }

        if is_master() {
            // scroll faster in navigation layer
            let multiplier = if keyboard.layer() == 1 { 3 } else { 1 };

            if rotary.1 != 0 {
                set_vertical_wheel_delta(-rotary.1 * multiplier);
            }
            if rotary.0 != 0 {
                set_horizontal_wheel_delta(rotary.0 * multiplier);
            }
        }

        oled::rotary_oled_task(keyboard.user().rotary_state);
    }

    fn key_changed(keyboard: &mut Kb, column: u8, row: u8, pressed: bool) {
        oled::draw_key(keyboard, column, row, pressed);
    }

    fn oled_task(keyboard: &mut OmkKeyboard<Self>) {
        oled::oled_task(keyboard);
    }

    type MatrixRowType = u8;
}

const impl Default for UserKeyboard {
    fn default() -> Self {
        Self {
            rotary_state: 0,
            last_layer: u8::MAX,
            last_error_count: u8::MAX,
        }
    }
}

#[progmem]
static KEYMAP: Keymap<UserKeyboard> = {
    use omk::keys::*;

    #[rustfmt::skip]
    #[keymap(UserKeyboard)]
    [
        [
            [ESCAPE, KC_1  , KC_2  , KC_3  , KC_4  , KC_5  ,                 KC_6  , KC_7  , KC_8  , KC_9  , KC_0  , DELETE],
            [TAB   , KC_Q  , KC_W  , KC_E  , KC_R  , KC_T  ,                 KC_Y  , KC_U  , KC_I  , KC_O  , KC_P  , BCKSPC],
            [L_SHFT, KC_A  , KC_S  , KC_D  , KC_F  , KC_G  ,                 KC_H  , KC_J  , KC_K  , KC_L  , SMICLN, ENTER],
            [L_SHFT, KC_Z  , KC_X  , KC_C  , KC_V  , KC_B  ,                 KC_N  , KC_M  , COMMA , DOT   , SLASH , R_SHFT],
                    [L_GUI , L_ALT , LAYHD1, SPACE , L_CTRL, NO_OP , NO_OP , R_CTRL, SPACE , R_ALT , L_ALT , R_GUI],
        ],
        [
            [KC_F12, KC_F1 , KC_F2 , KC_F3 , KC_F4 , KC_F5 ,                 KC_F6 , KC_F7 , KC_F8 , KC_F9 , KC_F10, KC_F11],
            [TAB   , BRI_UP, HOME  , ARRO_U, END   , PAGEUP,                 PRIVK1, MS_BT1, MS_UP , MS_BT2, RESET , BCKSPC],
            [L_SHFT, BRI_DO, ARRO_L, ARRO_D, ARRO_R, PAGEDW,                 KP_MIN, MS_LFT, MS_DWN, MS_RGT, KP_0  , ENTER],
            [L_SHFT, PLAYPS, VOL_DO, MUTE  , VOL_UP, NO_OP ,                 PREV_T, NEXT_T, MS_BT3, DOT   , SLASH , R_SHFT],
                    [L_GUI , L_ALT , NO_OP , SPACE , L_CTRL, NO_OP , NO_OP , R_CTRL, SPACE , R_ALT , L_ALT , R_GUI],
        ],
    ]
};
