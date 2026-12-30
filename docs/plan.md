# Plan and open questions

Tick off steps and questions here as they are settled, and write each answer into the file it belongs to.

## Suggested order of work

1. [ ] Settle the open questions that need the workstation: which print tool is installed (`--version`, `--help`, `--info`), and how pt-print behaves on this printer. Also check early that the router's local DNS entry, a test certificate and Google's redirect address work for the chosen host name, because Google sign-in depends on them. Local accounts don't.
2. [x] Core with the tape list, the file backend and tests, including the WebAssembly check. An empty Leptos page released as one program, to prove that works early. Reproduce one label from the current script (text and cable layout; logos come with step 5).
3. [x] Print queue and the chosen print backend, then one short real print approved by the user. The first real print, one label through ptouch-print, worked on 2026-12-30. The pt-print comparison is still open.
4. [x] Web editor: text labels, the shared queue and the library.
5. [x] Pictures and external editing (download and upload).
6. [x] Cable templates and series.
7. [ ] Sign-in, HTTPS and the move to the Lenovo Tiny: system service, USB permissions, network access. Local accounts are built and `contrib/` has example files; the install on the Tiny, HTTPS and the host name remain.

## Open questions

- [ ] Which other tapes does the user have, besides TZe-251? (Widths and colours, for the starting list.)
- [x] Which ptouch-print is installed: 1.9. Its `--cut` does not cut (see `printing.md`).
- [ ] Can ptouch-print 1.9 make a real cut between images (`--precut`)? Test with the printer.
- [ ] Can labels shorter than 24.5 mm be cut separately within a strip? Test with one short print.
- [ ] Is a real cut between labels wanted, or is a printed line to cut by hand enough?
- [x] External editor: none is started; download and upload (see `labels-and-pictures.md`).
- [x] Cables: RJ45 and electric cords. Starting values of 6 and 8 mm are typical figures, not measured; editable per label.
- [x] The user agrees with the queue design in `docs/queue-and-library.md`.
- [ ] Does the user agree with the proposals in `docs/accounts-and-hosting.md`? (Built as proposed for local accounts.)
- [x] The name Etiqueue had no account or repository on GitHub on 2026-12-30.
- [x] Trademarks: the registers were not searched (TMview refuses automated requests; web searches found nothing). The user chose to proceed on 2026-12-30.
- [ ] Licence wording: GPL-3.0 only, or "or any later version"? Building in pt-print's code rules out the second.
- [ ] Can the user's router hold a local DNS entry for one host name?
- [ ] Does another service already get certificates for the existing DuckDNS name?
- [ ] pt-print or ptouch-print, after the comparison on the real printer?
- [x] Sign-in: local accounts first. Google may follow.
- [ ] May anyone remove other people's queued labels and edit shared templates? Proposed: yes, and deleted templates can be restored.
