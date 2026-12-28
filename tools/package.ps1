# Builds the Windows x64 release and writes a ZIP plus a SHA-256 manifest.
#   pwsh -File tools/package.ps1 -Target windows-x64
#   -Output    new or empty folder outside the repository that receives everything the build writes
#   -WinDivertRoot  optional path to the extracted WinDivert-2.2.2-A release for voice-qos
#   -Installers  also write Setup.exe and the MSIX (see installers.ps1)
#   Programs are signed when VK_SIGN_PFX is set (see sign.ps1).
#   -SelfTest  check staging, manifest and architecture rules on a synthetic bundle; builds nothing
param(
    [ValidateSet('windows-x64')][string]$Target = 'windows-x64',
    [string]$Output,
    [string]$WinDivertRoot,
    [switch]$SelfTest,
    [switch]$Installers
)

$ErrorActionPreference = 'Stop'
$flutterVersion = '3.50.4'
$runtimeFiles = 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll'
$programs = 'VasleshKon-service.exe', 'vasleshkon-cli.exe'
$root = Split-Path $PSScriptRoot
# The development PC keeps everything disposable in this folder. Elsewhere any folder will do.
$workspace = 'E:\AI\'
if (-not $Output) {
    $base = (Test-Path $workspace) ? "${workspace}Workspace" : [IO.Path]::GetTempPath()
    $Output = Join-Path $base 'vk-package' (Get-Date -Format 'yyyyMMdd-HHmmss-fff')
}

function Assert-Exit([string]$what) {
    if ($LASTEXITCODE) { throw "$what failed with exit code $LASTEXITCODE." }
}

# The COFF machine type of a PE image, or 0 when the file is not one.
function Get-Machine([string]$file) {
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($file))
    try {
        $stream = $reader.BaseStream
        if ($stream.Length -lt 0x40 -or $reader.ReadUInt16() -ne 0x5A4D) { return 0 }
        $stream.Position = 0x3C
        $header = $reader.ReadUInt32()
        if ($header + 6 -gt $stream.Length) { return 0 }
        $stream.Position = $header
        if ($reader.ReadUInt32() -ne 0x4550) { return 0 }
        $reader.ReadUInt16()
    } finally { $reader.Dispose() }
}

