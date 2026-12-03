# rklight

Small lighting controller for the Royal Kludge RK65 (USB `342d:e481`), replacing the vendor app.
One Rust binary: a CLI plus a window. Linux first, Windows later.

## Safety

On this keyboard every lighting "set" is written to flash, even without a save. So rklight:

- writes once per action: bars apply 300 ms after you let go, never while dragging
- reads first and skips writes that wouldn't change anything
- only lets protocol version and get/set of lighting values 1 to 4 on channel 3 reach the
  device. EEPROM reset, bootloader jump, keymap writes and RK's channel 0 are refused.
- stores the keyboard's settings the first time it sees them (`rklight restore`)
- never streams or animates

## Linux setup

The keyboard's hidraw node is root-only until you install the udev rule:

```sh
sudo cp packaging/60-rklight.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Build: `cargo build --release` (needs `systemd-devel` / `libudev-dev` and `pkg-config`).

## Use

```sh
rklight                       # window
rklight status
rklight set --effect 1 --hue 170 --sat 255 --brightness 200
rklight profile save Work     # also: apply, delete, list
rklight restore
rklight name-effect 1 Solid
```

Hue runs 0 to 255 around the wheel: 0 red, 85 green, 170 blue. Effects 0 to 45 are RK's own
and unnamed (1 is solid colour), so name them as you find them.

Config: `~/.config/rklight/config.toml`.
