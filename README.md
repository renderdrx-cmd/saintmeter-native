# saintmeter

a free loudness meter for windows and mac: one file in, integrated lufs, true
peak and loudness range out, against a genre target. native, no webview, no
account, and the audio never leaves your computer.

site: https://saintmarzi-repos.freebuff.site/saintmeter/ · repo:
https://github.com/renderdrx-cmd/saintmeter-native

## download

version 1.0.1, windows and mac.

on windows, take the setup:

- [saintmeter-1.0.1-windows-x64-setup.exe](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v1.0.1/saintmeter-1.0.1-windows-x64-setup.exe) - the normal download. it installs for your user only, without an admin prompt, at `%LOCALAPPDATA%\Programs\saintmeter`, and puts one saintMeter entry in the start menu and one line in the installed apps list.
- [saintmeter-1.0.1-windows-x64.exe](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v1.0.1/saintmeter-1.0.1-windows-x64.exe) - the portable app, one file, nothing to install. keep it in a folder of its own: it updates itself in place.
- [saintmeter-1.0.1-windows-x64.zip](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v1.0.1/saintmeter-1.0.1-windows-x64.zip) - the same exe in a zip.

on mac, take the dmg for your chip:

- [saintmeter-1.0.1-macos-arm64.dmg](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v1.0.1/saintmeter-1.0.1-macos-arm64.dmg) - apple silicon. open it, drag `saintmeter` into `Applications`.
- [saintmeter-1.0.1-macos-x64.dmg](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v1.0.1/saintmeter-1.0.1-macos-x64.dmg) - intel macs, the same way.
- [saintmeter-1.0.1-macos-arm64.zip](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v1.0.1/saintmeter-1.0.1-macos-arm64.zip) - the fallback: holds `saintmeter.app`, drag it to applications.
- [saintmeter-1.0.1-macos-x64.zip](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v1.0.1/saintmeter-1.0.1-macos-x64.zip) - the same app for intel macs, as a zip.

## the warning the first time

the windows build is not signed with a paid certificate. windows may say
"windows protected your pc": choose *more info*, then *run anyway*.

the mac build is signed ad hoc, so macOS does not call it damaged. it is not
notarized: if macOS says it cannot check the developer, right click the app and
choose *open* the first time. after that a double click is enough.

the mac dmg is tested on a real Apple silicon Mac and works there: it opens,
the app goes into applications, and it runs. it is not notarized, so a
downloaded copy still needs the right click and *open* the first time.

the Intel dmg is built and checked in CI, but it was not opened on an Intel Mac.

## load a file

- drag a file onto the window, or
- click the empty area in the middle, or the `open file` link in the top right,
  or give `open file` a key in the shortcuts window.

a long file is read and measured while the window keeps working: a faint
`analysing…` line shows first, then the numbers for the part that is done, and
the curve in the advanced view fills up. opening another file stops the one
that runs, so two files never mix.

## shortcuts

- space: play and pause. this is the only key that is set at the start.
- every other action can take a key in the settings panel, under `shortcuts`:
  play / pause, open file, swap track and reference, basic view, advanced view,
  settings, theme, save, clear track, quit.
- the arrows walk the track 5 seconds, also while the key is held.

## what the saved text holds

the menu under the name has `save`: one plain text file with the values of the
track, in sections. it holds the file name and the date, the genre target, the
integrated loudness, the momentary max (the loudest 400 ms block), the short
term max (the loudest 3 s window), the true peak and how it was oversampled,
the sample peak, the peak to loudness ratio, the loudness range with its low
and high, the standard it follows, and one row per streaming service. the curve
at the end is the integrated value up to that second, and the header says so.

## what it reads

wav, mp3, aiff, flac, ogg and m4a. `aif`, `caf` and `aac` are offered by the
open dialog too. wma is not read. `tests/readable.rs` makes one file per format
and checks that the app opens it.

## where the settings live

- windows: `%APPDATA%\saintmeter\settings`
- mac: `~/Library/Application Support/saintmeter/settings`

one small text file: genre, theme, tooltips, auto update, the size and place of
the window, and your shortcuts. it is left alone by an update.

