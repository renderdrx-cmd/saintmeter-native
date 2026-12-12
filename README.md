# saintmeter native

## download

version 0.1.13, windows and mac.

on windows, take the setup:

- [saintmeter-0.1.13-windows-x64-setup.exe](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v0.1.13/saintmeter-0.1.13-windows-x64-setup.exe) - the normal download. it installs for your user only, without an admin prompt, at `%LOCALAPPDATA%\Programs\saintmeter`, and puts one saintMeter entry in the start menu and one line in the installed apps list.
- [saintmeter-0.1.13-windows-x64.exe](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v0.1.13/saintmeter-0.1.13-windows-x64.exe) - the portable app, one file, nothing to install. keep it in a folder of its own: it updates itself in place.
- [saintmeter-0.1.13-windows-x64.zip](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v0.1.13/saintmeter-0.1.13-windows-x64.zip) - the same exe in a zip.
- [saintmeter-0.1.13-macos-arm64.dmg](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v0.1.13/saintmeter-0.1.13-macos-arm64.dmg) - the normal mac download: open it, drag `saintmeter` to `Applications`.
- [saintmeter-0.1.13-macos-arm64.zip](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v0.1.13/saintmeter-0.1.13-macos-arm64.zip) - the fallback on apple silicon: holds `saintmeter.app`, drag it to applications.
- [saintmeter-0.1.13-macos-x64.zip](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v0.1.13/saintmeter-0.1.13-macos-x64.zip) - the same app for intel macs, as a zip.
- [saintmeter-0.1.13-macos-x64.dmg](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v0.1.13/saintmeter-0.1.13-macos-x64.dmg) - the same dmg for intel macs.

the setup leaves your settings alone. the uninstall in the settings panel, or
the line in windows settings under apps, removes the program and the start menu
entry and asks whether the settings file should go too.

the mac build is signed ad hoc, so macOS does not call it damaged. it is not
notarized: if macOS says it cannot check the developer, right click the app and
choose open the first time.

## what it is

- free and fully open source
- nothing is uploaded: the audio file stays on your device and is never sent anywhere
- no account, no sign-up, no tracking
- feedback goes straight to the maker by email: renderdrx@gmail.com

## build from source

```sh
cargo build --release
```

the app is rust and egui, no webview, no browser engine. mac and windows.

the old tauri app stays in `saintmeter-desktop`. this is a separate app with its
own bundle id, so both can be installed at the same time.

## run

```sh
cargo run
```

release builds are made by github actions for windows x64, mac apple silicon
and mac intel.

## what it does

- load an audio file, show lufs, true peak and lra
- loudness over time with a dashed target line
- basic and advanced tabs
- verdict against a genre target
- reference track with the difference to the main track
- streaming changes per service
- playback with the space bar
- seek: a click or a drag on the curve, and the arrow keys for 5 seconds
- shortcuts: play / pause starts on space, and every action can take a key in the shortcuts window
- auto update: a newer build is downloaded, checked and put in place
- a menu under the name: open, save every number as text, clear, quit
- the saved text: integrated, momentary max, short-term max, true peak, sample peak,
  peak to loudness, lra with its low and high, the standard, and the streaming rows
- settings: theme, tooltips, updates, report, uninstall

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
- next: 1.0.0.

## measure

the loudness engine follows itu-r bs.1770-4 and ebu r128. `tests/loudness_ffmpeg.rs`
compares it with `ffmpeg -af ebur128=peak=true` and fails when integrated, lra or
true peak differ by more than 0.1.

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

## license

private work, no license yet.
