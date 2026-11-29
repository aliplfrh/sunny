# Build the NSIS installer + updater signature and write `latest.json`.
#
# Usage (from the repo root, PowerShell):
#   powershell -File scripts/release.ps1
#   powershell -File scripts/release.ps1 -Tag v1.0.2.1
#   powershell -File scripts/release.ps1 -CheckGuardOnly -Tag v2.0.0
#   powershell -File scripts/release.ps1 -VerifyOnly -Tag v2.0.0
#
# Requires the updater private key at %USERPROFILE%\.tauri\sunny.key
# (or set TAURI_SIGNING_PRIVATE_KEY yourself). The public half of that key
# must match `plugins.updater.pubkey` in apps/sunny/src-tauri/tauri.conf.json.

param(
    [ValidatePattern('^v[0-9]+(?:\.[0-9]+){2,3}(?:-[0-9A-Za-z.-]+)?$')]
    [string]$Tag,
    # Read-only preflight: check tree, HEAD and tag without building.
    [switch]$CheckGuardOnly,
    # Read-only post-publish check: re-read the served manifest and its assets.
    [switch]$VerifyOnly
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$confPath = Join-Path $root "apps\sunny\src-tauri\tauri.conf.json"
$conf = Get-Content $confPath -Raw | ConvertFrom-Json
$version = $conf.version
if (-not $Tag) { $Tag = "v$version" }

function Get-GitText {
    param([string[]]$Arguments)
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & git -C $root @Arguments 2>&1 | ForEach-Object { $_.ToString() }
        $code = $LASTEXITCODE
    }
    finally {
        $ErrorActionPreference = $previous
    }
    if ($code -ne 0) {
        throw "git $($Arguments -join ' ') failed (exit $code): $($output -join ' ')"
    }
    return $output
}

function Assert-ReadyToRelease {
    $dirty = @(Get-GitText -Arguments @("status", "--porcelain"))
    if ($dirty.Count -gt 0) {
        throw "Refusing to build: the working tree is dirty. Commit or stash first.`n$($dirty -join "`n")"
    }
    $head = ((Get-GitText -Arguments @("rev-parse", "HEAD")) -join "").Trim()
    $tagCommit = ((Get-GitText -Arguments @("rev-parse", "$Tag^{commit}")) -join "").Trim()
    if ($tagCommit -ne $head) {
        throw "Refusing to build: $Tag points at $tagCommit but HEAD is $head. Check out the tagged commit, or tag it first."
    }
    Write-Host "==> Guard OK: clean tree, HEAD equals $Tag ($head)" -ForegroundColor Green
}

function ConvertTo-ResponseText {
    param($Content)
    if ($Content -is [byte[]]) {
        return [Text.Encoding]::UTF8.GetString($Content)
    }
    return [string]$Content
}

function Test-PublishedRelease {
    param([string]$ExpectedVersion, [string]$ExpectedTag)

    $manifestUrl = "https://github.com/aliplfrh/sunny/releases/latest/download/latest.json"
    try {
        $response = Invoke-WebRequest -Uri $manifestUrl -UseBasicParsing -MaximumRedirection 5 -TimeoutSec 30
    }
    catch {
        throw "Could not fetch $manifestUrl : $($_.Exception.Message)"
    }
    if ($response.StatusCode -ne 200) {
        throw "Updater endpoint returned HTTP $($response.StatusCode)."
    }
    try {
        $manifest = (ConvertTo-ResponseText $response.Content) | ConvertFrom-Json
    }
    catch {
        throw "Manifest is not valid JSON (a UTF-8 BOM will do this): $($_.Exception.Message)"
    }
    if ($manifest.version -ne $ExpectedVersion) {
        throw "Published version is '$($manifest.version)', expected '$ExpectedVersion'."
    }

    $platform = $manifest.platforms.'windows-x86_64'
    if (-not $platform -or -not $platform.url -or -not $platform.signature) {
        throw "Manifest has no windows-x86_64 URL and signature."
    }
    $installerUrl = [string]$platform.url
    if ($installerUrl -notlike "https://github.com/aliplfrh/sunny/releases/download/$ExpectedTag/*") {
        throw "Installer URL '$installerUrl' is not under release $ExpectedTag."
    }
    try {
        $headResponse = Invoke-WebRequest -Uri $installerUrl -Method Head -UseBasicParsing -MaximumRedirection 5 -TimeoutSec 30
    }
    catch {
        throw "Installer URL did not respond: $($_.Exception.Message)"
    }
    if ($headResponse.StatusCode -ne 200) {
        throw "Installer URL returned HTTP $($headResponse.StatusCode)."
    }

    try {
        $sigResponse = Invoke-WebRequest -Uri "$installerUrl.sig" -UseBasicParsing -MaximumRedirection 5 -TimeoutSec 30
    }
    catch {
        throw "Could not fetch the published .sig asset: $($_.Exception.Message)"
    }
    $publishedSignature = (ConvertTo-ResponseText $sigResponse.Content).Trim()
    if ($publishedSignature -ne ([string]$platform.signature).Trim()) {
        throw "latest.json signature does not match the published .sig asset."
    }

    Write-Host "==> Verified published release $ExpectedTag : version $($manifest.version), installer reachable, signature matches." -ForegroundColor Green
}

if ($VerifyOnly) {
    Test-PublishedRelease -ExpectedVersion $version -ExpectedTag $Tag
    return
}

Assert-ReadyToRelease

# Build metadata is descriptive, never the source of the executable's SemVer.
# The UI validates it against the running package version before showing the label.
# Written with a fixed layout so building never dirties the working tree.
$releaseInfo = "{`n  `"version`": `"$version`",`n  `"release_tag`": `"$Tag`"`n}`n"
[System.IO.File]::WriteAllText(
    (Join-Path $root "apps\sunny\src-tauri\release-info.json"),
    $releaseInfo,
    (New-Object System.Text.UTF8Encoding($false))
)

if (-not $env:TAURI_SIGNING_PRIVATE_KEY) {
    $keyPath = Join-Path $env:USERPROFILE ".tauri\sunny.key"
    if (-not (Test-Path $keyPath)) {
        throw "Updater private key not found at $keyPath. Run: npx @tauri-apps/cli@2 signer generate -w `"$keyPath`""
    }
    $env:TAURI_SIGNING_PRIVATE_KEY = Get-Content $keyPath -Raw
}

