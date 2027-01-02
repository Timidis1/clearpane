<p align="center"><img src="docs/images/banner.webp" width="100%" alt="Smooth Clearpane in motion: the file explorer with its right-click menus, Task Manager and settings, and the music player with sports and Discord. The glass takes the colours of each wallpaper"></p>
<h1 align="center">Smooth Clearpane</h1>
<p align="center">Windows 11 the way you know it, only made of glass.</p>
<p align="center"><a href="https://github.com/Timidis1/clearpane/releases/latest">Download</a> · <a href="CHANGELOG.md">What is new</a> · <a href="https://github.com/Timidis1/clearpane/issues">Ideas and bugs</a></p>

It takes the place of the taskbar, Start, Alt+Tab, quick settings, the file explorer, Task Manager, settings, title bars and the right-click
menu. Everything stays where Windows has it, and takes its colours from your wallpaper. It speaks 40 languages. Built on [Smooth](https://github.com/fursonek/smooth)
by fursonek and its contributors.

![The bar, quick settings, home panel and Start](docs/images/dark.jpg)

> **Early beta.** Version 0.8 replaces big parts of Windows, so expect rough edges. `clearpane.exe --try` starts it next to the normal taskbar
> and takes no keys.

## What it does

### File explorer

Tabs, pinned folders, archives and all the views of Windows. Every folder keeps its own order and view. <kbd>Win</kbd>+<kbd>E</kbd> and the folders you open go there.

- **Right-click menus:** the same order and names as in Windows, for files and for the desktop, and the next menu opens beside the first.
- **Gallery:** all photos and videos by day, in their own shape.
- **Save and open:** the windows in which programs ask for a file look the same, with everything where Windows has it.
- **Preview:** read pictures, texts and PDFs right beside the list.
- **Search:** narrow it down by type, date, size and place, look into documents, and save it for later.
- **Copying, moving and deleting** have windows of their own: how fast it goes, pause, and both files side by side before one is replaced.

![The file explorer with pictures and their details, and the right-click menu of the desktop with *View* open beside it](docs/images/files.jpg)

### Task Manager and settings

- **Task Manager:** big graphs for CPU, memory, disk, network and GPU, and pages for app history, startup apps, users, details and services.
- **Themes:** every Windows theme with its picture, any accent colour you like, and light or dark for apps and for Start on their own.
- **Settings:** those of Windows and of Clearpane in one window, in the same order as in Windows, with a search through all of them.
  Once in those of Clearpane, only they are listed.
- **Title bars:** the windows of other apps get matching ones.

![Task Manager, and the page for themes in the settings](docs/images/windows.jpg)

### Music and sound

- **Music:** rest the pointer on the song in the pill to see its cover, pause, skip, shuffle, repeat and change how loud it is.
- **Fits the player:** Spotify gets its own volume and a heart for liked songs, podcasts and films get buttons to jump back and ahead. Other players
  get what they offer.
- **Lyrics**, once you switch them on: the pill shows the line that is being sung below the name of the song, and the player shows it on the cover.
- **Sound:** devices, a mixer for each app, balance, quality, spatial sound and the sounds of Windows on one page.

![The song that is playing, opened from the pill, and the page for sound in the settings](docs/images/music.jpg)

### Pop-ups, sports and screens

- **Notifications and songs** pop up in the pill, or in the corner you drag them to. Answer a message right there, and choose for each app what it may do. The banners of Windows can be off for all apps or only some.
- **Sports:** follow your teams in the NFL, NBA, NHL, MLB, college sports and the big soccer leagues. The bar shows the live score or the next game.
- **Screens:** drag them to where they stand, and change resolution, refresh rate, scale, HDR and brightness. A change goes back by itself unless you
  keep it.
- **Folders on the bar:** hold one app over another and let go. The folder opens above the bar.
- **The bar:** it can lie at the bottom or the top, or stand at the left or the right edge. Drag the pill and the other islands where you like, put the
  weather, the symbols and the clock in your own order, or choose the layout of Windows, with Start and the apps on the left. Apps you had
  pinned to the Windows taskbar come along.
- **Discord:** your voice channel on the bar, and who joins it. Click it to see who is there, and to mute, deafen, stream or leave. Off until you
  switch it on, and Discord asks you first. If Discord does not allow the connection yet, the names are read from its window, without pictures or controls.
- **Smirr:** if you have [Smirr](https://github.com/Timidis1/smirr), my rain and snow for the desktop, the bar can have a button for its panel. The snow
  settles on the bar.

![Pop-ups in the corner, the page for screens, and sports and Discord on the bar](docs/images/popups.jpg)

### Keep what you like of Windows

The file explorer, the save and open windows, Task Manager, settings, title bars and right-click menu each have a switch. Open the settings, go to
*Smooth Clearpane → General* and turn one off: Windows shows its own again. Without the file explorer the save and open windows are those of
Windows, too, and without the settings our window only has what belongs to Clearpane.

The home panel, clipboard, search, lyrics, virtual desktops on the bar and the rest come from Smooth 0.7.1, whose [readme](https://github.com/fursonek/smooth#what-it-does) shows them.
What changed in each version is in the [changelog](CHANGELOG.md).

## Getting it

Download `clearpane.exe` from the [latest release](https://github.com/Timidis1/clearpane/releases/latest) and open it. For a PC with an ARM
processor, take `clearpane-arm64.exe`.
The file is not signed, so Windows may say that it protected your PC. *More info* and then *Run anyway* starts it.

It asks GitHub for a new version when it starts, and when the PC wakes up after half a day or more. *Settings → Smooth Clearpane → About* has a switch for that.
What goes online is in the [privacy policy](PRIVACY.md). How to check your download or report a security problem is in the [security policy](SECURITY.md).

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
Two icons by [Pictogrammers](https://pictogrammers.com), [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0). The leaf is from the
[Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) by Microsoft, MIT. Not connected with Microsoft, ESPN or Discord.
