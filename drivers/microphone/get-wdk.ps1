<#
Downloads the headers, libraries and tools that build.ps1 needs from nuget.org to target/wdk (330 MB, 2 GB unpacked).
Nothing is installed.
#>
param([string]$To = "$PSScriptRoot\..\..\target\wdk")
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$version = '10.0.28000.3231'
# With the SHA-256 of each file.
$packages = @{
    'wdk.x64' = 'microsoft.windows.wdk.x64', '47BBA11323E1B3A5E2D3B2F1B055FD3BAFFB6D9A8F1055C325B714FB0A744666'
    'sdk.cpp' = 'microsoft.windows.sdk.cpp', 'BD4D044D4EBDE9841FCB89572F803ECF617F13740C433A87A5C1BAB6E275FECE'
    'sdk.cpp.x64' = 'microsoft.windows.sdk.cpp.x64', '283F33573D4A2208247400DEC0A62B287D7F35777B4CD039AC09500FFC12B020'
}
New-Item -ItemType Directory -Force $To | Out-Null
$To = (Resolve-Path $To).Path
foreach ($name in $packages.Keys) {
    $folder = "$To\$name"
    if (Test-Path $folder) { continue }
    $id, $hash = $packages[$name]
    $file = "$To\$id.nupkg"
    Invoke-WebRequest -UseBasicParsing "https://api.nuget.org/v3-flatcontainer/$id/$version/$id.$version.nupkg" -OutFile $file
    if ((Get-FileHash $file -Algorithm SHA256).Hash -ne $hash) { throw "$file is not the expected file." }
    # What is left of a try that was stopped.
    if (Test-Path "$folder.part") { Remove-Item -Recurse -Force "$folder.part" }
    [IO.Compression.ZipFile]::ExtractToDirectory($file, "$folder.part")
    # A folder that is there is complete.
    Rename-Item "$folder.part" $name
    Remove-Item $file
}
