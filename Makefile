# Installs into ~/.local by default; no root needed except for `make udev`.
PREFIX ?= $(HOME)/.local

.PHONY: build install uninstall udev

build:
	cargo build --release

install: build
	install -Dm755 target/release/rklight $(PREFIX)/bin/rklight
	install -Dm644 packaging/rklight.desktop $(PREFIX)/share/applications/rklight.desktop
	install -Dm644 packaging/rklight.svg $(PREFIX)/share/icons/hicolor/scalable/apps/rklight.svg
	-update-desktop-database $(PREFIX)/share/applications 2>/dev/null
	@echo "Installed. If the keyboard can't be opened, run: make udev"

uninstall:
	rm -f $(PREFIX)/bin/rklight $(PREFIX)/share/applications/rklight.desktop \
	      $(PREFIX)/share/icons/hicolor/scalable/apps/rklight.svg

# Needs root: lets your user open the keyboard's raw HID device.
udev:
	sudo install -Dm644 packaging/60-rklight.rules /etc/udev/rules.d/60-rklight.rules
	sudo udevadm control --reload-rules
	sudo udevadm trigger
