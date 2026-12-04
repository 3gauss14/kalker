# A local, per-user installer. It never downloads or starts the input executable.
[CmdletBinding(SupportsShouldProcess)]
param(
    [ValidateSet('Install', 'Update', 'Rollback', 'Doctor')]
    [string] $Action = 'Doctor',
    [string] $InstallDir = '',
    [string] $Artifact,
    [ValidatePattern('^[0-9A-Fa-f]{64}$')]
    [string] $ExpectedSha256,
    [ValidatePattern('^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-exp\.(0|[1-9][0-9]*))?$')]
    [string] $Version,
    [ValidateSet('stable', 'experimental')]
    [string] $Channel,
    [scriptblock] $VerifiedReleaseFetcher,
    [switch] $AddToPath
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

if (-not $InstallDir) {
    if (-not $env:LOCALAPPDATA) {
        throw 'Pass -InstallDir explicitly when LOCALAPPDATA is not defined.'
    }
    $InstallDir = Join-Path $env:LOCALAPPDATA 'Programs/Kalker'
}
$Root = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir)
$Bin = Join-Path $Root 'bin'
$Active = Join-Path $Bin 'kalker.exe'
$Revisions = Join-Path $Root 'revisions'
$LockPath = Join-Path $Root 'installation.lock'

function Assert-PlainPath([string] $Path) {
    # Never follow junctions/symlinks for writes in a managed installation.
    $part = [IO.Path]::GetFullPath($Path)
    while ($part) {
        if (Test-Path -LiteralPath $part) {
            $entry = Get-Item -LiteralPath $part -Force
            if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) {
                throw "Refusing to follow a link or junction: $part"
            }
        }
        $parent = [IO.Directory]::GetParent($part)
        $part = if ($parent) { $parent.FullName } else { $null }
    }
}

function Get-Sha([string] $Path) {
    Assert-PlainPath $Path
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "Expected a file: $Path"
    }
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Assert-Hash([string] $Sha) {
    if ($Sha -cnotmatch '^[0-9a-f]{64}$') { throw 'Invalid stored SHA-256.' }
}

function Compare-KalkerVersion([string] $Left, [string] $Right) {
    $pattern = '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-exp\.(0|[1-9][0-9]*))?$'
    if ($Left -cnotmatch $pattern -or $Right -cnotmatch $pattern) { throw 'Invalid version.' }
    $l = $Left.Split('-')
    $r = $Right.Split('-')
    $comparison = ([version]($l[0])).CompareTo([version]($r[0]))
    if ($comparison -ne 0) { return $comparison }
    if ($l.Count -ne $r.Count) { return ($r.Count - $l.Count) }
    if ($l.Count -eq 1) { return 0 }
    return ([long]($l[1].Substring(4))).CompareTo([long]($r[1].Substring(4)))
}

function Read-Revision([string] $Sha) {
    Assert-Hash $Sha
    $path = Join-Path $Revisions "$Sha.json"
    Assert-PlainPath $path
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw 'The current executable is not a recorded managed revision; no file will be overwritten.'
    }
    $record = Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
    if ($record.sha256 -cne $Sha -or $record.version -cnotmatch '^[0-9]+\.[0-9]+\.[0-9]+(-exp\.[0-9]+)?$') {
        throw 'Invalid revision record.'
    }
    return $record
}

function Write-AtomicText([string] $Path, [string] $Content) {
    Assert-PlainPath $Path
    $parent = Split-Path -Parent $Path
    $prefix = Join-Path $parent ('.tmp-' + [Guid]::NewGuid().ToString('N'))
    $temporary = "$prefix.json"
    try {
        [IO.File]::WriteAllText($temporary, $Content, [Text.UTF8Encoding]::new($false))
        if ([IO.File]::Exists($Path)) {
            [IO.File]::Replace($temporary, $Path, "$prefix.old")
            Remove-Item -LiteralPath "$prefix.old" -Force
        } else {
            [IO.File]::Move($temporary, $Path)
        }
    } finally {
        if ([IO.File]::Exists($temporary)) { [IO.File]::Delete($temporary) }
    }
}

