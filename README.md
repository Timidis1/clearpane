# Smooth Clearpane

A new look for Windows 11, built on [Smooth](https://github.com/fursonek/smooth) by fursonek and its contributors.

Smooth replaces the taskbar, Start, Alt+Tab and the quick settings. Smooth Clearpane is meant to bring the same glass to the rest of
Windows: the file manager, Task Manager, settings, title bars and the right-click menu.

> **Early.** The file explorer, Task Manager, settings, title bars and the desktop's right-click menu are here. More screens of Windows are still to come.

![The bar, quick settings, home panel and Start](docs/images/dark.jpg)

## Getting it

Download `clearpane.exe` from the [latest release](https://github.com/Timidis1/clearpane/releases/latest) and open it.
The file is not signed, so Windows may say that it protected your PC. *More info* and then *Run anyway* starts it.

A few times a day it asks GitHub whether there is a new version. *Settings → About* has a switch for that.

## Using it

```
clearpane.exe --try        beside the Windows taskbar, no keys taken
clearpane.exe              the real thing
clearpane.exe --install    copies it to your programs, with a shortcut
clearpane.exe --restore    brings the Windows taskbar back
```

Needs Windows 11 on x64. To remove it, use *Installed apps* in Windows.

If you used Smooth, your settings come along at the first start. Settings are in `%LOCALAPPDATA%\Clearpane`.

## Building it

Get [Rust](https://rustup.rs) and the Visual Studio C++ build tools, then run `cargo build --release`. The program is
`target\release\clearpane.exe`. See [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/DESIGN.md](docs/DESIGN.md).

## Licence

GPL 3.0, like Smooth. Three of its crates (`motion`, `shapes` and `compose`) are also under MIT or Apache 2.0.
Weather data by [Open-Meteo](https://open-meteo.com), CC BY 4.0. Scores from ESPN. Not connected with Microsoft, ESPN or Discord.
