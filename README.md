# Etiqueue

A small web app for a shared label printer. Several people design labels, add them to one queue, and print the queue as one strip, so that less tape is wasted.

A Brother P-touch printer feeds about 25 mm of blank tape for every print job. Ten labels printed one by one waste about 250 mm; printed as one strip, about 25 mm.

Etiqueue is not affiliated with or endorsed by Brother. Brother product names are used only to describe compatibility.

## What it does

- **One shared queue**, with a preview of the whole strip, its length and who added each label, confirmed before anything prints.
- **Text labels** with an adjustable height and a live preview.
- **Pictures** before and after the text: trim, turn, invert, contrast, threshold or dithering. Download a copy to edit it elsewhere and upload the result.
- **Cable labels** sized from the diameter: wrapped around a thin cable, or a flag on a thick one.
- **Saved labels** with fill-in fields such as `{port}`, and numbered series such as 1 to 24.
- **Local accounts** with one-time invitation links.
- **One program:** the web server, browser files and SQLite are built in.

The preview and the print come from the same renderer, pixel for pixel.

## State

Early. Developed and tried on Linux (Arch) with a Brother PT-P710BT on USB, 24 mm tape.

- Printing on the real printer goes through `ptouch-print`. It has been used for a few short prints.
- Other printers and tape widths are untested. The starting tape list holds only TZe-251.
- There is no automatic cut between labels: a dashed line or a blank gap separates them.
- Google sign-in is not built.
- The server install below, including HTTPS behind a proxy, has not been tried yet.

## Build

You need:

- a recent stable [Rust](https://rustup.rs/) (developed with 1.100)
- a C compiler, for the built-in SQLite
- to print: [`ptouch-print`](https://dominic.familie-radermacher.ch/projekte/ptouch-print/) (tested with 1.9)
- a font, found with `fc-match` (fontconfig) unless you name one

```sh
rustup target add wasm32-unknown-unknown
cargo install cargo-leptos --locked
cargo leptos build --release --precompress
```

The result is `target/release/etiqueue`.

## Try it

```sh
./target/release/etiqueue
```

Open <http://127.0.0.1:3000>. The terminal shows a setup code for creating the first account, which is the administrator.

**By default nothing is printed.** "Printing" saves PNG files in the data folder, and the page says so. To use the printer:

```sh
ETIQUEUE_PRINTER=ptouch-print ./target/release/etiqueue
```

## Settings

Environment variables:

| Variable | Meaning | Default |
|---|---|---|
| `ETIQUEUE_PRINTER` | `file` (saves PNGs, uses no tape) or `ptouch-print` | `file` |
| `ETIQUEUE_DATA` | Folder for the database and PNGs | `$XDG_DATA_HOME/etiqueue`, else `~/.local/share/etiqueue` |
| `ETIQUEUE_FONT` | Font file for labels | the system's sans-serif |
| `ETIQUEUE_TAPES` | Your own tape list, like [`tapes.toml`](crates/etiqueue-core/data/tapes.toml) | built in |
| `ETIQUEUE_AUTH` | `local` accounts, or `none` for one person on this machine | `local` |
| `ETIQUEUE_PUBLIC_URL` | The HTTPS address of your reverse proxy | none |
| `ETIQUEUE_TRUSTED_PROXIES` | Proxy addresses whose `X-Forwarded-For` counts, comma separated | none |
| `LEPTOS_SITE_ADDR` | Listen address. Not loopback only with a public URL | `127.0.0.1:3000` |

A forgotten password: `etiqueue reset-password NAME` prints a link to choose a new one.

## Use it from other devices

Etiqueue speaks plain HTTP and listens on its own machine only. To reach it from phones and other computers, put a reverse proxy with HTTPS in front of it and set `ETIQUEUE_PUBLIC_URL`. Do not expose it to the internet; use a VPN for access from outside.

[`contrib/`](contrib/) has examples of a systemd service, a udev rule for the printer, a settings file and an nginx configuration. The steps are in [Accounts and hosting](docs/accounts-and-hosting.md#installing-on-a-server).

## Develop

```sh
cargo leptos watch      # reloads on change
```

Before a change is finished, all of these pass:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
cargo check -p etiqueue-core --target wasm32-unknown-unknown
cargo leptos build
```

Tests never use a printer.

| Crate | Contains |
|---|---|
| `etiqueue-core` | Label model, tape list, rendering, strip building |
| `etiqueue-print` | Print backends: PNG files and `ptouch-print` |
| `etiqueue-app` | Leptos pages and server functions |
| `etiqueue-frontend` | WebAssembly entry point |
| `etiqueue-server` | The `etiqueue` program: web server, accounts, queue, library, print worker |

More in [`docs/`](docs/).

## Licence

GPL-3.0-only; see [LICENSE](LICENSE). The font used by the tests, Liberation Sans, is under the [SIL Open Font License](crates/etiqueue-core/tests/fonts/LICENSE).
