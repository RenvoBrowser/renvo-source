; Installer di Renvo (Inno Setup 7). Si compila con installer\release.ps1, che passa la versione:
;   ISCC.exe /DAppVersion=0.2.0 installer\renvo.iss

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
; AppId fisso: tiene insieme installazioni e aggiornamenti. Non cambiarlo.
AppId={{6F1E2C3A-5B7D-4E9A-9C21-8E4D3B2A1F60}
AppName=Renvo
AppVersion={#AppVersion}
AppVerName=Renvo {#AppVersion}
AppPublisher=PACIOCS
AppPublisherURL=https://github.com/RenvoBrowser/renvo
AppSupportURL=https://github.com/RenvoBrowser/renvo/issues
AppUpdatesURL=https://github.com/RenvoBrowser/renvo/releases
; Installazione per utente: niente UAC, e l'aggiornamento automatico può sostituire i file.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\Renvo
DisableDirPage=auto
DisableProgramGroupPage=yes
DefaultGroupName=Renvo
LicenseFile=..\LICENSE
InfoBeforeFile=info-it.txt
OutputDir=..\dist
OutputBaseFilename=RenvoSetup-{#AppVersion}
SetupIconFile=..\assets\renvo.ico
UninstallDisplayIcon={app}\renvo.exe
UninstallDisplayName=Renvo
Compression=lzma2/ultra64
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
; Se Renvo è aperto, l'installer lo chiude (serve agli aggiornamenti silenziosi).
CloseApplications=force
; Un solo installer di Renvo alla volta: un secondo, lanciato per errore, esce subito invece
; di sovrascrivere i file del primo e chiudere il Renvo appena riaperto.
SetupMutex=RenvoSetupMutex
RestartApplications=no
VersionInfoVersion={#AppVersion}
VersionInfoDescription=Installer di Renvo

[Languages]
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\target\release\renvo.exe"; DestDir: "{app}"; Flags: ignoreversion
; GStreamer: plugin e librerie accanto all'eseguibile, dove Servo li cerca
Source: "..\target\release\gst-bundle\*.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\PRIVACY.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Renvo"; Filename: "{app}\renvo.exe"
Name: "{autoprograms}\Renvo (finestra anonima)"; Filename: "{app}\renvo.exe"; Parameters: "--private"
Name: "{autodesktop}\Renvo"; Filename: "{app}\renvo.exe"; Tasks: desktopicon

[Run]
; Installazione normale: casella "Avvia Renvo" alla fine.
Filename: "{app}\renvo.exe"; Description: "{cm:LaunchProgram,Renvo}"; Flags: nowait postinstall skipifsilent
; Aggiornamento con "Riavvia per aggiornare": Renvo passa /RELAUNCH e viene riaperto.
Filename: "{app}\renvo.exe"; Flags: nowait runasoriginaluser; Check: WantRelaunch

[CustomMessages]
it.UpdTitle=Aggiornamento di Renvo
it.UpdHeading=Aggiornamento a Renvo %1
it.UpdHint=Non spegnere il PC. Renvo si riapre da solo alla fine
it.UpdProgress=Aggiornamento in corso: %1%%
en.UpdTitle=Updating Renvo
en.UpdHeading=Updating to Renvo %1
en.UpdHint=Don't turn off the PC. Renvo reopens on its own when done
en.UpdProgress=Updating: %1%%

[Code]
function WantRelaunch: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/RELAUNCH') = 0 then
      Result := True;
end;

// Aggiornamento lanciato da "Riavvia e aggiorna" (/SILENT /RELAUNCH): la finestra di
// avanzamento dice che è un aggiornamento e mostra la percentuale, non solo la barra.
procedure InitializeWizard;
begin
  if WantRelaunch then
  begin
    WizardForm.Caption := CustomMessage('UpdTitle');
    WizardForm.PageNameLabel.Caption := FmtMessage(CustomMessage('UpdHeading'), ['{#AppVersion}']);
    WizardForm.PageDescriptionLabel.Caption := CustomMessage('UpdHint');
  end;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if WantRelaunch and (CurPageID = wpInstalling) then
  begin
    WizardForm.PageNameLabel.Caption := FmtMessage(CustomMessage('UpdHeading'), ['{#AppVersion}']);
    WizardForm.PageDescriptionLabel.Caption := CustomMessage('UpdHint');
  end;
end;

procedure CurInstallProgressChanged(CurProgress, MaxProgress: Integer);
var
  Percent: Integer;
begin
  if WantRelaunch and (MaxProgress > 0) then
  begin
    Percent := Integer((Int64(CurProgress) * 100) div MaxProgress);
    WizardForm.StatusLabel.Caption := FmtMessage(CustomMessage('UpdProgress'), [IntToStr(Percent)]);
  end;
end;
