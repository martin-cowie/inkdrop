<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.png">
    <img src="assets/logo.png" width="240" alt="inkdrop logo">
  </picture>
</p>

# inkdrop

[![Build](https://github.com/martin-cowie/inkdrop/actions/workflows/build.yml/badge.svg?branch=master)](https://github.com/martin-cowie/inkdrop/actions/workflows/build.yml)

Drag a PDF onto a printer tile and it prints, via IPP. Printers are discovered
automatically on the local network via mDNS, and only printers that handle
**PDF**, **URF** or **PWG-Raster** are shown, with a badge for each. When a
printer doesn't take PDF directly, the PDF is rasterized locally and sent as
PWG-Raster instead.

inkdrop is a desktop app built with [GPUI Kit](https://crates.io/crates/gpui-kit).
It is developed on macOS; Windows and Linux builds are to follow.

## Layout

A Cargo workspace of two crates:

- `crates/core` (`inkdrop-core`): discovery, the PDF-to-printer pipeline,
  printer status, and the `inkdrop-print` command-line tool.
- `crates/app` (`inkdrop`): the GPUI app. Core runs on a tokio runtime of its
  own, because GPUI's executors have no tokio reactor; it reports printers
  over a channel to a task on GPUI's foreground executor.

## Prerequisites

- Rust (stable toolchain, `cargo`)
- At least one printer on the same network/subnet as this machine that
  advertises support for one of those formats (most AirPrint / IPP Everywhere
  printers do). mDNS discovery requires being on the same L2 network segment
  as the printer — it will not find printers across VPNs or routed subnets.

## Run

```sh
cargo run
```

The first build downloads PDFium into `crates/core/native/` (git-ignored).
`PDFIUM_DYNAMIC_LIB_PATH` names a different directory to load it from.

### Inkdrop.app

On an Apple silicon Mac, this builds `target/release/Inkdrop.app`, with PDFium
and its licences inside:

```sh
cargo install cargo-packager --locked   # once
cargo app
```

The app is unsigned
([#14](https://github.com/martin-cowie/inkdrop/issues/14)), so it is only
suitable for your own Macs. Build it without `PDFIUM_DYNAMIC_LIB_PATH` set, or
there may be no PDFium to copy in.

To list printers that mDNS can't find — such as the [simulated
printer](#simulated-printer) — set `INKDROP_PRINTERS` to a comma-separated list
of their `ipp://` URIs:

```sh
INKDROP_PRINTERS=ipp://localhost:1631/ipp/print cargo run
```

Each is checked over IPP every 10 seconds and shown while it answers and
handles a supported format, so it can be started after inkdrop.

For a release build, use `cargo build --release`.

## Testing it

1. Run the app on a machine on the same network as a qualifying printer.
2. Within a few seconds you should see a 🖨️ tile per printer found, showing
   its name, IPP URL, model (if advertised), which format(s) it supports,
   its state (ready, printing, or stopped and why, e.g. "Stopped: out of
   paper") and how many jobs it has queued. If none appear, you'll see a 🤔
   with an explanation — check the troubleshooting section below.
3. Drag a PDF from Finder over a printer tile. The tile tints green. Dragging
   anything else, or more than one file, tints it red. Files are judged by
   their contents, not their names. The app also asks for the "not allowed"
   cursor over a red tile, but macOS owns the cursor of a file drag, so it may
   not appear.
4. Drop the PDF on the tile. The tile shows "Sending…", then "Sent to
   printer" on success, or an error message on failure. It then follows
   your job through the printer's queue ("Your job: 2nd of 3", "Printing
   your job") until it reports "Printed", or that the job was cancelled or
   failed. Dropping something that isn't a single PDF shows "Not a PDF".
5. Check the physical printer for output.

Printers are asked for their state while the app runs. inkdrop subscribes to a
printer's IPP event notifications (RFC 3995/3996) and refreshes when it reports
a change; printers without them are polled every 5 seconds, or every 2 while
jobs are queued.

Logs go to the terminal: each printer as it's discovered, and which format
it's using to print (`RUST_LOG=inkdrop_core=debug cargo run` for more
detail, including every mDNS service seen and why it was or wasn't
included).

**Be gentle with cheap/consumer printers during testing.** Their embedded
IPP servers are often single-threaded and can become unresponsive (stop
answering pings entirely) if hit with several large print jobs in quick
succession — if that happens, give it a minute, or power-cycle it.

**Don't have a spare printer, or don't want to burn paper and ink on every
test?** See [Testing the print path](#testing-the-print-path) below.

## Testing the print path

`inkdrop-print` is a second binary that runs just the "print this PDF to that
printer" step — the same conversion and IPP submission code the app uses,
without the GUI or mDNS discovery:

```sh
cargo run -p inkdrop-core --bin inkdrop-print -- document.pdf ipp://192.168.1.20:631/ipp/print
```

It asks the printer what it accepts, converts the PDF if needed (e.g. to
PWG-Raster), submits a Print-Job, and reports the job id and state — or the
printer's status code and `status-message` if it rejects the job. Options:

- `--format auto|pdf|pwg-raster` — `auto` (the default) behaves like the
  app, preferring PDF. The others force that format even if the printer
  doesn't advertise it, which is how to exercise raster conversion against a
  printer that also takes PDF.
- `--title <name>` — job title (defaults to the file name).
- `-v` — debug logs: the print plan, each raster page header, and the IPP
  operation and job attributes sent and received. `-vv` also dumps every
  printer attribute.

### Simulated printer

For a printer that doesn't use paper, run
[ippsample](https://github.com/istopwg/ippsample)'s `ippserver` in Docker:

```sh
./scripts/sim-start.sh     # ipp://localhost:1631/ipp/print
./scripts/sim-stop.sh
```

Set `SIM_PORT` to publish it on a different host port. It doesn't advertise
over mDNS (Docker Desktop can't pass multicast through anyway), so to see it
in the app, name it in `INKDROP_PRINTERS` (see [Run](#run)); `inkdrop-print` can
address it directly. It accepts
`application/pdf`, `image/jpeg` and `image/pwg-raster`, so use
`--format pwg-raster` to test conversion. Received jobs are saved in
`.docker/dev/ipp-server/spool/ipp-sim/`. `ippserver` spools whatever it is
sent without checking it, so check a raster job against the PWG spec with
`ippdoclint`:

```sh
docker compose exec ipp-server ippdoclint -v -i image/pwg-raster /spool/ipp-sim/<job-file>.ras
```

Server logs: `docker compose logs -f ipp-server`.

### Fake printer for manual testing

To try out the printer state and job tracking by hand, run the fake printer
the automated tests use, and drive it by typing commands:

```sh
cargo run -p inkdrop-core --example fake-printer          # ipp://127.0.0.1:1632/ipp/print
INKDROP_PRINTERS=ipp://127.0.0.1:1632/ipp/print cargo run    # in another terminal
```

inkdrop still lists any real printers it finds on the network, so drop files
on the "Fake Printer" tile. It prints queued jobs one at a time, taking 10 seconds each (`--speed` to
change it), and reports each job as it arrives. Type `help` for the
commands, such as:

- `stop media-empty-error`, `stop media-jam-error cover-open-error`, then
  `start`: stop the printer with those reasons, and start it again.
- `reasons toner-low-warning`: a warning while the printer carries on.
- `hold 3`, `release 3`, `cancel 3`, `abort 3`, `complete 3`: change a job.
- `forget 3`: forget a job, as printers that keep little history do.
- `offline`, `online`: stop and start answering requests.
- `auto off`: stop printing jobs by itself, so that only commands move them.
- `status`: show the printer and its queue.

`--no-notifications` makes it a printer without IPP event notifications,
which inkdrop polls instead, and `--raster` one that only takes PWG-Raster.

## Troubleshooting

- **No printers show up**: Confirm the printer and this machine are on the
  same subnet, and no firewall is blocking mDNS (UDP 5353) or the printer's
  IPP port (usually 631). On macOS, System Settings → Firewall may need an
  exception for the `inkdrop` binary the first time you run it. Also check
  with `RUST_LOG=inkdrop_core=debug` — it logs the raw `pdl` TXT value for every
  mDNS service it sees, which tells you exactly what formats the printer is
  (or isn't) advertising.
- **Printer found but printing fails**: Right before submitting the job, the
  app asks the printer over IPP which formats it accepts, whatever mDNS
  advertised. It sends PDF if the printer takes it, otherwise PWG-Raster; if
  the printer takes neither, printing is refused rather than sending a
  doomed job, and the tile shows "Printer no longer supports PDF". This
  includes printers that only take URF: they are listed, but no URF encoder
  is implemented yet.
- **"PDFium is unavailable" on startup**: the library isn't in the directory
  `cargo build` downloaded it to (or `PDFIUM_DYNAMIC_LIB_PATH` doesn't point
  at the right directory) and no system-wide PDFium install was found either.

## Automated tests

```sh
cargo test --workspace
```

No printer, Docker or network setup is needed. The tests run against a fake
IPP printer (`crates/core/tests/support/mod.rs`) and generate their PDFs on
the fly; `cargo build` downloads PDFium for them, as for inkdrop itself.

- **Unit tests** sit beside the code, in `#[cfg(test)]` modules.
- **Integration tests** are in `crates/core/tests/`. `print_cli.rs` runs the
  real `inkdrop-print` binary against fake printers. `mdns_discovery.rs`
  advertises fake printers over real mDNS, so it needs a network interface
  with multicast (loopback alone won't do).

The GPUI view has no automated tests; try it by hand against the
[fake printer](#fake-printer-for-manual-testing).

To measure coverage of the core library (CI fails below 95%):

```sh
cargo llvm-cov -p inkdrop-core     # needs cargo-llvm-cov; add --html for a report
```

## Pre-push checks

Once per clone, enable the pre-push hook, which runs `cargo fmt --check` and
`cargo clippy --all-targets -- -D warnings` before each push (CI also runs
`cargo fmt --check`):

```sh
git config core.hooksPath .githooks
```
