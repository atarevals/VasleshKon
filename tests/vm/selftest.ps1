# Check the harness itself: exit code, read-only payload, no network, timeout, refusal to reuse a results folder.
param([string]$Work = "E:\AI\Claude\Temp\vk-vm\selftest-$([guid]::NewGuid().ToString('N'))")
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Path "$Work\payload" | Out-Null
Set-Content "$Work\payload\hello.txt" 'hello'
Set-Content "$Work\exit7.ps1" @'
if ((Get-Content C:\vm\payload\hello.txt) -ne 'hello') { exit 20 }
try { Set-Content C:\vm\payload\hello.txt 'changed' -ErrorAction Stop; exit 21 } catch { }
if (@(Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object Status -eq 'Up').Count) { exit 22 }
Write-Output 'ran'
exit 7
'@
Set-Content "$Work\hang.ps1" 'Start-Sleep 3600'

$ps = (Get-Process -Id $PID).Path
$failed = 0
function Test-Run([string]$name, [int]$want, [string[]]$runArgs) {
    & $ps -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\run.ps1" @runArgs
    $ok = $LASTEXITCODE -eq $want
    if (-not $ok) { $script:failed++ }
    Write-Host ("{0} {1}: exit {2}, expected {3}" -f $(if ($ok) { 'PASS' } else { 'FAIL' }), $name, $LASTEXITCODE, $want)
}
Test-Run 'exit code' 7 @('-Script', "$Work\exit7.ps1", '-Payload', "$Work\payload", '-Results', "$Work\exit7", '-TimeoutSeconds', '300')
Test-Run 'timeout' 124 @('-Script', "$Work\hang.ps1", '-Results', "$Work\hang", '-TimeoutSeconds', '60')
Test-Run 'used results folder' 125 @('-Script', "$Work\exit7.ps1", '-Results', "$Work\exit7")
if ((Get-Content "$Work\payload\hello.txt") -ne 'hello') { Write-Host 'FAIL payload changed on the host'; $failed++ }
# Two callers at once must queue, and the VM of a killed run must be stopped by the next one.
$both = 1, 2 | ForEach-Object {
    Start-Process $ps -PassThru -NoNewWindow -ArgumentList '-NoProfile', '-File', "$PSScriptRoot\run.ps1", '-Script', "$Work\exit7.ps1", '-Payload', "$Work\payload", '-Results', "$Work\parallel$_"
}
$both | ForEach-Object { $null = $_.Handle; $_.WaitForExit(); if ($_.ExitCode -ne 7) { Write-Host "FAIL parallel run: exit $($_.ExitCode)"; $failed++ } }
$victim = Start-Process $ps -PassThru -NoNewWindow -RedirectStandardOutput "$Work\killed.txt" -ArgumentList '-NoProfile', '-File', "$PSScriptRoot\run.ps1", '-Script', "$Work\hang.ps1", '-Results', "$Work\killed"
$victimId = ''
for ($i = 0; $i -lt 600 -and -not $victim.HasExited; $i++) {
    # Follow the victim's own VM. Another run may hold the sandbox while the victim queues.
    $victimId = [regex]::Match("$(Get-Content "$Work\killed.txt" -Raw)", 'sandbox ([0-9a-f-]{36})').Groups[1].Value
    if ($victimId -and "$(wsb list --raw)" -match $victimId) { break }
    Start-Sleep 1
}
if ($victim.HasExited -or $i -ge 600) { Write-Host 'FAIL the run to kill never started its sandbox'; $failed++ }
$victim.Kill()   # Our own harness process, not the VM.
$victim.WaitForExit()
if ("$(wsb list --raw)" -notmatch $victimId) { Write-Host 'FAIL the killed run left no sandbox, so recovery was not tested'; $failed++ }
Test-Run 'after a killed run' 7 @('-Script', "$Work\exit7.ps1", '-Payload', "$Work\payload", '-Results', "$Work\after")
if ("$(wsb list --raw)" -match $victimId) { Write-Host 'FAIL the killed sandbox is still running'; $failed++ }
exit $failed
