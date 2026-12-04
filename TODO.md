# rklight to-do

## Bugs from the first hands-on test (2026-12-03)

- [x] Keyboard preview overflows its card and isn't centred: the RK65 is 16 key units wide, the code assumed 15
- [x] "Restore original lighting" overlaps the "Save current as…" field: replaced by an "Original" chip at the start of the profile row
- [x] Effect tiles show the current colour, which says nothing about the effect: show its name, or that it's unnamed
- [x] Colour changes look broken on effects that use their own colours (13, 42): the colour section now says when an effect ignores the colour

## Effects

- [x] Effects come from RK's public QMK source (hangshengkeji/qmk_firmware, keyboards/rk/R65): stock QMK effects in QMK's order, so no hand catalogue needed. The walkthrough and `rklight catalogue` are gone
- [x] Preview runs the real effect math (src/effects.rs) on RK's LED table; typing or clicking keys drives the reactive effects
- [x] Melih compared on the keyboard (2026-12-04): E481 uses key positions, not the published chain-grid coordinates; fixed. 45 lights WASD and arrows
- [x] 45 is always green, whatever the colour setting

## Next

- [x] Desktop entry and icon so rklight shows up in the KDE launcher; `make install` for the binary and udev rule
- [x] Document binding profiles to KDE shortcuts (`rklight profile apply NAME`)
- [ ] GitHub Actions: Linux release binary on each tag
- [ ] Windows build and test
- [x] Research: RK's software for a command that sets colours without writing flash. There's none: RK ships no app for the E481, only VIA JSONs, and its web driver speaks plain VIA and doesn't list the E481 (docs/RK-APP-PROTOCOL.md). No capture needed
- [ ] Custom firmware with our own effects: only if the PCB matches the 20240319 revision the community firmware targets, and with a way back to stock

## Done

- [x] Empty space at the bottom of the window: gaps now spread the spare height, window fits its content on first open

- [x] v1: VIA protocol layer with command allowlist, no-op skipping, no save writes; CLI; first-run backup
- [x] Filmstrip UI redesign (PR #1)
- [x] Background replug watcher, no idle redraws
- [x] Public repo, README, protocol notes, MIT license
