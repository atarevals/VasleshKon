# Installs, upgrades and removes with the real ZIP, the way a user does.
# Start it only through run.ps1. The payload holds package.zip, original\ (a copy of VasleshKon-Source), common.ps1
# and an empty package\ folder. The exit code is the number of failed checks.
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -or -not (Test-Path 'C:\vm\payload\package.zip')) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 125
}
. 'C:\vm\payload\common.ps1'
$app = "$dir\App"
$download = "$work\My Downloads"
$script:failed = 0
function Add-Check([string]$what, [bool]$ok, $detail) {
    Write-Output "$(if ($ok) { 'PASS' } else { 'FAIL' }) $what"
    if (-not $ok) { $script:failed++; Write-Output "     $detail" }
}
function Invoke-Batch([string]$folder, [string]$arguments) { Invoke-Program "$env:SystemRoot\System32\cmd.exe" "/d /c `"`"$folder\VasleshKon.bat`" $arguments`" <nul" }
function Expand-Download { Expand-Archive 'C:\vm\payload\package.zip' $download; "$download\VasleshKon" }
function Get-Problems([string]$folder) {
    $wanted = @{}
    [IO.File]::ReadAllLines("$folder\MANIFEST.sha256") | Where-Object { $_ } | ForEach-Object { $hash, $path = $_ -split '  ', 2; $wanted[$path] = $hash }
    $found = @{}
    Get-ChildItem $folder -Recurse -File -Force | ForEach-Object { $found[$_.FullName.Substring($folder.Length + 1).Replace('\', '/')] = (Get-FileHash $_.FullName).Hash }
    $found.Remove('MANIFEST.sha256')
    @($wanted.Keys | Where-Object { $found[$_] -ne $wanted[$_] } | ForEach-Object { "missing or wrong: $_" }) + @($found.Keys | Where-Object { -not $wanted.ContainsKey($_) } | ForEach-Object { "extra: $_" })
}
function Get-Status([string]$folder) { $r = Invoke-Batch $folder 'statusjson'; try { $r.text | ConvertFrom-Json } catch { [pscustomobject]@{ unreadable = $r.text } } }
function Test-Working($status) { $status.proxy -and $status.task -and $status.hosts -and -not $status.taskproblem }
function Get-Rest { @(Get-ChildItem $dir -Recurse -Force -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName.Substring($dir.Length + 1) }) }

[IO.File]::AppendAllText($hosts, "`r`n10.7.7.7 nas.example # mine`r`n", $latin1)
$hostsBefore = [IO.File]::ReadAllBytes($hosts)
$same = { [Convert]::ToBase64String([IO.File]::ReadAllBytes($hosts)) -eq [Convert]::ToBase64String($hostsBefore) }

# A first install
$from = Expand-Download
$problems = @(Get-Problems $from)
Add-Check 'the extracted ZIP matches its own list' (-not $problems.Count) ($problems -join '; ')
$clock = [Diagnostics.Stopwatch]::StartNew()
$r = Invoke-Batch $from 'install -NoPrompt'
Write-Output "install took $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s"
$status = Get-Status $from
Add-Check 'install from the ZIP works' ($r.code -eq 0 -and (Test-Working $status)) "$($r.code) $($r.text) $(Get-Text $status)"
$problems = @(Get-Problems $app)
Add-Check 'App is the complete package' (-not $problems.Count) ($problems -join '; ')
$tray = Get-OurTasks | Where-Object TaskName -eq 'VasleshKon Tray'
Add-Check 'the tray task exists and runs' ([string]$tray.State -eq 'Running') "state $($tray.State)"
Remove-Item $download -Recurse -Force
$r = Invoke-Batch $dir 'status'
Add-Check 'everything works after the download was deleted' ($r.code -eq 0 -and (Test-Working (Get-Status $dir))) "$($r.code) $($r.text)"
$r = Invoke-Batch $dir 'stop'
$stopped = Get-Status $dir
$s = Invoke-Batch $dir 'start'
Add-Check 'stop and start work from the installed copy' ($r.code -eq 0 -and -not $stopped.proxy -and $s.code -eq 0 -and (Test-Working (Get-Status $dir))) "$($r.code) $($r.text) / $($s.code) $($s.text)"
$window = Start-Process "$app\vasleshkon.exe" -PassThru
Start-Sleep 15
$window.Refresh()
Add-Check 'the window opens and stays open' (-not $window.HasExited -and $window.MainWindowHandle -ne 0) "exited $($window.HasExited), code $(if ($window.HasExited) { $window.ExitCode }), handle $($window.MainWindowHandle)"
if (-not $window.HasExited) { Stop-Process -Id $window.Id -Force }
$r = Invoke-Batch $dir 'uninstall -NoPrompt'
Start-Sleep 2
Add-Check 'uninstall from the installed copy works' ($r.code -eq 0 -and -not (Get-Host) -and -not @(Get-OurTasks).Count -and -not @(Get-OurRules).Count) "$($r.code) $($r.text)"
Add-Check 'the hosts file is back, byte for byte' (& $same) ''
Write-Output "left after the first uninstall: $((Get-Rest) -join ', ')"

# An upgrade from 2.7.0 with settings of its own
if (Test-Path $dir) { Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue }
$r = Invoke-Program $ps "-NoProfile -ExecutionPolicy Bypass -File $work\original\VasleshKon.ps1 -Action install -NoPrompt -NoAppRestart -Tray on -Services Discord,Wattpad -Dns quad9 -Mode split2 -LogLevel problems"
if ($r.code) { throw "2.7.0 was not installed: $($r.code) $($r.text)" }
$config = [IO.File]::ReadAllText("$dir\service.conf")
$log = Get-LogText
[IO.File]::WriteAllText("$dir\Data\VasleshKon-strategy.txt", 'v2:split2')
$from = Expand-Download
$r = Invoke-Batch $from 'install -NoPrompt'
$status = Get-Status $dir
Add-Check 'the upgrade from 2.7.0 works' ($r.code -eq 0 -and (Test-Working $status)) "$($r.code) $($r.text) $(Get-Text $status)"
$now = [IO.File]::ReadAllText("$dir\service.conf")
# The original's command takes the method from its argument each time, and automatic without one.
$expected = $config -replace 'mode=split2', 'mode=auto'
Add-Check 'the settings of 2.7.0 are kept, with the method as its own command treats it' ($now.Trim() -ceq $expected.Trim()) "was $(Get-Text $config) is $(Get-Text $now)"
Add-Check 'the log and the saved method are kept' ((Get-LogText).StartsWith($log) -and [IO.File]::ReadAllText("$dir\Data\VasleshKon-strategy.txt") -eq 'v2:split2') ''
$old = @('VasleshKon.ps1', 'VasleshKon-gui.ps1', 'VasleshKon-proxy.ps1', 'VasleshKon-proxy.cs', 'VasleshKon-service.cs', 'VasleshKon-service-install.ps1', 'VasleshKon.ico' | Where-Object { Test-Path "$dir\$_" })
$problems = @(Get-Problems $app)
Add-Check 'the old scripts are gone and App is complete' (-not $old.Count -and -not $problems.Count) "$($old -join ', ') $($problems -join '; ')"
$service = Get-Host
Add-Check 'the new program runs as LocalService' ($service.State -eq 'Running' -and $service.StartName -match 'LocalService' -and (Get-FileHash "$dir\VasleshKon-service.exe").Hash -eq (Get-FileHash "$from\VasleshKon-service.exe").Hash) "$($service.State) $($service.StartName)"
$r = Invoke-Batch $dir 'uninstall -NoPrompt'
Start-Sleep 2
Add-Check 'uninstall after the upgrade works' ($r.code -eq 0 -and -not (Get-Host) -and -not @(Get-OurTasks).Count -and -not @(Get-OurRules).Count) "$($r.code) $($r.text)"
Add-Check 'the hosts file is back, byte for byte, after the upgrade too' (& $same) ''
Write-Output "left after the second uninstall: $((Get-Rest) -join ', ')"
exit $script:failed
