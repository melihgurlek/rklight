# RK65 lighting protocol

Findings from probing an RK65 (`342d:e481`) on Windows and Linux, December 2026.

## Device

| Property | Value |
| --- | --- |
| USB ID | VID `0x342D`, PID `0xE481` |
| Strings | Hangsheng / RK-R65 |
| Config interface | interface 1, usage page `0xFF60`, usage `0x61` |
| Report size | 32 bytes each way, report ID 0 (send 33 bytes with a leading `0x00`) |
| Other interfaces | 0: boot keyboard; 2: system control, consumer (media), NKRO keyboard |
| VIA protocol | 12 (`0x000C`) |
| Layers | 9 |
| Lighting channel | 3 (`qmk_rgb_matrix`); channels 1, 2 and 5 reply `0xFF` |

## Commands

Replies echo the command byte first. An unsupported command or channel replies `0xFF`.

| Command | Bytes sent (after the report ID) | Reply |
| --- | --- | --- |
| Protocol version | `01` | `01 00 0C` |
| Get lighting value | `08 03 id` | `08 03 id value…` |
| Set lighting value | `07 03 id value…` | echo |
| Save lighting | `09 03` | echo |

Lighting value ids:

| id | Value | Notes |
| --- | --- | --- |
| 1 | brightness, 1 byte | Rounds on write: 153 reads back as 151, 154 as 153 |
| 2 | effect, 1 byte | 0 to 45; higher values clamp to 45. 0 to 44 are stock QMK effects in QMK's order (see [Effects](#effects)); 45 is RK's own |
| 3 | speed, 1 byte | |
| 4 | colour, hue byte + saturation byte | Hue 0 to 255 maps to 0 to 360° |

## Every set writes flash

A set with no save still persists: set effect 1 and hue 0, unplug, replug, and the keyboard is
still red. So every set is a flash write, and `09 03` (save) is never needed.

## Channel 0

RK-specific. Reads: value 1 = 7, value 2 = 4, values 3 and 4 = 0, 5 and up unsupported. Its
meaning is unknown; rklight never writes to it.

## Effects

RK publishes the R65 firmware source: [hangshengkeji/qmk_firmware, keyboards/rk/R65](https://github.com/hangshengkeji/qmk_firmware/tree/master/keyboards/rk/R65)
(written for USB ID `342D:E453`; RK's official VIA file for `E481` lists the same effects).
It enables 43 stock QMK effects, so effect numbers follow QMK's `rgb_matrix_effects.inc` order with
the disabled ones skipped: 0 off, 1 Solid Color, 2 Alphas Mods … 44 Solid Multisplash. 45 is not
in the source; RK's VIA file calls it "Close All", and on the keyboard it lights only WASD and the
arrow keys, always green.

The published LED map's x/y step along the LED chain (which starts at the left Alt and snakes up
the board) instead of following the keys. The `E481` keyboard doesn't behave that way: Cycle Left
Right sweeps left to right and Cycle Up Down top to bottom, so its firmware uses key positions.
`src/effects.rs` keeps the published chain order and puts each LED at its key's position.
