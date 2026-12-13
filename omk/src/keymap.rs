//! This module defines the keymap structure and the `CustomKey` trait for handling custom key behaviors.
//! It provides the foundation for defining and managing keyboard layers and key actions.

use crate::{
    Keyboard, OmkKeyboard,
    primitive::{IndexByValue, progmem::ProgmemRef},
    usb::{
        add_consumer_code, clear_consumer_code,
        events::{add_code, remove_code},
    },
};

/// A trait for defining custom key behaviors.
///
/// This trait allows implementing custom actions for keys when they are pressed or released.
pub trait CustomKey<User: Keyboard>: Send + Sync {
    /// Called when the key is pressed. By default, it delegates to `on_pressed`.
    #[inline(always)]
    fn complete_on_pressed(&self, keyboard: &mut OmkKeyboard<User>, _row: u8, _column: u8) {
        self.on_pressed(keyboard);
    }

    /// Defines the action to perform when the key is pressed.
    fn on_pressed(&self, _keyboard: &mut OmkKeyboard<User>) {}

    /// Called when the key is released. By default, it delegates to `on_released`.
    #[inline(always)]
    fn complete_on_released(
        &self,
        keyboard: &mut OmkKeyboard<User>,
        _row: u8,
        _column: u8,
        _key_actual_layer: u8,
    ) {
        self.on_released(keyboard);
    }

    /// Defines the action to perform when the key is released.
    fn on_released(&self, _keyboard: &mut OmkKeyboard<User>) {}
}

/// Represents a basic key with a predefined keycode.
pub struct Key(pub u8);

impl<User: Keyboard> CustomKey<User> for Key {
    /// Adds the keycode to the USB report when the key is pressed.
    fn on_pressed(&self, _keyboard: &mut OmkKeyboard<User>) {
        add_code(self.0);
    }

    /// Removes the keycode from the USB report when the key is released.
    fn on_released(&self, _keyboard: &mut OmkKeyboard<User>) {
        remove_code(self.0);
    }
}

/// Represents a consumer key with a predefined keycode.
pub struct ConsumerKey(pub u16);

impl<User: Keyboard> CustomKey<User> for ConsumerKey {
    /// Adds the keycode to the USB report when the key is pressed.
    fn on_pressed(&self, _keyboard: &mut OmkKeyboard<User>) {
        add_consumer_code(self.0);
    }

    /// Removes the keycode from the USB report when the key is released.
    fn on_released(&self, _keyboard: &mut OmkKeyboard<User>) {
        clear_consumer_code();
    }
}

/// A row of a layer: both hands side by side, left hand first.
pub type Row<User> = [&'static dyn CustomKey<User>; <User as Keyboard>::MATRIX_COLUMNS];

/// A layer of the keymap
pub type Layer<User> = [Row<User>; <User as Keyboard>::MATRIX_ROWS];

/// Represents the entire keymap, consisting of multiple layers.
#[repr(transparent)]
pub struct Keymap<User: Keyboard> {
    layers: [Layer<User>; <User as Keyboard>::LAYER_COUNT],
}

impl<User: Keyboard> Keymap<User> {
    /// Build a keymap from its layers.
    pub const fn new(layers: [Layer<User>; <User as Keyboard>::LAYER_COUNT]) -> Self {
        Self { layers }
    }
}

impl<User: Keyboard> IndexByValue<usize> for ProgmemRef<Keymap<User>> {
    type Data = ProgmemRef<Layer<User>>;

    #[inline(always)]
    fn at(&self, index: usize) -> Self::Data {
        debug_assert!(index < User::LAYER_COUNT);
        // `Keymap` is `repr(transparent)` over its layers array, so this
        // pointer cast addresses the same layout.
        let ptr = self
            .as_ptr()
            .address()
            .cast::<Layer<User>>()
            .wrapping_add(index);
        unsafe { ProgmemRef::new(ptr) }
    }
}
