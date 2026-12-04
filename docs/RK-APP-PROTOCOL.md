# RK's own software for the R65

The plan in [CAPTURE.md](CAPTURE.md) was to record RK's Windows app and look for a lighting
command that doesn't write flash. Checked on 2026-12-04, before installing or capturing anything:
**RK has no app for this keyboard**, and the software it does have speaks plain VIA. Nothing was
installed, captured or sent to the keyboard.

## What RK ships for the R65

[rkgamingstore.com/pages/software](https://rkgamingstore.com/pages/software): both R65 entries
(wired and wireless) link their "Driver Download" to `VIA_Software_Download_Guide.zip`, not to
RK's Windows app (`RK_Keyboard_Software_Setup_V4.6`, which other models get).

The zip holds a VIA guide PDF and VIA definition JSONs. `R65 Wired Windows QMK.json` is ours
(`0x342D:0xE481`, name `RK-R65`). Its menu has only the four stock lighting controls on
channel 3: brightness (`3,1`), effect (`3,2`, 46 options), speed (`3,3`), colour (`3,4`). There's no
per-key colour, no custom channel and no live mode. The wireless R65 is `0xE453`.

## RK's web driver

[drive.rkgaming.com](https://drive.rkgaming.com) is a WebHID app. Read from its bundle
(`assets/index-CZ0aJPUk.js`), without connecting the keyboard:

- Its QMK device list has `rk r65 wire` (`0xE508`), `rk r65 fr wire` (`0xE507`) and R75 Pro PT
  (`0xE598`), all on usage page `0xFF60`, usage `0x61`. **`0xE481` isn't listed**, so it wouldn't
  offer our keyboard. The menus are the same four channel-3 values as above.
- Its QMK protocol class sends only stock VIA commands: `01` protocol version, `02` keyboard
  value (`02 03` switch matrix, `02 04` firmware version), `05` set keycode, `06` reset keymap,
  `07`/`08`/`09` set/get/save custom value, `0A` EEPROM reset, `0C`–`10` macros, `11` layer count,
  `12` keymap buffer. Lighting goes through `07 03 id …` like rklight does.
- The per-key colour and live-effect commands in the bundle (`SetPerKeyCmd` `0x30`,
  `SetLedParamCmd` `0x35`, …, as feature reports) belong to RK's other protocol families
  (HangSheng/JuPeng boards on usage page `0xFF00`), not to QMK boards.

## Conclusion

RK's own tools can't do anything with the E481 that VIA can't, so a capture would only show the
`07 03` sets we already know, and those write flash. Animations streamed from the PC need
different firmware (see the custom firmware item in [TODO.md](../TODO.md)).

The newer R65 revisions (`0xE508`/`0xE507`) are also plain VIA as far as RK's web app goes.
