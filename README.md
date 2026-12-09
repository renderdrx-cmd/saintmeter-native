# saintmeter native

saintmeter as a fully native app. rust and egui, no webview, no browser engine.
mac and windows. your audio files never leave the device.

the old tauri app stays in `saintmeter-desktop`. this is a separate app with its
own bundle id, so both can be installed at the same time.

## run

```sh
cargo run
```

## build

```sh
cargo build --release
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
- settings: theme, tooltips, tray, dock, reset, uninstall, updates
- history of the last measurements, kept between starts

## measure

the loudness engine follows itu-r bs.1770-4 and ebu r128. `tests/loudness_ffmpeg.rs`
compares it with `ffmpeg -af ebur128=peak=true` and fails when integrated, lra or
true peak differ by more than 0.1.

## files

```
src/main.rs          window and start
src/app.rs           state and layout
src/model.rs         genres, services, verdict
src/ui/              theme, header, tabs, views, chart, footer
src/audio/           decode and playback
src/loudness/        k-weighting, gating, true peak
src/platform/        paths, tray, dock, uninstall
src/update/          check, download, install
```

## license

private work, no license yet.
