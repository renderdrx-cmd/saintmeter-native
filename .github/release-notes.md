saintmeter 1.0.1.

a free loudness meter for windows and mac. open an audio file and it shows the
integrated lufs, the true peak and the loudness range, against a genre target,
with a reference track to compare and the change each streaming service makes.
it is free and open source, it needs no account, and the audio file never
leaves your computer.

what is new since 1.0.0:
- the genre target sits on one line with the streaming rows: the genre name,
  its typical integrated loudness and a short word for where the track lands
  against it (on target, too loud, too quiet). the streaming rows answer what
  a service does; this line answers what the genre expects.
- every genre target now says where its number comes from, in the code: the
  median of a 2026 survey of 314,876 released tracks, apple's podcast figure,
  or a plain note that the number is a house value with no published source.
- the window comes back at the size and in the place you left it. a saved
  rectangle that no longer fits the screen is pulled back inside it, and one
  that makes no sense at all falls back to the default size in the middle.
  `reset window position` in the settings panel puts it back by hand.

site: https://saintmarzi-repos.freebuff.site/saintmeter/
repo and every file: https://github.com/renderdrx-cmd/saintmeter-native

windows: saintmeter-1.0.1-windows-x64-setup.exe is the normal download. mac:
saintmeter-1.0.1-macos-arm64.dmg or saintmeter-1.0.1-macos-x64.dmg.

the windows build is not signed with a paid certificate: windows may say
"windows protected your pc", choose more info, then run anyway. the mac build
is signed ad hoc and not notarized: right click the app and choose open the
first time.
