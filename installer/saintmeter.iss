; the windows setup for saintMeter. per user, no admin: the program goes to
; %LOCALAPPDATA%\Programs\saintmeter, one start menu entry and one line in the
; installed programs list. it is built by Inno Setup, free and on the runner.
;
; iscc /DVersion=0.1.9 /DSourceExe=...\target\release\saintmeter.exe saintmeter.iss

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef SourceExe
  #define SourceExe "..\target\release\saintmeter.exe"
#endif

[Setup]
AppId={{7C1E5B62-2A4D-4C0B-9F3E-5B7A1D2C8E44}
AppName=saintMeter
AppVersion={#Version}
AppVerName=saintMeter {#Version}
AppPublisher=saintMeter
AppPublisherURL=https://github.com/renderdrx-cmd/saintmeter-native
AppSupportURL=https://github.com/renderdrx-cmd/saintmeter-native
AppUpdatesURL=https://github.com/renderdrx-cmd/saintmeter-native/releases
VersionInfoVersion={#Version}
VersionInfoCompany=saintMeter
VersionInfoProductName=saintMeter
VersionInfoDescription=saintMeter loudness meter
; per user, never an admin prompt, and the same folder on every machine.
DefaultDirName={localappdata}\Programs\saintmeter
DefaultGroupName=saintMeter
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=
UsedUserAreasWarning=no
; the exe is the icon everywhere: the setup, the start menu entry, the list.
SetupIconFile=..\assets\saintmeter.ico
UninstallDisplayIcon={app}\saintmeter.exe
UninstallDisplayName=saintMeter {#Version}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
OutputDir=..\out
OutputBaseFilename=saintmeter-{#Version}-windows-x64-setup
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
AllowNoIcons=no
DisableDirPage=auto

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "saintmeter.exe"; Flags: ignoreversion

[Icons]
; one entry, in the start menu of this user, so the search finds it.
Name: "{userprograms}\saintMeter"; Filename: "{app}\saintmeter.exe"; WorkingDir: "{app}"; Comment: "loudness meter for lufs, true peak and lra"

[Run]
Filename: "{app}\saintmeter.exe"; Description: "start saintMeter"; Flags: nowait postinstall skipifsilent

[Code]
{ the settings file lives apart from the program, so the uninstall asks about
  it the way the app does, and leaves it alone unless the answer is yes. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Dir: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    Dir := ExpandConstant('{userappdata}\saintmeter');
    if DirExists(Dir) and (not UninstallSilent) then
    begin
      if MsgBox('Also remove the settings file?' + #13#10 +
                'It is in ' + Dir + '.' + #13#10 +
                'Choose No to keep the theme, the genre and the keys.',
                mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        DelTree(Dir, True, True, True);
    end;
  end;
end;
