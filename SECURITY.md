# Security

## Which versions get fixes

Only the [latest release](https://github.com/Timidis1/clearpane/releases/latest). If you have an older one, please update first and see whether the problem
is still there.

## Report a problem

**Please do not open a public issue for it.** Use
[Report a vulnerability](https://github.com/Timidis1/clearpane/security/advisories/new) instead. Only the maintainers can read that.

It helps to know:

- what somebody could do with it
- the steps that show it
- your version of Smooth Clearpane and of Windows

Leave passwords, tokens and private data out of the report and out of pictures.

We are a small team doing this in our free time. We answer as soon as we can, tell you when it is fixed, and name you in the changelog if you like.
Please keep it to yourself until the fix is out.

## What counts

For example: running code or getting administrator rights through Smooth Clearpane, reading what it stores (the clipboard history, sign-ins,
notifications), or getting it to install an update that is not ours.

A crash, or something that looks wrong, is a normal [issue](https://github.com/Timidis1/clearpane/issues).

If it is in the original as well, please also tell [Smooth](https://github.com/fursonek/smooth), which this is built on.

## Is my download the real one?

Only download from the [releases](https://github.com/Timidis1/clearpane/releases) here. The program is not signed, so Windows may warn about it.
Each release has a `SHA256SUMS.txt`. This shows the sum of your file to compare:

```powershell
Get-FileHash clearpane.exe
```

The built-in update makes this comparison by itself, and does not install a file that does not match.
