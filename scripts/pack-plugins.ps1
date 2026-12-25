# Build các plugin tải về và đóng gói thành file phát hành, mỗi plugin một zip có mọi file ở cấp cao nhất.
# Dùng chung cho release.yml và cho máy phát triển (xem "Plugin" trong docs/release.md):
#
#   powershell -ExecutionPolicy Bypass -File scripts/pack-plugins.ps1 -Out plugin-files
#
# -NoBuild: chỉ đóng gói những gì đã build. Chỉ có bản Windows x64.
param(
    [string]$Out = 'plugin-files',
    [switch]$NoBuild
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$target = 'x86_64-pc-windows-msvc'
$version = (Get-Content -Raw (Join-Path $root 'package.json') | ConvertFrom-Json).version

# id -> các crate cần build, các file trong thư mục build của chúng.
$plugins = @{
    webcam     = @{
        Crates = 'deckstudio-webcam', 'deckstudio-webcam-source'
        Files  = 'deckstudio-webcam.exe', 'deckstudio_webcam_source.dll'
    }
    microphone = @{
        Crates = 'deckstudio-microphone'
        Files  = 'deckstudio-microphone.exe'
    }
}

New-Item -ItemType Directory -Force $Out | Out-Null
foreach ($id in $plugins.Keys) {
    $plugin = $plugins[$id]
    $manifest = Join-Path $root "plugins/$id/plugin.json"
    $declared = (Get-Content -Raw $manifest | ConvertFrom-Json).version
    if ($declared -ne $version) {
        throw "$manifest có version $declared, app là $version"
    }
    if (-not $NoBuild) {
        $crates = $plugin.Crates | ForEach-Object { '-p', $_ }
        Push-Location $root
        try { cargo build --release --locked --target $target @crates } finally { Pop-Location }
        if ($LASTEXITCODE -ne 0) { throw "cargo build lỗi ($LASTEXITCODE)" }
    }
    $built = $plugin.Files | ForEach-Object { Join-Path $root "target/$target/release/$_" }
    $zip = Join-Path $Out "deckstudio-plugin-${id}_${version}_$target.zip"
    Compress-Archive -Force -Path (@($manifest) + $built) -DestinationPath $zip
    Write-Host "  $zip"
}
