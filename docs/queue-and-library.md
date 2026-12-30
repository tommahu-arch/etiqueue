# Shared queue, printing and library

Required by the user:

- Several people use the app at the same time.
- Everyone can add labels to one shared print queue.
- Everyone can trigger printing of the queue.
- Labels can be saved and reused as templates for later jobs.

The user confirmed the design below on 2026-12-30. The shared queue, the print worker and the library are built; series are built too. Until sign-in exists, "who added" is a name typed on the page.

## Shared queue

- The queue is a pool of waiting labels, stored in SQLite so it survives a restart. Each entry keeps its tape, copies, who added it, and the label **as rendered when it was added**. Later edits don't change it.
- "Print queue" takes the waiting labels that match the loaded tape and joins them into one strip. Labels for other tapes stay queued.
- The confirmation shows the strip, its length and who added each label. Print exactly the labels shown there. Labels added afterwards wait for the next strip.
- The trigger is atomic: the labels move from "waiting" to "printing" in one transaction. A second press, by the same or another person, does nothing.
- Split a strip longer than 1 m between labels, never inside one. Each part is a separate print job with its own leading waste.
- Adding a label carries an idempotency key, so a double click adds it once.
- People can change the number of copies, reorder labels and preview the whole strip for each tape.
- Separator between labels: real cut (if available), printed cut line, or blank gap.
- Show total tape length and estimated waste before printing.

## Print worker

- One server process, with one print worker. Only the worker talks to the printer, including status reads. Web requests read the last known status.
- The worker checks the tape again just before printing. If it changed, nothing prints and the labels go back to "waiting".
- Never retry an interrupted print automatically, because part of it may already be printed. Mark its labels "interrupted" and let someone choose to requeue or remove them.

## Library

- A field is `{name}`: letters, digits, spaces, `_` or `-` in braces. A label with an unfilled field can be saved but not queued.
- The editor sets the text height (default 120 px, as in the script). Its preview and length come from the same renderer as the queue.
- Shared saved labels, with a name, a preview and search.
- Using a saved label makes a copy, so the original doesn't change by accident.
- Templates can have fill-in fields, such as `{port}` or `{room}`, and can generate a series.
- Saved labels carry a version number. A save based on an old version is rejected, and the user can reload or save a copy. No live co-editing.
