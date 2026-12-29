<p align="center"><img src="docs/images/icon.png" width="128" alt="The icon of Smooth Clearpane: four squares of glass"></p>
<h1 align="center">Smooth Clearpane</h1>

A new look for Windows 11, built on [Smooth](https://github.com/fursonek/smooth) by fursonek and its contributors.

It takes the place of the Windows interface: the taskbar, Start, Alt+Tab and quick settings, and now the file explorer, Task Manager, settings, title
bars and the right-click menu too. It is all the same glass, and it takes its colours from your wallpaper.

![The bar, quick settings, home panel and Start](docs/images/dark.jpg)

> **Early beta.** Version 0.5 replaces big parts of Windows, so expect rough edges. More screens of Windows are still to come.

## What it does

### File explorer

Tabs, pinned folders, previews, archives and several views. <kbd>Win</kbd>+<kbd>E</kbd> and the folders you open go there. A right click on the desktop
brings up a menu that matches.

- **Gallery:** all photos and videos by day, in their own shape.
- **Search:** narrow it down by type, date, size and place, look into documents, and save it for later.
- **Copying, moving and deleting** have windows of their own: how fast it goes, pause, and both files side by side before one is replaced.

![The file explorer with pictures and their details, and the right-click menu of the desktop](docs/images/files.jpg)

### Task Manager and settings

- **Task Manager:** big graphs for CPU, memory, disk, network and GPU, and pages for app history, startup apps, users, details and services.
- **Themes:** every Windows theme with its picture, any accent colour you like, and light or dark for apps and for Start on their own.
- **Settings:** updates, storage, privacy, Bluetooth, printers, night light, gaming and more in one place.
- **Title bars:** the windows of other apps get matching ones.

![Task Manager, and the page for themes in the settings](docs/images/windows.jpg)

### Music and sound

- **Music:** rest the pointer on the song in the pill to see its cover, pause, skip, shuffle, repeat and change how loud it is.
- **Fits the player:** Spotify gets its own volume and a heart for liked songs, podcasts and films get buttons to jump back and ahead. Other players
  get what they offer.
- **Sound:** devices, a mixer for each app, balance, quality, spatial sound and the sounds of Windows on one page.

![The song that is playing, opened from the pill, and the page for sound in the settings](docs/images/music.jpg)

### Pop-ups, sports and screens

- **Notifications and songs** pop up in the pill, or in the corner you drag them to. The banners of Windows can be off for all apps or only some.
- **Sports:** follow your teams in the NFL, NBA, NHL, MLB, college sports and the big soccer leagues. The bar shows the live score or the next game.
- **Screens:** drag them to where they stand, and change resolution, refresh rate, scale, HDR and brightness. A change goes back by itself unless you
  keep it.
- **The bar:** it can lie at the bottom or the top, or stand at the left or the right edge. Drag the pill and the other islands where you like, or choose
  the layout of Windows, with Start and the apps on the left.
- **Discord:** your voice channel on the bar, and who joins it. Click it to see who is there, and to mute, deafen, stream or leave. Off until you
  switch it on, and Discord asks you first. If Discord does not allow the connection yet, the names are read from its window, without pictures or controls.

![Pop-ups in the corner, the page for screens, and sports and Discord on the bar](docs/images/popups.jpg)

### Keep what you like of Windows

The file explorer, Task Manager, settings, title bars and right-click menu each have a switch. Turn one off under *Look* in the settings, and Windows shows
its own again.

The home panel, clipboard, search, lyrics, virtual desktops on the bar and the rest come from Smooth 0.7.1, whose [readme](https://github.com/fursonek/smooth#what-it-does) shows them.
What changed in each version is in the [changelog](CHANGELOG.md).

## Getting it

Download `clearpane.exe` from the [latest release](https://github.com/Timidis1/clearpane/releases/latest) and open it. For a PC with an ARM
processor, take `clearpane-arm64.exe`.
The file is not signed, so Windows may say that it protected your PC. *More info* and then *Run anyway* starts it.

A few times a day it asks GitHub whether there is a new version. *Settings → About* has a switch for that.

## Using it

```
clearpane.exe --try        beside the Windows taskbar, no keys taken
clearpane.exe              the real thing
clearpane.exe --install    copies it to your programs, with a shortcut
clearpane.exe --restore    brings the Windows taskbar back
```

Needs Windows 11. To remove it, use *Installed apps* in Windows.

If you used Smooth, your settings come along at the first start. Settings are in `%LOCALAPPDATA%\Clearpane`.

## Building it

Get [Rust](https://rustup.rs) and the Visual Studio C++ build tools, then run `cargo build --release`. The program is
`target\release\clearpane.exe`. See [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/DESIGN.md](docs/DESIGN.md).

## Licence

GPL 3.0, like Smooth. Three of its crates (`motion`, `shapes` and `compose`) are also under MIT or Apache 2.0.
Weather data by [Open-Meteo](https://open-meteo.com), CC BY 4.0. Scores from ESPN.
Two icons by [Pictogrammers](https://pictogrammers.com), [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0). Not connected with Microsoft, ESPN or Discord.