## how to uninstall

- windows, with the setup: windows settings, apps, saintMeter, uninstall. that
  removes the program and the start menu entry. the settings file stays; delete
  `%APPDATA%\saintmeter` to remove it too. the `uninstall` row in the settings
  panel removes only the settings file, and closes the app.
- windows, portable: delete `saintmeter.exe`, and `%APPDATA%\saintmeter` with
  it if you want the settings gone.
- mac: drag `saintmeter` from `Applications` to the bin, and delete
  `~/Library/Application Support/saintmeter`.

## feedback

straight to the maker, by email: renderdrx@gmail.com. the settings panel has a
`feedback` row and a `report` row that open your mail app.

## what it does

- load an audio file, show lufs, true peak and lra
- loudness over time, with the genre target line
- basic and advanced tabs
- verdict against a genre target, and that target on one line with the
  streaming rows, with where the track lands against it
- reference track with the difference to the main track
- streaming changes per service
- playback with the space bar
- seek: a click or a drag on the curve, and the arrow keys for 5 seconds
- auto update: a newer build is downloaded, checked and put in place
- the window comes back at the size and in the place you left it
- a menu under the name: open, save every number as text, clear, quit
- settings: theme, tooltips, updates, shortcuts, report, feedback, uninstall

free and fully open source, no account and no tracking. the audio file stays on
your device and is never sent anywhere.

## measure

the engine follows itu-r bs.1770-4 and ebu r128: k-weighting, 400 ms blocks
with 75 percent overlap, absolute gate at -70 lufs, relative gate at -10 lu, a
3 second window for the range, and an oversampled true peak. the lfe channel is
not counted, as the standard says.

`tests/loudness_ffmpeg.rs` compares the numbers with `ffmpeg -af
ebur128=peak=true` and fails when integrated, lra or true peak differ by more
than 0.1. `tests/audit_reference.rs` prints a table of reference signals next to
ffmpeg, and `tests/audit_timing.rs` prints how long a 10 minute track takes.
`AUDIT.md` holds the audit, the numbers, and what is still open.

## build from source

```sh
cargo build --release
cargo test
```

rust and egui, no webview, no browser engine. the tests that compare with
ffmpeg need `ffmpeg` on the path. release builds are made by github actions for
windows x64, mac apple silicon and mac intel.

the old tauri app stays in `saintmeter-desktop`. this is a separate app with its
own bundle id, so both can be installed at the same time.

## files

```
src/main.rs          window and start
src/app.rs           state and layout
src/model.rs         genres, services, verdict
src/ui/              theme
src/audio/           decode and playback
src/loudness/        k-weighting, gating, true peak
src/settings.rs      settings file
src/update.rs        the update check
src/report.rs        report mail and links
assets/              the gear of the settings button, the app icon and the windows ico
installer/           the inno setup script for the windows setup
tools/make_icons.py  draws the app icon, the ico and the 1024 png for mac
```

## roadmap

- 0.1.2: shortcuts. play stays on space, every other key is yours to set.
- 0.1.3: auto update. no console window on windows any more.
- 0.1.4: a menu under the name, and save of the numbers as a text file.
- 0.1.5: the saved text holds every value of both tabs, and the history is gone.
- 0.1.6: the saved text is laid out for a person to read.
- 0.1.7: seek on the curve and with the arrow keys, and a switch to the reference starts it.
- 0.1.8: only space is bound at the start, and the keys live in their own window.
- 0.1.9: a real windows setup, per user and without admin, and the icon inside the exe.
- 0.1.10: the app icon of the webview build, and a clean temp folder after an update.
- 0.1.11: exact numbers, 7.1 counted, an honest empty state, and more in the saved text.
- 0.1.12: a click on the drop area opens the file picker, and a dmg for mac.
- 0.1.13: a long file is measured without freezing the window, and its numbers come as they are made.
- 1.0.0: the first release that is meant to last: the same app, with the loose ends tied.
- 1.0.1: the genre target on the streaming line, with a word for where the track lands, and a window that opens where you left it.

## license

mit. free to use, change and share, with the copyright line kept. see `LICENSE`.
