saintmeter measures a track: lufs, true peak and lra, against a genre target.
one file, native, no webview. your audio never leaves the device.

a long file does not freeze the window any more. the file is read and measured
on a worker thread that leaves a core for the window, so the window keeps
drawing and can be dragged the whole time.
the numbers come while the file is still measured: a faint "analysing…" line
first, then the length, then the numbers for the part that is done, and the
curve fills up in the advanced view. a 10 minute stereo file shows its first
number after 0.7 s instead of 5 s.
opening or dropping another file stops the one that runs, so two files never
mix.

windows: saintmeter-0.1.13-windows-x64-setup.exe is the normal download. mac:
saintmeter-0.1.13-macos-arm64.dmg or saintmeter-0.1.13-macos-x64.dmg.

not notarized: if macOS says it cannot check the developer, right click the app
and choose open the first time.
