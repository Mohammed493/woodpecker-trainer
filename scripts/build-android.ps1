# Build a Tauri Android APK with the local SDK and NDK.
#
#   powershell -File scripts/build-android.ps1              # debug APK, arm64
#   powershell -File scripts/build-android.ps1 -Release     # signed release APK
#
# Signing uses the keystore at %USERPROFILE%\.woodpecker\woodpecker-release.keystore
# with its password in release-secret.txt (or $env:WOODPECKER_KEYSTORE_PASS).
# Both live outside the repository. Back them up: Android will not install an
# update signed by a different key.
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

$buildTools = Get-ChildItem (Join-Path $env:ANDROID_HOME 'build-tools') -Directory -ErrorAction SilentlyContinue |
  Sort-Object { [version]$_.Name } -Descending |
  Select-Object -First 1
if (-not $buildTools) { throw 'Android build-tools not found.' }

$env:Path = "$env:JAVA_HOME\bin;$env:USERPROFILE\.cargo\bin;$env:ProgramFiles\nodejs;$env:ANDROID_HOME\platform-tools;$env:Path"
# Keep test APKs small: strip debug info from the Rust library (133 MB -> 15 MB).
$env:CARGO_PROFILE_DEV_STRIP = 'symbols'

Push-Location $app
try {
  # `tauri android build` builds release by default; --debug opts into a debug APK.
  if ($Release) {
    npx tauri android build --apk --target $Target
  } else {
    npx tauri android build --apk --debug --target $Target
  }
  if ($LASTEXITCODE -ne 0) { throw "tauri android build failed with exit code $LASTEXITCODE" }
} finally {
  Pop-Location
}

$apkDir = Join-Path $app 'src-tauri/gen/android/app/build/outputs/apk'
$apk = Get-ChildItem $apkDir -Recurse -Filter *.apk |
  Sort-Object LastWriteTime -Descending |
  Select-Object -First 1
if (-not $apk) { throw 'Build finished but no APK was produced.' }

if (-not $Release) {
  $mb = [math]::Round($apk.Length / 1MB, 1)
  Write-Host "APK: $($apk.FullName) ($mb MB)"
  $gradlew = Join-Path $app 'src-tauri/gen/android/gradlew.bat'
  if (Test-Path $gradlew) { & $gradlew --stop 2>&1 | Out-Null }
  return
}

# --- Release: align and sign ---------------------------------------------------
$keystore = Join-Path $env:USERPROFILE '.woodpecker\woodpecker-release.keystore'
$secretFile = Join-Path $env:USERPROFILE '.woodpecker\release-secret.txt'
$password = $env:WOODPECKER_KEYSTORE_PASS
if (-not $password -and (Test-Path $secretFile)) {
  $password = (Get-Content $secretFile -Raw).Trim()
}
if (-not (Test-Path $keystore) -or -not $password) {
  Write-Warning 'No release keystore found; the APK is unsigned. See the header of this script.'
  Write-Host "Unsigned APK: $($apk.FullName)"
  return
}

$version = (Get-Content (Join-Path $app 'src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json).version
$outDir = Join-Path $root 'dist/android'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$aligned = Join-Path $outDir 'aligned-tmp.apk'
$final = Join-Path $outDir "woodpecker-trainer-$version-$Target-release.apk"

& (Join-Path $buildTools.FullName 'zipalign.exe') -f -p 4 $apk.FullName $aligned
if ($LASTEXITCODE -ne 0) { throw 'zipalign failed.' }
& (Join-Path $buildTools.FullName 'apksigner.bat') sign `
  --ks $keystore --ks-key-alias woodpecker `
  --ks-pass "pass:$password" --key-pass "pass:$password" `
  --out $final $aligned
if ($LASTEXITCODE -ne 0) { throw 'apksigner failed.' }
Remove-Item $aligned -Force -ErrorAction SilentlyContinue

& (Join-Path $buildTools.FullName 'apksigner.bat') verify --print-certs $final
if ($LASTEXITCODE -ne 0) { throw 'Signed APK failed verification.' }

$mb = [math]::Round((Get-Item $final).Length / 1MB, 1)
Write-Host "Signed APK: $final ($mb MB)"

# The Gradle daemon inherits the caller's stdout and can keep a piped shell open
# long after the build is done. Stop it so scripts return promptly.
$gradlew = Join-Path $app 'src-tauri/gen/android/gradlew.bat'
if (Test-Path $gradlew) {
  & $gradlew --stop 2>&1 | Out-Null
}
