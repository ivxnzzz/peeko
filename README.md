# Peeko

A tiny dock for Windows 10 and 11 (64-bit). It sits at the bottom of your main screen, above the taskbar, and peeks up when you need it.

![The face, peeking up](docs/face.png)

![The dock](docs/dock.png)

![The box, open](docs/box.png)

These pictures are drawn by Peeko's own code with stand-in icons. On your PC it shows the real Windows icons.

[![Watch the Peeko ad: a tiny dock for windows, it's free](promo/thumbnail.png)](promo/peeko-promo.mp4)

**[Watch the ad](promo/peeko-promo.mp4)** (27 seconds, with sound). The icons, song and files in it are made up. How it was made is in [promo](promo/README.md).

**Version 1.0.** The logic is tested, but it has had little use on real PCs so far. If something goes wrong, please [open an issue](https://github.com/ivxnzzz/peeko/issues).

Peeko is free. If you like it, you can [buy me a coffee](https://buymeacoffee.com/ivxnzzz) ☕

## Start

Download [`peeko.exe`](https://github.com/ivxnzzz/peeko/releases/latest/download/peeko.exe), or build it yourself (below). Put it in a folder it can stay in, then open it. There is nothing to install.
Windows may warn about an unknown publisher, because the file is not signed. Choose **More info**, then **Run anyway**, or build it yourself (below).

On the first start it pins File Explorer, your browser, VS Code, Terminal and Settings, if you have them.

## Use

| Do this | To |
|---|---|
| Stay on the little face for a moment, or click it | bring the dock up |
| Click an icon | open the app, show its window, or minimize it |
| Stay on the icon of an open app | see small live pictures of its windows. Click one to go there, or its x to close that window |
| Right-click an icon | see its windows, open a new one, remove it from the dock, close |
| Drag an icon | move it |
| Drag the dock by its clock | put it anywhere along the bottom, top, left or right, corners too. It holds on a little in the middle |
| Click the date or clock | see the calendar |
| Click the three small bars | open the music player (they show while something plays) |
| Click `+` | pick apps to add or remove |
| Drop an app, shortcut or file on the dock, or on the face | add it |
| Alt+Space, or click `>` | open the box |
| Right-click the clock | calendar, music, pc status, add apps, settings, help, quit |

If another program already uses Alt+Space, Peeko uses Ctrl+Alt+Space. `/settings` shows the one that works, and changes it.

In the box, type an app's or a file's name, a sum like `1250*12+300`, or a command:

`/` shows eight commands and **more**. The ones you use move to the top, and so do the apps you open from the search.

| Command | What it does |
|---|---|
| `/add`, `/add notepad` | shows all your apps to pick from, or adds one right away |
| `/clock` | date, calendar and timer |
| `/timer 20` | 20 minutes. The dock counts down and beeps. Click "time's up" to clear it |
| `/music` | what is playing, with play, skip and seek |
| `/pc` | battery, volume, brightness, processor, memory, disk, wifi, bluetooth |
| `/clip` | things you copied. Pick one to paste it |
| `/note buy milk` | saves a note. `/note` shows them all |
| `/work`, `/code`, `/play` | three sets of apps for the dock, each with its own icons |
| `/vol 40`, `/bright 70` | volume and brightness |
| `/wifi`, `/bluetooth` | turns them on or off |
| `/shot` | saves the whole screen in Pictures, Screenshots |
| `/snip` | lets you pick a part of the screen |
| `/lock` | locks the pc |
| `/light`, `/dark` | switches the theme |
| `/hide` | turns hiding when idle on or off |
| `/settings` | icons, size, color, clock, shortcut, start with pc and more |
| `/help` | a short guide |
| `/folder` | opens Peeko's own files |
| `/coffee` | opens my Buy Me a Coffee page, if you like Peeko |
| `/quit` | closes Peeko |

- **Notes and copies:** Enter copies a note or pastes a copy. Del or a right-click removes it.
- **Player:** Enter plays or pauses, left and right skip.
- **PC page:** click a volume or brightness bar, scroll over it, or use left and right. Enter turns wifi or bluetooth on and off.
- **Line icons** fit common apps. Others show two letters.

The player shows whatever Windows shows in its own media controls, so Spotify, YouTube in a browser and most players work. Some apps do not tell the length or the cover. Brightness works on most laptops, and on monitors that allow it over the cable.

The file search looks at names only, in Desktop, Documents, Downloads, Pictures, Videos and Music.

What you copy is kept in memory only, at most 20 things, and is gone when Peeko closes. Copies that a password manager marks as private are skipped. Turn it off with **copy history** in `/settings`.

Grey icons are closed, colored ones are open. A short line means one window, a long line means more.

## Update

Close the old one with `/quit`, then put the new `peeko.exe` from [Releases](https://github.com/ivxnzzz/peeko/releases) in its place. Your pins and settings stay.

## Files

With more than one screen, Peeko goes to the one the mouse is on. `/settings` can keep it on the main one, and **place** there also changes the edge.

- Settings, pins, notes and what you use most: `%APPDATA%\Peeko` (`/folder` opens it). For a shortcut that is not in the list, edit `hotkey` in `peeko.txt` and restart Peeko.
- Saved icons and the list of apps: `%LOCALAPPDATA%\Peeko`

Peeko itself sends nothing over the internet. "search web" opens Google in your browser, and `/coffee` opens my Buy Me a Coffee page there.

To remove it: turn off **start with pc** in `/settings`, `/quit`, then delete the exe and those two folders.

## Build

With Rust and the Visual Studio C++ build tools:

    cargo build --release

The exe is then in `target\release`. `cargo test` checks the logic.

- `src/ui.rs` what it shows and how it answers
- `src/draw.rs` the drawing
- `src/apps.rs`, `calc.rs`, `config.rs` apps, sums, settings
- `src/live.rs` the calendar, and what the player, pc and copies pages show
- `src/files.rs` the file search
- `src/side.rs` asks Windows about music and the pc
- `src/win.rs` everything else that talks to Windows

## License

MIT, see [LICENSE](LICENSE). The font is JetBrains Mono, under its own license in `assets/JetBrainsMono-OFL.txt`. The open-source libraries inside `peeko.exe` are listed with their licenses in [CREDITS.txt](CREDITS.txt).
