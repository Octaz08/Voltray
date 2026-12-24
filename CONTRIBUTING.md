# Contributing to Voltray

Thanks for helping. The most useful things you can send:

- **A device that isn't recognised, or shows a wrong level.** In Voltray, right-click the tray
  icon › **My device isn't recognised…**. It fills in a GitHub issue for you, without your name, PC
  name or folders.
- **"It works on my …"** for a model the app marks *Not confirmed on this model yet*: open the
  device's page and answer Yes to **Is this level right?**.
- **Code**, for a device, a fix or a translation. For anything bigger, or anything you can see on
  screen, please open an issue first, so we agree on it before you spend time on it.

## Build and test

You need [Rust](https://rustup.rs). Most of the app (reading answers, drawing, texts) builds and is
tested on Linux and macOS too; only the Windows calls need Windows.

```sh
cd app
cargo test             # parsing, drawing, texts, what goes in a report
cargo run --release    # on Windows: the app itself
```

From Linux, for Windows (`apt install mingw-w64`, `rustup target add x86_64-pc-windows-gnu`):

```sh
(cd app && cargo clippy --release --target x86_64-pc-windows-gnu)    # must have no warning
(cd setup && cargo test && cargo clippy --release --target x86_64-pc-windows-gnu)
./scripts/build_release.sh     # the exe
./scripts/build_installer.sh   # the setup: dist/VoltraySetup-<version>.exe (needs nsis and Pillow)
./scripts/build_setup.sh       # the small setup that downloads the latest release
```

[app/ARCHITECTURE.md](app/ARCHITECTURE.md) says what each file does and how to draw every screen
without Windows.

## Rules that must not be broken

- **Everything is local.** Nothing about the user or their devices is ever sent: no server, no
  statistics, no crash reports, no telemetry.
- **Devices are only read.** Never send a device a request that changes it (lighting, DPI, sleep
  timer, firmware). The scan and learned devices never write at all, and only open vendor-defined
  interfaces (usage page 0xFF00 and up), never the ones that carry keys or movement. One exception, off
  until the user turns it on: a PlayStation controller on Bluetooth is asked for its full reports, which
  lasts until it disconnects (`playstation.rs`).
- **Reports are cleaned.** The diagnostics report and what "My device isn't recognised" puts in the
  GitHub link never hold a folder path, a user name, a PC name, or a Bluetooth name or address. Add a
  test for any new field that could carry one. The page must show every line that goes in the link.
- **Online only by choice.** The only requests to the internet are for updates, off by default: a
  `GET` to GitHub's releases API once a day, and the download of a release, which runs only if its
  SHA-256 matches the one GitHub lists. G HUB and SteelSeries GG are read on 127.0.0.1 only. "Open on
  GitHub" and "Join us on Discord" only open the browser, on a click.
- **No admin rights, no listening socket, no driver, nothing injected into games.** Programs are
  started by their full path.
- **No real names in the code.** Tests use made-up ones (Camille, PC-CAMILLE).

## Adding a device

Only add requests that are documented somewhere public, or that you captured yourself from your own
device, and that only ask. Say where they come from in the pull request, and whether you tried them on
the real device.

| Brand | Where |
|---|---|
| Corsair, HyperX, SteelSeries mice, ASUS | a line in the table in `app/src/catalog.rs` (product ids, which interface, which protocol); a new protocol is a `Proto` with its answer parser and a test |
| Any other brand | a line in the table in `app/src/models.rs`, with the recipe that reads it; a new protocol is a `Recipe` in `app/src/recipe.rs` (what's sent, what the answer means), with a captured answer in its tests and its question in `only_known_questions` (or `only_known_conversations`) |
| SteelSeries headsets | the table in `app/src/steelseries.rs` |
| Razer | the table in `app/src/razer.rs` |
| Logitech headsets | the curves in `app/src/logitech.rs` (mice and keyboards are found by themselves) |

Then update the devices table in [app/README.md](app/README.md#supported-devices). A model says
"Not confirmed on this model yet" until someone has tried it; then add it to `app/src/tried.rs`, which
gives it the tick. Never add one because it should work.

## Texts and translations

Plain, short English, in sentence case. Every text on screen goes through `tr("…")` or
`trf("… {} …", &[…])`; the English is the key, and each other language has it in a table of its own.
Tests fail when a language misses a text. `cargo test translated_previews -- --ignored` draws every
page in each of them, wide and narrow, in `app/target/previews`, and `cargo test translated_texts_fit
-- --ignored` says which texts are cut or cover another. Both need the Inter fonts, and Noto Sans CJK
for Chinese. Reports stay in English.

The app and both setups speak the same languages and open in Windows' own (English when it isn't
there). To add one, say Italian (`it`):

1. `setup/src/langs.rs`: a line in `LANGS` (a new saved number, `it`, "Italiano", its Windows id `0x10`).
2. `app/src/it.rs`: a copy of `fr.rs`, translated; `mod it;` in `main.rs` and `crate::it::IT` in
   `TABLES` (`i18n.rs`). Months, the space before "%" and ": " are texts in it too.
   A code with a dash takes "_" in the file's name (`pt_br.rs`). Where a word changes with the number
   before it, write `{} [godziny|godzin]`: the first is for 2, 3, 4, 22…, the second for the rest (Polish).
3. `setup/src/i18n.rs`: the online setup's texts, in the same way.
4. `installer/lang/it.nsh`: a copy of `en.nsh`, translated, and its `!include` in `voltray.nsi`.
5. `cargo test` in `app` and in `setup`: they say what's missing or too long. Then look at the
   previews, at the app with `voltray.exe --snapshot DIR --lang it`, and at the setups with
   `VoltraySetup.exe --snapshot DIR`.

## Look

It follows Windows 11: Segoe UI Variable, plain filled icons, light and dark from the system,
rounded corners. Device icons are drawn for each size (`app/src/pictogram.rs`), never scaled.
Simple on the surface, choices one click deeper. New alerts are off by default. Please add a picture
to a pull request that changes something on screen.

Yellow (the logo's) is for main buttons, switches and whatever is chosen, with black on it; on a
light background its lines and links are dark gold. Orange is for what's low or needs a look, never for
a button.

## License

Voltray is under the [GPL-3.0](LICENSE); what you contribute is under the same license.
