<p align="center"><img src="site/img/icon.svg" width="96" alt=""></p>
<h1 align="center">Raseef · رصيف</h1>
<p align="center">A liquid glass dock for Windows 11. Icons grow under the pointer, and windows pour into them.</p>
<p align="center"><a href="https://github.com/EmadEdu2033/raseef/releases/latest/download/raseef.exe"><b>Download raseef.exe</b></a> · <a href="https://raseef-app.github.io/">Website</a> · <a href="#بالعربي">بالعربي</a></p>

![A window pours into its icon on the dock and comes back](site/img/genie.webp)

*Raseef* is Arabic for a quay, the place where things dock. It takes the place of the taskbar, the Start menu, Alt+Tab and the quick
settings. It is one native program written in Rust, drawn by the compositor that Windows itself uses. No browser engine, no background
service, no account.

> **State: 0.6, early.** It runs, and it is careful with your taskbar, but it is young, so expect rough edges. `raseef --try` starts it next
> to the normal taskbar and changes nothing.

**Raseef is based on [Smooth](https://github.com/fursonek/smooth) 0.5.0** by fursonek and its contributors, who made most of what you read about
below. New in Raseef are the liquid glass, the dock and its growing icons, windows that pour into them, and the list of what uses your camera and
microphone. [CHANGELOG.md](CHANGELOG.md) has all of it.

## What it does

**The dock** is made of liquid glass: its edge bends what is behind it, live, like a lens. Icons grow under the pointer. A window that is minimised pours
into its icon, and comes out of it again. It costs nothing while nothing moves, and it steps aside for games.

![Icons grow under the pointer](site/img/wave.webp)

**The bar** has one island per thing: apps, date and weather, memory, processor, disks, network, AI plan limits, GitHub
activity, screen time, wallpaper. Drag islands and apps to reorder them. Icons grow under the pointer, windows show live
previews that can be dragged to where the window should go, a program that wants you turns amber. It appears on every
screen, at the bottom or at the top, and always in the middle, whatever is on it. It can hide by itself, always or only
while a window reaches it: touch the edge of the screen and it comes out from under the pointer, spreading to both
sides.

Hover over a player on the bar to play, pause or skip tracks from its window preview. Raseef shows the controls the
player offers to Windows when it can match the app to a single media session. Turn off *Settings → Home panel → Music*
to hide these controls.

**It answers to the touch.** Icons give way when pressed and hop when they open something, until its window is there. Buttons
light up from the point of the click, islands rise to meet the pointer. There is a calm style without the bounces, and
three speeds.

**The pill** in the middle shows what matters now: the music with a live sound wave, a running timer, the next event, a
notification, a volume change, a microphone or camera in use, a login code to copy. Click it and it becomes the home panel:

- player with seeking, timer and focus mode;
- stash: the last things you copied, and files you dropped on the pill, ready to be dragged out again into any program;
- to-do list, notifications, calendar. “Dentist at 3 pm tomorrow” is enough to add an event.

**What you copied** opens with <kbd>Win</kbd>+<kbd>V</kbd>: texts, links, colours, files, and pictures you can actually see.
Type to search, arrows to choose, and <kbd>Enter</kbd> puts it right where you were typing. What you use often can be kept for good.

**A screenshot** flies into the pill and waits there for a few seconds. Drag it straight into a chat or a folder, or point at it for a
closer look and draw on it. If you do nothing, it goes away by itself, and is in the list if you need it later.

![The clipboard list](site/img/clips.webp)

**Start and search** open with the Windows key: apps, Steam games, settings, files, sums, a few words with a meaning
of their own (`timer 10`, `yt lo-fi`, `gh rust`), and the web. A right click on an app pins it, runs it as administrator, shows where
its file is, or uninstalls it.

**Alt+Tab** shows live windows. Type to filter, press a number to jump, Delete to close.

**AI plan limits** of all your accounts are one small mark on the bar, a ring for each that empties as the plan is used,
quiet until little is left. A click shows how much of every limit is left, when it starts over, and whether it will last at
this pace. The numbers come from what other programs keep on your computer: [T3 Code](https://github.com/pingdotgg/t3code)
(every account you use in it), Claude Code, Codex, Antigravity, or [any file or address of your own](#limits-from-anywhere).

**Agents.** If you let several of them work in T3 Code, the pill can tell you when one is done, has a question or needs your
permission, and a click opens that thread. Off until you switch it on under *Notifications*.

**Quick settings** hold Wi-Fi, Bluetooth, sound output, a volume for every app, brightness (external monitors too), power
mode, colour picker, night light, and the icons other programs keep in the notification area. While a program uses your camera or microphone, a green
or orange dot shows on the bar, and quick settings name the program.

<p align="center"><img src="site/img/quick.webp" width="45%" alt="Quick settings"> <img src="site/img/home.webp" width="39%" alt="The home panel"></p>

Colours follow the wallpaper. There is a dark and a light theme, English and Polish, keyboard control everywhere, names
and values for screen readers, and no movement when Windows is told to show no animations.

| Keys | |
|---|---|
| <kbd>Win</kbd> | Start and search |
| <kbd>Win</kbd>+<kbd>1</kbd>…<kbd>9</kbd> | that app on the bar; with <kbd>Shift</kbd> a new window |
| <kbd>Win</kbd>+<kbd>A</kbd> | quick settings |
| <kbd>Win</kbd>+<kbd>B</kbd> | focus the first notification-area icon in quick settings. Use the arrows to choose one and <kbd>Shift</kbd>+<kbd>F10</kbd> or the Menu key to open its menu |
| <kbd>Win</kbd>+<kbd>V</kbd> | what you copied; <kbd>Ctrl</kbd>+<kbd>Enter</kbd> copies it without pasting, <kbd>Ctrl</kbd>+<kbd>P</kbd> keeps it, <kbd>Ctrl</kbd>+<kbd>Tab</kbd> shows only pictures, texts or files |
| <kbd>Alt</kbd>+<kbd>Tab</kbd> | windows |
| middle click on an app | new window by default. Turn on *Settings → Bar → Apps → Middle-click to close an app* to close all its windows instead |
| drag a window's preview | move the window there, also to another screen; <kbd>Esc</kbd> puts it back |
| right click | menu; <kbd>Shift</kbd>+right click on a notification-area icon to pin it, unpin it or end its program |

Each of these can be handed back to Windows in the settings.

Turn on *Settings → Bar → Floating panels* to open Start, search, quick settings and other panels above the bar without moving its icons.
If the bar is at the top, panels open below it. Turn the switch off to let the islands expand again.

To show the bar on the main monitor alone, turn off *Settings → Bar → On every screen*. With a bar on every screen, *Open apps* below it chooses
whether each shows all open apps or only those with a window on that screen.

To keep a notification-area icon on the bar, open quick settings and choose *Pin icons* beside *In the background*.
You can also use *Settings → Bar → Tray icons*. Pinned icons appear together while their apps are running.
Drag the group to move it. When space runs out, select the count to see the rest in quick settings.

## Your taskbar always comes back

Replacing a part of the system is only acceptable if it can never leave you without one.

- What the taskbar was like is written down **before** it is hidden.
- A second, tiny process waits for the first. When Raseef quits, crashes or is killed, even together with its process tree, that one
  puts the taskbar back. After a crash it also starts Raseef again, unless it had been running for less than a minute.
- No system file is touched, nothing is injected into other programs, no administrator rights are needed.
- If all else fails: `raseef --restore`.

## Getting it

Download `raseef.exe` from the [latest release](https://github.com/EmadEdu2033/raseef/releases/latest). It is one file:

```
raseef.exe --try        beside the Windows taskbar, no keys taken
raseef.exe              the real thing
raseef.exe --install    copies it to your programs, with a shortcut
```

The file is not signed, so Windows may warn about it the first time. To build it yourself, get [Rust](https://rustup.rs) and the
Visual Studio C++ build tools, and run `cargo build --release`; the program is then in `target\release`.

`--quit` ends it, and `--uninstall` (or *Installed apps* in Windows) removes it. Settings, to-dos and the rest live in
`%LOCALAPPDATA%\Raseef`; `config.toml` can be edited by hand.

Needs Windows 11 on x64. Raseef has been tried on build 26200; Smooth, on 26300.

If you used Smooth, Raseef takes over your settings the first time it starts, and leaves the old ones where they are.

**Updates** come from inside. When there is a new version, the pill says so; a click shows what is new, and *Update now* brings
it. Raseef is back within a second or two, with a running timer still running. If the new version does not start, the old one takes its place
again. Nothing is installed without that click, and *Settings → About* has a switch to stop looking.

## What it costs

Measured on an ordinary laptop with Windows 11, December 2026:

| | |
|---|---|
| Program file | 3.7 MB, nothing beside it |
| Memory, as Task Manager shows it | about 30 MB |
| Processor, at rest | under 1 % |

The interface sleeps between events, and the compositor moves things at the refresh rate of each screen without it. Processor
time at rest comes from reading the load for the islands every two seconds, and from the sound wave while music plays.

## Privacy

There is no telemetry and no account. One thing is on from the start, and can be switched off under *Settings → About*: a few times a
day Raseef asks GitHub whether there is a new version. GitHub sees what it sees of every visitor, an address and the name of the program. Everything
else talks to the network only once you switch it on:

| | |
|---|---|
| New versions | nothing about you or your computer, to [GitHub](https://github.com/EmadEdu2033/raseef/releases) |
| Weather | what you type to find your town, then its coordinates, to [Open-Meteo](https://open-meteo.com) |
| GitHub activity | your public contributions page, once you enter a user name |
| Calendars | the `.ics` addresses you add |
| AI plan limits | the `https://` addresses you add, if any |

Login codes are found by looking at notifications on your computer, and stay there. The clipboard list, pictures included, is
a folder on your computer and nothing else. It can be switched off, and leaves out what password managers mark as private. AI plan limits come from files T3 Code and Codex keep on your computer and from the
status line of Claude Code, which you can connect in the settings. Antigravity is asked through its own command line, `agy`; Raseef never signs in anywhere for them. The pictures of
people in notifications come from the list of notifications Windows keeps.

## Limits from anywhere

*Settings → AI limits → Something else* takes the path of a JSON file or an `https://` address. Whatever can write this
can put a limit on the bar:

```json
{
  "name": "Budget",
  "windows": [{ "label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200 }]
}
```

`used` is a percentage unless there is an `of`. `resets_at` is a date or Unix seconds, `minutes` is how long the limit runs; both
may be left out. For several accounts, give a list of these, or `{"accounts": [...]}`. The file is read again every few minutes.

## Known limits

- Virtual desktops and Win+Tab stay with Windows.
- Night light and casting have no public interface, so those tiles open the page Windows has for them.
- While a program that runs as administrator is in front, Windows keeps its keys from normal programs, so the Windows key and
  Alt+Tab behave as usual there.
- Some parts have only been tested with made-up data, because the computer they were written on does not have the hardware:
  battery, laptop brightness, joining a Wi-Fi network.
- Not tried at all: touch screens, input method editors, games in exclusive full screen, ARM64.

## The code

| | |
|---|---|
| [`crates/motion`](crates/motion) | springs that can be interrupted at any moment |
| [`crates/shapes`](crates/shapes) | colours, palettes from a wallpaper, rectangles |
| [`crates/compose`](crates/compose) | glass, shadows, text and springs on the Windows compositor |
| [`crates/core`](crates/core) | everything decided without asking Windows; fully unit-tested |
| [`crates/platform`](crates/platform) | windows, sound, media, notifications, network, taskbar |
| [`crates/shell`](crates/shell) | the program |

[docs/DESIGN.md](docs/DESIGN.md) explains how it works and why. [CONTRIBUTING.md](CONTRIBUTING.md) says how to change it.
The website is in [`site`](site). [`film`](film) makes the film about Smooth, and is kept as it came.

## Licence

The program is free software under the [GNU GPL, version 3](LICENSE), as is Smooth, on which it is based. Raseef was changed from Smooth 0.5.0 in December 2026.
Parts of the glass follow [Liquid Glass Kit](https://github.com/bilalgursen/liquid-glass) by Bilal Abdullah Gürşen, under MIT; see [NOTICE](NOTICE). `motion`, `shapes` and `compose` can be used in anything, under
MIT or Apache 2.0. Weather data by [Open-Meteo](https://open-meteo.com), CC BY 4.0.

Raseef is an independent project, not affiliated with or endorsed by Microsoft. Windows is a trademark of Microsoft.

Raseef is an independent project, not connected with Microsoft.

## بالعربي

<div dir="rtl">

**رصيف** دوك من الزجاج السائل لويندوز 11، بيشتغل مكان شريط المهام. الأيقونات بتكبر تحت الماوس، والشبابيك بتنسكب جوا أيقوناتها لما تصغّرها.

- **التحميل:** نزّل [raseef.exe](https://github.com/EmadEdu2033/raseef/releases/latest/download/raseef.exe) وافتحه. ملف واحد من غير تثبيت ومن غير حساب.
- **لو ويندوز حذّرك:** الملف لسه من غير توقيع رقمي. اختار More info وبعدها Run anyway، أو ابنيه بنفسك من الكود.
- **عشان تقفله:** كليك يمين على الدوك واختار Quit، وشريط ويندوز بيرجع مكانه على طول.
- **التجربة من غير ما يتغير حاجة:** شغّله بالأمر `raseef.exe --try`.

البرنامج مبني على [Smooth](https://github.com/fursonek/smooth) من fursonek، وهو برنامج حر برخصة GPL 3.0. لغة البرنامج نفسه إنجليزي وبولندي لحد دلوقتي.

</div>
