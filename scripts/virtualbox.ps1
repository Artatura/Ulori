param(
    [string]$VmName = "Ulori Dev",
    [string]$IsoPath = ".\dist\ulori-dev.iso",
    [int]$MemoryMb = 2048,
    [int]$Cpus = 2
)

$ErrorActionPreference = "Stop"

$vbox = Get-Command VBoxManage -ErrorAction SilentlyContinue
if (-not $vbox) {
    $candidates = @(
        "$env:ProgramFiles\Oracle\VirtualBox\VBoxManage.exe",
        "${env:ProgramFiles(x86)}\Oracle\VirtualBox\VBoxManage.exe"
    )

    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate) {
            $vbox = @{ Source = $candidate }
            break
        }
    }
}

if (-not $vbox) {
    throw "VBoxManage was not found. Install VirtualBox or add VBoxManage.exe to PATH."
}

$iso = Resolve-Path -LiteralPath $IsoPath
$existing = & $vbox.Source list vms | Select-String "`"$VmName`""

if (-not $existing) {
    & $vbox.Source createvm --name $VmName --ostype Debian_64 --register | Out-Null
    & $vbox.Source modifyvm $VmName --memory $MemoryMb --cpus $Cpus --boot1 dvd --boot2 none --boot3 none --boot4 none --audio none --usb off
    & $vbox.Source storagectl $VmName --name "IDE" --add ide
}

& $vbox.Source storageattach $VmName --storagectl "IDE" --port 0 --device 0 --type dvddrive --medium $iso
& $vbox.Source startvm $VmName
