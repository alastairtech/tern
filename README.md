<p align="center">
  <img src="assets/logo/tern-256.png" width="128" alt="Tern logo">
</p>

<h1 align="center">Tern Desktop</h1>

<p align="center">
  A Linux desktop for the <a href="https://github.com/YaLTeR/niri">niri</a> compositor, written in Rust.
</p>

<p align="center">
  <img src="assets/screenshots/overview.jpg" alt="The Tern overview: live window previews, workspaces on the left, and a side panel with notifications, media, weather, battery, quick settings and system graphs">
</p>

## What is Tern?

niri is a Wayland compositor that tiles windows in a row you scroll through. It arranges windows and not much
else. Tern adds the rest of a desktop around it:

- **The overview** (`Super+Tab`) shows your open windows as live previews. Click one to switch to it, or drag it
  onto one of the workspaces down the left edge to move it there, or start typing to search instead. The panel on the right has notifications, media
  controls, weather, battery, Wi-Fi, Bluetooth, volume, brightness, and CPU, memory, GPU and network graphs for the last five
  minutes.
- **UniBar** is the bar, at the top or bottom of the screen. Most items open a menu when clicked: Wi-Fi networks,
  sound devices and per-app volume, battery details, the calendar, and the power menu. A USB drive or SD card
  mounts when you plug it in (not while the screen is locked) and shows in the bar until you safely remove it. Apps that put an icon in
  the tray (chat apps, Steam, Nextcloud, VPN clients) show up there too; right-click one for its menu.
