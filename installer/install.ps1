# Interactive installer for LLMQuota (Windows PowerShell 5.1+)
# Supports choosing any combination of CLI, Rust UI (egui), C++ UI (ImGui),
# or none (Web UI only). Works offline from an unzipped release or online from
# GitHub Releases.
[CmdletBinding()]
param(
    [switch]$Cli,
    [switch]$NoCli,
    [switch]$Egui,
    [switch]$NoEgui,
    [switch]$Imgui,
    [switch]$NoImgui,
    [switch]$WebOnly,
    [switch]$All,
    [switch]$Autostart,
    [switch]$NoAutostart,
    [switch]$AddPath,
    [switch]$NoPath,
    [string]$InstallDir = "",
    [string]$Version = "",
    [string]$FromDir = "",
    [switch]$NoLaunch,
    [switch]$Yes
)

$ErrorActionPreference = "Stop"

if (-not $InstallDir) {
    $InstallDir = Join-Path $env:LOCALAPPDATA "Programs\LLMQuota"
}

$wantCli = $true
$wantEgui = $false
$wantImgui = $false
$wantAutostart = $true
$wantPath = $true

$hasExplicit = $Cli -or $NoCli -or $Egui -or $NoEgui -or $Imgui -or $NoImgui -or $WebOnly -or $All -or $Autostart -or $NoAutostart -or $AddPath -or $NoPath

if ($WebOnly) {
    $wantCli = $false
    $wantEgui = $false
    $wantImgui = $false
}
if ($All) {
    $wantCli = $true
    $wantEgui = $true
    $wantImgui = $true
}
if ($Cli) { $wantCli = $true }
if ($NoCli) { $wantCli = $false }
if ($Egui) { $wantEgui = $true }
if ($NoEgui) { $wantEgui = $false }
if ($Imgui) { $wantImgui = $true }
if ($NoImgui) { $wantImgui = $false }
if ($Autostart) { $wantAutostart = $true }
if ($NoAutostart) { $wantAutostart = $false }
if ($AddPath) { $wantPath = $true }
if ($NoPath) { $wantPath = $false }

function Format-Mark([bool]$v) {
    if ($v) { return "[x]" } else { return "[ ]" }
}

if (-not $Yes -and -not $hasExplicit) {
    while ($true) {
        Write-Host ""
        Write-Host "LLMQuota installer (target: $InstallDir)" -ForegroundColor Cyan
        Write-Host "  [required] Core daemon & Web UI (llmquotad.exe)"
        Write-Host "  [1] $(Format-Mark $wantCli) Command-line & agent tool (llmquota.exe)"
        Write-Host "  [2] $(Format-Mark $wantEgui) Rust native desktop UI (llmquota-egui.exe)"
        Write-Host "  [3] $(Format-Mark $wantImgui) C++ native desktop UI (llmquota-imgui.exe)"
        Write-Host "  [4] $(Format-Mark $wantAutostart) Launch at Login"
        Write-Host "  [5] $(Format-Mark $wantPath) Add install folder to user PATH"
        Write-Host ""
        $choice = (Read-Host "Toggle 1-5, 'a' all, 'w' web-only, Enter install, 'q' cancel").Trim().ToLowerInvariant()
        switch ($choice) {
            ""  { break }
            "1" { $wantCli = -not $wantCli }
            "2" { $wantEgui = -not $wantEgui }
            "3" { $wantImgui = -not $wantImgui }
            "4" { $wantAutostart = -not $wantAutostart }
            "5" { $wantPath = -not $wantPath }
            "a" { $wantCli = $true; $wantEgui = $true; $wantImgui = $true }
            "w" { $wantCli = $false; $wantEgui = $false; $wantImgui = $false }
            "q" { Write-Host "Cancelled."; exit 0 }
            default { Write-Host "Unknown choice: $choice" -ForegroundColor Yellow }
        }
        if ($choice -eq "") { break }
    }
}

$tempDir = $null
$sourceDir = ""

