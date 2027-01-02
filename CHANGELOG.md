# Changes

What is under a version here becomes the text of its release, and what the program shows before it updates. So it is written for
those who use Smooth Clearpane: what they will notice, in plain words.

What came before is in the [changes of Smooth](https://github.com/fursonek/smooth/blob/main/CHANGELOG.md), up to 0.7.1.

## Next

- Rest the pointer on a notification and it opens right there, in the pill or wherever yours pop up, with the whole message, a field to answer in and its buttons. It stays short until then: no more **Reply** on it, and the notifications in Home stay closed.
- Windows' own popup no longer comes up in the corner when a notification changes its words, or while you write an answer. If Windows is slow to say what one of its popups is about, it goes away as soon as it does.
- **End task** ends Steam for good, on the bar and in the Task Manager. Only its window ended, and Steam opened it again. The same goes for other programs that leave their windows to a helper.
- **End task** on the bar works on store apps that were minimized all along.
- Turning the wheel over an app on the bar changes how loud it is even when a helper of it makes the sound.

## 0.8.2

- On the pages of Clearpane the settings only list what belongs to Clearpane, with *Return to Windows settings* below. They stood among all
  the pages of Windows.

## 0.8.1

- Whoever switched off *Replace File Explorer* keeps the Save and Open windows of Windows, too. They had come with 0.8.0 all the same.
- With *Replace the Windows settings* off, the settings of Clearpane only have what belongs to Clearpane, as before 0.8.0. All the pages of
  Windows were in there, whatever the switch said.
- Ctrl+C in the file explorer copies even while another program is busy with the clipboard. It did nothing then, and said nothing.
- Ctrl+Insert and Shift+Insert copy and paste there, too, as in Windows.
- A switch in the settings no longer gets lost when the PC is busy.

## 0.8.0

- *Save As*, *Open* and *Select Folder* look like the file explorer, in every program that asks for a file. Everything is where Windows has it.
  Hold Shift for the one from Windows, or switch it off under *Replace the Save and Open windows*. Programs that run as administrator, and the
  few that add fields of their own, keep the one from Windows.
- One window for all settings. Those of Clearpane used to open in a sheet of their own that closed as soon as you clicked elsewhere; now they are
  in the same window as the rest, and it stays open while you try things.
- The settings are where Windows has them, in the same order: notifications under *System*, Start, the taskbar and colors under
  *Personalization*. What only Clearpane has is under *Smooth Clearpane*.
- *Find a setting* looks through all of them at once.
- New pages that used to open the settings of Windows: *Mouse*, *Cameras*, *Graphics*, *Recovery*, *Language and region* and the *Advanced options*
  of Windows Update. The lock screen page has the screen saver, VPN connections are on the network page, contrast themes under *Accessibility*, and
  the list of what apps may use is longer.
- Notifications have their buttons, and messages can be answered right there. Long ones and those with a picture unfold in the list.
- The notifications page has what the one of Windows has: do not disturb at set times, and for each app banners, sound, the lock screen and
  high priority.
- The file explorer has a preview pane, in the *View* menu and with Alt+P: pictures, texts and PDFs can be read right beside the list. Alt+Shift+P is
  the details pane, as in Windows. Both have a button above the list, and they can be on together: the file on top, its details below.
- Delete works in the file explorer even while another file still waits for an answer, for example because a program has it open. Ctrl+D deletes
  too, as in Windows.
- Opening a folder window no longer makes the PC stutter for the first seconds. What other programs add to the menu is now loaded while nobody is
  using the PC.
- *Small icons* and *Content*, the two views that were missing.
- Two more tiles for the quick settings: *Nearby sharing* and *Live captions*. Switch them on in the settings, under *Quick settings*.
- Every folder in the file explorer keeps its own order, groups and view. What was set in Windows' own is taken over, and *Downloads* begins
  with what came last, under *Today*, *Yesterday*, *Last week* and so on.
- Sorted the other way round, folders come last, as in Windows.
- The texts of Clearpane are now in all 39 languages. In 24 of them they were still in English.
- A button for Smirr, for those who have it: a click opens its panel right there. Switch it on in the settings, where the other parts of the bar are.
- The numbers in the Task Manager no longer jump about while its window is moved.

## 0.7.1

- Notifications that are set to a place other than the pill are shown again. They were cut off out of sight.
- The popup of Windows no longer shows up in place of ours when Windows is slow to pass a message on.
- The file explorer opens folders with tens of thousands of things at once. It could stand still for many seconds.
- When an app wants you while the bar is hidden, only its icon hops up from the edge, not the whole bar.
- A PC that is only ever put to sleep hears of new versions too, when it wakes up.
- Settings and the quick settings call things by the same names as Windows: Airplane mode, Color, Personalization.
- Texts that were cut off in some languages: in the welcome, the volume mixer and the settings of the Task Manager.

## 0.7.0

### New

- Folders for the apps on the bar: hold one app over another for a moment and let go. A click opens the folder above the bar, a click on its
  name changes that, and an app comes out again by pulling it off the folder. The menu of an app can do the same.
- The parts of *Clock and status* can be put in any order: drag one along the pill. Pull it off the pill to move the whole pill, as before.
  What opens the same stays together, like date and time. *Settings → Islands* has a button that puts them back.
- *Output* and *Input* on the page about sound are folded until you open them, and stay the way you left them.
- The player that opens from the pill shows the words of the song on its cover, if *Lyrics* is on.

### Better

- In the volume mixer the sliders of all programs are equally long.
- Pointing at the song in the pill opens the player right away, without showing small keys in the pill first.
- When the player is smaller than the pill it comes out of, as with lyrics, the neighbours move up to it instead of leaving a gap.
- *Show more options* and other rows with an arrow in the menus of the File Explorer open beside the menu, as in Windows. Pointing at one is
  enough, and the arrow keys go in and out.
- In the menu of the desktop, *View*, *Sort by*, *New* and *Show more options* open beside it in the same way, and so does *Shut down or
  sign out* in the menu of the Start button.
- Those menus line up with the row they come from, stay on the screen, and scroll when they are taller than it.
- The right-click menus of files, folders, the desktop, the bar and Start have the order and the names of Windows, such as *Copy as path*,
  *Pin to Quick access* and *Show more options*. What Windows does not have comes after it. *Group by*, *Ascending* and *Descending* are
  there too.
- *App history* in the Task Manager is there at once with what it knew last time, and shows the network in use first. On a PC that
  remembers many networks it took up to a minute. The other pages no longer wait for each other.
- It looks for a new version when the PC starts, and no longer several times a day.
- All apps pinned to the Windows taskbar come along: also two shortcuts to the same program, parts of Windows like the Control Panel,
  and programs on a network drive.
- With lyrics the pill always shows the name of the song in the same place. The words run below it, a long line in parts, and the pill
  does not get much longer.
- More songs have lyrics, also when your player has a slightly shorter or longer version.

## 0.6.0

Everything new in Smooth 0.7.0 and 0.7.1 is in here, next to what Clearpane already had. The
[changes of Smooth](https://github.com/fursonek/smooth/blob/main/CHANGELOG.md) list all of it. Most of it is off until you switch it on.

### New

- The bar can stand upright at the left or the right edge, and has a left and a right end next to its middle. *As in Windows* under
  *Settings → Bar* puts Start and the apps on the left.
- With several screens, each one can have a bar or not, hide it by itself, and leave out islands.
- 40 languages, with Arabic and Persian laid out from right to left. The texts that only Clearpane has are still in English in the 24 new ones.
- The words of the song, in the pill and in the home panel, and a thin line for how far it is.
- Virtual desktops on the bar, an island for the graphics card, and the batteries of Bluetooth devices.
- Badges and progress on the apps of the bar, files can be dropped on them, and a window can be shown whole while you point at its preview.
- Start has folders, a list with letters, three sizes and three places to open. Win+X opens the tools of Windows.
- Text from a picture, QR codes for links, a stopwatch, a second calendar, and the weather hour by hour.
- New tiles in quick settings, such as dark mode, airplane mode, hotspot and VPN, and their order is up to you.
- Pop-ups can come on the screen you choose, also over programs in full screen, and tell when a window flashes.
- Settings can go into a file for another PC.
- There is a version for PCs with an ARM processor, `clearpane-arm64.exe`.

### Better

- What you copied is encrypted on the disk for your Windows account. An older version would start with an empty list.
- Pop-ups stay quiet while your screen is shared or recorded. *Settings → Notifications* has a switch for that.
- The size is a slider now, from 70 to 150 %.
- The settings have more pages, so what stood on long ones is easier to find.
- It does less while nothing changes, during a game and while Windows saves energy.

### Fixed

- The taskbar of Windows should no longer flash on a second screen, and it comes back whatever happened to Clearpane.
- Pressing Win over a game or a program that runs as administrator opens our Start instead of the one of Windows.
- A click on a notification of Discord and similar programs leads to the chat it is about.
- With a hidden bar at the top, the close button of a maximized window can be clicked again.

## 0.5.0

### New

- Rest the pointer on the song in the pill to see its cover and control it: pause, skip, go to another part, shuffle, repeat, and
  jump back or ahead in podcasts and films. A click still opens the home panel. A switch under *Home panel* turns it off.
- The volume next to the song is the one of the player itself, for Spotify and others that show it, and a heart likes the song there.
- Buttons that are only a picture say what they do when you point at them.
- The settings of Clearpane can be searched: just start typing.
- The settings have pages of their own for Windows Update, storage, privacy, time and typing, and gaming.
- New on the pages that were there: night light, adding and removing Bluetooth devices, printers, touchpad, keyboard, microphones,
  mobile hotspot, flight mode, proxy, the picture on the lock screen, the name of the PC, high contrast and the size of the pointer.
- Sound has a page of its own that can do everything the old sound window of Windows does: names, balance, quality, speaker setup, spatial sound, enhancements, listening to a microphone, a device for each app and for calls, and the sounds of Windows itself.
- The Task Manager has everything the one of Windows has: big graphs with all the numbers for CPU, memory, disk, network and GPU, and pages for app history, startup apps, users, details and services.
- Apps from the Store that start with Windows can be switched, too.
- Apps that start for everybody on the PC can be switched here, too. Windows asks first.
- The file explorer has a gallery: all photos and videos by day, in their own shape, as big or small as you like, from the folders you choose.
- A search in the file explorer can be narrowed down by type, date, size and place, look into documents and archives, and remembers what you searched for.
- It understands the words Windows knows, such as `size:>10MB`, `date:last week` or `cat OR dog`, and a search can be saved and opened again, here and in Windows.
- Many more columns to show and sort by in the file explorer, such as date taken, artist or file version. They can be moved and fitted.
- Check boxes on files, a compact view, protected system files, network drives and *Restore all* in the Recycle Bin.
- Copying, moving and deleting have windows of their own: how fast it goes and what is left, pause, both files side by side before one
  is replaced, and which program still has a file open. Those of Windows come back with a switch under *Look*.

### Fixed

- Settings, Task Manager and File Explorer were in Start and in the search twice.
- After an update the old version is removed even if one of its windows was still open.
- Icons in the file explorer have smooth edges.
- A right click on a drive has *More options*, such as formatting it.
- *Stream* in the Discord panel is coloured while you stream, and a second click stops it. It works in every language of Discord.
- The icons of apps in the search no longer wait for pictures from the internet or from a slow disk.

## 0.4.1

### New

- *Settings → Home panel → Opens with* chooses the list you see first: stash, to do, notifications, or the last one you used.
- Previews show the buttons an app has made for the Windows taskbar, such as shuffle, repeat and favourite in Cider.

### Better

- When the apps take the whole bar on an upright screen, they stand in the middle of it.
- Clicking an app with several windows shows their previews, so you choose which one to open. Clicking it again closes them. An app with one
  window opens as before, and Win with a number still goes through the windows.

### Fixed

- Previews of Chrome, Edge and other browser windows are no longer blank when another window has covered them for a while.

## 0.4.0

### New

- *Settings → Bar → Keep window previews in place* shows the windows of an app in the order they were opened, so they no longer swap places
  as you use them.
- Pointing at the preview of a window shows the window itself for as long as you stay there, as the Windows taskbar does.
- Where the apps do not all fit, as on an upright screen, pointing at them gives them the whole bar. The rest comes back when you leave.

### Better

- The sports panel lists only results of today and yesterday, no longer those of the day before.

### Fixed

- The bar no longer stays on top of a Remote Desktop, or anything else in full screen, that stretches over several screens.
- Notifications show on top of a Remote Desktop in full screen.
- The bar comes back over a Remote Desktop in full screen while you use something on another screen, and leaves when you click into it again.

## 0.3.0

### New

- Somebody joining your Discord voice channel can pop up as a card like notifications and songs do, in the same place:
  *Settings → Discord → Show the name → Card*.
- Connect Discord the official way: it asks you once, and then tells Clearpane who joins, with their picture. Discord may not allow this for
  everybody yet. If it does not, your channel is read from its window as before.
- Click your Discord channel on the bar to see who is there, who is talking and who is muted, and to mute, deafen or leave. *Stream* asks
  in Discord what you want to share. If Discord is not in English, it only opens the channel there.
- *Settings → Home panel → Only music* leaves out videos in a browser, such as YouTube and YouTube TV.
- When more notifications wait behind the one that pops up, it says how many: *PowerShell, +1*.
- An icon of its own: four squares of glass.

### Better

- A paused song no longer stays in the pill. It still waits in the home panel.

## 0.2.1

### Better

- Notifications of web apps such as Snapchat show the logo of the app, and those of other sites the one of Edge, instead of a letter.

### Fixed

- Clicking a new song that pops up in the pill brings up the app that plays it, as it does in the other places.

## 0.2.0

### New

- A file explorer of its own, in place of the Windows one: tabs, pinned folders, previews, archives and several views. Win+E and opened folders
  go there.
- A Task Manager and settings of their own.
- A new right-click menu on the desktop, and title bars that match in the windows of other apps.
- Each of these can be switched off on its own, and then Windows shows its own again: open *Look* in the new settings.
- A new song pops up for a moment, with its cover.
- Notifications and songs can pop up where you want them: drag one to a corner of the screen, or choose it under *Settings → Notifications*.
  When there are several they lie on top of each other, and pointing at them spreads them out.
- The settings have a page for your screens: drag them to where they stand, and change resolution, refresh rate, scale, orientation, HDR and
  brightness. What you change goes back by itself unless you keep it.
- The settings have a page for themes: every Windows theme with its picture, any accent colour you like, and light or dark for apps and for
  Start on their own.
- Keep the apps, or the pill, in the middle of the screen, with the other islands on both sides: *Settings → Bar → In the middle of the screen*.
- The pill can be dragged along the bar like the other islands.
- Follow your teams: *Settings → Sports* finds them by name, in the NFL, NBA, NHL, MLB, college sports and the big soccer leagues. An island on
  the bar shows the live score, or when the next game is, and a click lists all of your teams' games,
  with their records, college rankings and places in the soccer tables. Several live games, or the results of today and the next game, take turns
  on the bar.
- Experimental: see your Discord voice channel and its server on the bar. Discord has not approved this. When somebody joins, their name shows for a few seconds: in place of the channel, next
  to it, or in a bubble above. Switch it on in *Settings → Discord*; there is nothing to sign in to. Joins are only noticed while Discord shows the
  server of your channel.

### Better

- *Settings → Notifications → Turn off Windows banners* does so for every app at once, and below it single apps can have theirs back, in place of
  the pill. It now also works while you only try the program beside the taskbar.

### Fixed

- Notifications no longer show twice.
- New windows open in front.

## 0.1.0

### New

- Smooth Clearpane is its own program now, built on Smooth 0.6.0.
- Updates come from the Smooth Clearpane page on GitHub.
- If you used Smooth, your settings, lists and clipboard come along the first time you start it. Smooth keeps its own copy.
- The settings show a new version as soon as you open them, and one click on "Update now" brings it.
- Smooth closes by itself when Smooth Clearpane starts, so the two never share a taskbar.