function Save-Revision([string] $Source, [string] $Sha, [string] $Label) {
    Assert-Hash $Sha
    $copy = Join-Path $Revisions "$Sha.exe"
    Assert-PlainPath $copy
    if (-not [IO.File]::Exists($copy)) {
        $temporary = Join-Path $Revisions ('.tmp-' + [Guid]::NewGuid().ToString('N'))
        try {
            [IO.File]::Copy($Source, $temporary)
            if ((Get-Sha $temporary) -cne $Sha) { throw 'Artifact bytes changed while staging.' }
            [IO.File]::Move($temporary, $copy)
        } finally {
            if ([IO.File]::Exists($temporary)) { [IO.File]::Delete($temporary) }
        }
    }
    if ((Get-Sha $copy) -cne $Sha) { throw 'Stored revision failed SHA-256 verification.' }
    $recordPath = Join-Path $Revisions "$Sha.json"
    Assert-PlainPath $recordPath
    if ([IO.File]::Exists($recordPath)) {
        if ((Read-Revision $Sha).version -ne $Label) { throw 'These bytes already have a different recorded version.' }
    } else {
        Write-AtomicText $recordPath (@{sha256 = $Sha; version = $Label} | ConvertTo-Json -Compress)
    }
}

function Set-Active([string] $Sha, [string] $OldSha) {
    $record = Read-Revision $Sha
    $source = Join-Path $Revisions "$Sha.exe"
    if ((Get-Sha $source) -cne $Sha) { throw 'Stored revision failed SHA-256 verification.' }
    $temporary = Join-Path $Bin ('.tmp-' + [Guid]::NewGuid().ToString('N'))
    try {
        [IO.File]::Copy($source, $temporary)
        if ((Get-Sha $temporary) -cne $Sha) { throw 'Staged executable failed SHA-256 verification.' }
        Assert-PlainPath $Active
        if ($OldSha) {
            if ((Get-Sha $Active) -cne $OldSha) { throw 'The managed executable changed concurrently.' }
            # Prepare rollback before swapping. If replacement fails, an older record
            # remains usable, because entries are keyed by the active digest.
            $pointer = Join-Path $Revisions "$Sha.previous.json"
            Write-AtomicText $pointer (@{ previous = $OldSha } | ConvertTo-Json -Compress)
            [IO.File]::Replace($temporary, $Active, "$temporary.old")
            Remove-Item -LiteralPath "$temporary.old" -Force
        } else {
            [IO.File]::Move($temporary, $Active)
        }
    } finally {
        if ([IO.File]::Exists($temporary)) { [IO.File]::Delete($temporary) }
    }
    Write-Output "Active Kalker $($record.version): $Active"
}

