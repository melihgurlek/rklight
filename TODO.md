# rklight to-do

## Bugs from the first hands-on test (2026-12-03)

- [x] Keyboard preview overflows its card and isn't centred: the RK65 is 16 key units wide, the code assumed 15
- [x] "Restore original lighting" overlaps the "Save current as…" field: replaced by an "Original" chip at the start of the profile row
- [x] Effect tiles show the current colour, which says nothing about the effect: show its name, or that it's unnamed
- [ ] Colour changes look broken on effects that use their own colours (13, 42): the keyboard stores the colour but the effect ignores it. The app should say so instead of previewing a colour the keyboard won't show. (Interim: a tooltip on "Colour" explains it; the real fix needs the catalogue below)

## Effect catalogue

- [ ] Step through all 46 effects once on the real keyboard and record for each: a name, whether it follows the colour setting, whether speed does anything
    - [x] `rklight catalogue` built: sets green, steps effects 0 to 45, asks name, "is it green?" and what it looks like; saves after each effect, resumable with `--from N`, restores your lighting at the end
    - [x] In-app walkthrough too ("Identify them →" under the effect name): Yes/No for green, look chips, optional name, Back/Next/Stop. The terminal version felt engineer-made
    - [ ] Melih runs it on the keyboard (planned 2026-12-04)
- [ ] Preview: once the catalogue exists, play a 2–3 s approximation of the effect's kind when landing on it, rainbow for own-colour effects; or shrink it if the effects turn out too samey
- [ ] Ship that catalogue as built-in defaults (user names still override), so tiles, the preview and the colour section can tell the truth
- [ ] Add the catalogue to the README for other RK65 owners

## Next

- [x] Desktop entry and icon so rklight shows up in the KDE launcher; `make install` for the binary and udev rule
- [x] Document binding profiles to KDE shortcuts (`rklight profile apply NAME`)
- [ ] GitHub Actions: Linux release binary on each tag
- [ ] Windows build and test
- [ ] Research: capture RK's Windows app (Wireshark + USBPcap) for a command that sets colours without writing flash; only then consider custom animated effects

## Done

- [x] Empty space at the bottom of the window: gaps now spread the spare height, window fits its content on first open

- [x] v1: VIA protocol layer with command allowlist, no-op skipping, no save writes; CLI; first-run backup
- [x] Filmstrip UI redesign (PR #1)
- [x] Background replug watcher, no idle redraws
- [x] Public repo, README, protocol notes, MIT license
