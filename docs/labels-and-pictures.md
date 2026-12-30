# Labels and pictures

## Label types

- **Ethernet and thin cables, wrap:** text turned to read along the cable and repeated around it. Length = π x diameter + 5 mm overlap. Starts at 6 mm diameter and 4 mm text height. No auto line wrap: long text is scaled down to fit the tape's height, and refused below 14 px. Text only.
- **Electric cables, flag:** content, a gap of π x diameter, then the same content again, both the same way up. Starts at 8 mm diameter. Pictures are not repeated. Labels saved before diameters existed keep the script's 192 px gap (8.62 mm).
- **Notebooks and jars:** picture and text, with automatic or fixed length.
- **Series:** one label per value of a `{field}`, up to 100: one per line, or a range such as `1-24` (`01-24` keeps the zero). Added to the queue all or none.

## Pictures

- Crop, rotate, invert, contrast and threshold. Offer hard threshold (logos, line art) and dithering (photos), with a live preview.
- Scale to the final pixel size **before** converting to monochrome. Never resample a monochrome image.
- Treat transparent areas as white.
- External editing is **download and upload** on every device (decided by the user on 2026-12-30). The server never starts an editor: it could only do so on its own machine.
- A stored picture is never changed. An edited copy is a new picture that remembers its original, so the user can go back.
- A label takes a picture before and after the text, 20 px apart, full tape height. A cable flag repeats only the text.
- PNG, JPEG, WebP, GIF and BMP, up to 10 MB each and 500 MB in total. Unused pictures are not yet cleaned up.
- Cropping is by four trim sliders; dragging on the picture is not built. Fixed label length is not built.

## What label-generate.sh does today

The script is in `reference/label-generate.sh`. These are the results to match or improve on:

- Reads the text from `label_desc.txt` and wraps it at 600 px (`--text-pxl`). It then trims it, scales it to 120 px high and centres it on a 128 px tape.
- Default font: `CaskaydiaCoveNerdFontPropo-SemiLightItalic` (`--font`).
- Puts optional `logo_start.png` and `logo_end.png` before and after the text, scaled to 128 px high and converted with ImageMagick `-monochrome`. `--no-logo` turns them off.
- Puts 20 px between the parts (`--margins-pxl`).
- `--cable` repeats the text after a 192 px (27 mm) gap (`--cable-pxl`), which makes a flag around a cable. Logos are not repeated.
- `--copies=N` prints copies in one job, with `--pad 10 --cut --pad 10` between them and nothing after the last. It cannot combine different labels, which is the main gap to close.
- Previews in the terminal with `chafa` and asks before printing.
