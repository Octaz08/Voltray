<p align="center">
  <img src="docs/icon.png" width="88" alt="">
</p>

<h1 align="center">Voltray</h1>

<p align="center">
  <b>Battery levels for your wireless gear, right on the Windows 11 taskbar.</b><br>
  Headset, mouse, keyboard, controller and earbuds, from every brand, side by side.<br>
  No brand software needed. Free and open source, and nothing about you leaves your PC.
</p>

<p align="center">
  <a href="https://github.com/Octaz08/voltray/releases/latest/download/VoltraySetup.exe"><img src="docs/download.webp" width="312" alt="Download for Windows 11"></a>
</p>

<p align="center">
  <sub>Windows 11 (64-bit) · 7 languages · open source (GPL-3.0) · formerly Battery Tray</sub>
</p>

<p align="center">
  <a href="docs/voltray.mp4"><img src="docs/video.webp" alt="Voltray in 21 seconds: a headset at 80%, a controller at 61%, a keyboard at 42% and a mouse at 18%, side by side on the taskbar"></a><br>
  <sub><a href="docs/voltray.mp4">Watch it with sound</a> (21 seconds)</sub>
</p>

<p align="center">
  <img src="docs/hero.webp" alt="Voltray's main window with four devices, and the panel that opens from the taskbar">
</p>

## With or without G HUB and GG

Voltray reads your devices itself, straight from their receiver, their cable or Bluetooth,
so you don't need any brand software. If you like G HUB or SteelSeries GG, keep them:
Voltray works alongside them, and puts every brand in one place.

<p align="center">
  <img src="docs/brands.webp" alt="Five taskbar icons side by side: a SteelSeries headset, a Logitech mouse, an Xbox controller, SteelSeries earbuds with a level for each side, and a Razer keyboard">
</p>

- **No brand software needed.** Voltray asks the receiver, the cable or Windows' Bluetooth
  for the level, with requests that only read. A gaming device it doesn't know yet can
  often be learned with **Add a device**.
- **Every brand, one row.** G HUB shows Logitech, GG shows SteelSeries, Synapse shows
  Razer, and Windows keeps Bluetooth levels in Settings. Voltray puts them all on the
  taskbar, where you see them without opening anything.
- **Keep your brand app if you like it.** When G HUB is open, Voltray shows its number, so
  the two never disagree, and checks it against the receiver's own reading. SteelSeries GG
  works the same way, for the Arctis Nova 5 / 5X so far. For Logitech mice that only
  report a voltage, Voltray learns G HUB's curve while it runs, so the numbers still match
  once you close it.
- **Made for games.** A reminder to plug in what won't last when a game starts, a small
  overlay when something gets low, and alerts that wait until you leave a full-screen game.
- **Light and quiet.** A 1.4 MB setup and one small program: no driver, no Windows
  service, no admin rights, no account.

## On your taskbar

Each device gets its own small icon, with a ring that shows its level. Click one for the
panel: every device, its level and roughly how long it has left.

- **White** is fine, **amber** is your warning level (20% unless you change it), **red** is
  10% or less, **green** is charging.
- Four looks: the ring, icon and bar, icon and number, or just one icon for all your
  devices, with the device's picture small, medium or large.

<p align="center">
  <img src="docs/taskbar.webp" alt="The four taskbar looks: ring, icon and bar, icon and number, just one icon">
</p>

## Before you play, and while you play

You can't see the taskbar in a full-screen game, so Voltray can come to you:

- **Charge before you play**: when a game starts, one card lists what won't last the
  session, then goes away after 10 seconds.
- **In-game overlay**: a short alert in a corner of the game when a battery gets low, or
  your levels all the time, in **Minimal** or **Detailed**. Set it up on a pretend game
  screen that changes as you click. It can stay out of your streams and recordings.

Both are off until you turn them on.

<p align="center">
  <img src="docs/in-game.webp" alt="A game screen with the charge reminder, a red headset alert, and the overlay in Detailed and Minimal">
</p>

## A page for each device

The last 24 hours or 7 days, the time left, how much it uses an hour and when it was last
charged. **Battery health** shows how long a full charge lasts, month by month, so you see
the battery wear over time. **How it's read** says where the number comes from and whether
it matches G HUB or GG.

Rename a device, give it its own icon and colour, or set its own warning level and sound.

<p align="center">
  <img src="docs/device.webp" alt="A headset's page: battery history, time left, battery health month by month, and how it's read">
</p>

## Alerts that wait for your game

- A Windows notification when a battery gets low, again at 10%, and when it's charged if
  you want. Two devices low at once? One notification lists both, lowest first.
- **Quiet while a game is full screen**: alerts wait until you're back, unless something is
  about to die.
- **Evening check**: one reminder at 22:00 for anything that won't last tomorrow.

<p align="center">
  <img src="docs/alerts.webp" alt="The Alerts page: a level for each device, low battery alerts, and quiet while you play">
</p>

## When your device isn't on the list

**Add a device** listens for 30 seconds while you turn your device off and on, then asks
which number looks like its battery. It only listens: nothing is ever sent to your device,
and the keys you press are ignored.

