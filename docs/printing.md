# Printer, tapes and print backends

## Printer: Brother PT-P710BT

From Brother's [raster manual](https://download.brother.com/welcome/docp100064/cv_pte550wp750wp710bt_eng_raster_102.pdf) and [user guide](https://download.brother.com/welcome/docp100362/pt-p710bt_eng_ug_03.pdf) unless noted:

- USB ID `04f9:20af`. Resolution 180 x 180 dpi, so 1 mm = 7.09 px. Print head: 128 pins. An optional 180 x 360 dpi mode exists.
- Automatic cutter (full cut). **No half cut**, and the "cut each N labels" command is documented as unsupported.
- **Leading blank tape: about 25 mm per print job.** The cutter sits about 24.3 mm after the print head. This is the waste to reduce: 10 separate jobs waste about 250 mm, one strip about 25 mm.
- The shortest piece of tape it can feed out is 24.5 mm. Print length per job: 4.4 mm to 1000 mm. Split longer strips and tell the user.
- Margin (feed): 2 mm minimum, 127 mm maximum.
- Chain printing leaves the last label uncut in the printer, to save tape before the next job.
- With automatic cutting, about one pixel column is reportedly lost 22.7 mm after each cut, because printing pauses there ([pt-print](https://github.com/scito/pt-print)). Not checked on this printer.

Printable height in pixels, which differs between sources:

| Tape (mm) | 3.5 | 6 | 9 | 12 | 18 | 24 |
|---|---|---|---|---|---|---|
| Brother | 24 | 32 | 50 | 70 | 112 | 128 |
| ptouch-print, pt-print | 24 (pt-print) | 32 | 52 | 76 | 120 | 128 |

Default to Brother's values. An image taller than the tool's value is refused.

Checked on this printer on 2026-12-30 (`ptouch-print 1.9 --info`, no root needed): 24 mm laminated tape reports 128 px, media type `0x01`, tape colour `0x01` (white), text colour `0x08` (black), error `0x0000`.

## Tapes

- The user mainly uses **TZe-251** (24 mm, laminated, black on white, 8 m) and wants to manage different tapes. 24 mm is the widest tape this printer takes. Make TZe-251 the default for new labels.
- Keep tapes in an editable list (a data file, not constants in the code): name, width in mm, printable pixels, tape colour, text colour, type and roll length. The user can add their own.
- A label belongs to one tape, because one print job uses one cassette. The preview shows that tape's colours and printable area.
- Changing a label's tape lays it out again for the new height. Point out text that becomes too small. Never just scale the finished image.
- The printer reports the width, type, tape colour and text colour of the loaded cassette, not its product name. Never print on a wrong width: labels for another tape stay in the queue. Warn on a wrong colour or type, but let the user continue: the codes don't cover every tape reliably.
- For cables, Brother recommends flexible tape (TZe-FX, TZe-FX251 in 24 mm) and says other tapes may peel over time ([Brother on tapes](https://brothermobilesolutions.com/insights/article/right-tapes-for-the-job/)). The cable templates can suggest it, but must work with any tape. Brother also sells self-laminating cable tape (TZe-SL); its support on this printer is not checked.
- Group the waiting labels by tape, so people change cassettes less often.

## Print backends

Proposed order: evaluate pt-print first and keep ptouch-print as the fallback. Compare both on the real printer with one short strip before choosing.

### pt-print
- Source: https://github.com/scito/pt-print
- A Rust rewrite of ptouch-print, licensed GPL-3.0-only. Its author has tested it on one model: the PT-P710BT.
- `-C` cuts between different labels in one print, with `--multi-label`. `--chain` skips the final feed and cut. It also supports Bluetooth, and Windows and macOS.
- **As a program:** pass it finished PNGs. Etiqueue does the rendering, so the preview stays exact.
- **As a library:** its code is split into crates, including `pt-print-protocol` (Brother commands, status) and `pt-print-transport` (USB). They are not on crates.io and promise no stable interface. Using them means a Git dependency pinned to one commit, and it needs a recent Rust version (1.100 for version 0.4.0).
- Risk: young, essentially one author, and very few users (1 star on GitHub when checked).
- Start by running it as a program. Consider the library only if that proves too limiting.

### ptouch-print
- Checked: two copies older than version 1.7, [schulzh](https://github.com/schulzh/ptouch-print) and [enachb](https://github.com/enachb/ptouch-print). [Project page](https://dominic.familie-radermacher.ch/projekte/ptouch-print/).
- `--info` reports the tape width, printable pixels, media type, colours (as hex codes) and errors. Run it with `LC_ALL=C`, because messages are translated.
- `--image` needs a two-colour (black and white) PNG. Images are joined in command-line order.
- `--pad <n>` adds blank pixels. In the source checked, values outside 1 to 256 silently become 1. Prefer drawing the blank space into the image.
- `--cutmark` prints a dashed line and does **not** cut. Do not confuse it with `--cut`.
- **The installed 1.9** (Arch package `ptouch-print 1.9-1`, checked on 2026-12-30) has **no `--cut`**. `--cut` is accepted as a shortened `--cutmark` and writes identical pixels, so the current script prints a dashed line and does not cut. It has `--precut`, `--chain` and `--copies`; whether any of them cuts between labels is not checked. `--write-png` with `--force-tape-width 128` works without a printer.
- In that source, a failed print can still exit with 0. Check the output text too.

### Both
- Read the printer status before each print and apply the rules under "Tapes".
- Start the program directly with a list of arguments, never through a shell.
- Other Rust crates exist (`ptouch`, `ptouch-rs`, `labelo_p710bt`) but had very few downloads and no release since mid-2025 or earlier. Not evaluated further.
