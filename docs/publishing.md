# Publishing and licence

- **Name:** Etiqueue, chosen by the user (from "etiquette", a label, and "queue"). Use `etiqueue` for the crates, command, data folder and repository. A web search, crates.io, PyPI and npm showed no other use. On 2026-12-30 GitHub had no account and no repository with the name. The trademark registers were not searched; the user chose to proceed anyway.
- The project will be public on GitHub under **GPL-3.0**. Add the full licence text as `LICENSE`.
- Every dependency and bundled asset (fonts, icons, scripts) must be compatible with GPL-3.0. Check crates automatically with `cargo deny check licenses sources advisories` (settings in `deny.toml`; it passed on 2026-12-30). Check the licence before adding one, and list bundled assets with their licences. Prefer the fonts installed on the system over bundling any.
- Bundled assets: `crates/etiqueue-core/tests/fonts/LiberationSans-Regular.ttf` (tests only), SIL OFL 1.1, licence text beside it.
- ptouch-print is GPL-3.0, and pt-print is GPL-3.0-only. If Etiqueue builds pt-print's code in, the combined program can only be distributed under GPL-3.0, not under a later version.
- Put everything that must stay private in `.gitignore` in the first commit, because anything committed stays in the history. Use invented data in tests and screenshots.
- The README says the project is not affiliated with or endorsed by Brother, and names Brother products only to describe compatibility.
