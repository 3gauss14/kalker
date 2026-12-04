$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$installer = Join-Path $PSScriptRoot '../../cli/src/distribution/kalker-install.ps1'
$temp = Join-Path ([IO.Path]::GetTempPath()) "kalker-installer-$([Guid]::NewGuid().ToString('N'))"
$root = Join-Path $temp 'install'
$active = Join-Path $root 'bin/kalker.exe'
$old = Join-Path $temp 'old.exe'
$new = Join-Path $temp 'new.exe'
$null = New-Item -ItemType Directory -Path $temp
[IO.File]::WriteAllText($old, 'Fixture only, not executable')
[IO.File]::WriteAllText($new, 'Different non-executable fixture')
$hashOld = (Get-FileHash -LiteralPath $old).Hash
$hashNew = (Get-FileHash -LiteralPath $new).Hash
function Check-Active($expected) {
    if ((Get-FileHash -LiteralPath $active).Hash -ne $expected) { throw 'Unexpected active file.' }
}
function Expect-Failure([scriptblock] $task) {
    $passed = $true
    try { & $task } catch { $passed = $false }
    if ($passed) { throw 'An operation unexpectedly succeeded.' }
}
try {
    Expect-Failure { & $installer -Action Install -InstallDir $root -Artifact $old -ExpectedSha256 $hashNew -Version 1.0.0 }
    if (Test-Path -LiteralPath $root) { throw 'Bad digest created a destination.' }
    & $installer -Action Install -InstallDir $root -Artifact $old -ExpectedSha256 $hashOld -Version 1.0.0 -WhatIf
    if (Test-Path -LiteralPath $root) { throw 'WhatIf created a destination.' }
    & $installer -Action Install -InstallDir $root -Artifact $old -ExpectedSha256 $hashOld -Version 1.0.0
    Check-Active $hashOld
    Expect-Failure { & $installer -Action Update -InstallDir $root -Artifact $new -ExpectedSha256 $hashNew -Version 0.9.0 }
    Check-Active $hashOld
    & $installer -Action Update -InstallDir $root -Artifact $new -ExpectedSha256 $hashNew -Version 1.1.0
    Check-Active $hashNew
    & $installer -Action Doctor -InstallDir $root
    & $installer -Action Rollback -InstallDir $root
    Check-Active $hashOld
    [IO.File]::WriteAllText($active, 'External unmanaged replacement')
    Expect-Failure { & $installer -Action Update -InstallDir $root -Artifact $new -ExpectedSha256 $hashNew -Version 1.1.0 }
    if ([IO.File]::ReadAllText($active) -ne 'External unmanaged replacement') { throw 'Unmanaged file was overwritten.' }
    'Installer fixtures passed.'
} finally {
    Remove-Item -LiteralPath $temp -Recurse -Force
}
