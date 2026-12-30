# Builds Kelpline's setup into dist\. Needs Rust and Inno Setup 7, and the files that
# setup\third-party\README.md lists.
#
#   .\setup\build.ps1            what a release needs
#   .\setup\build.ps1 -Trial     without Equalizer APO's source, only for this PC
#   .\setup\build.ps1 -Check -Program <exe> -Out <folder>
#                                under another name, for tools\setup-check.ps1
param(
    [switch]$Trial,
    [switch]$Check,
    [string]$Program,
    [string]$Out,
    [string]$InnoSetup = "$env:ProgramFiles\Inno Setup 7\ISCC.exe"
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$parts = Join-Path $PSScriptRoot 'third-party'
if (-not $Out) { $Out = Join-Path $root 'dist' }

$installer = Join-Path $parts 'EqualizerAPO-x64-1.4.2.exe'
if (-not (Test-Path $installer)) { throw "Put Equalizer APO's installer in setup\third-party first. Its README says which." }
$hash = (Get-FileHash $installer -Algorithm SHA256).Hash
if ($hash -ne '7403be7427bbe1936a40dded082829b6e217fc4f5990fee5cba501f0ae055afa') {
    throw "This isn't the Equalizer APO installer that was expected: $hash"
}
$source = Join-Path $parts 'EqualizerAPO-src-1.4.2.zip'
if (-not ($Trial -or $Check) -and -not (Test-Path $source)) {
    throw "A release has to offer Equalizer APO's source code as well. Put EqualizerAPO-src-1.4.2.zip in setup\third-party, or use -Trial for a setup that stays on this PC."
}

if (-not $Program) {
    # The names of source files go into the program. Nobody needs to see on whose PC they
    # were. This replaces what .cargo\config.toml says, so that is here as well.
    $env:CARGO_ENCODED_RUSTFLAGS = @(
        '-C', 'target-feature=+crt-static',
        "--remap-path-prefix=$env:USERPROFILE=home", "--remap-path-prefix=$root=kelpline"
    ) -join [char]0x1f
    & cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw "Kelpline couldn't be built." }
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
    $Program = Join-Path $target 'release\kelpline.exe'

    # Libraries written in C keep the whole path in their error texts, so the name of the
    # person in it is blanked out there. It stays as long as it was, and nothing else moves.
    $plain = [Text.Encoding]::GetEncoding(28591)
    $bytes = $plain.GetString([IO.File]::ReadAllBytes($Program))
    $name = Split-Path $env:USERPROFILE -Leaf
    $old = "\Users\$name\"; $new = "\Users\$('x' * $name.Length)\"
    foreach ($wide in $false, $true) {
        $pair = $old, $new | ForEach-Object { if ($wide) { $plain.GetString([Text.Encoding]::Unicode.GetBytes($_)) } else { $_ } }
        $bytes = $bytes.Replace($pair[0], $pair[1])
    }
    $null = New-Item -ItemType Directory -Force (Join-Path $target 'setup')
    $Program = Join-Path $target 'setup\kelpline.exe'
    [IO.File]::WriteAllBytes($Program, $plain.GetBytes($bytes))
}
$version = [regex]::Match((Get-Content (Join-Path $root 'Cargo.toml') -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
$null = New-Item -ItemType Directory -Force $Out
$given = @("/DVersion=$version", "/DProgram=$Program", "/DOut=$Out", '/Qp')
if ($Check) { $given += '/DCheck' }
& $InnoSetup @given (Join-Path $PSScriptRoot 'kelpline.iss')
if ($LASTEXITCODE -ne 0) { throw "The setup couldn't be built." }

if (-not $Check) {
    Copy-Item $Program (Join-Path $Out 'Kelpline.exe') -Force
    if (Test-Path $source) { Copy-Item $source $Out -Force }
}
Get-ChildItem $Out -File | ForEach-Object {
    '{0}  {1:N1} MB  {2}' -f $_.Name, ($_.Length / 1MB), (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower()
}
