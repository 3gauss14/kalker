# The caller supplies its trusted bundled installer / verifier functions.
param([ValidateSet('stable','experimental')][string]$Channel, [string]$Current, [string]$Stage, [scriptblock]$TestTransport)

$repo = '3gauss14/kalker'
$remote = "github.com/$repo"
$workflow = "$remote/.github/workflows/release.yml"
$env:GH_HOST = 'github.com'
$env:GH_PROMPT_DISABLED = '1'
$env:GH_NO_UPDATE_NOTIFIER = '1'
$env:GH_NO_EXTENSION_UPDATE_NOTIFIER = '1'

function Invoke-KalkerGh([string[]]$Arguments) {
    if ($TestTransport) { return (& $TestTransport $Arguments) }
    # PowerShell 5 may represent normal native stderr as nonterminating
    # errors. The process status, not its progress stream, gates trust.
    $ErrorActionPreference = 'Continue'
    $reply = & $gh @Arguments
    if ($LASTEXITCODE -ne 0) { throw "GitHub CLI command failed: $($Arguments[0]) $($Arguments[1])." }
    return ($reply -join "`n")
}

# Resolve an installed application, not an alias, function, or downloaded script.
if (-not $TestTransport) {
    $gh = Get-Command 'gh.exe' -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Source
    if (-not $gh) { throw 'Install a current official GitHub CLI (gh) or pass a verified local artifact instead.' }
    if ((Split-Path -Parent $gh) -ieq (Get-Location).ProviderPath) {
        throw 'The updater will not use gh.exe from the current working directory.'
    }
}
$verifyHelp = Invoke-KalkerGh @('attestation','verify','--help')
foreach ($flag in @('--signer-workflow','--source-ref','--source-digest','--deny-self-hosted-runners')) {
    if (-not $verifyHelp.Contains($flag)) { throw "This GitHub CLI lacks $flag; update gh or use a verified local artifact." }
}

$number = '(?:0|[1-9][0-9]*)'
$core = "$number\.$number\.$number"
$pattern = if ($Channel -eq 'stable') { "^v$core$" } else { "^v$core-exp\.$number$" }
$catalog = Invoke-KalkerGh @('release','list','--repo',$remote,'--exclude-drafts','--limit','100','--json','tagName,isDraft,isPrerelease') | ConvertFrom-Json
$winner = $null
foreach ($release in $catalog) {
    if ($release.isDraft -or [bool]$release.isPrerelease -ne ($Channel -eq 'experimental') -or $release.tagName -cnotmatch $pattern) { continue }
    $version = $release.tagName.Substring(1)
    if (-not $winner -or (Compare-KalkerVersion $version $winner) -gt 0) { $winner = $version }
}
if (-not $winner) { throw "No published $Channel release was found in the last 100 releases." }
if ((Compare-KalkerVersion $winner $Current) -le 0) { return $null }

$tag = "v$winner"
$release = Invoke-KalkerGh @('release','view',$tag,'--repo',$remote,'--json','tagName,isDraft,isPrerelease,assets') | ConvertFrom-Json
if ($release.tagName -cne $tag -or $release.isDraft -or [bool]$release.isPrerelease -ne ($Channel -eq 'experimental')) {
    throw 'Release metadata no longer matches the requested channel.'
}
foreach ($file in @('kalker-windows.exe', 'SHA256SUMS')) {
    $asset = @($release.assets | Where-Object { $_.name -ceq $file })
    $limit = if ($file -ceq 'SHA256SUMS') { 65536 } else { 262144000 }
    if ($asset.Count -ne 1 -or $asset[0].size -le 0 -or $asset[0].size -gt $limit) {
        throw "The release lacks a uniquely named, expected-size $file."
    }
}
$commit = Invoke-KalkerGh @('api','--hostname','github.com',"repos/$repo/commits/$tag",'--jq','.sha')
if ($commit -cnotmatch '^[0-9a-f]{40}$') { throw 'Unable to resolve the release tag to a commit.' }
$null = Invoke-KalkerGh @('release','download',$tag,'--repo',$remote,'--dir',$Stage,'--pattern','SHA256SUMS','--pattern','kalker-windows.exe')
$manifest = Join-Path $Stage 'SHA256SUMS'
$artifact = Join-Path $Stage 'kalker-windows.exe'
Assert-PlainPath $manifest
Assert-PlainPath $artifact
if ((Get-Item -LiteralPath $manifest).Length -gt 65536 -or (Get-Item -LiteralPath $artifact).Length -gt 262144000) {
    throw 'Downloaded files exceeded the expected size limits.'
}
$actual = Get-Sha $artifact
$manifestHash = Get-Sha $manifest
foreach ($file in @($manifest, $artifact)) {
    $null = Invoke-KalkerGh @('attestation','verify',$file,'--hostname','github.com','--repo',$repo,
        '--signer-workflow',$workflow,'--source-ref',"refs/tags/$tag",'--source-digest',$commit,'--deny-self-hosted-runners',
        '--predicate-type','https://slsa.dev/provenance/v1')
}
$entries = @(Get-Content -LiteralPath $manifest | Where-Object { $_ -cmatch '^([0-9a-f]{64})  kalker-windows\.exe$' })
if ($entries.Count -ne 1 -or $entries[0].Substring(0,64) -cne $actual -or (Get-Sha $artifact) -cne $actual -or (Get-Sha $manifest) -cne $manifestHash) {
    throw 'The executable did not match the attested release manifest.'
}
return @{ Version = $winner; Artifact = $artifact; Sha = $actual }
