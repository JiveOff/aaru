# Makes aaru.exe ask for administrator rights when it is opened: Windows puts a shield on
# its icon and shows its prompt. Needs the Windows SDK, for mt.exe.
#
#   powershell -ExecutionPolicy Bypass -File tools\ask_admin.ps1 target\release\aaru.exe
#
# Done after the build rather than by crates/aaru/build.rs for two reasons: GPUI already puts its
# own manifest in the executable, and two cannot be linked together; and what the build
# makes for tests must run without a prompt.
param([Parameter(Mandatory)][string]$Program)
$ErrorActionPreference = 'Stop'

$Program = (Resolve-Path -LiteralPath $Program).Path
$kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
$mt = Get-ChildItem -Path "$kits\10.*\x64\mt.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $mt) { throw "mt.exe not found in ${kits}: install the Windows SDK" }

function Read-Manifest([string]$To) {
    & $mt.FullName -nologo "-inputresource:$Program;#1" "-out:$To" | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "mt.exe cannot read the manifest of $Program" }
    [IO.File]::ReadAllText($To)
}

$file = [IO.Path]::GetTempFileName()
try {
    # GPUI's manifest is kept, with this level changed: it also holds the display scaling.
    $manifest = Read-Manifest $file
    $level = 'level=(["''])(asInvoker|requireAdministrator)\1'
    if ([regex]::Matches($manifest, $level).Count -ne 1) {
        throw "Unexpected manifest in ${Program}:`n$manifest"
    }
    [IO.File]::WriteAllText($file, ($manifest -replace $level, 'level="requireAdministrator"'))
    & $mt.FullName -nologo -manifest $file "-outputresource:$Program;#1" | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "mt.exe cannot write the manifest of $Program" }

    $manifest = Read-Manifest $file
    if ($manifest -notmatch 'level="requireAdministrator"' -or $manifest -notmatch 'PerMonitorV2') {
        throw "Wrong manifest written in ${Program}:`n$manifest"
    }
} finally {
    Remove-Item -LiteralPath $file
}
Write-Host "$Program now asks for administrator rights"
