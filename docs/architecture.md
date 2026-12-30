# Architecture details

Rust, Leptos and an agnostic design are the user's decisions. The rest is proposed. The crate layout is in `CLAUDE.md`.

## Principles

- **Rendering:** the server renders again when a label is added to the queue, and only that image is printed and shown in the print confirmation. The browser may run the same code for an instant preview while editing. Test that both give identical pixels.
- **Fonts and pictures in the browser:** WebAssembly can't read the system's fonts or files. The core takes font and picture data as input. The server sends the browser the exact font file used, never a substitute.
- **Reverse proxy:** nginx is the recommended one, and it is optional. The app is its own web server and speaks plain HTTP, so any proxy can add HTTPS. Ship an example nginx configuration, and keep nginx-specific behaviour out of the code.
- **Storage:** SQLite, built into the program.

## Crates to start from

Proposed. These existed on crates.io with GPL-3.0-compatible licences on 2026-12-30. Check their current state and documentation before adding them, and don't write their APIs from memory.

| Purpose | Candidates |
|---|---|
| Web page | `leptos`, `leptos_router`, `leptos_meta` (0.8) |
| Web server | `axum` with `tokio`, connected by `leptos_axum` |
| Pictures | `image` |
| Text and fonts | `cosmic-text` (0.19, with fonts loaded from memory, compiles to WebAssembly together with `image`), or `parley` |
| SQLite | `rusqlite` or `sqlx` |
| Passwords | `argon2` |
| Google sign-in | `openidconnect` |
| Built-in files | `rust-embed` |

## Settings

Environment variables, until there is a configuration file.

| Variable | Meaning | Default |
|---|---|---|
| `ETIQUEUE_PRINTER` | `file` (saves PNGs, uses no tape) or `ptouch-print` | `file` |
| `ETIQUEUE_DATA` | Folder for the database and PNGs | `$XDG_DATA_HOME/etiqueue`, else `~/.local/share/etiqueue` |
| `ETIQUEUE_FONT` | Font file for labels | `fc-match sans-serif` |
| `ETIQUEUE_TAPES` | Tape list in TOML | built in |
| `LEPTOS_SITE_ADDR` | Listen address. Not loopback only with a public URL | `127.0.0.1:3000` |
| `ETIQUEUE_AUTH` | `local` accounts, or `none` for one person on this machine | `local` |
| `ETIQUEUE_PUBLIC_URL` | The HTTPS address of the reverse proxy | none |
| `ETIQUEUE_TRUSTED_PROXIES` | Proxy addresses whose `X-Forwarded-For` counts, comma separated | none |

The server functions reach the queue through the `Service` trait in `etiqueue-app`, which `etiqueue-server` implements.

## Leptos

- Checked on 2026-12-30: `leptos` 0.8.23 is the stable version, and 0.9 is a release candidate. Start with stable 0.8 and plan the move to 0.9. Read the [Leptos book](https://book.leptos.dev/) for the version in use, because its interfaces have changed between versions.
- Build with [`cargo-leptos`](https://github.com/leptos-rs/cargo-leptos), which compiles the server and the browser part together. Start from the official [Axum workspace template](https://github.com/leptos-rs/start-axum-workspace). Use stable Rust: the templates may select nightly, which is optional. Use plain CSS, so no Sass tool is needed.
- **One program:** by default, Leptos needs its `site` folder next to the program. To build that folder in:
  - 0.8 has no built-in support (`leptos_axum` 0.8.10 checked). Embed the folder with `rust-embed` and serve it from an Axum handler.
  - 0.9 adds an `embed` feature to `leptos_axum`.
  - The browser files must exist before the server is compiled. Build releases with `cargo leptos build --release --precompress`: with both options, `cargo-leptos` finishes the browser part first.
  - Test the release by running the program alone in an empty folder.
  - `cargo-leptos` 0.3.14 needs `bin-exe-name` when the program's name differs from its package's.
- **Server functions are public web addresses.** Check the signed-in user and validate the input inside each one. Hiding a button is not protection.
- Keep secrets, database and printer code behind the server-only feature, so none of it reaches the browser build.
- The server and the browser must first produce the same HTML. Create the drag and crop area only in the browser.
- If a Content Security Policy is set, it must allow `'wasm-unsafe-eval'`.

## Load

- Rendering must not block other requests. Run it, password hashing and printing outside the async runtime's own threads (`spawn_blocking` or a separate thread).
