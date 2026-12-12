saintmeter 1.0.0.

a free loudness meter for windows and mac. open an audio file and it shows the
integrated lufs, the true peak and the loudness range, against a genre target,
with a reference track to compare and the change each streaming service makes.
it is free and open source, it needs no account, and the audio file never
leaves your computer.

the way here, in a few lines:
- the numbers are exact: the -23.0 lufs reference tone reads -23.0, not -22.9
- 7.1 and other surround files count their back and side channels, the lfe
  stays out, as the standard says
- a file that is too short or silent says "no reading" instead of a verdict
- the saved text holds the momentary and short term maxima, the sample peak,
  the peak to loudness ratio, the loudness range with its low and high, and the
  standard it follows
- a click on the empty area opens the file picker
- a dmg for mac, so the app goes into applications with one drag
- a long file is measured without freezing the window, and its numbers come
  while it runs

site: https://saintmarzi-repos.freebuff.site/saintmeter/
repo and every file: https://github.com/renderdrx-cmd/saintmeter-native

windows: saintmeter-1.0.0-windows-x64-setup.exe is the normal download. mac:
saintmeter-1.0.0-macos-arm64.dmg or saintmeter-1.0.0-macos-x64.dmg.

the windows build is not signed with a paid certificate: windows may say
"windows protected your pc", choose more info, then run anyway. the mac build
is signed ad hoc and not notarized: right click the app and choose open the
first time.
