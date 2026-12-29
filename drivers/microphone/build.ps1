<#
Builds the driver, its tests, or both, with the compiler of Visual Studio and the WDK from NuGet.
See README.md. The driver is only signed when -Pfx is given, with a certificate for the test machine.
#>
param(
    [switch]$Test,
    [switch]$Probe,
    [switch]$Analyze,
    [string]$Pfx,
    [string]$PfxPassword,
    [string[]]$Define = @(),
    # For building Microsoft's sample the same way.
    [string]$Name = 'deckstudio-microphone',
    [string[]]$Source = @("$PSScriptRoot\src"),
    [string]$Inx = "$PSScriptRoot\deckstudio-microphone.inx",
    [string]$Out = "$PSScriptRoot\out",
    [string]$Wdk = "$PSScriptRoot\..\..\target\wdk"
)
$ErrorActionPreference = 'Stop'
$version = '10.0.28000.0'

function Invoke-Tool([string]$Tool, [string[]]$Arguments) {
    # Windows PowerShell takes what a program says on stderr for an error.
    $ErrorActionPreference = 'Continue'
    & $Tool @Arguments 2>&1 | ForEach-Object { "$_" } | Where-Object { $_ } | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "$(Split-Path -Leaf $Tool) ended with $LASTEXITCODE" }
}

$Wdk = (Resolve-Path $Wdk).Path
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'The C++ compiler of Visual Studio is missing.' }
$msvc = Get-ChildItem "$vs\VC\Tools\MSVC" | Sort-Object { [version]$_.Name } | Select-Object -Last 1 -Expand FullName
$cl = "$msvc\bin\Hostx64\x64\cl.exe"
$link = "$msvc\bin\Hostx64\x64\link.exe"
$kit = "$Wdk\wdk.x64\c"
$sdk = "$Wdk\sdk.cpp\c"
$sdkLib = "$Wdk\sdk.cpp.x64\c"
$ucrt = "$sdk\Include\$version\ucrt"
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$obj = "$Out\obj"
New-Item -ItemType Directory -Force $obj | Out-Null

