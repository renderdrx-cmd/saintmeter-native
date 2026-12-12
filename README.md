# saintmeter native

## download

version 0.1.8, windows and mac.

- [saintmeter-0.1.8-windows-x64.exe](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v0.1.8/saintmeter-0.1.8-windows-x64.exe) - the app itself, one file, nothing to install.
- [saintmeter-0.1.8-windows-x64.zip](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v0.1.8/saintmeter-0.1.8-windows-x64.zip) - the same exe in a zip.
- [saintmeter-0.1.8-macos-arm64.zip](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v0.1.8/saintmeter-0.1.8-macos-arm64.zip) - holds `saintmeter.app` for apple silicon, drag it to applications.
- [saintmeter-0.1.8-macos-x64.zip](https://github.com/renderdrx-cmd/saintmeter-native/releases/download/v0.1.8/saintmeter-0.1.8-macos-x64.zip) - the same app for intel macs.

the build is not notarized: on mac, right click the app and choose open the first time.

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
- settings: theme, tooltips, updates, report, uninstall

## roadmap

- 0.1.2: shortcuts. play stays on space, every other key is yours to set.
- 0.1.3: auto update. no console window on windows any more.
- 0.1.4: a menu under the name, and save of the numbers as a text file.
- 0.1.5: the saved text holds every value of both tabs, and the history is gone.
- 0.1.6: the saved text is laid out for a person to read.
- 0.1.7: seek on the curve and with the arrow keys, and a switch to the reference starts it.
- 0.1.8: only space is bound at the start, and the keys live in their own window.
- next: uninstall.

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
assets/              the gear and the app icon
```

## license

private work, no license yet.