<p align="center">
  <img src="docs/add-a-device.webp" alt="Add a device: picking the number that looks like the battery">
</p>

Still not right? **My device isn't recognised…** shows the few lines that help add it (its
model, its USB ids, what the scan heard) and opens a GitHub issue with them filled in. You
see every line first, and nothing is public until you press **Submit** on GitHub.

<p align="center">
  <img src="docs/report.webp" alt="My device isn't recognised: pick the device and the problem, then see exactly what GitHub will get">
</p>

## Light or dark, in 7 languages

It follows your Windows theme and language, or you can pick them: English, Français, Deutsch, Español,
Português (Brasil), Polski, 简体中文.

<p align="center">
  <img src="docs/theme.webp" alt="The main window in dark and light">
</p>

## What it reads, and what it does

Voltray is open source, so you don't have to take anyone's word for any of this: every line
of it is in this repository.

**It reads**

- The battery level and charging state of your devices, from their USB dongle or cable,
  with requests that only ask. It never sends a device anything that changes it: no
  lighting, DPI, sleep timer or firmware. Two go a step further: a Plantronics adapter has to
  be greeted before it answers, and a PlayStation controller on Bluetooth switches to its full
  reports, only if you turn on **Show its level**.
- What Windows already knows: Bluetooth battery levels and Xbox controllers.
- What AirPods and Beats broadcast over Bluetooth: a level for the left one, the right one and the
  case, in steps of 10%. Voltray only listens, while yours are connected to the PC.
- G HUB's numbers, and SteelSeries GG's for the Arctis Nova 5 / 5X so far, when they're
  running, through their local connection on this PC.

**It keeps, on your PC only**

- Its settings, in `HKCU\Software\Voltray`.
- 8 days of battery levels and 24 months of battery health, in `%LOCALAPPDATA%\Voltray`.

**It never**

- Sends anything about you or your devices. There's no account, no statistics and no
  crash report, so there's nothing to opt out of.
- Asks for admin rights, listens on a network port or installs a Windows service.
- Goes online, unless you turn on updates in Settings (off by default). Then it asks GitHub
  once a day for a new version, and only installs a download whose SHA-256 matches the one
  GitHub lists.

## Devices

Hundreds of models from more than 60 brands, plus anything Bluetooth that Windows shows a
battery for.

| | Brands and models |
|---|---|
| Headsets | **SteelSeries** Arctis Nova 7 / 5 / 3P / Pro Wireless, Arctis 7+ / 1 / 7 / 9 / Pro, GameBuds · **Logitech** G533 to G935, PRO X Wireless, PRO X 2, G522, G325 · **ASTRO** A20 X, A50 X, A50 Gen 5 · **Corsair** VOID, HS70, HS80, Virtuoso, HS80 MAX · **HyperX** Cloud II, Alpha, Alpha 2, III, Flight, Stinger · **Razer** BlackShark V2 HyperSpeed, Kraken V4 · **JBL** Quantum · **Audeze** Maxwell · **ASUS** ROG Pelta, Delta · **Sony** INZONE H5, H9 II, PULSE Elite and Explore · **MCHOSE** X9, R9, V9 · **Jabra** and **Plantronics / Poly** on their USB adapter |
| Mice | **Logitech** on a Lightspeed, Unifying or Bolt receiver · **Razer** Viper, DeathAdder, Basilisk, Cobra, Naga, Orochi · **SteelSeries** Aerox, Prime, Rival · **Corsair** Dark Core, M65, M75, Sabre, Scimitar · **HyperX** Pulsefire · **ASUS** ROG Chakram, Gladius, Harpe, Keris · **Glorious**, **LAMZU**, **WLmouse**, **G-Wolves**, **Pulsar**, **VXE**, **ATK**, **VGN**, **Ninjutso**, **Finalmouse**, **VAXEE**, **Keychron**, **Cooler Master**, **ROCCAT**, **NZXT**, **Attack Shark**, **MCHOSE**, **Endgame Gear** and more |
| Keyboards | **Logitech** G915, MX · **Razer** BlackWidow, DeathStalker · **Corsair** K57, K65 Plus, K70, K100 Air · **ASUS** ROG Azoth, Falchion, Strix Scope · **MCHOSE**, **AULA**, **AJAZZ**, **EPOMAKER**, **NuPhy**, **VGN**, **Royal Kludge**, **Alienware** Pro Wireless and more · **Keychron** over Bluetooth |
| Controllers | **Xbox** (adapter, cable, Bluetooth) · **PlayStation** DualSense, DualSense Edge, DualShock 4 (cable or Bluetooth) · **GameSir**, **FlyDigi**, **BEITONG**, **LeadJoy**, **8BitDo**, **ASUS** ROG Raikiri II |
| Bluetooth | Any headset, earbuds, speaker, mouse, keyboard or controller whose battery Windows shows (AirPods, Galaxy Buds, JBL and Bose speakers…) |

