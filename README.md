<h1 align="center">rklight</h1>

<p align="center">
  <b>A tiny, fast lighting controller for the Royal Kludge RK65.</b><br>
  One 6 MB Rust binary with a CLI and a window. No vendor app, no background service.
</p>

<p align="center">
  <img alt="Linux" src="https://img.shields.io/badge/Linux-supported-2ea44f">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-planned-lightgrey">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024-orange">
  <img alt="License" src="https://img.shields.io/badge/license-MIT-blue">
</p>

<p align="center"><img src="docs/screenshot.png" width="440" alt="rklight window: a glowing RK65 preview, an effect filmstrip, colour swatches, hue and saturation bars, brightness and speed"></p>

---

## Why

The RK65 speaks the open QMK/VIA protocol, so you don't need RK's Windows-only software to change
its lighting. rklight sets brightness, effect, speed and colour, keeps named profiles, and gets out
of the way.

**It doesn't need to keep running.** Settings are stored in the keyboard itself, so they survive
closing the app, unplugging and rebooting, even on another computer.

## Features

- Brightness, effect (46 built-in), speed and colour with presets
- Profiles: save the current look as "Work" or "Gaming" and switch in one click
- Name the effects as you discover them (RK doesn't publish their names)
- Backs up your original settings the first time it connects, with one-click restore
- Reconnects on its own when you unplug and replug the keyboard
- About 35 MB of memory with the window open, no CPU while idle, nothing when closed

## Built to protect your keyboard

On this keyboard **every lighting change is a write to flash memory**, which wears out after a
limited number of writes. Most VIA tools assume changes are free. rklight doesn't:

| Guard | What it does |
| --- | --- |
| One write per action | Bars apply 300 ms after you let go, never while you drag |
| No-op skip | Reads the keyboard first and only writes values that actually changed |
| Command allowlist | Only protocol version and get/set of the four lighting values reach the device. EEPROM reset, bootloader jump, keymap writes and RK's private channel are refused in code |
| No streaming | No host-driven animation, ever |
| Never touches firmware | Read-only on everything except lighting |

## Install

### Linux

```sh
make install   # binary, launcher entry and icon into ~/.local (no root)
make udev      # once, asks for sudo: lets your user open the keyboard
```

Then open **rklight** from your app launcher. Building needs Rust plus `systemd-devel` on Fedora
or `libudev-dev` on Debian/Ubuntu, and `pkg-config`.

## Usage

Run `rklight` with no arguments for the window, or use the CLI:

```sh
rklight status                                    # show current lighting
rklight set --effect 1 --hue 170 --sat 255        # solid blue
rklight set --brightness 200 --speed 100
rklight profile save Work                         # also: apply, delete, list
rklight restore                                   # back to how the keyboard came
rklight name-effect 1 Solid
rklight catalogue                                 # step through all 46 effects and record each
```

RK doesn't publish what its effects are. Click **Identify them →** in the window (or run
`rklight catalogue`): the keyboard turns green and steps through every effect, asking for a name, whether it shows green (some effects use their own
colours) and what it looks like. That's about 48 flash writes, once. Your lighting is put back
afterwards.

Profiles work well with KDE shortcuts: in System Settings → Shortcuts → Custom Shortcuts, add a
command such as `rklight profile apply Gaming`.

Hue runs 0 to 255 around the colour wheel: 0 red, 43 yellow, 85 green, 128 cyan, 170 blue,
213 magenta. Saturation 0 is white.

Profiles, effect names and the backup live in `~/.config/rklight/config.toml`.

## Compatibility

Tested on an RK65 that reports USB ID `342d:e481` (Hangsheng / RK-R65), VIA protocol 12.
Other RK boards with VIA support may work with a changed ID, but are untested. If your
`lsusb` shows a different ID, open an issue with the output of `rklight status`.

How the keyboard talks is written up in [docs/PROTOCOL.md](docs/PROTOCOL.md).

## Roadmap

- Windows build
- Custom animated effects (CPU heat, music pulse), but only once a command is found that changes
  colours without writing to flash

## License

MIT. Not affiliated with Royal Kludge.
