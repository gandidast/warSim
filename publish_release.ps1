param(
    [Parameter(Mandatory = $true)]
    [string]$Version,
    [string]$Repo = "",
    [string]$Notes = "",
    [string]$NotesFile = "",
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

$cleanVer = $Version.Trim().TrimStart("v", "V")
if ([string]::IsNullOrWhiteSpace($cleanVer)) {
    throw "Bitte eine gültige Versionsnummer angeben, z. B. -Version 0.2.0"
}
$tag = "v$cleanVer"

# Optional local config file (gitignored) to avoid typing -Repo every time
$localCfg = Join-Path $PSScriptRoot "release_config.local.ps1"
if (Test-Path $localCfg) {
    . $localCfg
}
if ([string]::IsNullOrWhiteSpace($Repo) -and $env:WARSIM_GITHUB_REPO) {
    $Repo = $env:WARSIM_GITHUB_REPO
}
if ([string]::IsNullOrWhiteSpace($Repo) -and (Test-Path (Join-Path $PSScriptRoot ".git")) -and (Get-Command gh -ErrorAction SilentlyContinue)) {
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    $detected = & gh repo view --json nameWithOwner --jq .nameWithOwner 2>$null
    $ghExit = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    if ($ghExit -eq 0 -and -not [string]::IsNullOrWhiteSpace($detected)) {
        $Repo = $detected.Trim()
    }
}

if (-not $DryRun -and [string]::IsNullOrWhiteSpace($Repo)) {
    throw "Kein GitHub-Repository angegeben. Nutze -Repo 'owner/repo' oder lege release_config.local.ps1 an."
}

if (-not [string]::IsNullOrWhiteSpace($NotesFile)) {
    if (-not (Test-Path $NotesFile)) {
        throw "NotesFile nicht gefunden: $NotesFile"
    }
    $Notes = Get-Content -Path $NotesFile -Raw -Encoding UTF8
}
if ([string]::IsNullOrWhiteSpace($Notes)) {
    $Notes = "WarSim $tag"
}

$running = Get-Process warsim-app -ErrorAction SilentlyContinue | Where-Object {
    try { $_.Path -and $_.Path.StartsWith($PSScriptRoot, [System.StringComparison]::OrdinalIgnoreCase) } catch { $false }
}
if ($running) {
    throw "warsim-app.exe läuft noch im Projektordner (PID $($running.Id -join ', ')). Bitte zuerst schließen!"
}

if (-not [string]::IsNullOrWhiteSpace($Repo)) {
    $env:WARSIM_GITHUB_REPO = $Repo
    Write-Host ">> Baking default GitHub repo into launcher: $Repo" -ForegroundColor Cyan
}

Write-Host ">> Baue Release-Binaries (warsim-app + warsim-launcher)..." -ForegroundColor Cyan
& cargo build --release --bin warsim-app --bin warsim-launcher
if ($LASTEXITCODE -ne 0) {
    throw "cargo build --release fehlgeschlagen (Exit $LASTEXITCODE)."
}

$distDir = Join-Path $PSScriptRoot "dist"
$stageDir = Join-Path $distDir "stage"
if (Test-Path $stageDir) {
    Remove-Item -Path $stageDir -Recurse -Force
}
New-Item -ItemType Directory -Path (Join-Path $stageDir "data\nations") -Force | Out-Null

Copy-Item -Path (Join-Path $PSScriptRoot "target\release\warsim-app.exe") -Destination (Join-Path $stageDir "warsim-app.exe") -Force
Copy-Item -Path (Join-Path $PSScriptRoot "data\nations\*.ron") -Destination (Join-Path $stageDir "data\nations\") -Force

$zipName = "warsim-$tag-win64.zip"
$zipPath = Join-Path $distDir $zipName
$shaPath = "$zipPath.sha256"
$launcherOut = Join-Path $distDir "WarSim-Launcher.exe"

if (Test-Path $zipPath) {
    Remove-Item -Path $zipPath -Force
}

Write-Host ">> Erstelle Paket $zipName..." -ForegroundColor Cyan
Compress-Archive -Path (Join-Path $stageDir "*") -DestinationPath $zipPath -Force

$hash = (Get-FileHash -Path $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
[System.IO.File]::WriteAllText($shaPath, "$hash  $zipName`n", [System.Text.UTF8Encoding]::new($false))

Copy-Item -Path (Join-Path $PSScriptRoot "target\release\warsim-launcher.exe") -Destination $launcherOut -Force
Remove-Item -Path $stageDir -Recurse -Force

Write-Host ""
Write-Host "Paket erfolgreich erstellt:" -ForegroundColor Green
Write-Host "  ZIP:      $zipPath"
Write-Host "  SHA-256:  $hash"
Write-Host "  Launcher: $launcherOut (einmalig an Freunde schicken)"

if ($DryRun) {
    Write-Host ""
    Write-Host "DryRun aktiv - kein Upload zu GitHub durchgeführt." -ForegroundColor Yellow
    exit 0
}

if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
    throw "GitHub CLI (gh) nicht gefunden. Bitte installieren oder Dateien manuell in GitHub Releases hochladen."
}

& gh auth status 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) {
    throw "Nicht bei GitHub CLI angemeldet. Bitte einmalig 'gh auth login' ausführen."
}

Write-Host ">> Veröffentliche Release $tag auf GitHub ($Repo)..." -ForegroundColor Cyan
& gh release create $tag $zipPath $shaPath $launcherOut --repo $Repo --title "WarSim $tag" --notes $Notes
if ($LASTEXITCODE -ne 0) {
    throw "gh release create fehlgeschlagen (Exit $LASTEXITCODE)."
}

Write-Host ""
Write-Host "Release $tag veröffentlicht: https://github.com/$Repo/releases/tag/$tag" -ForegroundColor Green
