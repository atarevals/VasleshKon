# W14: restarting a stand-in Discord, in a disposable VM.
# Start it only through tests\vm\run.ps1. The payload holds profiles.exe, the test binary of
# crates/windows/tests/profiles.rs (cargo test -p vk-windows --test profiles --no-run).
$ErrorActionPreference = 'Stop'
$tests = 'C:\vm\payload\profiles.exe'
if (-not (Test-Path $tests)) {
    [Console]::Error.WriteLine('This script starts and stops programs. It runs only inside Windows Sandbox.')
    exit 3
}

$root = 'C:\vk\profile'
$app = "$root\local\Discord\app-1"
$menu = "$root\roaming\Microsoft\Windows\Start Menu\Programs\Discord Inc"
New-Item -ItemType Directory -Force $app, "$root\local\DiscordPTB", $menu | Out-Null
# Any program that keeps running will do.
Copy-Item "$env:SystemRoot\System32\PING.EXE" "$app\Discord.exe"

# Each shortcut leaves a marker, so the check sees which ones were opened.
$shell = New-Object -ComObject WScript.Shell
foreach ($entry in @{ 'Discord' = 'Discord'; 'Discord PTB' = 'PTB' }.GetEnumerator()) {
    $link = $shell.CreateShortcut("$menu\$($entry.Key).lnk")
    $link.TargetPath = "$env:SystemRoot\System32\cmd.exe"
    $link.Arguments = "/c echo opened> $root\reopened-$($entry.Value).txt"
    $link.Save()
}

$output = & $tests --ignored --exact vm_restart_reopens_only_what_was_running 2>&1 | Out-String
$ok = $LASTEXITCODE -eq 0 -and $output -match '1 passed'
Write-Output "$(if ($ok) { 'PASS' } else { 'FAIL' }) a running Discord is reopened, an idle channel is left, and with none running the stable one opens"
Write-Output $output
ConvertTo-Json @(@{ check = 'restart'; ok = $ok; detail = $output }) | Set-Content 'C:\vm\out\profiles.json' -Encoding UTF8
exit $(if ($ok) { 0 } else { 1 })