function Get-HashLines([string]$folder) {
    Get-ChildItem $folder -Recurse -File -Force | ForEach-Object {
        $path = [IO.Path]::GetRelativePath($folder, $_.FullName).Replace('\', '/')
        "$((Get-FileHash $_.FullName).Hash.ToLower())  $path"
    }
}

# Folders of the build machine. No shipped program may name one.
$private = @($root, $Output, $env:USERPROFILE, $env:CARGO_HOME, $env:RUSTUP_HOME, $env:PUB_CACHE) | Where-Object { $_ }

function Find-PrivatePath([string]$file) {
    $bytes = [IO.File]::ReadAllBytes($file)
    foreach ($text in [Text.Encoding]::Latin1.GetString($bytes), [Text.Encoding]::Unicode.GetString($bytes)) {
        foreach ($path in $private) {
            foreach ($form in $path, $path.Replace('\', '/'), $path.Replace('\', '\\')) {
                if ($text.Contains($form, [StringComparison]::OrdinalIgnoreCase)) { return $path }
            }
        }
    }
}

function New-Package([string]$bundle, [string]$rust, [string]$runtime, [string]$folder, [string]$name) {
    $stage = Join-Path $folder 'stage'
    $app = (New-Item -ItemType Directory (Join-Path $stage 'VasleshKon')).FullName
    Copy-Item "$bundle/*" $app -Recurse
    Copy-Item "$root/LICENSE", "$root/THIRD-PARTY-NOTICES.txt", "$PSScriptRoot/VasleshKon.bat" $app
    # Pictures and docs stay on GitHub.
    $readme = [IO.File]::ReadAllText("$root/README.md") -replace 'src="docs/', 'src="https://raw.githubusercontent.com/atarevals/VasleshKon/main/docs/'
    [IO.File]::WriteAllText("$app/README.md", ($readme -replace '(href="|\]\()docs/', '$1https://github.com/atarevals/VasleshKon/blob/main/docs/'))
    foreach ($file in $runtimeFiles) {
        if (Test-Path "$runtime/$file") { Copy-Item "$runtime/$file" $app }
    }
    foreach ($file in $programs) {
        if (Test-Path "$rust/$file") { Copy-Item "$rust/$file" "$app/$file" }
    }

    $required = @('vasleshkon.exe', 'flutter_windows.dll', 'vk_client.dll', 'data/app.so',
        'data/icudtl.dat', 'data/flutter_assets') + $runtimeFiles + $programs
    $wrong = @(
        $required | Where-Object { -not (Test-Path "$app/$_") } | ForEach-Object { "$_ is missing" }
        Get-ChildItem $app -Recurse -File -Force |
            Where-Object { $_.Extension -in '.exe', '.dll' -and (Get-Machine $_.FullName) -ne 0x8664 } |
            ForEach-Object { "$([IO.Path]::GetRelativePath($app, $_.FullName)) is not an x64 image" }
        foreach ($file in Get-ChildItem $app -Recurse -File -Force) {
            $path = Find-PrivatePath $file.FullName
            if ($path) { "$([IO.Path]::GetRelativePath($app, $file.FullName)) names the build folder $path" }
        }
    )
    if ($wrong) { throw "The bundle cannot ship: $($wrong -join '; ')." }

    # Before the manifest: a signature changes the file.
    if ($env:VK_SIGN_PFX) {
        $programs = Get-ChildItem $app -Recurse -File -Include *.exe, *.dll
        & "$PSScriptRoot/sign.ps1" ($programs | Where-Object { (Get-AuthenticodeSignature $_).Status -eq 'NotSigned' })
    }

    # Makes the app clean up after itself. installers.ps1 leaves it out.
    [IO.File]::WriteAllText("$app/portable.txt", "This is the portable VasleshKon. Disconnecting or closing the app undoes its Windows changes.`n")

    if ($WinDivertRoot) {
        $voice = New-Item -ItemType Directory -Path "$app/voice"
        $expected = @{
            'WinDivert.dll' = 'C1E060EE19444A259B2162F8AF0F3FE8C4428A1C6F694DCE20DE194AC8D7D9A2'
            'WinDivert64.sys' = '8DA085332782708D8767BCACE5327A6EC7283C17CFB85E40B03CD2323A90DDC2'
        }
        foreach ($runtimeName in $expected.Keys) {
            Copy-Item -LiteralPath "$WinDivertRoot/x64/$runtimeName" -Destination $voice.FullName
            if ((Get-FileHash -LiteralPath "$app/voice/$runtimeName").Hash -ne $expected[$runtimeName]) {
                throw "Unexpected WinDivert runtime file $runtimeName"
            }
        }
        Copy-Item -LiteralPath "$WinDivertRoot/LICENSE" -Destination "$app/voice/WinDivert-LICENSE.txt"
    }

    # For the setup, which copies these files and has to notice an incomplete extraction.
    [IO.File]::WriteAllText("$app/MANIFEST.sha256", (@(Get-HashLines $app) -join "`n") + "`n")

    $zip = Join-Path $folder "$name.zip"
    [IO.Compression.ZipFile]::CreateFromDirectory($stage, $zip)
    # sha256sum format: extract the ZIP beside the manifest to check every line.
    $lines = @(Get-HashLines $stage) + "$((Get-FileHash $zip).Hash.ToLower())  $name.zip"
    [IO.File]::WriteAllText((Join-Path $folder "$name.sha256"), ($lines -join "`n") + "`n")
}

function New-FakeImage([string]$file, [uint16]$machine = 0x8664) {
    $bytes = [byte[]]::new(0x48)
    $bytes[0] = 0x4D; $bytes[1] = 0x5A; $bytes[0x3C] = 0x40; $bytes[0x40] = 0x50; $bytes[0x41] = 0x45
    [BitConverter]::GetBytes($machine).CopyTo($bytes, 0x44)
    [IO.File]::WriteAllBytes($file, $bytes)
}

function Test-Package([string]$work) {
    # Builds a complete synthetic bundle, applies one change and packages it.
    function Invoke-Case([string]$case, [string]$leaveOut, [scriptblock]$change) {
        $bundle = "$work/$case/bundle"
        $runtime = "$work/$case/runtime"
        $rust = "$work/$case/rust"
        New-Item -ItemType Directory "$bundle/data/flutter_assets", $runtime, $rust | Out-Null
        foreach ($file in 'vasleshkon.exe', 'flutter_windows.dll', 'vk_client.dll') {
            if ($file -ne $leaveOut) { New-FakeImage "$bundle/$file" }
        }
        foreach ($file in $runtimeFiles) {
            if ($file -ne $leaveOut) { New-FakeImage "$runtime/$file" }
        }
        foreach ($file in $programs) {
            if ($file -ne $leaveOut) { New-FakeImage "$rust/$file" }
        }
        Set-Content "$bundle/data/app.so", "$bundle/data/icudtl.dat", "$bundle/data/flutter_assets/a" $case
        if ($change) { & $change }
        New-Package $bundle $rust $runtime "$work/$case" 'test'
    }

    function Assert-Refused([string]$case, [string]$expected, [string]$leaveOut, [scriptblock]$change) {
        try { Invoke-Case $case $leaveOut $change } catch {
            if (-not "$_".Contains($expected)) { throw "${case}: unexpected error: $_" }
            if (Test-Path "$work/$case/test.zip") { throw "${case}: a ZIP was written anyway." }
            return
        }
        throw "${case}: the bundle was accepted."
    }

    Invoke-Case 'good'
    $out = "$work/good/extracted"
    [IO.Compression.ZipFile]::ExtractToDirectory("$work/good/test.zip", $out)
    Copy-Item "$work/good/test.zip" $out
    $lines = Get-Content "$work/good/test.sha256"
    foreach ($line in $lines) {
        $hash, $path = $line -split '  ', 2
        if ((Get-FileHash "$out/$path").Hash -ne $hash) { throw "good: wrong hash for $path." }
    }
    if ($lines.Count -ne @(Get-ChildItem $out -Recurse -File).Count) { throw 'good: the manifest misses a file.' }
    foreach ($file in @('LICENSE', 'THIRD-PARTY-NOTICES.txt', 'README.md', 'VasleshKon.bat', 'portable.txt') + $runtimeFiles + $programs) {
        if (-not (Test-Path "$out/VasleshKon/$file")) { throw "good: $file was not shipped." }
    }
    $listed = @(Get-Content "$out/VasleshKon/MANIFEST.sha256")
    $actual = @(Get-HashLines "$out/VasleshKon" | Where-Object { $_ -notlike '*  MANIFEST.sha256' })
    if (Compare-Object $listed $actual) { throw 'good: the inner manifest does not match.' }

    Assert-Refused 'x86' 'data\plugin.dll is not an x64 image' '' { New-FakeImage "$bundle/data/plugin.dll" 0x014C }
    Assert-Refused 'arm64' 'vasleshkon.exe is not an x64 image' '' { New-FakeImage "$bundle/vasleshkon.exe" 0xAA64 }
    Assert-Refused 'text' 'vk_client.dll is not an x64 image' '' { Set-Content "$bundle/vk_client.dll" ('MZ' * 64) }
    Assert-Refused 'noclient' 'vk_client.dll is missing' 'vk_client.dll'
    Assert-Refused 'private' 'app.so names the build folder' '' { Set-Content "$bundle/data/app.so" "at $root\crates\x.rs" }
    Assert-Refused 'noservice' 'VasleshKon-service.exe is missing' 'VasleshKon-service.exe'
    Assert-Refused 'noruntime' 'vcruntime140_1.dll is missing' 'vcruntime140_1.dll'
    Write-Host "Self-test passed (work files in $work)."
}

# Nothing is created until every check below has passed.
$missing = [Collections.Generic.List[string]]::new()

$Output = [IO.Path]::GetFullPath($Output, (Get-Location).ProviderPath)
if ((Test-Path $workspace) -and -not $Output.StartsWith($workspace, [StringComparison]::OrdinalIgnoreCase)) {
    $missing.Add("An -Output folder under $workspace, not $Output")
} elseif ("$Output\".StartsWith("$root\", [StringComparison]::OrdinalIgnoreCase)) {
    $missing.Add("An -Output folder outside the repository, not $Output")
} elseif ((Test-Path $Output) -and (Get-ChildItem $Output -Force)) {
    $missing.Add("An empty -Output folder, $Output has files")
}

if ($SelfTest) {
    if ($missing) { throw $missing[0] }
    New-Item -ItemType Directory -Force $Output | Out-Null
    Test-Package $Output
    exit 0
}

$channel = (Select-String -Path "$root/rust-toolchain.toml" -Pattern '^channel = "(.+)"').Matches[0].Groups[1].Value
$toolchain = "$channel-x86_64-pc-windows-msvc"
if (-not (Get-Command rustup -ErrorAction Ignore)) {
    $missing.Add("rustup with the $toolchain toolchain")
} elseif (-not ((& rustup toolchain list) -match "^$([regex]::Escape($toolchain))( |$)")) {
    $missing.Add("Rust $toolchain (rustup toolchain install $toolchain --profile minimal)")
}

# Ask Visual Studio, not PATH: Git ships an unrelated link.exe.
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = if (Test-Path $vswhere) {
    & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
}
$linker = $runtime = $null
if ($vs) {
    $tools = "$(Get-Content "$vs\VC\Auxiliary\Build\Microsoft.VCToolsVersion.default.txt" -ErrorAction Ignore)".Trim()
    $redist = "$(Get-Content "$vs\VC\Auxiliary\Build\Microsoft.VCRedistVersion.default.txt" -ErrorAction Ignore)".Trim()
    $linker = Get-Item "$vs\VC\Tools\MSVC\$tools\bin\Hostx64\x64\link.exe" -ErrorAction Ignore
    $runtime = Get-Item "$vs\VC\Redist\MSVC\$redist\x64\Microsoft.VC*.CRT" -ErrorAction Ignore | Select-Object -First 1
} else {
    $missing.Add("Visual Studio Build Tools with 'Desktop development with C++'")
}
if (-not $linker) { $missing.Add('MSVC link.exe for x64') }
if (-not $runtime -or ($runtimeFiles | Where-Object { -not (Test-Path "$runtime\$_") })) {
    $missing.Add("VC runtime redistributables ($($runtimeFiles -join ', '))")
}

if (-not (Get-Command flutter -ErrorAction Ignore)) {
    $missing.Add("Flutter $flutterVersion on PATH")
} else {
    [Console]::OutputEncoding = [Text.Encoding]::UTF8
    $found = (& flutter --version --machine | ConvertFrom-Json).frameworkVersion
    if ($found -ne $flutterVersion) { $missing.Add("Flutter $flutterVersion, found $found") }
    # Read it all first: flutter crashes when the pipe closes early.
    $doctor = & flutter doctor
    $check = "$($doctor -match '\] Visual Studio - ')"
    if ($check -notmatch '^\[(√|✓)\]') {
        $missing.Add("A passing Visual Studio check in 'flutter doctor', got: $($check ? $check : 'no result')")
    }
}

if ($missing.Count) {
    Write-Host "Cannot package $Target. Missing:"
    $missing | ForEach-Object { Write-Host "  - $_" }
    exit 1
}

$version = (Select-String -Path "$root/Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
New-Item -ItemType Directory -Force "$Output\temp" | Out-Null
$env:TEMP = $env:TMP = "$Output\temp"
$env:CARGO_TARGET_DIR = "$Output\cargo"
$env:RUSTUP_TOOLCHAIN = $toolchain
$cargoHome = $env:CARGO_HOME ? $env:CARGO_HOME : "$env:USERPROFILE\.cargo"
if (-not $env:PUB_CACHE) { $env:PUB_CACHE = "$Output\pub" }

Push-Location $root
# Added to the flags in .cargo/config.toml. RUSTFLAGS would replace them.
$flags = @("--remap-path-prefix=$root=vasleshkon", "--remap-path-prefix=$cargoHome=cargo", '-Clink-arg=/PDBALTPATH:%_PDB%') |
    ForEach-Object { "'$_'" }
try { & cargo build --config "target.x86_64-pc-windows-msvc.rustflags=[$($flags -join ', ')]" --locked --release --target x86_64-pc-windows-msvc -p vk-client -p vk-windows --lib --bins } finally { Pop-Location }
Assert-Exit 'Rust build'
$rust = "$Output\cargo\x86_64-pc-windows-msvc\release"
$env:VK_CLIENT_DLL = "$rust\vk_client.dll"

# Flutter writes its build beside the sources, so it builds a copy outside the repository.
& robocopy "$root\app" "$Output\app" /E /NFL /NDL /NJH /NJS /NP /XD "$root\app\build" "$root\app\.dart_tool" "$root\app\windows\flutter\ephemeral"
if ($LASTEXITCODE -ge 8) { throw "Copying the app failed with robocopy code $LASTEXITCODE." }
Push-Location "$Output\app"
try {
    & flutter pub get --enforce-lockfile
    Assert-Exit 'flutter pub get'
    & flutter build windows --release --no-pub
    Assert-Exit 'Flutter build'
} finally { Pop-Location }

$name = "VasleshKon-$version-$Target"
New-Package "$Output\app\build\windows\x64\runner\Release" $rust $runtime $Output $name
Write-Host "Wrote $Output\$name.zip and $name.sha256."
if ($Installers) { & "$PSScriptRoot/installers.ps1" -App "$Output\stage\VasleshKon" -Output $Output -Version $version }
