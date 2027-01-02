# Privacy

Last changed: December 30, 2026

Smooth Clearpane runs on your PC. It has no account, no ads and no tracking, and there is no server of ours. Nothing you do in it is sent to the
people who make it.

## What stays on your PC

Your settings, to-do list, events, what you copied, screen time and similar things are kept in `%LOCALAPPDATA%\Clearpane`. You can open that folder
under *Settings → Privacy & security*, and delete anything in it. *Remember what I copy* can be switched off under *System → Clipboard*.

## Discord

This part is off until you switch it on.

If you connect Discord, it asks you first. After that the Discord app on your PC tells Clearpane:

- which voice channel you are in, with the name and picture of its server
- who is in it and who joins or leaves, with their names and pictures
- your own Discord ID, to tell you apart from the others

Clearpane uses this only to show it to you. It does not read your messages, does not keep the names or pictures on the disk, and does not pass
anything on. The only thing it keeps is the key Discord gives it, encrypted by Windows for your user. That key is only ever sent to Discord.

*Stream* looks for the button that shares your screen in the Discord window and presses it. What is shared is up to you and Discord.

*Settings → Smooth Clearpane → Discord → Disconnect* deletes the key and tells Discord to end it. You can also remove Clearpane in Discord under *User Settings →
Authorized Apps*.

If you show your voice channel without connecting, or Discord does not allow the connection, Clearpane reads its name and the people in it from the
Discord window on your PC. That is not kept or sent anywhere.

## What goes online

Like any program that asks a website for something, Clearpane shows that website your IP address. It asks:

| Who | What for | When |
|---|---|---|
| GitHub | new versions | when it starts, and when the PC wakes up after half a day or more, unless you switch it off |
| GitHub | public contributions | if you enter a name |
| Discord | signing in, pictures | if you connect it |
| Open-Meteo | weather and air quality for the town you chose, or for where you are to about a kilometre | if you choose one of them |
| LRCLIB | the words of a song, by its title and artist | if you open the lyrics or show them in the pill |
| ESPN | scores, schedules and logos | if you look for or follow a team |
| Addresses you enter yourself | calendars, plan limits | if you add them |

Where you are comes from Windows, which asks you first and can take it back.

A web search opens in your browser. Each of these services has its own privacy policy.

## Changes and questions

If this changes, the new text is on this page, and [its history](https://github.com/Timidis1/clearpane/commits/main/PRIVACY.md) shows what changed.
Questions are welcome under [Issues](https://github.com/Timidis1/clearpane/issues). Please leave out anything private, because everybody can read them.
