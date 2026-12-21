<p align="center">
  <img src="docs/icon.png" width="88" alt="">
</p>

<h1 align="center">Battery Tray</h1>

<p align="center">
  <b>The battery of your headset, mouse, controller and earbuds, right on the Windows 11 taskbar.</b><br>
  Free, small, and it works offline. No brand software needed.
</p>

<p align="center">
  <a href="https://github.com/Octaz08/battery-tray-releases/releases/latest/download/BatteryTraySetup.exe"><img src="docs/download.png" width="312" alt="Download for Windows 11"></a>
</p>

<p align="center">
  <img src="docs/hero.png" alt="Battery Tray's main window with four devices, and the panel that opens from the taskbar">
</p>

## New in 0.17

- **[In-game overlay page](#your-batteries-over-your-game)**: set up the overlay on a pretend
  game screen and see the result as you go.
- **Rings on the device cards**: each level is a ring with the number inside, and a bolt
  while it charges.
- **[Centred taskbar icons](#on-your-taskbar)**: the device's picture now sits right in the
  middle of its icon, in every look and at every size. Pick it small, medium or large.
- **[One setup for every version](#install)**: `BatteryTraySetup.exe` always installs the
  latest version and checks the file before running it.
- Start Battery Tray again from the Start menu and its main window opens.

## On your taskbar

Each device gets its own small icon with its level, so you know where you stand without
opening anything. Click an icon for the panel: every device, its level and roughly how long
it has left.

- **White** is fine, **amber** is your warning level (20% unless you change it), **red** is
  10% or less, **green** is charging.
- Pick the look you like: icon and number, ring, icon and bar, or just one icon for all
  your devices, with the device's picture small, medium or large. It always sits right in
  the middle of its icon.

<p align="center">
  <img src="docs/taskbar.png" alt="The four taskbar looks: icon and number, ring, icon and bar, just one icon">
</p>

## A page for each device

Open Battery Tray to see the last 24 hours and 7 days of each battery, the time it has
left and when it was last charged. Rename a device, give it its own icon and colour, or
set its own warning level and sound.

<p align="center">
  <img src="docs/device.png" alt="A mouse's page: battery history, time left, name, icon, colour and alerts">
</p>

## Your batteries over your game

In a full-screen game you can't see the taskbar, so Battery Tray can show your batteries in
a corner of the game: a short alert when one gets low, or the levels all the time. It's off
until you turn it on.

Set it up on a page with a pretend game screen: pick **Minimal** or **Detailed**, the
corner, the size and the devices, and the screen shows the result right away. Click a corner
of the screen to move it there, or **Try it on my screen** to see the real thing.

<p align="center">
  <img src="docs/overlay.png" alt="The In-game overlay page: a pretend game screen with the overlay in its corner, and its choices">
</p>

## Alerts that wait for your game

- A Windows notification when a battery gets low and, if you want, when it's charged.
- **Quiet while a game is full screen**: alerts wait until you're back, unless something is
  about to die.
- **Evening check**, also off until you turn it on: one reminder at 22:00 for anything that
  won't last tomorrow.

<p align="center">
  <img src="docs/alerts.png" alt="The Alerts page in light: low battery, games and reminders">
</p>

## It learns new devices

Not on the list? **Add a device** listens for 30 seconds while you turn your device off and
on, then asks which number looks like its battery. It only listens: nothing is ever sent to
your device, and the keys you press are ignored.

<p align="center">
  <img src="docs/add-a-device.png" alt="Add a device: picking the number that looks like the battery">
</p>

## Light or dark, like Windows

It follows your Windows theme, or you can pick one.

<p align="center">
  <img src="docs/theme.png" alt="The main window in dark and light">
</p>

## Supported devices

| Brand | Devices |
|---|---|
| SteelSeries | Arctis Nova 7, Nova 5, Nova 3P / 3X, Nova Pro Wireless, Arctis 7+, Arctis 1 / 7 / 9 / Pro Wireless, GameBuds (USB dongle) |
| Logitech | Mice and keyboards with a Lightspeed, Unifying or Bolt receiver (uses G HUB's numbers when G HUB is running) |
| Razer | Wireless mice and keyboards on their HyperSpeed dongle or cable: Viper, DeathAdder, Basilisk, Cobra, Naga, BlackWidow V3 / V4 HyperSpeed and more |
| Controllers | Xbox controllers (adapter, cable or Bluetooth), DualSense and DualShock 4 |
| Bluetooth | Any headset, earbuds, speaker, mouse, keyboard or controller that shows a battery level in Windows Settings (AirPods, Galaxy Buds, JBL and Bose speakers, for example) |

Not on the list? **Add a device** can learn many gaming devices by listening to them.

## Install

<img src="docs/setup.png" width="380" align="right" alt="The setup: Install Battery Tray, with Start with Windows ticked">

1. [Download `BatteryTraySetup.exe`](https://github.com/Octaz08/battery-tray-releases/releases/latest/download/BatteryTraySetup.exe).
2. Run it and click **Install**. It gets the latest version from this page, checks it
   against GitHub's SHA-256 fingerprint, and installs it for you only, with no admin prompt.
3. Windows SmartScreen may warn because the app isn't signed yet: click **More info**, then
   **Run anyway**.

Each device's icon goes on the taskbar by itself. Drag an icon into the `^` menu to hide
it, and it stays where you put it.

The setup only contacts GitHub when you click **Install**, and sends nothing about you.
What changed in each version is in the [release notes](https://github.com/Octaz08/battery-tray-releases/releases).

**To update:** run `BatteryTraySetup.exe` again. If you already have the latest version, it
says so. Your settings and icon positions stay.

**To remove it:** Settings › Apps › Installed apps › **Battery Tray** › Uninstall.

<br clear="right">

## Privacy

Battery Tray reads battery levels on your PC and keeps them there. There's no account and
no ads, and your battery history never leaves your PC.

- Nothing is sent anywhere unless you choose to share something under **Help improve
  Battery Tray**. Each choice asks first, turns off in one click, and **Delete what this PC
  sent** erases it.
- Before anything is sent, folder paths, your user name, your PC name and Bluetooth names
  are removed.
- Your devices are only read. Battery Tray never changes their lighting, DPI or settings.
- No admin rights, no driver, no Windows service.

## Questions

<details>
<summary><b>Windows says it protected my PC</b></summary>

That's SmartScreen: the app isn't code-signed yet. Click **More info**, then **Run anyway**.
To check you have the real file, compare its SHA-256 with the one in the release notes
(`certutil -hashfile BatteryTraySetup.exe SHA256`). The setup then checks the version it
downloads by itself, and won't run a file that doesn't match.
</details>

<details>
<summary><b>Do I need G HUB, SteelSeries GG or Razer Synapse?</b></summary>

No. Battery Tray reads the devices itself. If G HUB is running, it uses G HUB's numbers so
both always match.
</details>

<details>
<summary><b>Will it slow down my games?</b></summary>

No. It's one small program that checks the levels every 20 seconds.
While a game is full screen, its alerts wait until you're back.
</details>

<details>
<summary><b>My device doesn't show up</b></summary>

Try **Add a device** in the main window. If that doesn't find it, right-click an icon and
choose **Fix a problem…**, or open an [issue](https://github.com/Octaz08/battery-tray-releases/issues)
with the name of your device.
</details>

## Problems or ideas

Right-click an icon and choose **Fix a problem…**, or open an
[issue](https://github.com/Octaz08/battery-tray-releases/issues).

<sub>Made for Windows 11 (64-bit).</sub>
