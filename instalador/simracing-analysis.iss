; Instalador do SimRacing Analysis (Inno Setup 6). Use instalador\gerar.ps1, que compila e confere tudo.
#ifndef Versao
  #error Rode instalador\gerar.ps1
#endif
#define Nome "SimRacing Analysis"
#define Exe "simracing-analysis.exe"

[Setup]
AppId={{6B0D5C0E-2C1B-4B0E-9C39-5A7E51E0A4D1}
AppName={#Nome}
AppVersion={#Versao}
AppVerName={#Nome} {#Versao}
; Só para o usuário atual: não pede senha de administrador.
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#Nome}
DisableProgramGroupPage=yes
DisableDirPage=auto
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\dist
OutputBaseFilename=SimRacing-Analysis-{#Versao}-instalador
SetupIconFile=icone.ico
UninstallDisplayIcon={app}\{#Exe}
UninstallDisplayName={#Nome}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; Atualizar por cima: pede para fechar o app e o overlay que estiverem abertos.
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "atalho"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Origem}\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Licencas}"; DestDir: "{app}\licencas"; DestName: "bibliotecas.txt"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}\licencas"; DestName: "SimRacing Analysis.txt"; Flags: ignoreversion
Source: "..\crates\core\data\CREDITOS.md"; DestDir: "{app}\licencas"; DestName: "mapas.txt"; Flags: ignoreversion
Source: "..\crates\app\assets\m4gt3\CREDITOS.md"; DestDir: "{app}\licencas"; DestName: "modelo 3D.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Nome}"; Filename: "{app}\{#Exe}"
Name: "{autodesktop}\{#Nome}"; Filename: "{app}\{#Exe}"; Tasks: atalho

[Run]
Filename: "{app}\{#Exe}"; Description: "{cm:LaunchProgram,{#Nome}}"; Flags: nowait postinstall skipifsilent

; As voltas ficam em %APPDATA%\SimRacingAnalysis e não são apagadas ao desinstalar.
