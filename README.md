# Battery Tray

See the battery level of your wireless headset, mouse, keyboard and controller right on
the Windows 11 taskbar: one small icon per device, with a pictogram above the percentage.

**[Download the latest version](https://github.com/Octaz08/battery-tray-releases/releases/latest)**

- **White** normal, **amber** 20% or less, **red** 10% or less, **green** charging.
- Click an icon for a panel with every device, its level and roughly how long it has left.
- Optional alerts when a battery gets low or a device is fully charged.
- Follows the Windows light and dark theme. Starts with Windows (you can turn that off).
- Works offline. It sends nothing unless you turn something on yourself.

## Install

1. Download `battery-tray.exe` from the [latest release](https://github.com/Octaz08/battery-tray-releases/releases/latest).
2. Put it in a folder you'll keep, for example `Downloads\BatteryTray` or `%LOCALAPPDATA%\BatteryTray`.
3. Double-click it. Windows SmartScreen may warn because the app isn't signed yet:
   click **More info**, then **Run anyway**.

Each device gets its own icon on the taskbar. Drag an icon into the `^` menu to hide it,
and it stays where you put it.

**To update:** download the new `battery-tray.exe`, put it in place of the old one and
start it. Your settings and icon positions stay.

## Supported devices

| Brand | Devices |
|---|---|
| SteelSeries | Arctis Nova 7, Nova 5, Nova 3P / 3X, Nova Pro Wireless, Arctis 7+, Arctis 1 / 7 / 9 / Pro Wireless, GameBuds (USB dongle) |
| Logitech | Mice and keyboards with a Lightspeed, Unifying or Bolt receiver (uses G HUB's numbers when G HUB is running) |
| Bluetooth | Any headset, mouse, keyboard or controller that shows a battery level in Windows Settings (Xbox and PlayStation controllers, for example) |

Made for Windows 11 (64-bit).

## Privacy

Battery Tray reads battery levels on your PC and keeps them there. Nothing is sent
anywhere unless you choose to share something under **Help improve Battery Tray** in the
menu, and each choice asks first. Before anything is sent, folder paths, your user name,
your PC name and Bluetooth names are removed.

## Problems or ideas

Right-click an icon and choose **Fix a problem…**, or open an
[issue](https://github.com/Octaz08/battery-tray-releases/issues).
