# Build signed Windows installers with Tauri updater artifacts.
#
#   powershell -File scripts/build-windows.ps1
#
# Requires the updater private key at %USERPROFILE%\.woodpecker\updater.key
# and its password in updater-secret.txt (or $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD).
# Both live outside the repository. See docs/UPDATES.md.
[CmdletBinding()]
param(
  [string]$Notes = ''
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$app = Join-Path $root 'app'

$key = Join-Path $env:USERPROFILE '.woodpecker\updater.key'
$secret = Join-Path $env:USERPROFILE '.woodpecker\updater-secret.txt'
if (-not (Test-Path $key)) {
  throw "Updater signing key not found at $key. See docs/UPDATES.md."
}
$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content $key -Raw).Trim()
if (-not $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -and (Test-Path $secret)) {
  $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = (Get-Content $secret -Raw).Trim()
}

$env:Path = "$env:USERPROFILE\.cargo\bin;$env:ProgramFiles\nodejs;$env:Path"

Push-Location $app
try {
  # NSIS is the updater artifact on Windows; the MSI is for manual installs.
  npx tauri build --bundles nsis msi
  if ($LASTEXITCODE -ne 0) { throw "tauri build failed with exit code $LASTEXITCODE" }
} finally {
  Pop-Location
}

$version = (Get-Content (Join-Path $app 'src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json).version
$bundle = Join-Path $root 'target\release\bundle'
$out = Join-Path $root 'dist\windows'
New-Item -ItemType Directory -Force -Path $out | Out-Null

# The bundle folder keeps older builds, so select this version's installers only:
# picking the first `.exe` could describe the previous release in latest.json.
$installers = Get-ChildItem $bundle -Recurse -File -ErrorAction SilentlyContinue |
  Where-Object { $_.Extension -in '.exe', '.msi' -and $_.Name -like "*_${version}_*" }
if (-not $installers) { throw "Build finished but no $version installers were produced." }

$copied = @()
foreach ($file in $installers) {
  Copy-Item $file.FullName $out -Force
  $copied += Get-Item (Join-Path $out $file.Name)
  $sig = "$($file.FullName).sig"
  if (Test-Path $sig) {
    Copy-Item $sig (Join-Path $out "$($file.Name).sig") -Force
  }
}

$nsis = $installers | Where-Object { $_.Extension -eq '.exe' } | Select-Object -First 1
if ($nsis) {
  $sigPath = "$($nsis.FullName).sig"
  if (-not (Test-Path $sigPath)) {
    Write-Warning 'NSIS installer has no .sig file; latest.json was not written.'
  } else {
    # GitHub stores spaces in asset names as dots, so the manifest must use the
    # normalized name or the download URL 404s.
    $asset = [uri]::EscapeDataString(($nsis.Name -replace ' ', '.'))
    $url = "https://github.com/Mohammed493/woodpecker-trainer/releases/download/v$version/$asset"
    $manifest = [ordered]@{
      version   = $version
      notes     = if ($Notes) { $Notes } else { "Woodpecker Trainer $version" }
      pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
      platforms = [ordered]@{
        'windows-x86_64' = [ordered]@{
          signature = (Get-Content $sigPath -Raw).Trim()
          url       = $url
        }
      }
    }
    $manifestPath = Join-Path $out 'latest.json'
    # Write UTF-8 without a BOM: serde_json rejects the BOM and the updater
    # would report "Could not fetch a valid release JSON".
    $json = $manifest | ConvertTo-Json -Depth 5
    [IO.File]::WriteAllText($manifestPath, $json, (New-Object System.Text.UTF8Encoding($false)))
    $copied += Get-Item $manifestPath
  }
}

$sums = Join-Path $out 'SHA256SUMS.txt'
$copied |
  Where-Object { $_.Name -match '\.(exe|msi)$' } |
  ForEach-Object { '{0}  {1}' -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash, $_.Name } |
  Set-Content -Path $sums -Encoding ascii

Write-Host "Windows artifacts in $out"
$copied | ForEach-Object { Write-Host ("  {0}  ({1:N2} MB)" -f $_.Name, ($_.Length / 1MB)) }