Write-Host "==> Building Sunny $version (signed updater artifacts)" -ForegroundColor Cyan
Push-Location (Join-Path $root "apps\sunny")
try {
    npx.cmd --yes @tauri-apps/cli@2 build
    if ($LASTEXITCODE -ne 0) { throw "Installer build failed (exit $LASTEXITCODE)" }
} finally {
    Pop-Location
}

$bundleDir = Join-Path $root "target\release\bundle\nsis"
# Pilih installer untuk versi ini saja: folder bundle menyimpan artefak versi
# lama, dan `Select-Object -First 1` bisa mengambil yang salah.
$setup = Get-ChildItem $bundleDir -Filter "Sunny_${version}_*-setup.exe" | Select-Object -First 1
if (-not $setup) { throw "NSIS installer for $version not found in $bundleDir" }
$sig = Get-Item "$($setup.FullName).sig" -ErrorAction SilentlyContinue
if (-not $sig) { throw "Updater signature not found - createUpdaterArtifacts must be true" }

$signature = (Get-Content $sig.FullName -Raw).Trim()
$manifest = [ordered]@{
    version   = $version
    notes     = "Sunny $tag"
    pub_date  = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = [ordered]@{
        "windows-x86_64" = [ordered]@{
            signature = $signature
            url       = "https://github.com/aliplfrh/sunny/releases/download/$tag/$($setup.Name)"
        }
    }
}
$latestPath = Join-Path $root "latest.json"
# Tulis tanpa BOM: updater gagal decode JSON yang diawali BOM.
$json = $manifest | ConvertTo-Json -Depth 6
[System.IO.File]::WriteAllText($latestPath, $json, (New-Object System.Text.UTF8Encoding($false)))

Write-Host ""
Write-Host "Installer : $($setup.FullName)" -ForegroundColor Green
Write-Host "Signature : $($sig.FullName)" -ForegroundColor Green
Write-Host "Manifest  : $latestPath" -ForegroundColor Green
Write-Host ""
Write-Host "Publish with:" -ForegroundColor Cyan
Write-Host "  gh release create $tag `"$($setup.FullName)`" `"$($sig.FullName)`" latest.json --title `"Sunny $tag`" --latest --verify-tag"
Write-Host "After publishing, verify the served release with:"
Write-Host "  powershell -File scripts/release.ps1 -VerifyOnly -Tag $tag"
