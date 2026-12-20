# MouseHop

Per-app profiles for Logitech G mice, without G HUB.

MouseHop currently supports the G305 only. Support for more mice is coming
in future updates.

Each profile has its own DPI, polling rate and button actions, and MouseHop
switches profiles automatically when the app in front changes.

## Installation

Logitech G HUB and other mouse customization software aren't compatible with
MouseHop, because two programs controlling the mouse at once will fight over
it. Quit or uninstall them before opening MouseHop.

1. Go to the **Releases** section on the right side of this repository's main
   page, open the latest release, and download `mousehop.exe` from its
   **Assets** list.
2. Put `mousehop.exe` somewhere permanent, for example
   `%LOCALAPPDATA%\MouseHop\mousehop.exe`. ("Start with Windows" points at
   wherever the exe is, so don't run it from Downloads and then move it.)
3. Run it. Windows SmartScreen will warn that the app is unrecognised, because
   it isn't code-signed. Click **More info > Run anyway**.
4. The settings window opens on first run. MouseHop then lives in the tray.
   Left-click the tray icon for settings; right-click for the menu.

The tray icon's dot shows the state: green = working, grey = no mouse found or
mouse asleep, amber = paused or a problem.

## Uninstalling

Untick "Start with Windows", quit MouseHop from the tray, then delete the exe
and `%APPDATA%\MouseHop`.

## Credits

Protocol knowledge from the Solaar, libratbag, cvuchener/hidpp, Open GHub and
OpenLogi projects. Not affiliated with Logitech.

License: MIT.
