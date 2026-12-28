# Prepares a release: sets the version, updates CHANGELOG.md, commits and tags. It pushes nothing.
#   pwsh -File tools/bump.ps1 3.0.0-beta.2
param([Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+(-[a-z]+\.\d+)?$')][string]$Version)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Split-Path $PSScriptRoot)
if (git status --porcelain) { throw 'Commit or stash your changes first.' }
if (git tag --list "v$Version") { throw "v$Version exists already." }

$old = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
if ($old -ne $Version) {
    foreach ($file in 'Cargo.toml', 'app/pubspec.yaml') {
        $text = [IO.File]::ReadAllText("$PWD/$file")
        $text = [regex]::new('(?m)^(version(?: = "|: ))' + [regex]::Escape($old)).Replace($text, "`${1}$Version", 1)
        [IO.File]::WriteAllText("$PWD/$file", $text)
    }
    cargo update --workspace --offline
}
npx --yes git-cliff@2.14.2 --tag "v$Version" --output CHANGELOG.md
git add Cargo.toml Cargo.lock app/pubspec.yaml CHANGELOG.md
git commit --quiet -m "release: version $Version"
git tag "v$Version"
Write-Host "Ready. Publish it with: git push origin main v$Version"
