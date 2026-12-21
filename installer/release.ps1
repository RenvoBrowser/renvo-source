# Pubblica una nuova versione di Renvo:
#   1. compila renvo.exe (release)
#   2. crea dist\RenvoSetup-<versione>.exe con Inno Setup
#   3. scrive dist\latest.json (versione, link, SHA-256) letto dagli aggiornamenti automatici
#   4. crea la release v<versione> su GitHub con installer e latest.json
# La versione viene da Cargo.toml: alzala li prima di lanciare lo script.
#
#   .\installer\release.ps1 [-Notes "cosa cambia"] [-SkipBuild] [-NoPublish]

param(
    [string]$Notes = "",
    [switch]$SkipBuild,
    [switch]$NoPublish
)
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$Repo = "PACIOCS/renvo"
Set-Location $Root

$Version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "Renvo $Version"

# Windows PowerShell 5.1 tratta come errore tutto ciò che un programma scrive su stderr
# (cargo ci scrive anche i messaggi normali): per i comandi esterni conta solo il codice d'uscita.
function Invoke-Native([scriptblock]$Command) {
    $previous = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try { & $Command 2>&1 | ForEach-Object { "$_" } | Out-Host } finally { $ErrorActionPreference = $previous }
}

if (-not $SkipBuild) {
    Invoke-Native { cargo build --release }
    if ($LASTEXITCODE -ne 0) { throw "build fallita" }
}

$Iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 7\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $Iscc) { throw "Inno Setup non trovato" }
New-Item -ItemType Directory -Force dist | Out-Null
& $Iscc /Q "/DAppVersion=$Version" installer\renvo.iss
if ($LASTEXITCODE -ne 0) { throw "installer non creato" }

$SetupName = "RenvoSetup-$Version.exe"
$Setup = Join-Path $Root "dist\$SetupName"
$Hash = (Get-FileHash $Setup -Algorithm SHA256).Hash.ToLower()
$Manifest = [ordered]@{
    version = $Version
    setup   = "https://github.com/$Repo/releases/download/v$Version/$SetupName"
    sha256  = $Hash
    notes   = $Notes
}
$Json = $Manifest | ConvertTo-Json
[IO.File]::WriteAllText((Join-Path $Root "dist\latest.json"), $Json, (New-Object Text.UTF8Encoding $false))
Write-Host "installer: $Setup"
Write-Host "sha256:    $Hash"

if ($NoPublish) { return }

$Body = if ($Notes) { $Notes } else { "Renvo $Version" }
$Body += "`n`nSHA-256 di $SetupName`: ``$Hash``"
Invoke-Native { gh release create "v$Version" $Setup "dist\latest.json" --repo $Repo --title "Renvo $Version" --notes $Body }
if ($LASTEXITCODE -ne 0) { throw "release non pubblicata" }
Write-Host "pubblicata: https://github.com/$Repo/releases/tag/v$Version"
