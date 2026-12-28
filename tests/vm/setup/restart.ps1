# The setup cases that need a restart of Windows or the user's DNS settings.
# Start it only through run.ps1, with the payload of check.ps1. The sandbox runs it again after each restart.
# The exit code is the number of failed checks.
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -or -not (Test-Path 'C:\vm\payload\package\setup-test.exe')) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 125
}
. 'C:\vm\payload\common.ps1'
$app = "$dir\App"
$log = "$out\checks.txt"
function Add-Check([string]$what, [bool]$ok, $detail) { [IO.File]::AppendAllText($log, "$(if ($ok) { 'PASS' } else { 'FAIL' }) $what$(if (-not $ok) { " | $detail" })`n") }
function Restart-Windows([string]$next) {
    Set-Content "$work\next.txt" $next
    & shutdown.exe /r /t 0
    Start-Sleep 600
    exit 125
}
# Every file of the package with the right content, and nothing beside them.
function Get-AppProblems {
    $wanted = @{ 'MANIFEST.sha256' = (Get-FileHash "$work\package\MANIFEST.sha256").Hash }
    Get-Content "$work\package\MANIFEST.sha256" | ForEach-Object { $hash, $path = $_ -split '  ', 2; $wanted[$path] = $hash }
    $found = @{}
    Get-ChildItem $app -Recurse -File -Force -ErrorAction SilentlyContinue | ForEach-Object { $found[$_.FullName.Substring($app.Length + 1).Replace('\', '/')] = (Get-FileHash $_.FullName).Hash }
    @($wanted.Keys | Where-Object { $found[$_] -ne $wanted[$_] } | ForEach-Object { "missing or wrong: $_" }) + @($found.Keys | Where-Object { -not $wanted.ContainsKey($_) } | ForEach-Object { "extra: $_" })
}
function Install-Original {
    $r = Invoke-Program $ps "-NoProfile -ExecutionPolicy Bypass -File $work\original\VasleshKon.ps1 -Action install -NoPrompt -NoAppRestart -Tray on"
    if ($r.code) { throw "the original was not installed: $($r.code) $($r.text)" }
}
$phase = if (Test-Path "$work\next.txt") { (Get-Content "$work\next.txt" -Raw).Trim() } else { 'first' }

if ($phase -eq 'first') {
    # Discord's own files belong to the user, although the setup runs elevated.
    $settings = "$env:APPDATA\discord\settings.json"
    $launcher = "$env:LOCALAPPDATA\Discord\launcher_settings.toml"
    $me = [Security.Principal.WindowsIdentity]::GetCurrent().User
    New-Item -ItemType Directory (Split-Path $settings), (Split-Path $launcher) | Out-Null
    [IO.File]::WriteAllText($settings, '{"BACKGROUND_COLOR":"#202225","IS_MAXIMIZED":true}')
    $acl = Get-Acl $settings; $acl.SetOwner($me); Set-Acl $settings $acl
    # The best that this Windows can do for the user: a task with a limited token. If its file belongs to
    # Administrators too, there is no limited token here, and the owner cannot tell who wrote a file.
    Register-ScheduledTask -TaskName 'limited-control' -Action (New-ScheduledTaskAction -Execute 'cmd.exe' -Argument "/c echo x> $work\control.txt") `
        -Principal (New-ScheduledTaskPrincipal -UserId ([Security.Principal.WindowsIdentity]::GetCurrent().Name) -LogonType Interactive -RunLevel Limited) | Out-Null
    Start-ScheduledTask 'limited-control'
    for ($i = 0; $i -lt 50 -and -not (Test-Path "$work\control.txt"); $i++) { Start-Sleep -Milliseconds 200 }
    Unregister-ScheduledTask 'limited-control' -Confirm:$false
    $owner = { param($path) (Get-Acl $path).GetOwner([Security.Principal.SecurityIdentifier]).Value }
    $values = { $o = Get-Content $settings -Raw | ConvertFrom-Json; @($o.PSObject.Properties | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join ' ' }
    $before = & $values
    $r = Invoke-Setup "run install --installed `"$date`""
    $during = & $values
    Add-Check 'an install points Discord at the bridge' ($r.code -eq 0 -and $during -match 'NEW_UPDATE_ENDPOINT=http://127\.0\.0\.1:44380/' -and $during.Contains('BACKGROUND_COLOR=#202225')) "$($r.code) $during $($r.text)"
    $files = @($settings, $launcher | Where-Object { Test-Path $_ })
    $owners = @($files | ForEach-Object { "$_ $(& $owner $_)" }) -join '; '
    if ((& $owner "$work\control.txt") -eq $me.Value) {
        Add-Check 'the Discord files belong to the desktop user' (-not @($files | Where-Object { (& $owner $_) -ne $me.Value }).Count) $owners
    } else { [IO.File]::AppendAllText($log, "NOT PROVEN that Discord's files are written without elevation: this Windows has no limited token | $owners`n") }
    $r = Invoke-Setup "run remove --installed `"$date`""
    Add-Check 'removing gives Discord its earlier settings back' ($r.code -eq 0 -and (& $values) -eq $before -and -not (Test-Path $launcher)) "$($r.code) $(& $values), launcher file there: $(Test-Path $launcher)"
    Remove-Item (Split-Path $settings), (Split-Path $launcher) -Recurse -Force
    # 2.7.0 with Cloudflare chosen, upgraded and then removed. The file is the one its cfdns command writes.
    . 'C:\vm\payload\loopback.ps1'
    Add-LoopbackAdapter
    $adapter = Get-NetAdapter | Where-Object InterfaceDescription -match 'KM-TEST'
    $servers = { (Get-DnsClientServerAddress -InterfaceIndex $adapter.ifIndex -AddressFamily IPv4).ServerAddresses -join ',' }
    Install-Original
    [IO.File]::WriteAllText("$dir\my notes.txt", 'mine')
    [IO.File]::WriteAllText("$dir\VasleshKon-sysdns.json", (ConvertTo-Json -InputObject @{ ifIndex = $adapter.ifIndex; name = $adapter.Name; v4 = @('10.9.9.9', '10.9.9.8'); v6 = @() }))
    Set-DnsClientServerAddress -InterfaceIndex $adapter.ifIndex -ServerAddresses '1.1.1.1', '1.0.0.1'
    $r = Invoke-Setup "run install --installed `"$date`""
    Add-Check 'an upgrade leaves the Cloudflare choice alone' ($r.code -eq 0 -and (& $servers) -eq '1.1.1.1,1.0.0.1') "$($r.code) $(& $servers) $($r.text)"
    # The scripts of 2.7.0 are replaced by one batch file, and nothing of the user's is touched.
    $scripts = 'VasleshKon.ps1', 'VasleshKon-gui.ps1', 'VasleshKon-proxy.ps1', 'VasleshKon-proxy.cs', 'VasleshKon-service.cs', 'VasleshKon-service-install.ps1', 'VasleshKon.ico'
    $stay = @($scripts | Where-Object { Test-Path "$dir\$_" })
    Add-Check 'an upgrade removes the old scripts' (-not $stay.Count) ($stay -join ', ')
    $same = (Test-Path "$dir\VasleshKon.bat") -and (Test-Path "$app\VasleshKon.bat") -and (Get-FileHash "$dir\VasleshKon.bat").Hash -eq (Get-FileHash "$app\VasleshKon.bat").Hash
    Add-Check 'VasleshKon.bat is the new one' ($same -and (Get-FileHash "$dir\VasleshKon.bat").Hash -ne (Get-FileHash "$work\original\VasleshKon.bat").Hash) "same as in App: $same"
    $r = Invoke-Program "$env:SystemRoot\System32\cmd.exe" "/d /c `"`"$dir\VasleshKon.bat`" status`" <nul"
    # The original's status has a line for each setting too, so the running program has to be the new one as well.
    Add-Check 'VasleshKon.bat status answers from the new program' ($r.code -eq 0 -and $r.text -and -not $stay.Count) "$($r.code) $($r.text)"
    Add-Check 'a file of the user stays' (Test-Path "$dir\my notes.txt") ''
    $r = Invoke-Setup "run remove --installed `"$date`""
    Add-Check 'removing brings back the DNS servers from before 2.7.0 changed them' ($r.code -eq 0 -and (& $servers) -eq '10.9.9.9,10.9.9.8') "$($r.code) $(& $servers) $($r.text)"

    Add-Check 'removing takes the batch file and leaves the file of the user' (-not (Test-Path "$dir\VasleshKon.bat") -and (Test-Path "$dir\my notes.txt")) (@(Get-ChildItem $dir -ErrorAction SilentlyContinue).Name -join ', ')
    Remove-Item "$dir\my notes.txt" -ErrorAction SilentlyContinue

    # Remove while a program from App runs, install again, restart.
    $r = Invoke-Setup "run install --installed `"$date`""
    $problems = @(Get-AppProblems)
    Add-Check 'an install copies the whole package' ($r.code -eq 0 -and -not $problems.Count) "$($r.code) $($problems -join '; ')"
    $busy = Start-Process "$app\data\busy.exe" '-n 3600 127.0.0.1' -PassThru -WindowStyle Hidden
    $r = Invoke-Setup "run remove --installed `"$date`""
    Add-Check 'removing works while a program from App runs' ($r.code -eq 0 -and -not $busy.HasExited -and -not (Get-Host)) "$($r.code) $($r.text)"
    $r = Invoke-Setup "run install --installed `"$date`""
    Add-Check 'installing again works while the old program still runs' ($r.code -eq 0 -and -not $busy.HasExited) "$($r.code) $($r.text)"
    Restart-Windows 'app'
}

if ($phase -eq 'app') {
    $problems = @(Get-AppProblems)
    Add-Check 'after the restart App is complete and nothing old is left' (-not $problems.Count) ($problems -join '; ')
    $r = Invoke-Setup "run remove --installed `"$date`""
    Add-Check 'removing leaves only Data' ($r.code -eq 0 -and -not (Test-Path $app) -and -not (Test-Path "$dir\Setup")) "$($r.code) $(@(Get-ChildItem $dir -ErrorAction SilentlyContinue).Name -join ', ')"

    # Windows restarts right after the program was replaced, before the new service was ever started.
    Install-Original
    Start-Sleep 3
    $before = Save-Machine "$work\saved-restart"
    # As text, because a saved object comes back with its fields in another order.
    $parts = @{ log = $before.log }
    foreach ($part in $before.machine.Keys) { $parts[$part] = [string](Get-Text $before.machine[$part]) }
    Export-Clixml -InputObject $parts -Path "$work\before.xml"
    $r = Invoke-Setup "run install --installed `"$date`" --die replace-program:after"
    Add-Check 'the setup died after replacing the program' ($r.code -eq 99) "$($r.code) $($r.text)"
    Restart-Windows 'middle'
}

if ($phase -eq 'middle') {
    # Nobody has run the setup since the restart.
    $serves = $false
    for ($i = 0; $i -lt 60 -and -not $serves; $i++) { $routes = Test-Routes 'remove' $null; $serves = $routes.serves; if (-not $serves) { Start-Sleep -Milliseconds 500 } }
    Add-Check 'after a restart in the middle the service comes up by itself' $serves (Get-Text @{ service = (Get-Host).State; exit = (Get-Host).ExitCode })
    $before = Import-Clixml "$work\before.xml"
    $r = Invoke-Setup "resume --installed `"$date`""
    for ($i = 0; $i -lt 20; $i++) {
        $now = Get-Machine
        $differences = @($now.Keys | Where-Object { [string](Get-Text $now[$_]) -cne $before[$_] } | ForEach-Object { "$_ was $($before[$_]) and is $(Get-Text $now[$_])" })
        if (-not $differences.Count) { break }
        Start-Sleep -Milliseconds 500
    }
    Add-Check 'resume then brings back 2.7.0 entirely' (-not $differences.Count) "$($r.code) $($differences -join '; ') $($r.text)"
    Add-Check 'the log kept its lines' (Get-LogText).StartsWith($before.log) ''

    # An uninstall by the installed program cannot delete that program's own file. Windows does it at the restart.
    $r = Invoke-Setup "run install --installed `"$date`""
    $u = Invoke-Program "$app\vasleshkon-cli.exe" 'uninstall -NoPrompt'
    $marked = @(Get-ChildItem $app -Recurse -File -Force -ErrorAction SilentlyContinue | ForEach-Object Name)
    Add-Check 'an uninstall by the installed program leaves only its own renamed file in App' ($r.code -eq 0 -and $u.code -eq 0 -and $marked.Count -eq 1 -and $marked[0] -match '^vasleshkon-cli\.exe\.[0-9a-f]{16}\.old$') "$($r.code) $($u.code) $($marked -join ', ') $($u.text)"
    Restart-Windows 'gone'
}

if ($phase -eq 'gone') {
    $left = @(Get-ChildItem $dir -Recurse -Force -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName.Substring($dir.Length + 1) })
    Add-Check 'after the restart App and the renamed file are gone' (-not (Test-Path $app)) ($left -join ', ')
    Add-Check 'only Data is left' (-not @($left | Where-Object { $_ -ne 'Data' -and $_ -notlike 'Data\*' }).Count) ($left -join ', ')
}
$lines = Get-Content $log
$lines
exit @($lines | Where-Object { $_ -like 'FAIL*' }).Count