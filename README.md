# Voltray

The battery of every wireless thing on your desk, in the Windows 11 taskbar: headset, earbuds,
mouse, keyboard, controller and speaker, whatever the brand. One glance, no app to open.

Everything stays on your PC. Voltray has no account, no server, no statistics and no
crash reports. It only goes online if you turn on updates, and then only to ask GitHub for a
new version.

**Download:** [the latest setup](https://github.com/Octaz08/voltray/releases/latest).
It installs for your user only, with no admin prompt. English and French (it follows Windows,
or pick one in Settings).

**Coming from Battery Tray?** Same app, new name. The setup takes its place and keeps your
settings, history and "Start with Windows" choice.

## Why use it next to G HUB or SteelSeries GG?

You don't have to choose. Voltray works with them, and without them.

- **Every brand in one place.** G HUB shows Logitech, GG shows SteelSeries, Synapse shows Razer,
  Windows shows Bluetooth. Voltray shows all of them side by side, in the taskbar, all the
  time, instead of inside a window you have to open.
- **The same number as your vendor app.** When G HUB or GG is open, Voltray shows their
  number, so the two never disagree. It also reads the device itself and tells you if the two
  differ ("Checked" on the device's page).
- **Close the vendor app if you want.** When G HUB or GG isn't running, Voltray reads the
  dongle directly. For Logitech mice that only report a voltage, it learns G HUB's own curve
  while G HUB runs, so the numbers still match after you close it.
- **Things vendor apps don't do:** a small overlay over your game when something gets low, a
  reminder when a game starts to plug in what won't last, alerts that wait until you leave a
  full-screen game, one notification for several devices instead of a pile, an evening check,
  and battery health (how many hours a full charge lasts, month by month).
- **Simple on the surface.** It works with no setup. The taskbar icons, colours, alerts and
  overlay can all be changed, one click deeper, when you want to.

## What it reads, and what it does

**It reads:**

- The battery level and charging state of your devices, from their USB dongle or cable, with
  requests that only ask (the same ones the open-source projects below document). It never
  sends a device anything that changes it: no lighting, DPI, sleep timer or firmware.
- What Windows already knows: Bluetooth battery levels (the ones in Settings › Bluetooth &
  devices) and Xbox controllers.
- G HUB's and SteelSeries GG's numbers, when they're running, through their local connection on
  this PC (127.0.0.1). Nothing leaves the PC.

**It keeps, on your PC only:**

- Its settings, in `HKCU\Software\Voltray`.
- 8 days of battery levels (for the charts) and 24 months of battery health, in
  `%LOCALAPPDATA%\Voltray`. They are never sent, and never put in a report.

**It never:**

- Sends anything about you or your devices. There is nothing to opt out of.
- Asks for admin rights, listens on a network port, or installs a Windows service.
- Goes online, unless you turn on updates (off by default, it asks first). Then it asks GitHub
  once a day whether there's a new version, and only installs a download whose SHA-256 matches
  the one GitHub lists for it.

**When something doesn't work,** Fix a problem… looks for the usual causes on your PC, with a
button to fix each one, and the
diagnostics report shows what each device answered. The report has folder paths, your user
name, your PC name and Bluetooth names removed, so you can paste it in a GitHub issue. You
decide what to paste; Voltray sends nothing itself.

**When your device isn't recognised,** My device isn't recognised… shows the few lines that help
add it (its model, its USB ids, what a scan heard). **Open on GitHub** opens a new issue in your
browser with those lines filled in (GitHub sees them when the page opens); it's public only once
you press Submit there.

## Devices

| Brand | Devices |
|---|---|
| SteelSeries | Arctis Nova 7 / 5 / 3P / Pro Wireless, Arctis 7+ / 7 / 9 / 1 / Pro Wireless, GameBuds; Aerox 3 / 5 / 9 Wireless, Prime Wireless, Rival 3 Wireless, Rival 650 |
| Logitech | Mice and keyboards on a Lightspeed, Unifying or Bolt receiver or a cable (anything that reports a battery); G533, G535, G633, G635, G733, G933, G935, PRO X Wireless headsets |
| Razer | Wireless mice and keyboards on HyperSpeed or the cable: Viper, DeathAdder, Basilisk, Cobra, Naga, Orochi, BlackWidow, DeathStalker… |
| Corsair | VOID / VOID PRO / VOID ELITE Wireless, HS70 Wireless, Virtuoso XT / SE / MAX, VOID Wireless V2, HS80 MAX |
| HyperX | Cloud II Wireless, Cloud Alpha Wireless, Cloud Alpha 2 Wireless, Cloud III S Wireless, Cloud Flight |
| ASUS | ROG Chakram, Gladius, Harpe, Keris, Pugio, Spatha, Strix wireless mice, TUF Gaming M4 Wireless, Omni receiver; ROG Azoth, Falchion, Strix Scope keyboards |
| MCHOSE | M7, L7, A7 V2, A5, K7, G7, G3 mice; X9, R9, V9 headsets; K87, G98 Pro, G75 Pro keyboards |
| Jabra, Plantronics | Headsets on a Jabra Link 380 / 390 or a Plantronics BT600 adapter |
| Controllers | Xbox (adapter, cable, Bluetooth), DualSense, DualShock 4, GameSir, FlyDigi, 8BitDo (D-input mode), BEITONG, LeadJoy, ROG Raikiri II |
| Smaller brands | Endgame Gear, AULA, AJAZZ, EPOMAKER, Royal Kludge, NuPhy, VGN, ATK, Pulsar, LAMZU, Glorious, Keychron and many more |
| Bluetooth | Any headset, earbuds, speaker, mouse, keyboard or controller whose battery Windows shows |

Some of these have only been read the way their protocol is documented, not tried on the real
device yet: their page in Voltray says "Not confirmed on this model yet". If yours shows a
wrong level, or isn't found, use **My device isn't recognised…** (right-click the tray icon).

A gaming device that isn't listed can often still be read: **Add a device** listens to what it
sends for 30 seconds (read only) and learns where its battery level is.

The full list, with how each one is read, is in [app/README.md](app/README.md#supported-devices).

## Thanks

Voltray reads devices the way these open-source projects documented them:
[HeadsetControl](https://github.com/Sapd/HeadsetControl) (headsets),
[Solaar](https://github.com/pwr-Solaar/Solaar) (Logitech HID++),
[LGSTrayBattery](https://github.com/andyvorld/LGSTrayBattery) (the G HUB connection),
[openrazer](https://github.com/openrazer/openrazer) (Razer),
[rivalcfg](https://github.com/flozz/rivalcfg) (SteelSeries mice),
[G-Helper](https://github.com/seerge/g-helper) (ASUS mice), and the Linux kernel's
hid-corsair-void driver.

## Build

| Folder | What it is |
|---|---|
| [`app`](app) | The tray app, in Rust. Windows-only code is behind `#[cfg(windows)]`; the rest (parsing, drawing, texts) builds and tests on Linux too |
| [`installer`](installer) | The setup wizard (NSIS): per user, no admin prompt |
| [`setup`](setup) | `VoltraySetup.exe`, the small setup that downloads the latest release and checks its SHA-256 before running it |
| [`scripts`](scripts) | Release builds |

```sh
(cd app && cargo test)                                          # the app's logic, drawing and texts
(cd app && cargo build --release --target x86_64-pc-windows-gnu)  # cross-compiled from Linux, or on Windows with Rust
./scripts/build_installer.sh                                    # dist/VoltraySetup-<version>.exe (needs NSIS)
```

Every behaviour in detail: [app/README.md](app/README.md). To help, add a device or translate:
[CONTRIBUTING.md](CONTRIBUTING.md).

## License

GPL-3.0: you can use, study, change and share Voltray; a copy you share, changed or not,
must stay open source under the same license. See [LICENSE](LICENSE).
