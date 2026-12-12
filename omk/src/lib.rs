#![no_std]
#![feature(
    asm_experimental_arch,
    sync_unsafe_cell,
    associated_type_defaults,
    const_trait_impl,
    const_convert,
    likely_unlikely,
    const_default,
    const_destruct,
    const_array,
    const_try,
    derive_const,
    min_generic_const_args
)]
#![allow(incomplete_features)]
// We are on only one proc, with one thread, so there is no need to worry about static mut ref
#![allow(static_mut_refs)]
#![warn(clippy::nursery, clippy::pedantic)]
// Theses lints from clippy pedantic are too restrictive or pointless in this project.
// Some of these could be fixed if possible, especially for the documentation.
#![allow(
    clippy::inline_always,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::missing_panics_doc,
    clippy::missing_errors_doc,
    clippy::struct_excessive_bools
)]

// Lets the `#[key]`/`#[keymap]` macros refer to `omk::...` even inside `omk`.
extern crate self as omk;

use avr_base::{
    pins::Pin,
    register::{USBCON, USBE},
};
use avr_delay::{delay_ms, delay_us};
use core::{
    arch::asm,
    cell::SyncUnsafeCell,
    marker::PhantomData,
    ops::{BitAnd, BitOrAssign, ShlAssign, ShrAssign},
    panic::PanicInfo,
};
mod limited_storage;
#[cfg(feature = "oled")]
use crate::timer::timer_read;
use crate::{
    init::disable_watchdog,
    interrupts::InterruptsHandler,
    keymap::{CustomKey, Key, Keymap},
    keys::{KC_0, KC_1, KC_A, L_SHFT},
    limited_storage::LimitedStorage,
    primitive::{Array2D, BinPackedArray, IndexByValue, progmem::ProgmemRef},
    rotary_encoder::RotaryEncoder,
    serial::shared_memory::{MasterSharedMemory, SlaveSharedMemory},
    timer::timer_init,
    usb::{events::hid_task, get_mouse_delta, set_mouse_delta},
};
pub use limited_storage::Oom;
use lufa_rs::{USB_Init, USB_USBTask};

pub use keyboard_macros::{
    eeprom, entry, image_dimension, include_animation, include_font_plate, include_image, key,
    keymap, progmem,
};

pub mod atomic;
#[cfg(feature = "oled")]
pub mod graphics;
pub mod i2c;
pub mod init;
pub mod keymap;
pub mod keys;
pub mod matrix;
pub mod primitive;
pub use primitive::{eeprom, progmem};
pub mod interrupts;
pub mod rotary_encoder;
pub mod serial;
pub mod timer;
pub mod usb;

#[cfg(feature = "oled")]
const FPS: usize = 30;
#[cfg(feature = "oled")]
const FPS_DELTA_MS: usize = 1000 / FPS;

