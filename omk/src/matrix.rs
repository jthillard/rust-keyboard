//! This module provides functionality for managing the keyboard matrix.
//! It includes methods for initializing, scanning, and processing the matrix state.

use crate::{
    Keyboard, OmkKeyboard,
    atomic::atomic,
    is_left,
    timer::{timer_elapsed, timer_read},
};

use avr_base::pins::{GPIO_INPUT_PIN_DELAY, NO_PIN, Pin};
use avr_delay::{delay_cycles, delay_us};

pub type const MATRIX_IO_DELAY: u64 = 30;

impl<User: Keyboard> OmkKeyboard<User> {
    /// Sets a GPIO pin as output and drives it low atomically.
    ///
    /// This is used to select a row in the keyboard matrix.
    pub fn gpio_atomic_set_pin_output_low(pin: Pin) {
        atomic(|| {
            pin.gpio_set_pin_output();
            pin.gpio_write_pin_low();
        });
    }
    /// Sets a GPIO pin as input with a pull-up resistor atomically.
    ///
    /// This is used to unselect a row in the keyboard matrix.
    ///
    pub fn gpio_atomic_set_pin_input_high(pin: Pin) {
        atomic(|| {
            pin.gpio_set_pin_input_high();
        });
    }
    /// Selects a specific row in the keyboard matrix.
    ///
    /// Returns `true` if the row was successfully selected, or `false` if no row is selected.
    #[must_use]
    pub fn select_row(row: u8) -> bool {
        let pin = User::ROW_PINS[row as usize];
        if pin != NO_PIN {
            Self::gpio_atomic_set_pin_output_low(pin);
            return true;
        }
        false
    }
    /// Unselects a specific row in the keyboard matrix.
    ///
    /// Returns `true` if the row was successfully unselected, or `false` if no row is selected.
    #[must_use]
    pub fn unselect_row(row: u8) -> bool {
        let pin = User::ROW_PINS[row as usize];
        if pin != NO_PIN {
            Self::gpio_atomic_set_pin_input_high(pin);
            return true;
        }
        false
    }

    /// Reads the state of a specific column pin in the keyboard matrix.
    ///
    /// Returns `true` if the pin is high, or `false` if the pin is low.
    #[must_use]
    pub fn read_matrix_pin(pin: Pin) -> bool {
        if pin == NO_PIN {
            true
        } else {
            pin.gpio_read_pin()
        }
    }

    /// Reads the columns of a specific row in the keyboard matrix and updates the matrix state.
    fn matrix_read_cols_on_row(current_matrix: &mut [User::MatrixRowType], current_row: u8) {
        // Start with a clear matrix row
        let mut current_row_value = 0.into();

        if !Self::select_row(current_row) {
            // Select row
            return; // skip NO_PIN row
        }

        delay_cycles::<{ GPIO_INPUT_PIN_DELAY }>();

        // For each col...
        let mut row_shifter = User::MATRIX_ROW_SHIFTER;
        for col_index in 0..User::COLUMNS_PER_HAND {
            let pin_state = Self::read_matrix_pin(User::COL_PINS[col_index]);

            // Populate the matrix row with the state of the col pin
            current_row_value |= if pin_state { 0.into() } else { row_shifter };
            if is_left() {
                row_shifter <<= 1;
            } else {
                row_shifter >>= 1;
            }
        }

        // Unselect row
        let _ = Self::unselect_row(current_row);
        delay_us::<{ MATRIX_IO_DELAY }>();

        // Update the matrix
        current_matrix[current_row as usize] = current_row_value;
    }

    /// Initializes the keyboard matrix by setting all rows and columns to their default states.
    pub fn matrix_init(&self) {
        for row in 0..User::MATRIX_ROWS {
            let _ = Self::unselect_row(row as u8);
        }
        for col in 0..User::COLUMNS_PER_HAND {
            Self::gpio_atomic_set_pin_input_high(User::COL_PINS[col]);
        }
    }

