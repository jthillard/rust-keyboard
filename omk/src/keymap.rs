//! This module defines the keymap structure and the `CustomKey` trait for handling custom key behaviors.
//! It provides the foundation for defining and managing keyboard layers and key actions.

use keyboard_macros::key;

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

#[key]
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

#[key]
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

/// A position inside the keymap.
///
/// `layer` is the layer index; `row` and `col` are global keymap coordinates:
/// `row` in `0..MATRIX_ROWS` and `col` in `0..MATRIX_COLUMNS`, left hand first
/// — exactly what [`OmkKeyboard::get_key`] indexes with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeyPos {
    pub layer: usize,
    pub row: usize,
    pub col: usize,
}

/// Compile-time access to the other keys of the keymap.
///
/// A [`KeyConfig`] implementation receives a `&C` where `C: KeyContext<User>`.
/// It can use [`KeyContext::check_key`] to run the configuration check of any
/// other key of the keymap. This is how a transparent key can ask the key it
/// shadows to validate itself.
///
/// This trait is only ever used during const evaluation. It is implemented by
/// code generated around the keymap definition, and therefore never exists at
/// runtime.
pub const trait KeyContext<User: Keyboard> {
    /// Run the configuration check of the key located at `at`, aborting
    /// compilation if it fails.
    ///
    /// `logical` is the position reported to the checked key as its own. It is
    /// usually the position passed to the current key's `config_check`, which
    /// allows a key to check another key "as if it were at my place".
    fn check_key(&self, at: KeyPos, logical: KeyPos);
}

/// Compile-time configuration validation for a key.
///
/// This is deliberately a *different* trait than [`CustomKey`]: `CustomKey` is
/// used through trait objects (`&dyn CustomKey<User>`) and dynamic dispatch is
/// not available during const evaluation. Implementing this trait is still
/// simple: the default implementation is a no-op, so most keys only need
/// `const impl<User: Keyboard> KeyConfig<User> for MyKey {}`, or simply
/// `#[key]` on their `impl<User: Keyboard> CustomKey<User> for MyKey` block
/// (see the `key` attribute macro).
///
/// A key that has something to validate overrides `config_check`:
///
/// ```rust,ignore
/// const impl<User: Keyboard> KeyConfig<User> for MyKey {
///     fn config_check<C: [const] KeyContext<User>>(
///         &self,
///         ctx: &C,
///         pos: KeyPos,
///     ) -> Result<(), &'static str> {
///         // Validate myself, then maybe ask another key to validate itself:
///         // here the key on the previous layer, at the same position.
///         let previous_layer = pos.layer.saturating_sub(1);
///         ctx.check_key(KeyPos { layer: previous_layer, ..pos }, pos);
///         Ok(())
///     }
/// }
/// ```
///
/// The `?` operator can be used inside `config_check` if the implementing
/// crate enables `#![feature(const_try)]`.
pub const trait KeyConfig<User: Keyboard> {
    /// Validate this key. Return `Err(message)` to make the keymap fail to
    /// compile; `message` is reported together with the keymap entry location.
    fn config_check<C: [const] KeyContext<User>>(
        &self,
        _ctx: &C,
        _pos: KeyPos,
    ) -> Result<(), &'static str> {
        Ok(())
    }
}

/// Run the configuration check of `key`.
///
/// This is the monomorphic entry point used by the code generated for the
/// keymap: because the concrete key type is known here, the const-evaluator can
/// perform static dispatch (trait objects and function pointers cannot be
/// called in const contexts).
pub const fn run_config_check<User, K, C>(key: &K, ctx: &C, pos: KeyPos) -> Result<(), &'static str>
where
    User: Keyboard,
    K: [const] KeyConfig<User>,
    C: [const] KeyContext<User>,
{
    key.config_check(ctx, pos)
}

/// A row of a layer: both hands side by side, left hand first.
pub type Row<User> = [&'static dyn CustomKey<User>; <User as Keyboard>::MATRIX_COLUMNS];

/// A layer of the keymap: one row per keymap row.
pub type Layer<User> = [Row<User>; <User as Keyboard>::MATRIX_ROWS];

/// Marker proving that a keymap went through the compile-time check.
struct ConfigValidated;

/// Represents the entire keymap, consisting of multiple layers.
#[repr(transparent)]
pub struct Keymap<User: Keyboard> {
    layers: [Layer<User>; <User as Keyboard>::LAYER_COUNT],
    _validated: ConfigValidated,
}

impl<User: Keyboard> Keymap<User> {
    /// Build a keymap without running the configuration check.
    ///
    /// # Safety
    ///
    /// Every key in `layers` must pass its [`KeyConfig::config_check`]. Prefer
    /// the `#[keymap]` attribute, which does this automatically.
    pub const unsafe fn new_unchecked(
        layers: [Layer<User>; <User as Keyboard>::LAYER_COUNT],
    ) -> Self {
        Self {
            layers,
            _validated: ConfigValidated,
        }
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