pub trait Keyboard:
    Sized + const Default + 'static + PrivateConfig + InterruptsHandler<Self>
{
    type const LAYER_COUNT: usize;

    /// Number of rows of the whole keymap: both hands side by side.
    type const MATRIX_ROWS: usize;
    /// Number of columns of the whole keymap: both hands side by side.
    type const MATRIX_COLUMNS: usize;
    /// Smallest type containing at least `COLUMNS_PER_HAND` bits
    type MatrixRowType: PartialEq
        + BitAnd<Output = Self::MatrixRowType>
        + BitOrAssign
        + ShlAssign<u8>
        + ShrAssign<u8>
        + Copy
        + const From<u8> = u8;

    const ROW_PINS: [Pin; Self::MATRIX_ROWS];
    const COL_PINS: [Pin; Self::COLUMNS_PER_HAND];
    const LEFT_ENCODER_PIN1: Pin;
    const LEFT_ENCODER_PIN2: Pin;
    const RIGHT_ENCODER_PIN1: Pin;
    const RIGHT_ENCODER_PIN2: Pin;
    const ROTARY_ENCODER_PIN1: Pin = if is_left() {
        Self::LEFT_ENCODER_PIN1
    } else {
        Self::RIGHT_ENCODER_PIN1
    };
    const ROTARY_ENCODER_PIN2: Pin = if is_left() {
        Self::LEFT_ENCODER_PIN2
    } else {
        Self::RIGHT_ENCODER_PIN2
    };
    const ROTARY_ENCODER_RESOLUTION: i8 = 1;

    const RED_LED_PIN: Pin;
    const SOFT_SERIAL_PIN: Pin;

    const FONT_DIM: (u8, u8, usize);
    type const CHAR_WIDTH: u8;
    type const CHAR_HEIGHT: u8;
    const USER_FONTPLATE: progmem::ProgmemRef<[u8; Self::FONT_SIZE]>;

    const CHAR_PER_ROWS: u8 = Self::FONT_WIDTH / Self::CHAR_WIDTH;

    /// This **MUST** be in progmem !
    const KEYMAP: progmem::ProgmemRef<Keymap<Self>>;

    const MATRIX_ROW_SHIFTER: Self::MatrixRowType = if is_left() {
        1
    } else {
        1 << (Self::COLUMNS_PER_HAND - 1)
    }
    .into();

    const THIS_HAND_OFFSET: usize = if is_right() { Self::MATRIX_ROWS } else { 0 };
    const OTHER_HAND_OFFSET: usize = Self::MATRIX_ROWS - Self::THIS_HAND_OFFSET;

    const MOUSE_BASE_SPEED: u8 = 1;
    const MOUSE_MAX_SPEED: u8 = 12;
    const MOUSE_ACCELERATION: u16 = 10;

    const FONTPLATE: Array2D<
        { Self::FONT_WIDTH },
        { Self::FONT_HEIGHT },
        u16,
        ProgmemRef<BinPackedArray<{ Self::FONT_SIZE }>>,
    > = Array2D::<_, _, _, ProgmemRef<_>>::from_existing(unsafe { Self::USER_FONTPLATE.cast() });

    fn rotary_encoder_handler(_keyboard: &mut OmkKeyboard<Self>, _rotation: (i8, i8)) {}

    /// Called when the state of a key changes.
    ///
    /// `column` and `row` are global keymap coordinates — converted from the
    /// physical matrix coordinates once, right after scanning: `row` in
    /// `0..MATRIX_ROWS`, `column` in `0..MATRIX_COLUMNS`, left hand first.
    fn key_changed(_keyboard: &mut OmkKeyboard<Self>, _column: u8, _row: u8, _pressed: bool) {}

    #[cfg(feature = "oled")]
    fn oled_task(_keyboard: &mut OmkKeyboard<Self>) {}

    /// A Holder for all suplementary data that you want accessible from the interrupts handlers.
    /// You need to implement Default on it for initialisation.
    type InterruptAccessibleMemory: const Default = ();
}

pub trait PrivateConfig {
    /// Number of physical matrix columns handled by one hand:
    /// `MATRIX_COLUMNS / 2`.
    type const COLUMNS_PER_HAND: usize;
    /// Number of rows of the physical scanning matrix, both hands:
    /// `MATRIX_ROWS * 2`.
    type const MATRIX_SCAN_ROWS: usize;
    type const MATRIX_KEYS_COUNT: usize;
    type const FONT_SIZE: usize;
    type const FONT_WIDTH: u8;
    type const FONT_HEIGHT: u8;
}

pub type PressHandler<User> =
    fn(key: &dyn CustomKey<User>, row: u8, column: u8, keyborad: &mut OmkKeyboard<User>);
pub type UnPressHandler<User> =
    fn(key: &dyn CustomKey<User>, row: u8, column: u8, layer: u8, keyboard: &mut OmkKeyboard<User>);

pub struct OmkKeyboard<User: Keyboard + PrivateConfig> {
    user: User,

    raw_matrix: [User::MatrixRowType; User::MATRIX_ROWS],
    previous_matrix: [User::MatrixRowType; User::MATRIX_SCAN_ROWS],
    current_matrix: [User::MatrixRowType; User::MATRIX_SCAN_ROWS],

