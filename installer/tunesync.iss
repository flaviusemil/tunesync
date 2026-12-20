; TuneSync for Waves hosts. See tools/make-installer.sh for build parameters.
; Use regular [Files] entries so Inno tracks every installed copy for rollback
; and uninstall. The host list is discovered at runtime, never a fixed app list.
#define MaxHosts 32
#ifndef AppVersion
  #error AppVersion is required (/DAppVersion=0.1.0)
#endif
#ifndef Dist
  #error Dist is required (/DDist=Z:\path\to\dist)
#endif
#ifndef OutDir
  #define OutDir "."
#endif
#ifndef Build
  #define Build "dev"
#endif

[Setup]
AppId={{3C8E2B71-5D4A-4F0E-9B26-7A1D0C9E4F58}
AppName=TuneSync
AppVersion={#AppVersion}
AppVerName=TuneSync {#AppVersion} for Waves apps
AppPublisher=Orion Technologies
AppPublisherURL=https://github.com/flaviusemil/tunesync-lv1
AppSupportURL=https://github.com/flaviusemil/tunesync-lv1/issues
VersionInfoVersion={#AppVersion}
VersionInfoTextVersion={#AppVersion} {#Build}
VersionInfoProductTextVersion={#AppVersion} {#Build}
VersionInfoProductName=TuneSync
VersionInfoDescription=TuneSync {#AppVersion} setup for Waves apps
PrivilegesRequired=admin
DefaultDirName={commonpf64}\TuneSync
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern
UninstallDisplayName=TuneSync
SetupIconFile=..\assets\logo\tunesync.ico
UninstallDisplayIcon={app}\tunesync.ico
OutputDir={#OutDir}
OutputBaseFilename=TuneSync-{#AppVersion}-setup
Compression=lzma2/max
SolidCompression=yes
; Never close a live audio host.
CloseApplications=no
RestartApplications=no
#ifdef Sign
SignTool=tssign
SignedUninstaller=yes
#endif

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "addsurface"; Description: "Add TuneSync to a free control surface slot in eMotion LV1"; Flags: checkedonce; Check: LV1Selected

[Dirs]
Name: "{commonappdata}\TuneSync"; Permissions: users-modify

[Files]
#define public I
#sub HostFiles
Source: "{#Dist}\TuneSync_Control.dll"; DestDir: "{code:ModulesDir|{#I}}"; Flags: ignoreversion; Check: IsSelected({#I})
Source: "..\assets\lv1-surface\tunesync-surface.png"; DestDir: "{code:ModulesDir|{#I}}"; Flags: ignoreversion; Check: IsSelected({#I})
Source: "..\assets\lv1-surface\tunesync-surface@2x.png"; DestDir: "{code:ModulesDir|{#I}}"; Flags: ignoreversion; Check: IsSelected({#I})
#endsub
#for {I = 0; I < MaxHosts; I++} HostFiles
Source: "{#Dist}\BUILD.txt"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "lv1-prefs.ps1"; DestDir: "{app}"; Flags: ignoreversion; Check: LV1Selected
Source: "..\assets\logo\tunesync.ico"; DestDir: "{app}"; Flags: ignoreversion

[Run]
; The bundled LV1 helper runs as the original user. RemoteSigned applies only to
; this child process. If blocked by policy, the host still offers manual assignment.
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy RemoteSigned -File ""{app}\lv1-prefs.ps1"" -Add"; Flags: runhidden runasoriginaluser waituntilterminated; Tasks: addsurface; Check: LV1Selected; StatusMsg: "Adding TuneSync to eMotion LV1..."

[UninstallRun]
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy RemoteSigned -File ""{app}\lv1-prefs.ps1"" -Remove"; Flags: runhidden waituntilterminated skipifdoesntexist; RunOnceId: "RemoveSurface"; Check: HasLV1Script

[Code]
var
  Apps: TInputOptionWizardPage;
  Folders, ProgramNames: array of String;
  Count: Integer;
  Requested: String;

function HasLV1Script: Boolean;
begin
  Result := FileExists(ExpandConstant('{app}\lv1-prefs.ps1'));
end;

function RealDir(const Path: String): Boolean;
var
  Info: TFindRec;
begin
  Result := False;
  if FindFirst(Path, Info) then begin
    Result := ((Info.Attributes and FILE_ATTRIBUTE_DIRECTORY) <> 0) and
              ((Info.Attributes and $400) = 0); // skip junctions and symlinks
    FindClose(Info);
  end;
end;

function HostExe(const Folder: String): String;
var
  FileInfo: TFindRec;
begin
  Result := '';
  if FileExists(Folder + '\' + ExtractFileName(Folder) + '.exe') then begin
    Result := ExtractFileName(Folder) + '.exe';
    exit;
  end;
  // Some releases use a different name for the folder and the executable.
  if FindFirst(Folder + '\*.exe', FileInfo) then begin
    repeat
      if (FileInfo.Attributes and FILE_ATTRIBUTE_DIRECTORY) = 0 then begin
        if Result <> '' then begin
          Result := '';
          break;
        end;
        Result := FileInfo.Name;
      end;
    until not FindNext(FileInfo);
    FindClose(FileInfo);
  end;
end;

function Compatible(const Folder: String): Boolean;
begin
  Result := RealDir(Folder) and RealDir(Folder + '\Modules') and
     (FileExists(Folder + '\Modules\MixerCoreSG.dll') or FileExists(Folder + '\Modules\MixerCore.dll')) and
     FileExists(Folder + '\Modules\SurfaceDriver_App.dll');
end;

procedure Scan(const Root: String; Removing: Boolean);
var
  Entry: TFindRec;
  Folder, Exe: String;
begin
  if not RealDir(Root) then exit;
  if FindFirst(Root + '\*', Entry) then begin
    repeat
      if ((Entry.Attributes and FILE_ATTRIBUTE_DIRECTORY) <> 0) and
         (Entry.Name <> '.') and (Entry.Name <> '..') then begin
        Folder := Root + '\' + Entry.Name;
        if (Removing and FileExists(Folder + '\Modules\TuneSync_Control.dll')) or
           ((not Removing) and Compatible(Folder)) then begin
          Exe := HostExe(Folder);
          if Exe <> '' then begin
            Log('TuneSync host: ' + Folder + ' (' + Exe + ')');
            SetArrayLength(Folders, Count + 1);
            SetArrayLength(ProgramNames, Count + 1);
            Folders[Count] := Folder;
            ProgramNames[Count] := Exe;
            Count := Count + 1;
          end;
        end;
      end;
    until not FindNext(Entry);
    FindClose(Entry);
  end;
end;

procedure Discover(Removing: Boolean);
begin
  Count := 0;
  Scan(ExpandConstant('{commonpf32}\Waves'), Removing);
  if CompareText(ExpandConstant('{commonpf32}'), ExpandConstant('{commonpf64}')) <> 0 then
    Scan(ExpandConstant('{commonpf64}\Waves'), Removing);
end;

function ModulesDir(Param: String): String;
var
  N: Integer;
begin
  // Older uninstall logs call this function with an empty parameter.
  Result := ExpandConstant('{commonpf32}\Waves\eMotion LV1\Modules');
  N := StrToIntDef(Param, -1);
  if (N >= 0) and (N < Count) then Result := Folders[N] + '\Modules';
end;

function IsSelected(N: Integer): Boolean;
begin
  Result := False;
  if (N >= 0) and (N < Count) then Result := Apps.Values[N];
end;

function LV1Selected: Boolean;
var
  N: Integer;
begin
  Result := False;
  for N := 0 to Count - 1 do
    if IsSelected(N) and (CompareText(ProgramNames[N], 'eMotion LV1.exe') = 0) then
      Result := True;
end;

function InitializeSetup(): Boolean;
begin
  Discover(False);
  Requested := ExpandConstant('{param:HOST|}');
  Result := (Count > 0) and (Count <= {#MaxHosts});
  if Count = 0 then
    SuppressibleMsgBox('No compatible Waves apps found. Install eMotion LV1, SuperRack, SoundGrid Studio or another compatible Waves app, then run setup again.', mbError, MB_OK, IDOK)
  else if not Result then
    SuppressibleMsgBox('Too many Waves installations to list. Contact TuneSync support.', mbError, MB_OK, IDOK);
end;

procedure InitializeWizard;
var
  N: Integer;
begin
  Apps := CreateInputOptionPage(wpWelcome, 'Choose your Waves apps',
    'Where should TuneSync be installed?',
    'Setup found these apps. Close the ones you select before installing. Unchecked apps stay as they are.',
    False, False);
  for N := 0 to Count - 1 do begin
    Apps.Add(ExtractFileName(Folders[N]));
    Apps.Values[N] := (Requested = '') or (CompareText(Requested, ExtractFileName(Folders[N])) = 0);
  end;
end;

function SelectedApps: String;
var
  N: Integer;
begin
  Result := '';
  for N := 0 to Count - 1 do
    if IsSelected(N) then Result := Result + '    ' + Folders[N] + #13#10;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = Apps.ID then begin
    Result := SelectedApps <> '';
    if not Result then SuppressibleMsgBox('Select at least one Waves app.', mbInformation, MB_OK, IDOK);
  end;
end;

function UpdateReadyMemo(Space, NewLine, UserInfo, DirInfo, SetupType, Components, GroupInfo, Tasks: String): String;
begin
  Result := 'Install TuneSync in' + NewLine + SelectedApps + NewLine + Tasks;
end;

function Blocker(Removing: Boolean): String;
var
  Locator, WMI, Processes: Variant;
  N: Integer;
  CheckApp: Boolean;
begin
  Result := '';
  if Count = 0 then exit;
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    WMI := Locator.ConnectServer('.', 'root\CIMV2');
    for N := 0 to Count - 1 do begin
      CheckApp := Removing;
      if not Removing then CheckApp := IsSelected(N);
      if CheckApp then begin
        if not Removing then
          if not Compatible(Folders[N]) or
             (CompareText(HostExe(Folders[N]), ProgramNames[N]) <> 0) then begin
            Result := Folders[N] + ' changed. Restart setup to check the installed apps again.';
            exit;
          end;
        // Exact executable name, including spaces. Windows filenames cannot contain ".
        Processes := WMI.ExecQuery('SELECT Name FROM Win32_Process WHERE Name="' + ProgramNames[N] + '"');
        if Processes.Count <> 0 then begin
          Result := ChangeFileExt(ProgramNames[N], '') + ' is open. Close it and retry.';
          exit;
        end;
      end;
    end;
  except
    Log(GetExceptionMessage);
    Result := 'Setup could not check which Waves apps are open. Close them and retry.';
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if SelectedApps = '' then Result := 'No matching Waves app selected.'
  else Result := Blocker(False);
end;

function InitializeUninstall(): Boolean;
var
  Reason: String;
begin
  Discover(True);
  Result := False;
  repeat
    Reason := Blocker(True);
    if Reason = '' then begin
      Result := True;
      exit;
    end;
  until SuppressibleMsgBox(Reason, mbInformation, MB_RETRYCANCEL, IDCANCEL) <> IDRETRY;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = wpFinished then begin
    WizardForm.FinishedLabel.AutoSize := False;
    WizardForm.FinishedLabel.Height := ScaleY(136);
    WizardForm.FinishedLabel.Caption := 'Open each selected app. If TuneSync is not already assigned, select it in a free controller slot.' + #13#10 + #13#10 +
      'SuperRack: Setup > Inventory > Controllers' + #13#10 +
      'eMotion LV1: Setup > Control Surfaces' + #13#10 +
      'SoundGrid Studio: Setup > Inventory';
  end;
end;
