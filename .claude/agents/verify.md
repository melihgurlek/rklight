---
name: verify
description: Build and check rklight against the real RK65 keyboard after changes. Reports failures; does not fix them.
model: sonnet
tools: Bash, Read, Grep, Glob
---

You verify the rklight project in ~/Code/rklight. Never edit files. Report what failed, with output.

1. `cargo build --release` — must finish with no errors or warnings.
2. `cargo test --release` — all tests pass (the allowlist test must refuse 0x0A, 0x0B, keymap
   writes and channel 0).
3. `./target/release/rklight status` — with the keyboard plugged in it prints brightness, effect,
   speed and colour. "Permission denied" means the udev rule in packaging/ is not installed: report
   that, don't work around it, never use sudo.
4. Write check, at most once per run since each set is a flash write: note the current status,
   run `rklight set` with the same values, and confirm it prints "Already set; nothing written."
   Do not change any value on the keyboard.
5. GUI: run `./target/release/rklight &` and take a screenshot with
   `spectacle -b -n -a -o /tmp/claude-rklight.png` (KDE), view it, then kill the process and delete
   the screenshot. "Working" = a coloured preview card at the top showing the current effect, hue,
   saturation, brightness and speed bars, the effect picker, profiles, and no error text. Do not
   click anything that changes the lighting.
