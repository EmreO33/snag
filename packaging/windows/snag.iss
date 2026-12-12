; Inno Setup script for the Snag Windows installer.
;
; Build with:
;   iscc /DAppVersion=0.2.0 packaging\windows\snag.iss
;
; It expects snag.exe at packaging\windows\snag.exe (the release workflow copies
; it there) and writes the installer into dist\.
;
; Note what is deliberately NOT here: yt-dlp and ffmpeg. Snag offers to fetch
; yt-dlp from its own project on first run, and ffmpeg is the user's to install,
; so bundling either would ship something stale and unasked for.

#define AppName "Snag"
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#define AppExe "snag.exe"
#define AppPublisher "EmreO33"
#define AppURL "https://github.com/EmreO33/snag"

[Setup]
AppId={{CF8CC397-F68D-4940-8897-10A39126914A}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}/issues
AppUpdatesURL={#AppURL}/releases
VersionInfoVersion={#AppVersion}

DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
DisableDirPage=no
AllowNoIcons=yes

; Let the user decide between an all-users install and a per-user one, rather
; than demanding a UAC prompt for a single small executable.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog

ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

OutputDir=..\..\dist
OutputBaseFilename=Snag-{#AppVersion}-windows-setup
SetupIconFile=..\..\assets\icon.ico
LicenseFile=..\..\LICENSE
UninstallDisplayIcon={app}\{#AppExe}
; Deliberately without the version: package managers correlate an installed
; app across upgrades by its display name, so it has to stay stable. The
; version is carried by DisplayVersion.
UninstallDisplayName={#AppName}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "snag.exe"; DestDir: "{app}"; Flags: ignoreversion

; The app id is what Windows attributes notifications and taskbar buttons
; to. Snag claims it for its process at startup and registers it for
; notifications itself; stamping it here keeps a pinned shortcut in the same
; group as the running window.
#define AppUserModelID "EmreO33.Snag"

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"; AppUserModelID: "{#AppUserModelID}"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon; AppUserModelID: "{#AppUserModelID}"

[Registry]
; Snag 1.3.7 wrote this key believing it registered notifications. It did
; not, and later versions do not write it, but an uninstall clears it.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\{#AppUserModelID}"; Flags: uninsdeletekey dontcreatekey
; snag:// links, which is how the browser extension hands a page to Snag.
; HKA is the current user for a per-user install and the machine for a
; machine-wide one.
Root: HKA; Subkey: "Software\Classes\snag"; ValueType: string; ValueName: ""; ValueData: "URL:Snag"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\snag"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\snag\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"",0"
Root: HKA; Subkey: "Software\Classes\snag\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""
; The browsers' entries for the Download with Snag extension. Snag writes
; them itself when it starts (see native.rs); an uninstall takes them away.
Root: HKCU; Subkey: "Software\Google\Chrome\NativeMessagingHosts\io.github.emreo33.snag"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Chromium\NativeMessagingHosts\io.github.emreo33.snag"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\io.github.emreo33.snag"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Microsoft\Edge\NativeMessagingHosts\io.github.emreo33.snag"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Vivaldi\NativeMessagingHosts\io.github.emreo33.snag"; Flags: uninsdeletekey dontcreatekey
Root: HKCU; Subkey: "Software\Mozilla\NativeMessagingHosts\io.github.emreo33.snag"; Flags: uninsdeletekey dontcreatekey

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Snag writes nothing into its install folder, but a user who ran the installed
; copy in portable mode would have. Clean that up rather than leaving a stray
; folder behind.
Type: filesandordirs; Name: "{app}\data"

[Messages]
BeveledLabel={#AppName} {#AppVersion}