function Add-UserPath {
    if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
        throw '-AddToPath is supported only on Windows.'
    }
    if ($Bin.Contains(';')) { throw 'Cannot put a directory containing a semicolon on PATH.' }
    $current = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (-not $current) { $current = '' }
    $parts = $current.Split(';')
    if (-not ($parts | Where-Object { [Environment]::ExpandEnvironmentVariables($_.Trim().Trim('"')).TrimEnd('\', '/') -ieq $Bin.TrimEnd('\', '/') })) {
        $next = if ($current) { "$current;$Bin" } else { $Bin }
        [Environment]::SetEnvironmentVariable('Path', $next, 'User')
    }
    Write-Output 'User PATH is configured. Open a new terminal to use it.'
}

foreach ($path in @($Root, $Bin, $Active, $Revisions, $LockPath)) { Assert-PlainPath $path }
if ($Action -eq 'Doctor') {
    $commands = @(Get-Command kalker -CommandType Application -All -ErrorAction SilentlyContinue)
    Write-Output "Expected executable: $Active"
    if ($commands.Count -eq 0) { Write-Output 'PATH: no kalker application found.' }
    foreach ($candidate in $commands) { Write-Output "PATH candidate: $($candidate.Source)" }
    if (Test-Path -LiteralPath $Active -PathType Leaf) {
        $sha = Get-Sha $Active
        $record = Read-Revision $sha
        Write-Output "Managed version: $($record.version)"
        Write-Output "SHA-256: $sha"
    } else {
        Write-Output 'No managed executable found.'
    }
    return
}

if ($AddToPath -and [Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
    throw '-AddToPath is supported only on Windows.'
}
if ($AddToPath -and $Bin.Contains(';')) { throw 'Cannot put a directory containing a semicolon on PATH.' }
if ($Channel -and ($Action -ne 'Update' -or -not $VerifiedReleaseFetcher -or $Artifact -or $Version -or $ExpectedSha256)) {
    throw 'Online updates require the trusted fetcher bundled in kalker.exe. Use kalker update --channel stable or experimental.'
}
if ($Action -in @('Install', 'Update') -and -not $Channel) {
    if (-not $Artifact -or -not $ExpectedSha256 -or -not $Version) {
        throw 'Pass -Artifact, -Version, and a trusted -ExpectedSha256.'
    }
    $Source = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Artifact)
    if ($Source.StartsWith('\\')) { throw 'Copy the artifact to a local directory before installing.' }
    $null = Compare-KalkerVersion $Version $Version
    $expected = $ExpectedSha256.ToLowerInvariant()
    if ((Get-Sha $Source) -cne $expected) { throw 'Input SHA-256 did not match; nothing was installed.' }
}
if (-not $PSCmdlet.ShouldProcess($Root, "$Action Kalker")) { return }
if ($Action -ne 'Install' -and -not [IO.File]::Exists($Active)) { throw 'No managed installation found. Use -Action Install first.' }
$null = New-Item -ItemType Directory -Path $Root -Force
$stage = $null
$lock = [IO.File]::Open($LockPath, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
try {
    $old = ''
    if ([IO.File]::Exists($Active)) {
        $old = Get-Sha $Active
        $current = Read-Revision $old
    }
    if ($Channel) {
        if (-not $old) { throw 'No managed active revision.' }
        $stage = Join-Path $Root ('.download-' + [Guid]::NewGuid().ToString('N'))
        $null = New-Item -ItemType Directory -Path $stage
        $candidate = & $VerifiedReleaseFetcher $Channel $current.version $stage
        if (-not $candidate) {
            Write-Output "No newer $Channel build than $($current.version)."
            return
        }
        $Source = $candidate.Artifact
        $expected = $candidate.Sha
        $Version = $candidate.Version
        Assert-Hash $expected
    }
    if ($Action -eq 'Rollback') {
        $pointer = Join-Path $Revisions "$old.previous.json"
        Assert-PlainPath $pointer
        if (-not [IO.File]::Exists($pointer)) { throw 'No previous managed version is recorded.' }
        $next = (Get-Content -LiteralPath $pointer -Raw | ConvertFrom-Json).previous
        Assert-Hash $next
        Set-Active $next $old
    } elseif ($old -eq $expected) {
        if ($current.version -ne $Version) { throw 'These bytes already have a different recorded version.' }
        Write-Output "Kalker $Version is already active."
    } else {
        if ($Action -eq 'Install' -and $old) { throw 'A managed installation exists. Use -Action Update.' }
        if ($Action -eq 'Update' -and (-not $old -or  (Compare-KalkerVersion $Version $current.version) -le 0)) {
            throw 'Update requires a newer version; use Rollback for the previous managed version.'
        }
        $null = New-Item -ItemType Directory -Path $Bin, $Revisions -Force
        Save-Revision $Source $expected $Version
        Set-Active $expected $old
    }
    if ($AddToPath) { Add-UserPath }
} finally {
    try {
        if ($stage -and (Test-Path -LiteralPath $stage)) { Remove-Item -LiteralPath $stage -Force -Recurse }
    } finally { $lock.Dispose() }
}
