<#
Makes the test machine, installs Windows 11 in it without questions and takes the snapshot "clean".
It has no network, no sound of the computer and no shared folders. Existing machines are not touched.
#>
param(
    [Parameter(Mandatory)][string]$WindowsIso,
    [string]$Folder = 'D:\DeckStudio-VM'
)
$ErrorActionPreference = 'Stop'
$vmware = "${env:ProgramFiles(x86)}\VMware\VMware Workstation"
$vmx = "$Folder\dsmic-test\dsmic-test.vmx"
if (Test-Path $vmx) { throw "$vmx is already there." }
New-Item -ItemType Directory -Force "$Folder\dsmic-test", "$Folder\cd" | Out-Null

$password = 'Vm-' + [guid]::NewGuid().ToString('N').Substring(0, 16)
Set-Content "$Folder\password.txt" $password -NoNewline -Encoding Ascii
# The key signs drivers for this machine only; the certificate does not stay in the user's store.
$certificate = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=DeckStudio driver test' -CertStoreLocation Cert:\CurrentUser\My -NotAfter (Get-Date).AddYears(3)
Export-PfxCertificate -Cert $certificate -FilePath "$Folder\test.pfx" -Password (ConvertTo-SecureString $password -AsPlainText -Force) | Out-Null
Export-Certificate -Cert $certificate -FilePath "$Folder\cd\test.cer" | Out-Null
Remove-Item "Cert:\CurrentUser\My\$($certificate.Thumbprint)" -DeleteKey

$answers = (Get-Content "$PSScriptRoot\autounattend.xml" -Raw).Replace('@PASSWORD@', $password)
[IO.File]::WriteAllText("$Folder\cd\autounattend.xml", $answers)
Copy-Item "$PSScriptRoot\first-logon.ps1" "$Folder\cd"
$ErrorActionPreference = 'Continue'
& "$vmware\mkisofs.exe" -quiet -J -r -V ANSWERS -o "$Folder\answers.iso" "$Folder\cd" 2>&1 | ForEach-Object { "$_" }
& "$vmware\vmware-vdiskmanager.exe" -c -s 64GB -a lsilogic -t 0 "$Folder\dsmic-test\disk.vmdk" | Select-Object -Last 1
$ErrorActionPreference = 'Stop'
Remove-Item -Recurse "$Folder\cd"

# cpuid.7.edx hides IBRS, STIBP and SSBD: beside the hypervisor of Windows, VMware shows them on some
# processors only, and Windows stops with 0x5D.
@"
.encoding = "UTF-8"
config.version = "8"
virtualHW.version = "19"
displayName = "DeckStudio driver test"
guestOS = "windows9-64"
firmware = "bios"
numvcpus = "4"
cpuid.coresPerSocket = "4"
memsize = "4096"
sata0.present = "TRUE"
sata0:0.present = "TRUE"
sata0:0.fileName = "disk.vmdk"
sata0:1.present = "TRUE"
sata0:1.deviceType = "cdrom-image"
sata0:1.fileName = "$WindowsIso"
sata0:2.present = "TRUE"
sata0:2.deviceType = "cdrom-image"
sata0:2.fileName = "$Folder\answers.iso"
sata0:3.present = "TRUE"
sata0:3.deviceType = "cdrom-image"
sata0:3.fileName = "$vmware\windows.iso"
pciBridge0.present = "TRUE"
pciBridge4.present = "TRUE"
pciBridge4.virtualDev = "pcieRootPort"
pciBridge4.functions = "8"
usb.present = "FALSE"
ethernet0.present = "FALSE"
sound.present = "FALSE"
floppy0.present = "FALSE"
vmci0.present = "TRUE"
cpuid.7.edx = "0-0-00--------------------------"
svga.vramSize = "134217728"
isolation.tools.hgfs.disable = "TRUE"
isolation.tools.copy.disable = "TRUE"
isolation.tools.paste.disable = "TRUE"
tools.syncTime = "FALSE"
msg.autoAnswer = "TRUE"
"@ | Set-Content $vmx -Encoding Ascii

$vmrun = "$vmware\vmrun.exe"
& $vmrun -T ws start $vmx nogui
if ($LASTEXITCODE -ne 0) { throw 'The machine does not start.' }
# It turns itself off when it is done.
$until = (Get-Date).AddMinutes(75)
do {
    Start-Sleep 20
    if ((Get-Date) -gt $until) { throw 'Windows was not installed in time.' }
} while ((& $vmrun list) -contains $vmx)
(Get-Content $vmx) -replace '^sata0:([123])\.present = "TRUE"', 'sata0:$1.present = "FALSE"' | Set-Content $vmx -Encoding Ascii
& $vmrun -T ws snapshot $vmx clean
'The test machine is ready.'
