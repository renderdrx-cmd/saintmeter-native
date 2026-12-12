# winget

the three manifests for `winget install saintmeter`. they describe the windows
setup at the release, so winget installs the same file the site links to. they
are in `manifests/`, because `winget validate` reads every file in the folder it
is given and a readme there would stop it.

| file | what it holds |
| --- | --- |
| `renderdrx-cmd.saintmeter.yaml` | package id and version |
| `renderdrx-cmd.saintmeter.installer.yaml` | the setup url, its sha256, the silent switches, the installed apps entry |
| `renderdrx-cmd.saintmeter.locale.en-US.yaml` | name, publisher, description, licence, links, moniker |

the package id is `renderdrx-cmd.saintmeter`. the publisher is `renderdrx-cmd`,
the github account. the moniker is `saintmeter`, so `winget install saintmeter`
finds it as well as `winget install renderdrx-cmd.saintmeter`.

the setup is an inno setup file that installs for one user, in
`%LOCALAPPDATA%\Programs\saintmeter`, and asks for no admin password. so:
`InstallerType: inno`, `Scope: user`, `ElevationRequirement: elevationProhibited`,
and the silent switches `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART`.

## check

```sh
winget validate winget/manifests
```

`winget install --manifest winget/manifests` is the same check with a real
install, but it needs the `LocalManifestFiles` setting, which only an
administrator can turn on.

## a new version

1. make the release first, so the seven assets exist for the new tag.
2. take the sha256 of the setup from the release:

   ```sh
   curl -s https://api.github.com/repos/renderdrx-cmd/saintmeter-native/releases/tags/v1.0.1 \
     | python -c "import json,sys; [print(a['name'], a['digest']) for a in json.load(sys.stdin)['assets']]"
   ```

   or, with the file on disk: `sha256sum saintmeter-1.0.1-windows-x64-setup.exe`.
3. copy this folder to a folder named after the new version and change, in all
   three files, `PackageVersion`, `InstallerUrl`, `InstallerSha256`,
   `DisplayVersion`, `ReleaseDate`, and the release notes lines.
   the package id, the publisher, the product code and the switches stay.
4. `winget validate winget/manifests`. then put the three files in
   `manifests/r/renderdrx-cmd/saintmeter/<version>/` of a fork of
   `microsoft/winget-pkgs` and open a pull request.

## where the values come from

- `InstallerSha256`: the `digest` field of the setup asset on the release page.
- `ProductCode` `{7C1E5B62-2A4D-4C0B-9F3E-5B7A1D2C8E44}_is1`: the uninstall
  key the inno setup writes. it is fixed by the app id in
  `installer/saintmeter.iss`, so it never changes between versions.
- `DisplayName` `saintMeter`, `Publisher` `saintMeter`: the values the setup
  writes into the installed apps list. winget needs them to see a copy that was
  installed by hand.