**Tried on real devices so far:** an Arctis Nova 5, a Logitech PRO Wireless mouse, an Xbox
controller and a PS5 controller over Bluetooth, AirPods Pro 2, and a Bluetooth keyboard. All the others are read the way their
protocol is documented, with requests that only ask, but haven't been tried with Voltray
yet: their page says "Not confirmed on this model yet" and asks **Is this level right?** Answer
Yes or No: you see a short report, and you choose whether to post it on GitHub or Discord. That's
how a model gets its green tick for everyone.

**PS5 and PS4 controllers over Bluetooth** don't give their level until an app asks. Voltray
shows them as connected, with a **Show its level** switch on their page, off until you turn it
on, because some older games stop seeing the controller until it reconnects.

Every model, and how each one is read: [app/README.md](app/README.md#supported-devices).

## Install

<img src="docs/setup.webp" width="380" align="right" alt="The setup: Install Voltray, with Start with Windows ticked">

1. [Download `VoltraySetup.exe`](https://github.com/Octaz08/voltray/releases/latest/download/VoltraySetup.exe).
2. Run it and click **Install**. It gets the latest version from this page, checks it
   against GitHub's SHA-256 fingerprint, and installs it for you only, with no admin prompt.
3. Windows SmartScreen may warn because the app isn't signed yet: click **More info**, then
   **Run anyway**.

Each device's icon goes on the taskbar by itself. Drag an icon into the `^` menu to hide
it, and it stays where you put it.

**To update:** run the setup again, or choose **Ask me** or **Automatic** under Settings ›
Updates. Your settings stay.

**Coming from Battery Tray?** Run `VoltraySetup.exe`: it removes Battery Tray and brings
your settings, history and Start with Windows over to Voltray.

**To remove it:** Settings › Apps › Installed apps › **Voltray** › Uninstall.

<br clear="right">

## Questions

<details>
<summary><b>Windows says it protected my PC</b></summary>

That's SmartScreen: the app isn't code-signed yet. Click **More info**, then **Run anyway**.
To check you have the real file, compare its SHA-256 with the one in the
[release notes](https://github.com/Octaz08/voltray/releases/latest)
(`certutil -hashfile VoltraySetup.exe SHA256`). The setup then checks the version it
downloads by itself, and won't run a file that doesn't match.
</details>

<details>
<summary><b>Do I need G HUB, SteelSeries GG or Razer Synapse?</b></summary>

No. Voltray reads the devices itself. If G HUB is running, it uses G HUB's numbers so
both always match, and the same goes for SteelSeries GG with the Arctis Nova 5 / 5X so far.
</details>

<details>
<summary><b>Will it slow down my games?</b></summary>

It checks your devices every 20 seconds, and shows nothing over your game unless you turn
on the overlay or the charge reminder. Its alerts wait until you leave a full-screen game.
</details>

<details>
<summary><b>Why is it free?</b></summary>

It's a side project, open source under GPL-3.0: it stays free, with no ads and no
account, and anyone can check what it does.
</details>

<details>
<summary><b>My device doesn't show up</b></summary>

Try **Add a device** in the main window. If that doesn't find it, right-click an icon and
choose **My device isn't recognised…**: it fills in a GitHub issue for you. Not sure what to
pick? Ask on [Discord](https://discord.gg/wQ2g4DVhbM).
</details>

## Get help, or help make it better

**[Join the Voltray Discord](https://discord.gg/wQ2g4DVhbM)** to ask a question, say how
your device does, or suggest something. Bugs and devices to add still go on GitHub, so
nothing gets lost:

- **A device that isn't read, or reads wrong:** **My device isn't recognised…** in the
  tray menu.
- **Something doesn't work:** right-click an icon, **Fix a problem…**, or open an
  [issue](https://github.com/Octaz08/voltray/issues).
- **Code or a new device:** see [CONTRIBUTING.md](CONTRIBUTING.md).
- **A security problem:** see [SECURITY.md](SECURITY.md), please don't open a public issue.

## Thanks

Most devices are read the way these open-source projects worked them out:
[HaloBattery](https://github.com/HeyOkay/HaloBattery),
[BatteryHub](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor) and
[its Rust version](https://github.com/ferloom/Wireless-Device-Battery-Monitor),
[HeadsetControl](https://github.com/Sapd/HeadsetControl) (headsets),
[Solaar](https://github.com/pwr-Solaar/Solaar) (Logitech HID++),
[openrazer](https://github.com/openrazer/openrazer) (Razer),
[rivalcfg](https://github.com/flozz/rivalcfg) (SteelSeries mice),
[G-Helper](https://github.com/seerge/g-helper) (ASUS mice), and the Linux kernel's
hid-corsair-void driver.

## Build it yourself

It's written in Rust. The app's logic, drawing and texts build and test on Linux too; the
Windows exe is cross-compiled or built on Windows.

```sh
(cd app && cargo test)
(cd app && cargo build --release --target x86_64-pc-windows-gnu)
./scripts/build_installer.sh    # dist/VoltraySetup-<version>.exe (needs NSIS)
```

How it's put together, and every behaviour in detail: [app/README.md](app/README.md).

## License

[GPL-3.0](LICENSE): you can use, study, change and share Voltray. A copy you share,
changed or not, must stay open source under the same license.