try {
    if ($FromDir) {
        $sourceDir = (Resolve-Path $FromDir).Path
    } elseif ($PSScriptRoot -and (Test-Path (Join-Path $PSScriptRoot "llmquotad.exe"))) {
        $sourceDir = $PSScriptRoot
    } else {
        $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("llmquota-install-" + [System.Guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Path $tempDir -Force | Out-Null
        if (-not $Version) {
            Write-Host "Looking up latest LLMQuota release..."
            $latest = Invoke-RestMethod -Uri "https://api.github.com/repos/DanDuncalf/llmquota/releases/latest" -Headers @{ "User-Agent" = "llmquota-installer" }
            $Version = $latest.tag_name
        }
        $verNum = $Version.TrimStart("v")
        $assetName = "llmquota-$verNum-windows-x64.zip"
        $tag = if ($Version.StartsWith("v")) { $Version } else { "v$Version" }
        $url = "https://github.com/DanDuncalf/llmquota/releases/download/$tag/$assetName"
        $zipPath = Join-Path $tempDir $assetName
        Write-Host "Downloading $url ..."
        Invoke-WebRequest -Uri $url -OutFile $zipPath -UseBasicParsing
        $extractDir = Join-Path $tempDir "extract"
        Expand-Archive -Path $zipPath -DestinationPath $extractDir -Force
        $found = Get-ChildItem -Path $extractDir -Filter "llmquotad.exe" -Recurse | Select-Object -First 1
        if (-not $found) {
            throw "llmquotad.exe was not found inside $assetName"
        }
        $sourceDir = $found.DirectoryName
    }

    if (-not (Test-Path (Join-Path $sourceDir "llmquotad.exe"))) {
        throw "llmquotad.exe not found in $sourceDir"
    }

    $existingDaemon = Join-Path $InstallDir "llmquotad.exe"
    if (Test-Path $existingDaemon) {
        Write-Host "Stopping existing LLMQuota daemon..."
        try {
            & $existingDaemon --stop | Out-Null
        } catch {
            Write-Warning "Could not stop existing daemon cleanly: $($_.Exception.Message)"
        }
    }

    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null

    $toCopy = @("llmquotad.exe")
    if ($wantCli)   { $toCopy += "llmquota.exe" }
    if ($wantEgui)  { $toCopy += "llmquota-egui.exe" }
    if ($wantImgui) { $toCopy += "llmquota-imgui.exe" }

    $installed = @()
    foreach ($name in $toCopy) {
        $src = Join-Path $sourceDir $name
        if (-not (Test-Path $src)) {
            if ($name -eq "llmquotad.exe") {
                throw "Required binary missing: $src"
            }
            Write-Warning "Skipping $name (not present in $sourceDir)"
            continue
        }
        Copy-Item -Path $src -Destination (Join-Path $InstallDir $name) -Force
        $installed += $name
    }

    foreach ($extra in @("README.md", "LICENSE", "LICENSE.md", "LICENSE.txt")) {
        $src = Join-Path $sourceDir $extra
        if (Test-Path $src) {
            Copy-Item -Path $src -Destination (Join-Path $InstallDir $extra) -Force
        }
    }
    $skillSrc = Join-Path $sourceDir "skills\llmquota\SKILL.md"
    if (Test-Path $skillSrc) {
        $skillDst = Join-Path $InstallDir "skills\llmquota"
        New-Item -ItemType Directory -Path $skillDst -Force | Out-Null
        Copy-Item -Path $skillSrc -Destination (Join-Path $skillDst "SKILL.md") -Force
    }

    if ($wantPath) {
        $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
        if (-not $userPath) { $userPath = "" }
        $normInstall = $InstallDir.TrimEnd("\")
        $entries = $userPath -split ";" | Where-Object { $_ -ne "" }
        $exists = $entries | Where-Object { $_.TrimEnd("\").Equals($normInstall, [System.StringComparison]::OrdinalIgnoreCase) }
        if (-not $exists) {
            $newPath = if ($userPath) { "$userPath;$normInstall" } else { $normInstall }
            [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
            Write-Host "Added $normInstall to user PATH (open a new terminal to use it)."
        }
    }

    $daemonExe = Join-Path $InstallDir "llmquotad.exe"
    if ($wantAutostart) {
        Write-Host "Enabling Launch at Login..."
        & $daemonExe --autostart on
    }

    if (-not $NoLaunch) {
        Write-Host "Starting LLMQuota..."
        & $daemonExe --launch
    }

    Write-Host ""
    Write-Host "Installed to: $InstallDir" -ForegroundColor Green
    Write-Host "Binaries:     $($installed -join ', ')"
    Write-Host "Web UI:       http://127.0.0.1:8787"
} finally {
    if ($tempDir -and (Test-Path $tempDir)) {
        Remove-Item -Path $tempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