    layer: u8,
    keys_actual_layer: [i8; User::MATRIX_KEYS_COUNT],
    mouse_state: OmkMouse<User>,

    #[cfg(feature = "oled")]
    last_oled_rendering: u32,

    next_press_handler_override: Option<(PressHandler<User>, u8)>,
    release_handler_overrides: LimitedStorage<10, (UnPressHandler<User>, u8)>,
}

pub struct OmkMouse<User> {
    up: bool,
    down: bool,
    left: bool,
    right: bool,
    buttons_held_duration: u16,
    current_speed: u8,
    _phantom: PhantomData<User>,
}

const impl<User: Keyboard> Default for OmkMouse<User> {
    fn default() -> Self {
        Self {
            up: false,
            down: false,
            left: false,
            right: false,
            buttons_held_duration: 0,
            current_speed: User::MOUSE_BASE_SPEED,
            _phantom: PhantomData,
        }
    }
}

pub struct OmkShared<User: Keyboard> {
    master_memory: MasterSharedMemory<User>,
    slave_memory: SlaveSharedMemory<User>,
    rotary_encoder: RotaryEncoder<User>,
    _user: User::InterruptAccessibleMemory,
}

pub struct OmkMetaHolder<User: Keyboard> {
    pub keyboard: SyncUnsafeCell<OmkKeyboard<User>>,
    shared: SyncUnsafeCell<OmkShared<User>>,
}

unsafe impl<User: Keyboard> Sync for OmkShared<User> {}
impl<User: Keyboard> OmkMetaHolder<User> {
    /// # Safety
    /// Should only be called as part of the `keyboard_macro::entry`, not manually
    #[must_use]
    pub const unsafe fn new() -> Self {
        Self {
            keyboard: SyncUnsafeCell::new(OmkKeyboard {
                user: User::default(),
                raw_matrix: [0.into(); _],
                previous_matrix: [0.into(); _],
                current_matrix: [0.into(); _],
                layer: 0,
                keys_actual_layer: [0; _],
                mouse_state: OmkMouse::default(),
                #[cfg(feature = "oled")]
                last_oled_rendering: 0,
                next_press_handler_override: None,
                release_handler_overrides: LimitedStorage::new(),
            }),
            shared: SyncUnsafeCell::new(OmkShared {
                master_memory: MasterSharedMemory::new(),
                slave_memory: SlaveSharedMemory::new(),
                rotary_encoder: RotaryEncoder::new(),
                _user: User::InterruptAccessibleMemory::default(),
            }),
        }
    }
}

impl<User: Keyboard> OmkKeyboard<User> {
    #[inline(always)]
    pub fn panic_handler(info: &PanicInfo) -> ! {
        User::RED_LED_PIN.gpio_set_pin_output();
        User::RED_LED_PIN.gpio_write_pin_low();
        #[cfg(feature = "oled")]
        {
            let _ = Self::oled_on();
            Self::clear();
            Self::draw_text("/!\\ PANIC".chars(), 0, 0);

            if let Some(location) = info.location() {
                let line = location.line();
                Self::draw_text("line:".chars(), 0, User::CHAR_HEIGHT * 4);
                Self::draw_u16(line as u16, 0, User::CHAR_HEIGHT * 5);

                let column = location.column();
                Self::draw_text("col:".chars(), 0, User::CHAR_HEIGHT * 6);
                Self::draw_u16(column as u16, 0, User::CHAR_HEIGHT * 7);
            }

            let _ = Self::render(true);
        }
        loop {
            delay_us::<100_000>();
            User::RED_LED_PIN.gpio_write_pin_high();
            delay_us::<40000>();
            User::RED_LED_PIN.gpio_write_pin_low();
        }
    }
    pub fn init(&mut self) {
        avr_base::pins::B0.gpio_set_pin_output();
        avr_base::pins::B0.gpio_write_pin_high();
        User::RED_LED_PIN.gpio_set_pin_output();
        User::RED_LED_PIN.gpio_write_pin_high();
        disable_watchdog();
        timer_init();
        #[cfg(feature = "oled")]
        let _ = Self::init_graphics();
        Self::serial_init();
        RotaryEncoder::<User>::init();
        self.matrix_init();

        if is_master() {
            unsafe {
                USB_Init();
            }
        } else {
            // Needed for the code to works directly after flash, but seems to crash LUFA, which already resolve the problem on flash
            USBCON.write(USBCON & !USBE);
        }

        // Enable interrupts
        unsafe { asm!("sei") };
    }
    #[cfg_attr(not(feature = "oled"), allow(unused_assignments))]
    pub fn task(&mut self) {
        let rotary = RotaryEncoder::<User>::task(self);
        let mut changed = rotary.0 != 0 || rotary.1 != 0;
        if changed {
            User::rotary_encoder_handler(self, rotary);
        }
        changed |= self.matrix_task();
        self.mouse_task();

        #[cfg(feature = "oled")]
        {
            let current_time = timer_read();
            if current_time.wrapping_sub(self.last_oled_rendering) > FPS_DELTA_MS as u32 {
                User::oled_task(self);
                let _ = Self::render(changed);
                self.last_oled_rendering = current_time;
            }
        }

        self.usb_task();
    }

