# Voltray

Shows the battery level of your headset, earbuds, mouse, keyboard, controller and
speaker in the Windows 11 notification area: one icon per device, a small drawing of it
inside a **ring** that shows its level, so each device is easy to spot. **Make it yours**
offers three other looks with the same drawings: the device over a thin **bar**, over the
**number**, or **just one icon** for the device that needs it most ("+2" for the others).
If you had Battery Tray before, your taskbar keeps the look it had.

- **White** – normal · **amber** – 20% or less · **red** – 10% or less · **green** – charging
  (in the ring and the bar, the device itself stays white or black while it charges)
- An icon only shows while its device is connected: switch the headset off or
  disconnect the controller and its icon goes away (after about 45 s), then comes
  back when it reconnects. Untick **Hide devices that are off** in the menu to keep
  them shown in grey instead.
- In the window, a Bluetooth device or PlayStation controller that's off stays, greyed,
  with its last level; after a restart too, if it was used in the last three days.
- **Left-click** an icon for the panel: one tip when a device needs charging, for the
  one that runs out first ("Plug in your mouse now: about 3 h left, and it's full by
  20:10"), then every device with its
  level, a bar and its state or time left (once it has run for about 20 minutes). It
  follows the light/dark theme and closes when you click elsewhere or press Esc.
  **Open Voltray** and **Settings** are at the bottom; click a device to open its page.
  *Compact* in Make it yours makes its rows shorter.
- Hover an icon for the device name and status; **right-click** for the menu: **Open
  Voltray**, each device, **Show** (which device types get an icon), **Hide devices that
  are off**, the two alert switches, **In-game overlay**, refresh, **Start with Windows**, **Fix a
  problem…**, quit. When every device is off, the icon keeps the last level it saw ("Headset 47%,
  asleep").
- **Nap-aware**: a mouse or headset that stops answering for a moment (it naps when you
  don't use it) keeps its level for 2 minutes instead of flickering to grey.
- **Charging, guessed**: Bluetooth devices don't say when they're charging, so when the
  level goes up the device shows as charging (for 40 minutes after the last rise).
- **Instant start**: the last levels seen (12 hours at most) show right away at sign-in,
  until the devices answer; no alert fires before they do.
- Starts with Windows by default (turned on the first time it runs); untick
  **Start with Windows** in the menu to stop that.
- **Low battery alerts** and **Alert when charged** (menu, both off until you tick
  them): a Windows notification when a device drops to the low threshold, again at
  10%, and when a charging device reaches 100% (or is unplugged at 95% or more). The
  low one shows a level bar and the time left, with **Snooze** and **Dismiss**. A second
  device never covers the first: while a "battery low" notification is still there (on
  screen or in the notification centre), the next device joins it ("2 devices are low",
  one line each, lowest first), and a device you plug in leaves it quietly; the same for
  "charged". With
  *Do not disturb* on, Windows keeps them in the notification centre without a banner;
  to let them through, add Voltray to the priority list in Settings › System ›
  Notifications.
- **Earbuds** that tell left and right apart (Arctis GameBuds so far) show both: the left half of
  the ring is the left one, the right half the right one, each filling from the bottom in
  its own colour; the bar look has a short bar under each. One that's in its case is grey.
  The panel lists left and right too. The number, the alerts and the history follow the
  lower one.
- Icons follow the light/dark taskbar theme and are drawn for the exact icon size (Windows
  caps tray icons at 16 px at 100% scale, 20 px at 125%, 24 px at 150%), with every edge on
  a whole pixel and fewer details at the smallest sizes, so they stay sharp. A small bolt
  in the corner means charging. Numbers are in bold Segoe UI Variable, drawn by Windows
  like the clock.
- Icons appear on the taskbar, not hidden under the `^` arrow. Drag one into the `^`
  menu (or back out) and it stays where you put it, across restarts and updates.
- Refreshes every 20 s, and right away when a dongle or Bluetooth device connects
  or the PC wakes from sleep.
- Works offline, and sends nothing. It only goes online if you turn on updates
  (see [Security](#security)).

## The Voltray window

**Open Voltray** (panel, menu, or a click on a device in either) opens the main
window. It follows the light/dark app theme, or the one chosen in Make it yours.

- **Devices**: a card per device, most urgent first (or by name, or in your order: drag a
  card to move it): its level as a ring with the number inside (a bolt while charging), the
  last hours of use as a small chart (up to 24; the time it was off takes no room) and
  the time left.
  A tip at the top says when one needs charging, with **Remind me at 22:00** (or in an hour).
  **⋯** on a card: rename, change icon or colour, **Hide** (left out of the taskbar, the
  panel, the overlay and alerts until shown again; hidden devices wait under the list).
- **A device's page** (click its card): the battery history over **24 hours** or
  **7 days** (only the time it was on, a faint line between two uses or two days),
  with the warning level as a dashed line; how long it has left, how much
  it uses an hour, when it was last charged and how long a full charge lasts (these
  appear once there is enough history).
  **Battery health**: how long a full charge lasts, month by month, over the last 12
  months, measured only from the time the device is on and dropping (charging, nights
  and gaps of more than 25 minutes don't count). The first number needs about three
  hours of use spread over a week; the bars compare months once there are two. It says
  how precise it can be: *Precise* for devices that give exact levels and say when they
  charge (SteelSeries), *Good* when the level comes from the battery's voltage (Logitech),
  *Rough* when charging is only guessed or the level moves in big steps (Bluetooth,
  learned devices). It stays on this PC: `%LOCALAPPDATA%\Voltray\health.tsv`, one
  line per device and month, 24 months kept, never sent or put in a report.
  **How it's read** says where the number comes from and, for SteelSeries and Logitech,
  **Checked**: with SteelSeries GG or G HUB open, the app's number is shown and the dongle's or
  receiver's own reading is compared with it (a tick when they agree, an amber dot with both
  numbers when they don't); with the app closed, only the device is read.
- **Make it yours**: rename it, pick its icon and colour, and turn its taskbar icon off
  (it stays in the panel and the window). The new name and icon show everywhere in the
  app; the diagnostics report keeps the name the device reports.
- **Alerts for this device**: low battery alert on or off, the level it warns at (5% to
  50%; the taskbar icon turns amber and the overlay's orange alert fires at the same
  level), the notification sound, and "Tell me when it's charged". Until you change
  them, devices follow the **Alerts** page.
- **Add a device**: what's plugged in, the devices already shown marked *Added*. A gaming
  device Voltray can't read yet can be **learned**: pick it, **Start the scan**, and
  turn it off and on while Voltray listens for 30 seconds; then pick the number that
  looks like its battery (the one that changed when it woke up comes first). From then
  on it's read like the others (source *Learned*). The scan only listens: nothing is sent
  to the device, only its vendor-defined HID interfaces are opened (never the ones that
  carry keys or movement), and what's heard is kept as a few numbers per byte, in memory,
  for that scan only. A device that only answers its own software can't be learned.
  Learned devices are saved under `HKCU\Software\Voltray` (`Learned`). Once a new version can read
  a learned device by itself, it shows once, read the new way.
- **My device isn't recognised** (from Devices, Add a device, Settings or the tray menu): pick the
  device and what's wrong, and see exactly what GitHub will get
  ([details](#my-device-isnt-recognised)).
- **Alerts**: the low battery alert and its level, **Tell me when it's charged**, **Quiet
  while a game is full screen** (on: alerts wait until you leave the game, unless a device
  is at 5% or has less than 15 minutes), **Charge reminder when a game starts** (off: a few
  seconds after a game fills the screen, one card lists every device under your level,
  30% by default, for 10 seconds; once per game, works with the overlay off), the in-game
  overlay, and the **Evening check at 22:00** (off: one notification for anything that
  won't last tomorrow).
- **In-game overlay**: a pretend game screen (sunset, crosshair, health, ammo, minimap)
  with your overlay on it, drawn from your devices; every choice below changes it at
  once, and clicking a corner of that screen moves the overlay there. **Minimal** and
  **Detailed** are shown side by side as small examples; **Try it on my screen** shows the
  real overlay for 10 seconds. The tray right-click keeps the quick list.
- **Make it yours**: the taskbar style (ring, icon and bar, icon and number, just one
  icon), the **Icon size** (small, medium, large: how much of the icon the device's picture
  takes; Windows sets the icon's own size), **Battery colours** or **each device's own
  colour** (amber, red, green and grey still win), the theme (same as Windows, light, dark)
  and the panel (compact, detailed).
- **Settings**: **Start with Windows**, **Hide devices that are off**, **Language** (*Same as
  Windows*, the default, English when Voltray doesn't speak it; or *English*, *Français*, *Deutsch*, *Español*,
  *Português (Brasil)*, *Polski*, *简体中文*. The
  diagnostics report always stays in English so it can be pasted in a GitHub issue),
  **Updates** (*Off*, the default; *Ask me*; or
  *Automatic*, asked first when you turn them on: once a day Voltray asks GitHub
  for the latest release. *Ask me* shows a notification and a banner with **Update now**;
  *Automatic* installs it by itself when you're not in a game. Either way the new setup is
  downloaded from Octaz08/voltray, checked against the SHA-256 GitHub lists
  for it (no fingerprint or a different file: nothing runs), run silently, and Voltray
  comes back on the new version with your settings and history. No admin prompt), Fix a
  problem, My device isn't recognised, the diagnostics report, Report a problem on GitHub.

**Without a mouse or a screen:** Tab and Shift+Tab move from button to button, arrows inside a
list or a slider, Enter or Space press, Esc goes back. A device's menu has *Move back* and *Move
on one place* instead of dragging. Screen readers (Narrator, NVDA) read every button, switch,
slider and device, in the main window and in the panel.

The history stays on this PC: `%LOCALAPPDATA%\Voltray\history.tsv`, one line per
change (or every 10 minutes), 8 days kept. It is never sent and never put in a report.
Each device's choices are saved under `HKCU\Software\Voltray` (`Devices`).

## In-game overlay

In a game you can't see the taskbar, so Voltray can show your batteries on top
of the game instead. It's off until you turn on **Show batteries in games**, on the
**In-game overlay** page of the window or in the menu (**In-game overlay** there has every
choice as a quick list).

- **When**: *Only when low, for 10 seconds* (default) slides a card in from your
  corner when a device reaches the amber level (20%, same as the taskbar, or your
  `--low`) and again at 10% in red, with one soft pulse; a thin line counts the 10
  seconds. An alert that comes up outside a game waits for the next game, and is
  dropped if you charge the device first. *Always on screen* keeps the levels in the
  corner while you play.
- **Style**: *Minimal* (the device in a ring that shows its level, and the percentage)
  or *Detailed* (name, percentage and time left).
- **Corner** (top left by default), **Screen** (*With the game*, the default, follows
  the game to whichever screen it's on; or the main screen, or a set screen, numbered
  as in Settings › System › Display), **Size** (small, medium, large; it also follows
  each screen's scale).
- **Devices**: every device that has an icon, ticked unless you untick it. A device
  that connects for the first time starts ticked; one you untick stays unticked.
- **Games**: it shows only while a program fills a whole screen. Browsers, video
  players, slide shows, remote desktop and Windows' own screens never count. Programs
  it found are listed here; untick one to skip it. The list stays on this PC.
- **Hide from streams and recordings** (off by default): the overlay is left out of
  streams, recordings and screenshots, so only you see it. **Sound with the red
  alert** is off by default. **Try it on my screen** (**Preview** in the menu) shows it for
  10 seconds.
- It is an ordinary window that Windows draws on top: it never takes focus, clicks go
  through to the game, and nothing is injected into the game. That works in
  borderless and windowed games; a few games in true (exclusive) fullscreen hide it.
  The window only exists while the overlay (or the charge reminder) is on: with both
  off, nothing is drawn on top of games at all.
- Games with a kernel anti-cheat (Vanguard, EasyAntiCheat, BattlEye, FACEIT…) can
  look at windows drawn over them. If you'd rather not take any chance, leave the
  overlay and the charge reminder off (the default), and leave **Hide from streams and
  recordings** off.
- **Charge reminder when a game starts** (Alerts page, off by default) uses the same
  window, corner, size and screen: one card, "Charge before you play", with every ticked
  device that's under your level and not charging, lowest first. The low alerts waiting
  for that game are folded into it.

## Supported devices

| Source | How it's read | Devices |
|---|---|---|
| SteelSeries headsets (USB dongle / base station) | **SteelSeries GG's own number** when GG is open (Arctis Nova 5 / 5X so far), double-checked against the dongle; otherwise the SteelSeries HID protocol, per model | Arctis Nova 7 / 7X / 7P (all revisions), Nova 5 / 5X, Nova 3P / 3X Wireless, Nova Pro Wireless, Arctis 7+, Arctis 1 / 7X / 7P, Arctis 7 / Pro (2019, GameDAC), Arctis 9, Arctis Pro Wireless, Arctis GameBuds |
| Logitech mice and keyboards | **G HUB's own numbers** when G HUB is running (through its local connection, so the tray always matches G HUB); otherwise HID++ 2.0 through a Lightspeed, Unifying or Bolt receiver, or over the USB cable | Anything with a battery feature: G Pro, Superlight, G502 / G703 / G903 Lightspeed, MX series, G915, etc. |
| Logitech headsets (their own USB dongle) | **G HUB's own number** when G HUB is running; otherwise HID++ 2.0 straight from the dongle: the battery's voltage (feature 0x1F20), turned into a percentage with each model's curve, then G HUB's own curve once it has been learned (as for mice) | G533, G535, G633, G635, G733, G933, G935, G PRO / PRO X Wireless |
| Newer Logitech and ASTRO headsets (their own USB dongle) | **G HUB's own number** when G HUB is running; otherwise the battery request each one takes on its dongle | G PRO X 2, PRO X 3, G522, G325, ASTRO A20 X, A50 X, A50 Gen 5 |
| Corsair headsets | The VOID status report (`C9 64`, as the Linux kernel's driver reads it), or the "Bragi" protocol's two reads (battery level and charging) on newer ones; only reads | VOID / VOID PRO / VOID ELITE Wireless, HS70 / HS70 PRO Wireless, HS80 RGB Wireless, Virtuoso RGB, XT and SE, VOID Wireless V2, Virtuoso MAX, HS80 MAX |
| Corsair mice and keyboards | The same two reads through a SLIPSTREAM receiver or on the cable, asked until two answers agree (iCUE uses the same channel) | Dark Core RGB Pro (SE), Harpoon, Ironclaw, Katar Pro, M65 RGB Ultra, M75, Nightsabre, Darkstar, Sabre RGB Pro, Sabre v2 Pro, Sabre v3 Pro, Scimitar Elite; K57, K65 Plus, K70 Pro Mini, K70 Core TKL, K100 Air, Vanguard 96, MAKR 75 |
| HyperX headsets | Each model's battery, charging and "headset connected?" reads | Cloud II Wireless (and Core), Cloud Alpha Wireless, Cloud Alpha 2 Wireless, Cloud III and III S Wireless, Cloud Flight and Flight S, Cloud Stinger 2 and 3 Wireless |
| HyperX mice | The battery read NGENUITY uses | Pulsefire Haste Wireless, Haste 2 Wireless (Core, Mini, S), Saga Pro, Dart |
| SteelSeries mice | The battery request rivalcfg documents (one byte with the level and a charging flag) | Aerox 3 / 5 / 9 Wireless, Prime Wireless, Prime Mini Wireless, Rival 3 Wireless (and Gen 2), Rival 650 Wireless; on the dongle or the cable |
| ASUS mice | The `12 07` battery read G-Helper documents | ROG Chakram / Chakram X, Gladius II Wireless, Gladius III Wireless / Aimpoint, Harpe Ace and Harpe II Ace, Keris Wireless / Aimpoint / II Ace / II Origin, Pugio II, Spatha X, Strix Carry, Strix Impact II Wireless, TUF Gaming M4 Wireless, ROG Omni receiver, ProArt MD301 |
| Mice on a CompX receiver | Two reads in a 17-byte report with a checksum: "is the mouse there?" and its battery | ATK (A9, F1, U2, X1, Y9, Z1…), VXE (R1, MAD R), VGN Dragonfly, Pulsar, older LAMZU, Attack Shark R11 Ultra, Kysona, Scyrox, Redragon M916 Pro, GravaStar, Lofree Hypace, Teevolution, HATOR, DAREU, Hitscan Hyperlight, HECATE and more. A receiver several brands share shows as "Wireless mouse" |
| LAMZU, WLmouse, Glorious, G-Wolves… | One battery read as a USB feature report | LAMZU (Maya X, Orbital, Thorn, Atlantis…), WLmouse Beast X and Sword X, Glorious Model O / O- / D / D- / O 2 / D 2 Pro and Series One Pro Wireless, G-Wolves HSK, HTS, HTX, Fenrir and more, Attack Shark R5 Ultra / R6 / R8, Hitscan Hyperlight X, MCHOSE A5, Arbiter Akitsu, CRDRAKO, LunaFury |
| Attack Shark, Inphic, Delux (1D57 receivers) | Nothing is asked: the mouse sends its level every few seconds, and it counts once it has come twice in a row | Attack Shark X3 Max, X6 / R1, X11, X11 SE, V3 Pro, V6, G3 Pro; Inphic IN6, IN9 Pro, IN10; Delux M900 Pro; IO Nova SE; ARDOR GAMING Fury V2 |
| Other mice | Each brand's own battery read | Ninjutso Sora V2 / V3 / Ten, Sprime PM1, NZXT Lift Elite, Lenovo Legion M410, VAXEE, Pulsar eS, Cooler Master MM712 / MM731, ROCCAT Kone Pro Air, AJAZZ AJ159, HP Professor 1, Keychron (Ultra-Link 8K and Link receivers), VGN Turbo models, Finalmouse UltralightX and Starlight X, Fnatic BOLT, Endgame Gear XM2we / OP1we, EWEADN S9, Royal Kludge M3 and MG6 Pro, Machenike L7 and L9 X1, Fantech Raigor III, Motospeed X6, Press Play ICARUS V2, Thunderobot ML903, Zebronics |
| MCHOSE | The battery read of MCHOSE's own web app, one per family | Mice: M7 Ultra, L7 Ultra (and Ultra+, Pro+), A7 V2 (Pro, Ultra, and their + models), A5 V2 Ultra, K7 Ultra, K7 V2 Ultra+, G7, G3 V2, and newer ones on their cable. Headsets: X9, R9, V9, V9 Turbo, V9 Pro, V9 Pro 2. Keyboards: K87, K87 V3, G98 Pro, G75 Pro. The M7 and L7 Ultra share a receiver, so they share a name |
| Other headsets | Each brand's own battery read | JBL Quantum 350 to 950, Audeze Maxwell and Maxwell 2, Razer BlackShark V2 HyperSpeed, BlackShark V3 X HyperSpeed and Kraken V4, ROG Pelta, Delta II and Delta S Wireless, Sony INZONE H5 and H9 II, PULSE Elite and PULSE Explore on their PlayStation Link adapter, AULA A7Pro |
| Jabra and Plantronics headsets | On their own USB adapter: Jabra's battery read (GN protocol). The Plantronics adapter only answers once it's been greeted, so Voltray says hello to it and to the headset, then asks for the battery; no setting is written | Any headset behind a Jabra Link 380 or Link 390; Evolve2 65 Flex and Evolve3 75 on their cable; Plantronics / Poly headsets behind a BT600 |
| Other keyboards | Each brand's own battery read | AULA F87 Pro, F99 Pro, F75, F108 Pro, MINI60HE MAX and HERO 68 XS (cable); ROG Azoth (and Extreme, X), Falchion, Strix Scope RX TKL, Strix Scope II 96, or any ROG keyboard on the Omni receiver; Keychron keyboards on their receiver, only with modified firmware (see below); VGN N75 V2, V87 V2, V98 Pro V3, V108; dongles on a SONiX chip: AJAZZ AK820 Pro, EPOMAKER P75 / Galaxy100 / TIDE 75, Royal Kludge R75, NuPhy Air75 V2 and Halo75 V2, Lofree Flow2, MSI FORGE, CIDOO, ATK A87 / A98 Pro, WEIKAV, GANSS GS3075T, Meletrix Zoom, Lemokey; Alienware Pro Wireless; Attack Shark X820 Ultra; URX Core75. The AULA ones and the G75 Pro share a receiver, so they show as "Wireless keyboard" |
| Other controllers | The battery read of each brand's own app, on the controller's dongle or cable (Windows only ever says 100% for these). 8BitDo's are only listened to, in D-input mode | GameSir G7 Pro 8K, Cyclone 2 and 3, Nova (and Vision, Pro), Tarantula Pro, T3XS, N3S; FlyDigi Vader 5 Pro, Apex 5; ROG Raikiri II; BEITONG KP20, KP40D, KP70; LeadJoy; 8BitDo Pro 3, Pro 2, SN30 / SF30 Pro, Ultimate 2, 2C and others |
| Xbox controllers | Windows' own game controller battery report (Windows.Gaming.Input): a percentage and whether it's charging | Xbox Wireless Controller and Elite Series 2 on the Xbox Wireless Adapter, a USB cable or Bluetooth, and other pads with a battery that Windows sees as Xbox controllers |
| Razer mice and keyboards | Razer's 90-byte requests as USB feature reports: only "battery level" and "charging?", both read-only; nothing that changes the device is ever sent | Wireless models on their HyperSpeed dongle or their USB cable: Viper V2 / V3 / V4 Pro, Viper Ultimate, DeathAdder V2 / V3 / V4 Pro, Basilisk V3 Pro / X / Ultimate, Cobra Pro, Naga Pro / V2 Pro, Orochi V2, Pro Click, BlackWidow V3 / V4 HyperSpeed, DeathStalker V2 Pro, and more (see `razer.rs`) |
| PlayStation controllers | The battery in the controller's own input reports | DualSense, DualSense Edge, DualShock 4 over USB, or over Bluetooth with the switch on their page (or while Steam or another app has switched them to full reports) |
| Bluetooth | The battery level Windows already shows in Settings › Bluetooth & devices | Any Bluetooth headset, earbuds, speaker, mouse, keyboard or controller that reports one (Xbox controllers, Galaxy Buds, JBL and Bose speakers, The G-Lab Keyz keyboards in Bluetooth mode…) |
| AirPods and Beats | What they broadcast over Bluetooth, only listened to while yours are connected to the PC: a level for the left one, the right one and the case, in steps of 10% | AirPods, AirPods Pro and Beats earbuds; AirPods Max and Beats headphones have one level |
| Learned | A byte in the device's own reports, found by a scan in **Add a device** (read only) | Gaming devices on a 2.4 GHz dongle that send their level by themselves |

**The G-Lab keyboards:** in Bluetooth mode the level comes from Windows. In 2.4 GHz
(dongle) mode there's no published protocol for reading the battery, so switch the
keyboard to Bluetooth, or send a diagnostics report (below) so support can be added.

Bluetooth devices don't report charging, so they never turn green, except Xbox controllers:
Windows' game controller report adds the charging state to the same icon. When an Xbox controller
on Bluetooth is plugged into the PC it switches to its cable; its icon stays and shows the cable's reading.

**Tried on real devices so far:** the Arctis Nova 5 (dongle), the Logitech G PRO Wireless mouse
(receiver, and with G HUB), an Xbox controller, the DualSense and the G-Lab KEYZ ELITE 300
keyboard over Bluetooth. Only these say "Confirmed on this model" with a tick on their page. The
others are read the way their protocol is documented, with requests that only ask, and most say
"Not confirmed on this model yet". The list is in `app/src/tried.rs`.

**Razer:** not tested on real Razer hardware yet. A mouse that's asleep shows as off until it's
moved; keyboards are hidden until Show › Keyboards is ticked. The diagnostics report lists what each
Razer device answered (in the "log" lines) and marks its USB interfaces "Razer, supported (not
confirmed yet)" or "model not in the table", which is what's needed to fix or add a model. Razer
Synapse can stay open.

**Every other brand in the table:** read the way the open-source projects that documented each
protocol read them (HaloBattery, BatteryHub, HeadsetControl, the Linux kernel, rivalcfg, G-Helper),
with requests that only ask. Not tried with Voltray on the real devices yet: their page says
"Not confirmed on this model yet", and the diagnostics report shows what each one answered and
marks its USB interfaces "supported (not confirmed yet)". An answer that doesn't look exactly as
documented (wrong checksum, a level over 100, another app's question) is left out rather than shown.
A device only shows as off once it has answered at least once.

- A device that gives no level while charging keeps its last one. So do mice whose own level jumps up
  as soon as they're plugged in (VXE MAD R, Dark Project ME5 Pro), until they say 100%.
- Some never say when they charge (Audeze Maxwell, older JBL Quantum, PULSE, AJAZZ AJ159, VGN Turbo,
  Fnatic BOLT, most SONiX keyboards, a few Corsair receivers): it's guessed when the level goes up, as over Bluetooth.
- Some headsets lose their connection when they're asked too often, so they're asked less: Razer
  headsets every 5 minutes, the HyperX Cloud Stinger 2 every minute.
- Not read on purpose, because it would take more than a question: Razer BlackShark V3, V3 Pro and V2 Pro
  (2023), Barracuda X and Pro, Endgame Gear's 4K dongles, the MCHOSE K99 V3 (asking can wake it), AULA HERO 68
  Air and V9 Max+.
- Keychron keyboards tell their battery over Bluetooth, which works as for any Bluetooth device. On the 2.4 GHz
  receiver or the cable, Keychron's own firmware has no command for it, so no app can read it. Voltray does ask for
  the one some people add to their keyboard's firmware
  ([how](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/tree/main/docs/keychron_keyboard_firmware)),
  tested by its authors on the K5 Max, K8 Max and Q6 Ultra 8K. Without it the keyboard isn't shown there.
- 8BitDo controllers often send their level only once Steam or a game has asked them to. Voltray never does,
  so until then they aren't shown. On Bluetooth, Windows' own level is used.

**PlayStation controllers over Bluetooth:** a DualSense or DualShock 4 starts in a short report with
no battery, and sends the full one only once an app asks for it (Steam does, as do DS4Windows and
games with native support). In that mode, games that use the controller through DirectInput stop seeing
it until it reconnects, so Voltray doesn't ask by itself: the controller shows as connected, without a
level, and its page has a **Show its level** switch, off by default (`HKCU\Software\Voltray\PlayStationBluetooth`,
for all of them). With it on, Voltray reads the controller's motion calibration (feature report `0x05`,
as Linux does), which is what makes it send full reports; nothing in the answer is kept. Turning the
switch off takes effect once the controller reconnects. Over USB its level always shows.

**Logitech without G HUB:** older mice such as the G Pro Wireless only report their battery
voltage, and every app turns that into a percentage with its own curve. G HUB's curve isn't
public, so the tray learns it: while G HUB is running, each poll also reads the mouse's
voltage from the receiver and notes it next to G HUB's percentage (on this PC only, in
`HKCU\Software\Voltray\LogitechCurves`). Once a few voltage steps are known, the tray
uses that curve when G HUB is closed, so the number matches G HUB's. Before that it uses the
standard Li-ion curve (smoothed over the last few readings), which can differ from G HUB's
by 10–30 points, mostly between 20% and 50%. The diagnostics report shows the voltage and
which curve gave the percentage.

## Install

1. Run `VoltraySetup-<version>.exe` from the release. Windows SmartScreen may warn because
   it isn't signed: **More info › Run anyway**.
2. Click **Install**. It installs for you only, in `%LOCALAPPDATA%\Programs\Voltray`, with
   no admin prompt, and adds a Start menu entry. The last page can start it now and start it with
   Windows (ticked the first time; your choice is kept when you install a new version).
3. To remove it: Settings › Apps › Installed apps › **Voltray** › Uninstall. It asks whether
   to also delete your settings and battery history (kept unless you say yes).
4. Each device's icon goes on the taskbar by itself. Windows 11 puts new tray icons under
   the `^` arrow, so Voltray moves each new icon out once (the same switch as
   Settings › Personalization › Taskbar › **Other system tray icons**) and never again:
   if you drag an icon into the `^` menu, it stays there. Every icon has its own
   identity (a GUID made from the exe's path and the device), so Windows remembers each
   one separately, and an icon that hides while its device is off comes back in the same place.
   Moving the exe to another folder gives new icons, which go on the taskbar again.

It runs fine alongside Logitech G HUB and SteelSeries GG.

Without the setup: put `voltray.exe` somewhere permanent and run it. It turns on **Start
with Windows** by itself the first time; Startup launches the exe from where it is, so if you move
it later, run it once from the new place.

**Updating:** run the new setup; it closes the running copy and replaces it. Without the setup,
just start the new `voltray.exe`. If another copy is already running
from a different file, the new one closes it, takes over the "Start with Windows" entry,
and tells you where the old copy was so you can delete it. The version is shown at the
bottom of the right-click menu and at the top of the diagnostics report.

**Coming from Battery Tray** (Voltray's name before 0.19): run `VoltraySetup.exe`. It closes
Battery Tray and takes it out; Voltray's first start brings your settings, history, battery
health and "Start with Windows" choice along, then removes the old ones, and tells you. Its
icons are new to Windows, so they go on the taskbar again. A `battery-tray.exe` you ran
without a setup stays where it is: you can delete it. Battery Tray can't run next to Voltray.

## Options

```
voltray.exe [--interval SECONDS] [--low PERCENT] [--list]
```

| Option | Default | |
|---|---|---|
| `--interval` | 20 | seconds between checks (minimum 10) |
| `--low` | 20 | warning threshold in percent |
| `--list` | | print a diagnostics report (cleaned, safe to share) and exit; add `--full` to keep paths and names |
| `--snapshot DIR` | | draw the panel with sample devices into DIR as BMP files (dark, light, 100% and 125% scale), plus `tray-icons.bmp` (the tray icons at 100% to 200% scale on dark and light), `overlay-100.bmp`, `overlay-150.bmp` (the in-game overlay's four looks and the charge reminder over a made-up game scene) and `hub-*.bmp` (every page of the main window, the in-game overlay page in three looks), and exit; for checking the look |
| `--test-alerts` | | show a sample low-battery and a sample charged notification and exit |

Turning on **Start with Windows** saves the options you launched it with.

Which device types get an icon is set in the menu under **Show**: headsets, mice and
controllers are on by default, keyboards and other Bluetooth devices are off.
The choice is remembered.

## A device doesn't show up?

Right-click › **Fix a problem…** (also in Settings). Voltray looks for the usual causes and gives
each one it finds a button that fixes it: a headset that's off or a mouse asleep, a device type hidden in
**Show**, a Bluetooth device paired but not connected, icons Windows keeps out of the taskbar, or
a device that isn't supported yet.

**Diagnostics report…** (or `voltray.exe --list` in a terminal) opens the report
in Notepad. It lists every battery found, why a device didn't answer, every HID
interface and every Bluetooth battery Windows knows about. Folder paths, your user
name, your PC name, Bluetooth and Xbox adapter names and Bluetooth addresses are
removed, and its first line says so, so it is safe to paste anywhere, for example in an
issue on the project's GitHub page (**Report a problem on GitHub** in Settings).
`--list --full` keeps everything, for your own PC only.

### My device isn't recognised

**My device isn't recognised…** is for a device that isn't shown, or is shown wrong. Pick it, say
what's wrong, and the page shows every line GitHub will get: the device's model and kind, its USB
ids and interfaces, the level shown now, whether its brand's own app is running, the version of
Voltray and Windows, and, if ticked, what a 30-second scan heard (where a number looked like
a level and how it moved, never the messages themselves). *It's not in this list* names the other
USB devices that could be the one instead.

Your user name, PC name, folders, the name you gave the device and Bluetooth names (their owner
may have picked them) are never in it. **Open on GitHub** opens GitHub's *New issue* page in your
browser with that text filled in (it's part of the link, so GitHub sees it when the page opens);
it's public only once you press Submit, and you can change it first. **Copy** puts the same lines on the
clipboard. Voltray itself never sends anything.

### Is this level right?

The page of a device nobody has confirmed asks this once, while its level is shown. The answer (or
closing it) is saved with the device's other choices, on your PC, and the question goes away.

**Yes** shows a short report: the model, its USB ids, the level, how it was read, and the version of
Voltray and Windows. **Open on GitHub** opens a new issue with these lines filled in, **Copy and open
Discord** copies them and opens the Voltray Discord to paste them in #my-device, and **No thanks**
stops there. **No** opens *My device isn't recognised* with the device and *Wrong level* picked.
Voltray itself never sends anything. Names their owner may have picked (Bluetooth, Xbox) are left out.

## Build from source

1. Install Rust from <https://rustup.rs>. The default MSVC toolchain needs the
   *Visual Studio Build Tools* with "Desktop development with C++"; alternatively run
   `rustup default stable-x86_64-pc-windows-gnu`, which needs nothing else.
2. In this folder: `cargo build --release`
3. The app is `target\release\voltray.exe`.

Cross-compiled from Linux (`cargo build --release --target x86_64-pc-windows-gnu`), also run
`python3 ../scripts/pe_load_config.py target/x86_64-pc-windows-gnu/release/voltray.exe`
before handing the exe out: GNU ld doesn't point the exe's header at its load configuration, which
tells Windows to take the DLLs the app needs from System32 only (see Security below). MSVC builds
get the same from build.rs.

The setup file is built with NSIS (`makensis`, e.g. `apt install nsis`) from `../installer/`:
`../scripts/build_installer.sh` runs the release build, draws the side picture and writes
`dist/VoltraySetup-<version>.exe` with its SHA-256.

## The Microsoft Store's version

The same exe in a package, which the Store signs (`src/store.rs`). It never looks for updates (the Store
installs them), starts with Windows through the package's startup task, and keeps its settings and history
in the package's own place. Its first start copies those of the normal version and changes nothing there.
It leaves Windows' list of tray icons alone, so new icons wait in the ^ menu until they're dragged out.

`../scripts/build_store.sh` prepares the package; `pack_store.ps1` then makes the `.msix` on Windows. The
first number of its version is one more than Voltray's (0.20.1 is 1.20.1.0): the Store doesn't take a 0.

## Security

- Nothing about you or your devices is ever sent anywhere: there's no server, no statistics and no
  crash reports. The only requests to the internet are for updates, and only once turned on.
- **My device isn't recognised** opens a GitHub link in your browser, only when you press *Open on
  GitHub*: the text on the page, line for line. Voltray makes no request itself.
- **Join us on Discord** opens the Voltray Discord in your browser, only when you press it.
- No listening network ports, no admin rights, no driver. The only connections that aren't opt-in
  are to the vendor apps on this PC, G HUB (`127.0.0.1:9010`) and SteelSeries GG (the 127.0.0.1
  addresses in its `coreProps.json`; any other address there is ignored), and only `GET` requests.
- Devices are only read: SteelSeries, Logitech HID++ and Razer get battery and charging requests,
  nothing that changes a setting. Learned devices are never written to. A PlayStation controller on
  Bluetooth is asked for its full reports only with the switch on its page on (above).
- **Updates** (off until turned on, asked first) is a plain `GET` to GitHub's releases API once a
  day; nothing about the PC or its devices is in it. Installing (a click on **Update now**, or
  *Automatic*) downloads that release's `VoltraySetup-<version>.exe` from GitHub over HTTPS
  into `%LOCALAPPDATA%\Voltray\update`, reads it back through a handle nobody else can
  write to, and runs it (`/S`) only if its size and SHA-256 match what GitHub lists. While
  updates are on, the notification's button is a `voltray:update` link registered for
  this user only; it just hands the click to the running copy (any other link is ignored),
  and it's removed when updates are turned off or Voltray is uninstalled.
- The in-game overlay is a separate window: nothing is injected into games, and it only reads the
  name of the program in front (never sent).
- The DLLs the exe needs come from System32 only, not from the folder it's started from (a file
  named like `hid.dll` sitting in Downloads is never loaded). Notepad is started by its full path.
- The exe and the setup aren't code-signed yet, so Windows SmartScreen warns on first start
  ("More info" › "Run anyway"). GitHub shows each release file's SHA-256, to check you have the
  real one (`certutil -hashfile VoltraySetup-<version>.exe SHA256`).
- The setup needs no admin rights: it writes only to the user's own folder and registry
  (`HKCU`), and the uninstaller removes the same entries.

`cargo test` runs the protocol-parsing and icon tests (they also run on Linux/macOS;
`cargo test icon` writes `target/icon-preview.png` showing every icon state).

## How it's put together

File by file: [ARCHITECTURE.md](ARCHITECTURE.md). To change something or add a device:
[CONTRIBUTING.md](../CONTRIBUTING.md).

Protocol details (product ids, commands, byte offsets, the Li-ion voltage curve) come from what
these open-source projects documented:
[HaloBattery](https://github.com/HeyOkay/HaloBattery),
[BatteryHub](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor) and
[its Rust version](https://github.com/ferloom/Wireless-Device-Battery-Monitor) (all GPL-3.0: most of the
smaller brands, rewritten here from their documentation and code),
[BatteryTray](https://github.com/qu1ncky/BatteryTray) and
[OpenMouse](https://github.com/OpenMouse-Project) (some ROG, VGN, MCHOSE and AULA details, by way of HaloBattery),
[HeadsetControl](https://github.com/Sapd/HeadsetControl) (SteelSeries, Corsair and HyperX headsets),
[Solaar](https://github.com/pwr-Solaar/Solaar) (Logitech HID++),
[LGSTrayBattery](https://github.com/andyvorld/LGSTrayBattery) (the G HUB connection),
[openrazer](https://github.com/openrazer/openrazer) (Razer),
[rivalcfg](https://github.com/flozz/rivalcfg) (SteelSeries mice),
[G-Helper](https://github.com/seerge/g-helper) (ASUS mice), and the Linux kernel's hid-corsair-void
driver.
