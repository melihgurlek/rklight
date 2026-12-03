# rklight to-do

## Bugs from the first hands-on test (2026-12-03)

- [x] Keyboard preview overflows its card and isn't centred: the RK65 is 16 key units wide, the code assumed 15
- [x] "Restore original lighting" overlaps the "Save current as…" field: replaced by an "Original" chip at the start of the profile row
- [x] Effect tiles show the current colour, which says nothing about the effect: show its name, or that it's unnamed
- [ ] Colour changes look broken on effects that use their own colours (13, 42): the keyboard stores the colour but the effect ignores it. The app should say so instead of previewing a colour the keyboard won't show. (Interim: a tooltip on "Colour" explains it; the real fix needs the catalogue below)

## Effect catalogue

- [ ] Step through all 46 effects once on the real keyboard and record for each: a name, whether it follows the colour setting, whether speed does anything
    - Plan (agreed 2026-12-03, Melih does it next session): build `rklight catalogue` first. It sets the colour to green once, then steps effects 0 to 45 one at a time, asking for a name and "is it green? (y/n)". About 47 flash writes in total
- [ ] Ship that catalogue as built-in defaults (user names still override), so tiles, the preview and the colour section can tell the truth
- [ ] Add the catalogue to the README for other RK65 owners

## Next

- [ ] Desktop entry and icon so rklight shows up in the KDE launcher; `make install` for the binary and udev rule
- [ ] Document binding profiles to KDE shortcuts (`rklight profile apply NAME`)
- [ ] GitHub Actions: Linux release binary on each tag
- [ ] Windows build and test
- [ ] Research: capture RK's Windows app (Wireshark + USBPcap) for a command that sets colours without writing flash; only then consider custom animated effects

## Done

- [x] v1: VIA protocol layer with command allowlist, no-op skipping, no save writes; CLI; first-run backup
- [x] Filmstrip UI redesign (PR #1)
- [x] Background replug watcher, no idle redraws
- [x] Public repo, README, protocol notes, MIT license