if ($Test -or $Probe) {
    $env:INCLUDE = "$msvc\include;$ucrt;$sdk\Include\$version\um;$sdk\Include\$version\shared"
    $env:LIB = "$msvc\lib\x64;$sdkLib\ucrt\x64;$sdkLib\um\x64"
    if ($Probe) {
        # Runs beside the driver in the test machine.
        Invoke-Tool $cl @('/nologo', '/std:c++17', '/EHsc', '/W4', '/WX', '/O2', '/MT', "/I$PSScriptRoot\src", "/Fo$obj\",
            "/Fe$Out\probe.exe", "$PSScriptRoot\tests\probe.cpp", '/link', 'ole32.lib', 'setupapi.lib', 'winmm.lib', 'ksuser.lib')
        return
    }
    # The address sanitizer's library is found next to the compiler.
    $env:PATH = "$msvc\bin\Hostx64\x64;$env:PATH"
    foreach ($san in @(), @('/fsanitize=address')) {
        $exe = "$Out\ring_test$(if ($san) { '_asan' }).exe"
        Invoke-Tool $cl (@('/nologo', '/std:c++17', '/EHsc', '/W4', '/WX', '/Zi', '/MT', "/I$PSScriptRoot\src",
                "/Fo$obj\", "/Fd$obj\ring_test.pdb", "/Fe$exe") + $san + "$PSScriptRoot\tests\ring_test.cpp")
        Invoke-Tool $exe @()
    }
    return
}

$env:INCLUDE = "$msvc\include;$kit\Include\$version\km;$kit\Include\$version\shared;" +
"$sdk\Include\$version\shared;$ucrt;$kit\Include\$version\um;$sdk\Include\$version\um"
$common = @('/nologo', '/c', '/kernel', '/std:c++17', '/W4', '/WX', '/Zi', '/O2', '/Oi', '/GF', '/Gy', '/GR-', '/GS', '/guard:cf',
    '/Zp8', '/Zc:wchar_t', '/Zc:forScope', '/Zc:threadSafeInit-', '/FIwarning.h', '/wd4201', '/wd4595',
    '/D_WIN64', '/D_AMD64_', '/DAMD64', '/D_WIN32_WINNT=0x0A00', '/DWINVER=0x0A00', '/DWINNT=1', '/DNTDDI_VERSION=0x0A00000B',
    '/DNDEBUG', '/DUNICODE', '/D_UNICODE', '/D_USE_WAVERT_', '/D_USE_IPortClsRuntimePower',
    '/D_NEW_DELETE_OPERATORS_', '/DDEBUG_LEVEL=DEBUGLVL_TERSE', "/Fo$obj\", "/Fd$Out\$Name.compile.pdb")
$common += $Define | ForEach-Object { "/D$_" }
$common += $Source | ForEach-Object { "/I$_" }
# 28251: the annotations of PortCls' interfaces need not be repeated.
if ($Analyze) { $common += '/analyze', "/analyze:plugin$kit\bin\$version\x64\DRIVERS.dll", '/wd28251', '/analyze:external-', "/external:I$kit", "/external:I$sdk", "/external:I$msvc", '/external:W0' }
$files = $Source | ForEach-Object { Get-ChildItem "$_\*.cpp" } | Select-Object -Expand FullName
Get-ChildItem "$obj\*.obj" | Remove-Item
Invoke-Tool $cl ($common + '/MP4' + $files)

$sys = "$Out\$Name.sys"
$kernel = "$kit\Lib\$version\km\x64"
Invoke-Tool $link (@('/nologo', '/DRIVER', '/SUBSYSTEM:NATIVE,10.00', '/ENTRY:GsDriverEntry', '/NODEFAULTLIB', '/MACHINE:X64',
        '/DYNAMICBASE', '/NXCOMPAT', '/GUARD:CF', '/RELEASE', '/OPT:REF', '/OPT:ICF', '/INCREMENTAL:NO', '/DEBUG',
        '/MERGE:_TEXT=.text', '/MERGE:_PAGE=PAGE', '/SECTION:INIT,d', "/OUT:$sys", "/PDB:$Out\$Name.pdb", "/LIBPATH:$kernel",
        'bufferoverflowfastfailk.lib', 'ntoskrnl.lib', 'hal.lib', 'wmilib.lib', 'portcls.lib', 'stdunk.lib', 'libcntpr.lib',
        'ks.lib', 'ksguid.lib', 'ntstrsafe.lib') + (Get-ChildItem "$obj\*.obj" | Select-Object -Expand FullName))

$package = "$Out\package"
if (Test-Path $package) { Remove-Item -Recurse -Force $package }
New-Item -ItemType Directory $package | Out-Null
Copy-Item $sys $package
$inf = "$package\$Name.inf"
Copy-Item $Inx $inf
$release = (Get-Content "$PSScriptRoot\..\..\package.json" -Raw | ConvertFrom-Json).version
Invoke-Tool "$kit\bin\$version\x64\stampinf.exe" @('-f', $inf, '-a', 'amd64', '-d', '*', '-v', "$release.0")
Invoke-Tool "$kit\tools\$version\x64\infverif.exe" @('/v', '/w', $inf)
if ($Pfx) {
    Invoke-Tool "$kit\bin\$version\x86\Inf2Cat.exe" @("/driver:$package", '/os:10_NI_X64', '/uselocaltime')
    $signtool = "$sdk\bin\$version\x64\signtool.exe"
    foreach ($file in $sys, "$package\$Name.sys", (Get-ChildItem "$package\*.cat").FullName) {
        Invoke-Tool $signtool @('sign', '/q', '/fd', 'sha256', '/f', $Pfx, '/p', $PfxPassword, $file)
    }
}
Get-ChildItem $package | Select-Object Name, Length | Out-Host