- **Your phone, through [KDE Connect](https://kdeconnect.kde.org)** (Tern Settings → KDE Connect): set it up,
  pair phones and other computers, and choose what each may do. Once one is paired it shows on UniBar with its
  battery, and beside Wallpaper in the overview's side panel: ring it, send files or the clipboard, browse its
  files and open its messages.
- **Screenshots, screen recording and clipboard history**, in the bar and the overview's side panel: take a
  screenshot of the screen, a window or an area, see your latest ones, record any of them to a video (with
  the computer's sound if you like; the bar shows how long, click to stop), and copy anything you copied
  earlier again (`Super+V`).
  The clipboard history stays in memory and skips passwords copied from password managers.
- **Privacy**: when a sandboxed (Flatpak) app wants the camera, your location or a screenshot, Tern asks you
  first. Click Allow, or just touch your fingerprint reader. Settings → Privacy lists what each app can use, by
  category, and lets you take it away. If you have a firewall (firewalld or ufw), you can turn it on and choose
  what gets in from the same page.
- **Search** (`Super+Space`) finds apps, open windows, files and actions, and works out sums as you type
  (`2^10`, `200 * 15%`, `sqrt(2)`): Enter copies the answer. Type `>` then a command to run it.
  Click a software category, like Internet or Games, to list its apps, or the bag to open Bazaar. It has five
  looks to pick from in Settings → UniBar: Slab, Grid, Rail, Shelf and Headline.
- **Tern Settings** (`Super+,`) covers displays, wallpaper, the bar, window borders and gaps, per-app window rules,
  notifications, power and sleep, time and weather, users and fingerprints, privacy, shortcuts and default apps. You
  shouldn't need to edit a config file.
- Tern also has its own lock screen, wallpaper and notification service, and asks for your password (or
  fingerprint) when an app needs administrator rights.

<table>
  <tr>
    <td width="50%"><img src="assets/screenshots/search.png" alt="Search showing apps matching 'text'"></td>
    <td width="50%"><img src="assets/screenshots/calendar.png" alt="The calendar with a five-day forecast"></td>
  </tr>
  <tr>
    <td>Search</td>
    <td>Click the clock for the calendar and forecast</td>
  </tr>
</table>

<p align="center">
  <img src="assets/screenshots/settings.png" width="640" alt="Tern Settings on its UniBar page">
  <br><em>Tern Settings</em>
</p>

## How it works

Tern shows up as another choice on your login screen. Your current desktop stays installed and works as before.

The pieces:

- **niri** draws and arranges the windows. Tern starts it with your own niri settings and Tern's key bindings.
- **tern-shell** runs the bar, overview, search, menus and notifications. It uses NetworkManager for Wi-Fi,
  PipeWire for sound, BlueZ for Bluetooth and UPower for the battery.
- **tern-settings**, **tern-lock** and **tern-wallpaper** are the settings app, the lock screen and the background.
- **tern-osk** is the on-screen keyboard for touchscreens. It opens when you tap a text field, swipe up from the bottom edge, or from UniBar's
  keyboard button. The lock and login screens have it built in. Up to four shortcut keys sit along its top
  (UniBar search and the overview to start with); each can press keys, run a command or open part of Tern, with
  an icon of your choice.
- **Touchscreen gestures** (Tern Settings → Touchscreen gestures): a swipe in from each edge of the screen, and
  three- and four-finger swipes and taps, each set to open the keyboard, the overview or search, switch
  workspace or column, run a command, and more. Out of the box, swiping up from the bottom opens the keyboard,
  three fingers move between workspaces and columns, and four fingers swiping up open the overview.

It's all Rust, using [iced](https://iced.rs) for the interface. Tern installs into your home folder (`~/.local`)
and keeps its settings in `~/.config/tern`.

## What you need

- **Linux with systemd.** Tern is developed on Arch Linux. Arch-based distributions such as EndeavourOS or
  CachyOS should work the same way. On other distributions you'll need to install the packages yourself, and
  it hasn't been tested there.
- **niri 26.04 or newer.** On Arch the installer can install it for you.
- **A few gigabytes of free space and some patience.** Tern is built from source, and the first build takes
  several minutes.

The installer also offers to install what the bar and menus rely on: PipeWire for sound, NetworkManager for
Wi-Fi, BlueZ for Bluetooth, UPower for the battery, `playerctl` for media controls and `fd` for file search. If you
skip one, the matching menu is empty but everything else works.

### Optional: the COSMIC apps

The installer asks whether you want System76's COSMIC apps: Files, Text Editor, Terminal, Media Player, Image
Viewer and System Monitor. It installs only the apps, not the COSMIC desktop, and makes them your
default apps when it first installs them.

### Apps from Flathub

The installer sets up Flatpak with [Flathub](https://flathub.org) and installs
[Bazaar](https://github.com/kolunmi/bazaar), an app store for Flathub, so you can browse and install apps
from the launcher.

## Install

Open a terminal and run:

```bash
curl -fsSL https://raw.githubusercontent.com/alastairtech/tern/main/install.sh | bash
```

The installer:

1. checks your computer and shows what it found,
2. shows one checklist of what it would set up (missing packages, graphics drivers, the COSMIC apps, a
   login screen, Flathub and the Bazaar app store...): move with the arrow keys, turn items on or off with
   Space, and press Enter to start,
3. asks for your `sudo` password once, then does the rest on its own: it downloads Tern, builds it and
   adds it to your login screen, showing each step's progress (the full output goes to a log).

It needs nothing beyond what the Arch install USB has, and run from that USB it installs Arch first.

Then **log out, choose "Tern" on the login screen, and log in.**

If you'd rather read the code before running it, clone the repository and run the installer from there:

```bash
git clone https://github.com/alastairtech/tern.git
cd tern
./install.sh
```

### Getting started

| Keys | What it does |
| --- | --- |
| `Super+Tab` | Overview (keep holding Super and press Tab to step through windows) |
| `Super+Space` | Search |
| `Super+,` | Tern Settings |
| `Super+V` | Clipboard history |
| `Print` | Screenshot (pick an area; `Ctrl+Print` the screen, `Alt+Print` a window) |
| `Ctrl+Alt+Shift+R` | Record the screen; again to stop (`Shift+Print` an area) |
| `Super+T` | Terminal |
| `Super+Q` | Close the window |
| `Super+Alt+L` | Lock the screen |
| `Super+Shift+/` | Every shortcut |

You can change any of these in Tern Settings → Shortcuts.

### Updating

```bash
tern pull
```

Software Update shows when there's a newer Tern, with the changes since the one you have, and updates it the same
way. `tern pull` gets the latest code from GitHub, then builds and installs it. `tern update` only rebuilds the code you
already have. Some changes (system files, new packages) need the installer: `tern pull` says when the installer has
changed, and running the install command again does both.

### Removing Tern

Choose your old desktop at the login screen, then:

```bash
rm -f ~/.local/bin/tern ~/.local/bin/tern-* ~/.local/bin/niri-tern
rm -f ~/.config/systemd/user/tern*.service ~/.local/share/applications/tern-settings.desktop
rm -f ~/.local/share/icons/hicolor/*/apps/tern.png
rm -rf ~/.local/share/tern
sudo rm -f /usr/share/wayland-sessions/tern.desktop /usr/local/bin/tern-session
```

This leaves your settings in `~/.config/tern`. Delete that folder as well if you don't plan to come back.

## For developers

| Path | What |
| --- | --- |
| `crates/tern-shell` | UniBar, overview, search, menus, notifications |
| `crates/tern-settings` | Tern Settings |
| `crates/tern-lock` | lock screen (ext-session-lock-v1, PAM) |
| `crates/tern-wallpaper` | desktop background |
| `crates/tern-osk` | on-screen keyboard (virtual-keyboard-v1, input-method-v2); its keyboard is a library the lock and login screens use too |
| `crates/tern-common` | settings and image code shared by the above |
| `crates/tern-comp` | an experimental compositor of Tern's own (Smithay), nested only for now |
| `session/` | the login session: `tern.desktop`, `tern-session`, systemd units, key bindings |
| `bin/tern` | the dev command |

```bash
tern pull              # get the latest code from GitHub, then update
tern update            # build, install, restart the shell
tern update --no-build # reinstall session files and restart
tern restart           # restart the shell
tern logs              # follow the shell's log
tern nested            # a Tern session in a window, for testing
tern cursors           # download more cursor themes (Bibata, phinger, Catppuccin...)
tern status
```

`~/.config/tern/niri.kdl` is generated by `tern update` from your `~/.config/niri/config.kdl` (or niri's defaults),
with Tern's key bindings (`session/binds.kdl`) in place of your own, then the files Tern Settings writes.

The shell drives itself from a terminal too: `tern-shell msg switcher show`, `tern-shell msg search query TEXT`,
`tern-shell msg calendar toggle`, and so on.

**Live window previews** need a compositor that can capture single windows (ext-image-copy-capture). niri can from
26.12; with an older one the overview shows app icons instead.

**Tern's own niri** is for touchscreen gestures, and for live previews where the system's niri is older. `tern niri`
downloads the niri release named in `niri/version` and builds it for the Tern session only; `tern niri-remove` goes
back. (Set `NIRI_SRC` to build a checkout of your own instead.)

It has two small changes of Tern's, in `niri/patches`: windows glide up and down when the
on-screen keyboard makes room for itself, and touchscreen bind triggers for the gestures: `TouchEdgeSwipeUp`
(and `Down`, `Left`, `Right`) for a finger swiping in from an edge, `TouchSwipe3Up`, `TouchSwipe4Left` and so on,
and `TouchTap3` and `TouchTap4`. The patches go in for the build and come out after it, so the
niri checkout stays clean. `tern update` builds niri again when they or the release change.

## Licence

Tern is released under the [GNU General Public License v3.0 or later](LICENSE). `tern-comp` is based on
Smithay's `smallvil` example (MIT). Tern Settings → About lists the projects and crates Tern uses, with
their licences. The wallpapers in `assets/wallpapers` are by Alastair Ling, under
[CC BY-SA 4.0](assets/wallpapers/LICENSE). The Allo font in `assets/fonts` is by Josh Puckett, under the
[SIL Open Font License 1.1](assets/fonts/allo/OFL.txt).