    pub fn usb_task(&mut self) {
        if is_master() {
            hid_task();
            unsafe {
                USB_USBTask();
            }
        }
    }
    pub fn mouse_task(&mut self) {
        if self.mouse_state.up
            || self.mouse_state.down
            || self.mouse_state.left
            || self.mouse_state.right
        {
            let (mut x, mut y) = get_mouse_delta();
            self.mouse_state.buttons_held_duration =
                self.mouse_state.buttons_held_duration.saturating_add(1);

            let accel = u32::from(self.mouse_state.buttons_held_duration)
                .saturating_mul(u32::from(User::MOUSE_ACCELERATION))
                / 3000;
            let new_speed = u32::from(User::MOUSE_BASE_SPEED).saturating_add(accel);
            let max_speed = u32::from(User::MOUSE_MAX_SPEED);

            self.mouse_state.current_speed = if new_speed >= max_speed {
                User::MOUSE_MAX_SPEED
            } else {
                new_speed as u8
            };

            if self.mouse_state.up {
                y -= self.mouse_state.current_speed.cast_signed();
            }
            if self.mouse_state.down {
                y += self.mouse_state.current_speed.cast_signed();
            }
            if self.mouse_state.left {
                x -= self.mouse_state.current_speed.cast_signed();
            }
            if self.mouse_state.right {
                x += self.mouse_state.current_speed.cast_signed();
            }
            set_mouse_delta(x, y);
        } else {
            self.mouse_state.buttons_held_duration = 0;
            self.mouse_state.current_speed = User::MOUSE_BASE_SPEED;
        }
    }

    pub const fn layer(&self) -> u8 {
        self.layer
    }
    pub const fn user(&self) -> &User {
        &self.user
    }
    pub const fn user_mut(&mut self) -> &mut User {
        &mut self.user
    }
    pub const fn get_layer_up(&mut self, count: u8) -> u8 {
        self.layer - count
    }
    pub const fn get_layer_down(&mut self, count: u8) -> u8 {
        self.layer + count
    }
    pub const fn layer_up(&mut self, count: u8) {
        self.layer += count;
    }

