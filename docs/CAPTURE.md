# Capturing RK's Windows app

> **Not needed (2026-12-04):** RK has no Windows app for the E481, and its web driver speaks plain
> VIA. See [RK-APP-PROTOCOL.md](RK-APP-PROTOCOL.md). Kept in case a future board needs a capture.

Goal: find out how RK's own app sets per-key colours, and whether any of its commands change the
lights **without writing flash**. If one does, rklight can stream its own animations (CPU heat,
music, notifications) from the PC. See "Every set writes flash" in [PROTOCOL.md](PROTOCOL.md) for
why the VIA commands can't.

This is a brief for Claude Code on Windows. Melih does the clicking in RK's app; Claude sets up,
then analyses the capture and writes up the findings.

## Ground rules

- Never accept a firmware update in RK's app, and never flash anything. The keyboard's stock
  firmware (USB ID `342D:E481`) has no public backup.
- Don't send commands to the keyboard yourself. This session only records and decodes. Testing a
  command is the next step, in rklight, after a review.
- Close VIA (usevia.app) and rklight before capturing: only RK's app should talk to the keyboard.
- Don't type passwords during the capture: USBPcap records every USB device.
- Anything that needs admin (installing USBPcap, capturing) is Melih's to run. Give him the command.

## 1. Setup (once)

In an admin terminal:

```powershell
winget install --id WiresharkFoundation.Wireshark -e
winget install --id desowin.USBPcap -e
```

Reboot after USBPcap installs. Check that `& "$env:ProgramFiles\Wireshark\tshark.exe" -D` lists
`\\.\USBPcap1` (or more).

RK's app: Melih downloads the R65 software from RK's official site (rkgamingstore.com, Support /
Download). Don't fetch it from anywhere else.

## 2. Capture

Melih runs this from the repo root in an **admin** PowerShell, and follows its prompts:

```powershell
powershell -ExecutionPolicy Bypass -File tools\capture.ps1
```

It records all USB traffic while walking through these steps, timestamping each one:

1. Replug the keyboard (so the capture has its descriptors)
2. Open RK's app and let it find the keyboard
3. Built-in effect: pick one, change brightness once, change colour once
4. Per-key/custom lighting: Esc red, apply
5. Esc blue, apply
6. A pattern: WASD red, the rest blue, apply
7. Any live mode (music, screen sync, game): on for 10 s, then off
8. Replug: does the custom lighting come back? (persistence = flash write)
9. Put the lighting back how you like it

Output, in `captures\`: `rk-app-<time>.pcapng` (raw, stays local), `…-steps.tsv` (step markers,
answers) and `…-reports.tsv` (the keyboard's traffic only, extracted with tshark).

If extraction failed or looks empty, redo it by hand: find the keyboard with the display filter
`usb.idVendor == 0x342d` (note `usb.bus_id` and `usb.device_address`), then export that device's
frames with data (`usbhid.data`, `usb.capdata` or `usb.data_fragment`, depending on the Wireshark
version; SET_REPORT control transfers carry it in `usb.data_fragment`).

## 3. Analyse

For each step, list the reports sent to the keyboard and its replies. Known commands (first byte):
`01` protocol version, `07 03` set lighting value, `08 03` get, `09 03` save (VIA, see
PROTOCOL.md); VIA also defines `02`/`03` keyboard value, `04`/`05` keycodes, `0x12`/`0x13` keymap
buffer. Anything else, or anything on another interface or as a feature report, is RK's own.

Answer, with the bytes as evidence:

- Which interface, report ID and transfer type the app uses (VIA's interface 1, or something else)
- The per-key colour command: how a key is addressed (LED index? matrix row/col?), colour format
  (RGB or HSV), how many keys per report, and what "apply" sends
- Whether a save/commit command follows, and the step 8 answer: does it survive a replug?
- Step 7: does a live mode stream frames? At what rate, with which command? That's the one rklight
  needs: frequent sets that don't persist
- Step 3: does the app use VIA's lighting commands, or its own?

## 4. Hand back

On a branch from `master` (e.g. `rk-app-findings`):

- `docs/RK-APP-PROTOCOL.md`: the answers above, a table of commands, and open questions
- `captures/*-steps.tsv` and `captures/*-reports.tsv`. Before committing, drop any frames from the
  keyboard's typing endpoint (interface 0 and the NKRO interface's interrupt IN): they're keystrokes.
  Don't commit the raw `.pcapng`.

Open a PR and leave it for review.
