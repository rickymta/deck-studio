<#
Downloads the headers, libraries and tools that build.ps1 needs from nuget.org to target/wdk (330 MB, 2 GB unpacked).
Nothing is installed.
#>
param([string]$To = "$PSScriptRoot\..\..\target\wdk")
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$version = '10.0.28000.3231'
$packages = @{
    'wdk.x64'     = 'microsoft.windows.wdk.x64'
    'sdk.cpp'     = 'microsoft.windows.sdk.cpp'
    'sdk.cpp.x64' = 'microsoft.windows.sdk.cpp.x64'
}
New-Item -ItemType Directory -Force $To | Out-Null
$To = (Resolve-Path $To).Path
foreach ($name in $packages.Keys) {
    $folder = "$To\$name"
    if (Test-Path $folder) { continue }
    $id = $packages[$name]
    $file = "$To\$id.nupkg"
    Invoke-WebRequest -UseBasicParsing "https://api.nuget.org/v3-flatcontainer/$id/$version/$id.$version.nupkg" -OutFile $file
    [IO.Compression.ZipFile]::ExtractToDirectory($file, "$folder.part")
    # A folder that is there is complete.
    Rename-Item "$folder.part" $name
    Remove-Item $file
}
