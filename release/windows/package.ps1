param(
    [string]$Target = 'x86_64-pc-windows-msvc'
)
$ErrorActionPreference = 'Stop'

$targets = @{
    'x86_64-pc-windows-msvc'  = 'x64'
    'aarch64-pc-windows-msvc' = 'arm64'
}
$arch = $targets[$Target]
if (-not $arch) { throw "unsupported Windows target: $Target" }

$root = (Resolve-Path "$PSScriptRoot/../..").Path
Set-Location $root

if ($env:APP_VERSION) {
    $version = $env:APP_VERSION.Trim()
} else {
    $version = (git -C $root rev-parse --short=7 HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or -not $version) { throw 'cannot resolve commit hash version' }
}

cargo build --release --locked --target $Target --bin ikuai-group-switch
if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }

$binary = Join-Path $root "target/$Target/release/ikuai-group-switch.exe"
if (-not (Test-Path $binary)) { throw "missing binary: $binary" }

$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force -Path $dist | Out-Null
$archive = Join-Path $dist "iKuaiGroupSwitch-$version-windows-$arch.zip"
if (Test-Path $archive) { Remove-Item $archive -Force }
Compress-Archive -Path $binary -DestinationPath $archive -Force

$hash = (Get-FileHash -Path $archive -Algorithm SHA256).Hash.ToLower()
$summary = @(
    "### Windows ($arch)"
    "- Version: ``$version``"
    "- Artifact: ``$(Split-Path -Leaf $archive)``"
    "- SHA-256: ``$hash``"
)
$summary | Write-Host
if ($env:GITHUB_STEP_SUMMARY) {
    $summary | Add-Content -Path $env:GITHUB_STEP_SUMMARY
}
