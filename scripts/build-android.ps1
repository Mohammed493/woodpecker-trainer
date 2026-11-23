# Build a Tauri Android APK with the local SDK and NDK.
#
#   powershell -File scripts/build-android.ps1              # debug APK, arm64
#   powershell -File scripts/build-android.ps1 -Release     # unsigned release APK
#
# Prerequisites: Temurin JDK 21, Android SDK (platform 37, build-tools 37,
# platform-tools), NDK 27.x, Rust Android targets, and a generated
# app/src-tauri/gen/android project (`npx tauri android init`).
[CmdletBinding()]
param(
  [ValidateSet('aarch64', 'armv7', 'x86_64', 'i686')]
  [string]$Target = 'aarch64',
  [switch]$Release
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$app = Join-Path $root 'app'

# JDK: prefer an Adoptium 21 install, otherwise trust JAVA_HOME.
$jdk = Get-ChildItem 'C:\Program Files\Eclipse Adoptium' -Directory -Filter 'jdk-21*' -ErrorAction SilentlyContinue |
  Sort-Object Name -Descending |
  Select-Object -First 1
if ($jdk) { $env:JAVA_HOME = $jdk.FullName }
if (-not $env:JAVA_HOME) {
  throw 'JDK 21 not found. Install Eclipse Temurin 21 and set JAVA_HOME.'
}

if (-not $env:ANDROID_HOME) {
  $env:ANDROID_HOME = Join-Path $env:LOCALAPPDATA 'Android\Sdk'
}
if (-not (Test-Path (Join-Path $env:ANDROID_HOME 'platform-tools'))) {
  throw "Android SDK not found at $env:ANDROID_HOME."
}

$ndk = Get-ChildItem (Join-Path $env:ANDROID_HOME 'ndk') -Directory -ErrorAction SilentlyContinue |
  Sort-Object Name -Descending |
  Select-Object -First 1
if ($ndk) { $env:NDK_HOME = $ndk.FullName }

if (-not (Test-Path (Join-Path $app 'src-tauri/gen/android'))) {
  throw 'Android project missing. Run "npx tauri android init" in app/ first.'
}

$env:Path = "$env:JAVA_HOME\bin;$env:USERPROFILE\.cargo\bin;$env:ProgramFiles\nodejs;$env:ANDROID_HOME\platform-tools;$env:Path"
# Keep test APKs small: strip debug info from the Rust library (133 MB -> 15 MB).
$env:CARGO_PROFILE_DEV_STRIP = 'symbols'

Push-Location $app
try {
  $mode = if ($Release) { '--release' } else { '--debug' }
  npx tauri android build --apk $mode --target $Target
  if ($LASTEXITCODE -ne 0) { throw "tauri android build failed with exit code $LASTEXITCODE" }
} finally {
  Pop-Location
}

$apk = Get-ChildItem (Join-Path $app 'src-tauri/gen/android/app/build/outputs/apk') -Recurse -Filter *.apk |
  Sort-Object LastWriteTime -Descending |
  Select-Object -First 1
if (-not $apk) { throw 'Build finished but no APK was produced.' }

$mb = [math]::Round($apk.Length / 1MB, 1)
Write-Host "APK: $($apk.FullName) ($mb MB)"
if ($Release) {
  Write-Host 'Release APKs are unsigned; run zipalign + apksigner before installing.'
}
