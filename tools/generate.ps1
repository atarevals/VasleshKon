# Regenerates the Rust and Dart wire types from contract/v1.proto.
#   -Check     change nothing, fail when a checked-in file differs from fresh output
#   -RustOnly  leave Dart out, for hosts without Flutter
param([switch]$Check, [switch]$RustOnly)

$ErrorActionPreference = 'Stop'
$protocVersion = 'libprotoc 37.1'
$pluginVersion = '25.1.0'

$root = Split-Path $PSScriptRoot
$fresh = Join-Path ([IO.Path]::GetTempPath()) "vk-generate-$([guid]::NewGuid())"
$targets = [ordered]@{ rust = Join-Path $root 'crates/wire/src/generated' }

function Assert-Exit([string]$what) {
    if ($LASTEXITCODE) { throw "$what failed with exit code $LASTEXITCODE." }
}

$protoc = $env:PROTOC ? $env:PROTOC : 'protoc'
if (-not (Get-Command $protoc -ErrorAction Ignore)) { throw "protoc not found. Put $protocVersion on PATH or set PROTOC." }
$found = & $protoc --version
if ($found -ne $protocVersion) { throw "Expected $protocVersion, found $found." }

if (-not $RustOnly) {
    if (-not (Get-Command dart -ErrorAction Ignore)) { throw 'dart not found. Install Flutter, or pass -RustOnly to skip the Dart types.' }
    $packages = & dart pub global list
    Assert-Exit 'dart pub global list'
    if ($packages -notcontains "protoc_plugin $pluginVersion") {
        throw "protoc_plugin $pluginVersion is not active. Run: dart pub global activate protoc_plugin $pluginVersion"
    }
    if (-not (Get-Command protoc-gen-dart -ErrorAction Ignore)) { throw 'protoc-gen-dart not found. Add the pub cache bin folder to PATH.' }
    $targets.dart = Join-Path $root 'app/lib/engine/generated'
}

New-Item -ItemType Directory "$fresh/rust" | Out-Null
# rustup reads rust-toolchain.toml from the current folder, not from the manifest path.
Push-Location $root
try { & cargo run --locked --quiet -p vk-wiregen -- "$root/contract" "$fresh/rust" } finally { Pop-Location }
Assert-Exit 'Rust generation'
if (-not $RustOnly) {
    New-Item -ItemType Directory "$fresh/dart" | Out-Null
    & $protoc "--proto_path=$(Join-Path $root 'contract')" "--dart_out=$fresh/dart" v1.proto
    Assert-Exit 'Dart generation'
}

function Get-Hashes([string]$folder) {
    $hashes = @{}
    if (Test-Path $folder) {
        Get-ChildItem $folder -File | ForEach-Object { $hashes[$_.Name] = (Get-FileHash $_.FullName).Hash }
    }
    $hashes
}

$stale = foreach ($name in $targets.Keys) {
    if (-not $Check) {
        New-Item -ItemType Directory -Force $targets[$name] | Out-Null
        Copy-Item "$fresh/$name/*" $targets[$name]
    }
    $want = Get-Hashes "$fresh/$name"
    if (-not $want.Count) { throw "The $name generator wrote no files." }
    $have = Get-Hashes $targets[$name]
    @($want.Keys) + @($have.Keys) | Sort-Object -Unique | Where-Object { $want[$_] -ne $have[$_] } |
        ForEach-Object { Join-Path $targets[$name] $_ }
}

if ($stale) {
    $stale | ForEach-Object { Write-Host "STALE $_" }
    $fix = $Check ? 'Run tools/generate.ps1.' : 'Delete the files above, the generator no longer writes them.'
    throw "Generated files do not match contract/v1.proto. $fix Fresh output is in $fresh"
}
Write-Host "Generated types match contract/v1.proto ($($targets.Keys -join ', '))."
