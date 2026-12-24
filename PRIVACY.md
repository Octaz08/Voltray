# Privacy

*Voltray, for Windows. Last updated: 24 December 2026.*

**Voltray doesn't send anything about you, your PC or your devices.** There is no account, no server,
no statistics, no ads and no crash reports. The developer receives nothing.

## What Voltray reads, and where it stays

To show battery levels, Voltray reads on your PC:

- your devices' names, models, battery levels and whether they're charging, from their receiver, their
  cable, Bluetooth, or G HUB and SteelSeries GG when they run on the same PC;
- while its window is open, which other devices are connected, to show the ones it can't read yet;
- while your AirPods or Beats are connected to the PC, the battery levels they broadcast over Bluetooth.
  Other people's nearby can be heard too: Voltray uses the signal to leave them out, and never writes
  them down;
- the name of the program in front, only if you turn on the in-game overlay or the reminder before you
  play, or to hold notifications back during a full-screen game. The overlay keeps a list of the games
  it found, which you can see in its menu.

It keeps your settings, the battery history and battery health in your Windows user account, on your
PC only. Nobody else gets them.

- **From the Microsoft Store:** uninstalling Voltray deletes them. If you had the version from the
  website before, its own copy stays until you uninstall that one.
- **From the website:** they're in `%LOCALAPPDATA%\Voltray` and `HKEY_CURRENT_USER\Software\Voltray`.
  The uninstaller has a box to delete them.

## When Voltray goes online

- **From the Microsoft Store:** never. Microsoft installs the updates, under
  [Microsoft's privacy statement](https://privacy.microsoft.com/privacystatement).
- **From the website:** only if you turn on updates. Voltray then asks GitHub once a day for the latest
  version. Nothing about you or your devices is in that request; like any website, GitHub sees your IP
  address ([GitHub's privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement)).

## What you choose to share

"My device isn't recognised", "Help add it", "Is this level right?", "Report a problem" and "Join us on Discord" open a page in your browser.
Nothing is posted until you do it yourself there. The report Voltray writes for you leaves out folder
paths, your user name and your PC's name, and you can read all of it first. What you post on GitHub or
Discord is public and follows their own rules; you can edit or delete it there.

## Questions

[Open an issue](https://github.com/Octaz08/voltray/issues) (it's public), or use a
[private report](https://github.com/Octaz08/voltray/security/advisories/new) for something sensitive.