    pub const fn layer_down(&mut self, count: u8) {
        self.layer -= count;
    }
    /// Fetch the key at `layer`, `row`, `column`.
    ///
    /// Coordinates are global keymap coordinates: `row` in `0..MATRIX_ROWS`,
    /// `column` in `0..MATRIX_COLUMNS` (left hand first). The lookup indexes
    /// the keymap directly, with no arithmetic.
    pub fn get_key(&self, layer: u8, row: u8, column: u8) -> &'static dyn CustomKey<User> {
        User::KEYMAP
            .at(layer as usize)
            .at(row as usize)
            .at(column as usize)
            .read()
    }

    /// `row` and `column` are global keymap coordinates (see [`Self::get_key`]).
    pub fn key_pressed(&mut self, column: u8, row: u8) {
        self.keys_actual_layer[row as usize * User::MATRIX_COLUMNS + column as usize] =
            self.layer.cast_signed();

        let key = self.get_key(self.layer, row, column);
        match self.next_press_handler_override.take() {
            None => key.complete_on_pressed(self, row, column),
            Some((fun, i)) => {
                // Encode handler slot as a negative sentinel: slot 0 -> -1, etc.
                // This avoids colliding with valid layer indices (>= 0).
                self.keys_actual_layer[row as usize * User::MATRIX_COLUMNS + column as usize] =
                    -(i.cast_signed() + 1);
                unsafe {
                    self.release_handler_overrides.access(i).1 = self.layer;
                }
                fun(key, row, column, self);
            }
        }
    }

    /// `row` and `column` are global keymap coordinates (see [`Self::get_key`]).
    pub fn key_released(&mut self, column: u8, row: u8) {
        let key_actual_layer =
            self.keys_actual_layer[row as usize * User::MATRIX_COLUMNS + column as usize];
        if key_actual_layer >= 0 {
            self.get_key(key_actual_layer.cast_unsigned(), row, column)
                .complete_on_released(self, row, column, key_actual_layer.cast_unsigned());
        } else {
            let slot = ((-key_actual_layer).cast_unsigned() - 1) as u8;
            let (fun, layer) = unsafe { self.release_handler_overrides.pop(slot) };
            let key = self.get_key(layer, row, column);
            fun(key, row, column, layer, self);
        }
    }
    /// Try to register a new press / release handler pair, if there is available space for the release.
    /// Erase an eventual previous press handler ovveride.
    pub fn register_custom_handle(
        &mut self,
        press: PressHandler<User>,
        unpress: UnPressHandler<User>,
    ) -> Result<(), Oom> {
        if self.next_press_handler_override.is_some() {
            //return an error
            Err(Oom())
        } else {
            let i: u8 = self.release_handler_overrides.add((unpress, 0))?;
            self.next_press_handler_override = Some((press, i));
            Ok(())
        }
    }

    pub fn send_key_press(&mut self, key: &dyn CustomKey<User>) {
        key.on_pressed(self);
        self.usb_task();
        delay_ms::<5>();
    }
    pub fn send_key_release(&mut self, key: &dyn CustomKey<User>) {
        key.on_released(self);
        self.usb_task();
        delay_ms::<5>();
    }
    pub fn send_key(&mut self, key: &dyn CustomKey<User>) {
        self.send_key_press(key);
        self.send_key_release(key);
    }
    pub fn send_text(&mut self, txt: &str) {
        let mut uppercase = false;
        for c in txt.chars() {
            if c.is_uppercase() && !uppercase {
                self.send_key_press(L_SHFT);
                uppercase = true;
            } else if c.is_lowercase() && uppercase {
                self.send_key_release(L_SHFT);
                uppercase = false;
            }
            let lower = c.to_ascii_lowercase();
            if let Some(key) = match lower {
                'a'..='z' => Some(Key(KC_A.0 + lower as u8 - b'a')),
                '1'..='9' => Some(Key(KC_1.0 + lower as u8 - b'1')),
                '0' => Some(Key(KC_0.0)),
                _ => None,
            } {
                self.send_key(&key);
            }
        }

        if uppercase {
            self.send_key_release(L_SHFT);
        }
    }
}

// Side

/// Return true if `IS_KEYBOARD_RIGHT` env variable is set, false otherwise
#[inline(always)]
#[must_use]
pub const fn side() -> bool {
    match option_env!("IS_KEYBOARD_RIGHT") {
        Some(x) => !x.is_empty(),
        None => false,
    }
}
#[inline(always)]
#[must_use]
pub const fn is_left() -> bool {
    !side()
}
#[inline(always)]
#[must_use]
pub const fn is_right() -> bool {
    side()
}
#[inline(always)]
#[must_use]
pub const fn is_master() -> bool {
    is_left()
}