    /// Scans the keyboard matrix for changes and updates its state.
    ///
    /// Returns `true` if the matrix state has changed, or `false` otherwise.
    pub fn matrix_scan(&mut self) -> bool {
        let mut new_matrix = [0.into(); User::MATRIX_ROWS];
        for row in 0..User::MATRIX_ROWS {
            Self::matrix_read_cols_on_row(&mut new_matrix, row as u8);
        }

        let changed = if self.raw_matrix == new_matrix {
            false
        } else {
            self.raw_matrix = new_matrix;
            true
        };

        self.debounce(changed)
    }

    /// Handles the matrix task, including scanning and processing key events.
    ///
    /// Returns `true` if any key events were detected, or `false` otherwise.
    pub fn matrix_task(&mut self) -> bool {
        let our_matrix_changed = self.matrix_scan();
        self.serial_task();
        self.key_task(our_matrix_changed)
    }

    /// Processes key events based on the current and previous matrix states.
    pub fn key_task(&mut self, our_matrix_changed: bool) -> bool {
        let changed = our_matrix_changed
            || unsafe {
                self.previous_matrix
                    [User::OTHER_HAND_OFFSET..(User::OTHER_HAND_OFFSET + User::MATRIX_ROWS)]
                    .as_mut_array::<{ User::MATRIX_ROWS }>()
                    .unwrap_unchecked()
                    != self.current_matrix
                        [User::OTHER_HAND_OFFSET..(User::OTHER_HAND_OFFSET + User::MATRIX_ROWS)]
                        .as_mut_array()
                        .unwrap_unchecked()
            };
        if changed {
            for row in 0..(User::MATRIX_ROWS * 2) as u8 {
                if self.previous_matrix[row as usize] != self.current_matrix[row as usize] {
                    for column in 0..User::COLUMNS_PER_HAND as u8 {
                        let mut column_mask: User::MatrixRowType = 1.into();
                        column_mask <<= column;
                        let current_press = self.current_matrix[row as usize] & column_mask;
                        if self.previous_matrix[row as usize] & column_mask != current_press {
                            // Convert the physical matrix position into global
                            // keymap coordinates once, right after scanning:
                            // everything downstream works with those.
                            let keymap_row = row % (User::MATRIX_ROWS as u8);
                            let keymap_column = column
                                + if row >= User::MATRIX_ROWS as u8 {
                                    User::COLUMNS_PER_HAND as u8
                                } else {
                                    0
                                };
                            if current_press == 0.into() {
                                User::key_changed(self, keymap_column, keymap_row, false);
                                self.key_released(keymap_column, keymap_row);
                            } else {
                                User::key_changed(self, keymap_column, keymap_row, true);
                                self.key_pressed(keymap_column, keymap_row);
                            }
                        }
                    }
                }
            }
            self.previous_matrix = self.current_matrix;
        }
        changed
    }
}

static mut DEBOUNCING: bool = false;
static mut DEBOUNCING_TIME: u32 = 0;

pub const DEBOUNCE: u32 = 5;

impl<User: Keyboard> OmkKeyboard<User> {
    /// Debounces the matrix state to filter out noise and ensure stable key detection.
    fn debounce(&mut self, changed: bool) -> bool {
        let self_matrix = unsafe {
            self.current_matrix[User::THIS_HAND_OFFSET..User::THIS_HAND_OFFSET + User::MATRIX_ROWS]
                .as_mut_array()
                .unwrap_unchecked()
        };

        let mut cooked_changed = false;

        if changed {
            unsafe { DEBOUNCING = true };
            unsafe { DEBOUNCING_TIME = timer_read() };
        } else if unsafe { DEBOUNCING } && unsafe { timer_elapsed(DEBOUNCING_TIME) } >= DEBOUNCE {
            if *self_matrix != self.raw_matrix {
                *self_matrix = self.raw_matrix;
                cooked_changed = true;
            }
            unsafe { DEBOUNCING = false };
        }

        cooked_changed
    }
}
