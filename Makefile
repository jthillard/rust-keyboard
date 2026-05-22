TARGET_RS := atmega32u4-none

.PHONY: build left right flash both bloat clean build_env_setup

left: build
left: flash

right::
	IS_KEYBOARD_RIGHT=1 make

flash:
	DEVICE=$$(./examples/common/autoflash.sh); \
	avrdude -p m32u4 -c avr109 -P $$DEVICE -U flash:w:./build/rust-keyboard.elf -U eeprom:w:./build/rust-keyboard.elf

both: left
both: right

build:
	cargo build --release -p keyboard-$(USER)
	mkdir -p build
	cp ./target/$(TARGET_RS)/release/keyboard-$(USER).elf build/rust-keyboard.elf
	avr-strip ./build/rust-keyboard.elf

bloat:
	cargo bloat --release -p keyboard-$(USER) $(BLOAT)
	
clean:
	cargo clean
	rm build -rf

build_env_setup:
	sudo pacman -S --needed avr-gcc avr-libc avrdude
	rustup toolchain install nightly
	rustup override set nightly
	rustup component add rust-src --toolchain nightly
