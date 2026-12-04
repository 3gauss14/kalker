$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$installer = Join-Path $PSScriptRoot '../../cli/src/distribution/kalker-install.ps1'
$fetcher = Join-Path $PSScriptRoot '../../cli/src/distribution/fetch-release.ps1'
$temp = Join-Path ([IO.Path]::GetTempPath()) "kalker-fetch-fixture-$([Guid]::NewGuid().ToString('N'))"
$root = Join-Path $temp 'install'
$old = Join-Path $temp 'old.exe'
$active = Join-Path $root 'bin/kalker.exe'
$commit = 'abcd' * 10
$null = New-Item -ItemType Directory -Path $temp
[IO.File]::WriteAllText($old, 'Non-executable fixture original')
$hashOld = (Get-FileHash -LiteralPath $old).Hash
$state = @{ AttestationPasses = 0; DownloadedTag = $null; Mode = 'valid' }

$transport = {
    param([string[]]$Arguments)
    if ($Arguments[0] -eq 'release' -and 'github.com/3gauss14/kalker' -cnotin $Arguments) { throw 'Unexpected release host or repository.' }
    switch ("$($Arguments[0]) $($Arguments[1])") {
        'attestation verify' {
            if ('--help' -in $Arguments) {
                return '--signer-workflow --source-ref --source-digest --deny-self-hosted-runners'
            }
            foreach ($value in @('github.com','3gauss14/kalker','github.com/3gauss14/kalker/.github/workflows/release.yml',
                "refs/tags/$($state.DownloadedTag)",$commit,'--deny-self-hosted-runners','https://slsa.dev/provenance/v1')) {
                if ($value -cnotin $Arguments) { throw "Missing verification policy: $value" }
            }
            if ($state.Mode -eq 'no-attestation') { throw 'No signed attestation for this file.' }
            $state.AttestationPasses++
            return 'verified fixture'
        }
        'release list' {
            return @'
[{"tagName":"v1.9.9","isDraft":false,"isPrerelease":false},
 {"tagName":"v2.0.0-exp.10","isDraft":false,"isPrerelease":true},
 {"tagName":"v2.0.0-exp.9","isDraft":false,"isPrerelease":true},
 {"tagName":"v2.0.0","isDraft":false,"isPrerelease":false},
 {"tagName":"v9.0.0","isDraft":true,"isPrerelease":false},
 {"tagName":"v3.0.0","isDraft":false,"isPrerelease":true}]
'@
        }
        'release view' {
            return (@{
                tagName = $Arguments[2]
                isDraft = $false
                isPrerelease = $Arguments[2].Contains('-exp.')
                assets = @(
                    @{name = 'SHA256SUMS'; size = 100}
                    @{name = 'kalker-windows.exe'; size = 100}
                )
            } | ConvertTo-Json -Compress)
        }
        'release download' {
            $state.DownloadedTag = $Arguments[2]
            $directory = $Arguments[([Array]::IndexOf($Arguments,'--dir') + 1)]
            $artifact = Join-Path $directory 'kalker-windows.exe'
            [IO.File]::WriteAllText($artifact, "Non-executable fixture $($state.DownloadedTag)")
            $sha = ((Get-FileHash -LiteralPath $artifact).Hash).ToLowerInvariant()
            if ($state.Mode -eq 'wrong-digest') { $sha = '0' * 64 }
            [IO.File]::WriteAllText((Join-Path $directory 'SHA256SUMS'), "$sha  kalker-windows.exe`n")
            return ''
        }
        'api --hostname' {
            if ("repos/3gauss14/kalker/commits/v2.0.0" -cnotin $Arguments -and "repos/3gauss14/kalker/commits/v2.0.0-exp.10" -cnotin $Arguments) {
                throw 'Expected a channel tag.'
            }
            return $commit
        }
        default { throw "Unexpected command: $Arguments" }
    }
}.GetNewClosure()

$source = {
    param($Channel,$Current,$Stage)
    & $fetcher $Channel $Current $Stage $transport
}
try {
    & $installer -Action Install -InstallDir $root -Artifact $old -ExpectedSha256 $hashOld -Version 1.0.0
    foreach ($case in @('no-attestation','wrong-digest')) {
        $state.Mode = $case
        $failure = $null
        try { & $installer -Action Update -InstallDir $root -Channel stable -VerifiedReleaseFetcher $source } catch { $failure = $_.Exception.Message }
        $expectedFailure = if ($case -eq 'no-attestation') { 'No signed attestation' } else { 'did not match the attested' }
        if ($failure -notlike "*$expectedFailure*" -or (Get-FileHash -LiteralPath $active).Hash -ne $hashOld) {
            throw "$case should leave the verified active executable untouched."
        }
    }
    $state.Mode = 'valid'
    $state.AttestationPasses = 0
    & $installer -Action Update -InstallDir $root -Channel experimental -VerifiedReleaseFetcher $source
    if ($state.DownloadedTag -ne 'v2.0.0-exp.10' -or $state.AttestationPasses -ne 2) { throw 'Unexpected prerelease selection or verification count.' }
    & $installer -Action Update -InstallDir $root -Channel stable -VerifiedReleaseFetcher $source
    if ($state.DownloadedTag -ne 'v2.0.0' -or $state.AttestationPasses -ne 4) { throw 'Stable release must supersede its prerelease and verify both artifacts.' }
    & $installer -Action Update -InstallDir $root -Channel stable -VerifiedReleaseFetcher $source
    if ($state.AttestationPasses -ne 4) { throw 'Already-current release triggered another download.' }
    & $installer -Action Rollback -InstallDir $root
    if ([IO.File]::ReadAllText($active) -ne 'Non-executable fixture v2.0.0-exp.10') { throw 'Rollback selected the wrong verified revision.' }
    if (Get-ChildItem -LiteralPath $root -Filter '.download-*' -Force) { throw 'Download staging directory was not removed.' }
    'Release channel selection, provenance requirements, checksum rejection, and rollback passed with offline fixtures.'
} finally {
    Remove-Item -LiteralPath $temp -Recurse -Force
}
