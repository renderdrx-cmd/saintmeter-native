saintmeter measures a track: lufs, true peak and lra, against a genre target.
one file, native, no webview. your audio never leaves the device.

the numbers are exact now. integrated loudness was rounded to a 0.1 lu grid, so
the -23.0 lufs reference tone read -22.9; it reads -23.0. the lra uses the
exact window energies as well.
a 7.1 file counts its back and side channels: it reads -18.5 lufs where it used
to read nothing. the lfe stays out of the count, as the standard says.
a file that is too short or silent says "no reading" in quiet grey instead of
"too quiet", and the saved text says why there is no verdict or lra.
the saved text also holds the momentary max, the short-term max, the sample
peak, the peak to loudness ratio, the lra low and high, and a line that names
the standard. its curve is called "integrated so far", because that is what it
is.
the true peak now covers the first and the last samples of a file, and it no
longer carries a lift that only matched another meter: a clean tone reads its
own level to 0.01 db.

windows: saintmeter-0.1.11-windows-x64-setup.exe is the normal download. it
installs for this user only, without an admin prompt, at
%LOCALAPPDATA%\Programs\saintmeter, and updates replace that installed exe.

not notarized: on mac, right click the app and choose open the first time.
