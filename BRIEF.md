This is the brief.

* This will be a desktop app, using GPUI Kit (the `gpui-kit` crate). Building on macOS for now, with short term goals to support Windows and Linux builds. Keep the code portable and run CI on macOS only until those builds start.

* The repo shall be a Cargo workspace: `inkdrop-core` (discovery, printing, PDF and raster handling, status, and the `inkdrop-print` CLI) and `inkdrop-app` (the GPUI app). The former web service and its Vite/TypeScript frontend are removed.

* The core runs on its own tokio runtime thread. It sends updates to the UI over channels, drained by a task on GPUI's foreground executor.

* Use mDNS to find IPP printers on the network that can accept PDFs (this is important)

* Use SQLite, if any persistence is reqired. Nothing needs persisting yet, so do not add it until something does.

* The UI shall present a single window, showing a tile for each of capable printer, with the name underneath. Each tile shows the printer's state, its queue and the progress of your job, as the web UI did. If none are found, it will show a super big friendly "thinking" emoji, and explainatory text that no printer has been found. Printers may appear and disappear while the app runs, and the window follows.

* When the user drags a document over the printer tile the mouse icon shall reflect the suitability of that document: yes for PDF and no for anything else. The type is judged from the file's contents, using the `infer` crate, not from its extension. A drag is acceptable only if it is exactly one PDF. The tile also tints green or red as the files hover over it. The operating system owns the cursor of a file drag, so the "no" cursor is only attempted; the tint is the signal to rely on.

* When the user successfully drags a PDF to the printer icon, the app shall use IPP to print that PDF, converting to PWG-Raster locally when the printer does not take PDF directly.

* Packaging PDFium with the app is out of scope for now: `cargo run` is enough. See GitHub issue #8.
