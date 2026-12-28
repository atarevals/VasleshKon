# Shared by check.ps1 and restart.ps1, which dot-source it from the payload inside the VM.
$work = 'C:\vk'
$out = 'C:\vm\out'
$name = 'VasleshKonProxy'
$dir = "$env:ProgramFiles\VasleshKon"
$hosts = "$env:SystemRoot\System32\drivers\etc\hosts"
$date = '2026-01-01 00:00'
$latin1 = [Text.Encoding]::GetEncoding(28591)
$ps = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
if (-not (Test-Path $work)) {
    New-Item -ItemType Directory $work | Out-Null
    Copy-Item 'C:\vm\payload\package' "$work\package" -Recurse
    Copy-Item 'C:\vm\payload\original' "$work\original" -Recurse
}

function Invoke-Program([string]$file, [string]$arguments) {
    $p = Start-Process $file $arguments -PassThru -WindowStyle Hidden -RedirectStandardOutput "$work\out.txt" -RedirectStandardError "$work\err.txt"
    $null = $p.Handle
    if (-not $p.WaitForExit(180000)) { $p.Kill(); $p.WaitForExit(); return [pscustomobject]@{ code = -1; text = 'timed out' } }
    [pscustomobject]@{ code = $p.ExitCode; text = ([IO.File]::ReadAllText("$work\out.txt") + [IO.File]::ReadAllText("$work\err.txt")).Trim() }
}
# With a trace file set, each call is noted there, between the lines of the sampler below.
$script:trace = ''
function Add-Trace([string]$text) { if ($script:trace) { [IO.File]::AppendAllText($script:trace, "$(Get-Date -Format HH:mm:ss.fff) $text`n") } }
function Get-Journal { try { [IO.File]::ReadAllText("$dir\Setup\journal.txt") -replace '\s*\n', ' ' } catch { 'none' } }
function Invoke-Setup([string]$arguments) {
    Add-Trace "journal: $(Get-Journal)"
    Add-Trace ">>> $arguments"
    $r = Invoke-Program "$work\package\setup-test.exe" $arguments
    Add-Trace "<<< $($r.code): $($r.text -replace '\s*\n', ' / ')"
    Add-Trace "journal: $(Get-Journal)"
    $r
}
# Notes the service and the tray once a second, in its own file because two programs cannot append to one.
function Start-Sampler([string]$file) {
    Set-Content "$work\sampler.ps1" @"
while (`$true) {
    `$q = (& sc.exe queryex $name) -join ' ' -replace '\s+', ' '
    `$tray = [string](Get-ScheduledTask 'VasleshKon Tray' -ErrorAction SilentlyContinue).State
    `$pids = @(Get-Process 'VasleshKon-service' -ErrorAction SilentlyContinue | ForEach-Object { "`$(`$_.Id)/session `$(`$_.SessionId)" }) -join ' '
    [IO.File]::AppendAllText('$file', "`$(Get-Date -Format HH:mm:ss.fff) `$(`$q -replace '^.*?STATE', 'STATE') | tray `$tray | processes `$pids``n")
    Start-Sleep -Milliseconds 800
}
"@
    Start-Process $ps "-NoProfile -ExecutionPolicy Bypass -File $work\sampler.ps1" -PassThru -WindowStyle Hidden
}
function Get-Text($value) { ConvertTo-Json -InputObject $value -Depth 6 -Compress }
function Get-Host { Get-CimInstance Win32_Service -Filter "Name='$name'" }
function Get-OurRules { @(Get-DnsClientNrptRule | Where-Object Comment -eq 'VasleshKon') }
function Get-OurTasks { @(Get-ScheduledTask | Where-Object { $_.TaskPath -eq '\' -and $_.TaskName -in 'VasleshKon', 'VasleshKon Tray' } | Sort-Object TaskName) }

# What each account may do in a folder, however the rules are split or inherited.
function Get-Access([string]$path) {
    $rights = @{}
    foreach ($rule in (Get-Acl $path).GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])) {
        $key = "$($rule.AccessControlType) $($rule.IdentityReference)"
        $rights[$key] = [int]$rights[$key] -bor [int]$rule.FileSystemRights
    }
    @($rights.Keys | Sort-Object | ForEach-Object { "$_ $($rights[$_])" })
}

# Everything that has to be entirely old or entirely new.
function Get-Machine {
    $service = Get-Host
    $files = @(if (Test-Path $dir) { Get-ChildItem $dir -Recurse -File -Force | ForEach-Object {
        $relative = $_.FullName.Substring($dir.Length + 1)
        if ($relative -notlike 'Data\*' -and $relative -notlike 'Setup\*') { "$relative $((Get-FileHash $_.FullName).Hash)" } } | Sort-Object })
    [ordered]@{
        service = $(if ($service) { [ordered]@{ state = $service.State; start = $service.StartMode; account = $service.StartName; path = $service.PathName
            recovery = ((& sc.exe qfailure $name) -join ' ') -replace '\s+', ' ' } })
        files = $files
        # An empty folder with a closed journal may stay behind after a rollback.
        access = $(if ($files.Count) { @(Get-Access $dir) })
        dataAccess = $(if ($files.Count -and (Test-Path "$dir\Data")) { @(Get-Access "$dir\Data") })
        hosts = $latin1.GetString([IO.File]::ReadAllBytes($hosts))
        hostsSddl = (Get-Acl $hosts).Sddl.Replace('D:AI(', 'D:(')
        rules = @(Get-DnsClientNrptRule | ForEach-Object { "$($_.Comment) | $($_.DisplayName) | $($_.Namespace -join ',') | $($_.NameServers -join ',')" } | Sort-Object)
        tasks = @(Get-OurTasks | ForEach-Object { [ordered]@{ name = $_.TaskName; running = ([string]$_.State -eq 'Running'); xml = [string](Export-ScheduledTask -TaskName $_.TaskName) } })
        method = $(if (Test-Path "$dir\Data\VasleshKon-strategy.txt") { [IO.File]::ReadAllText("$dir\Data\VasleshKon-strategy.txt") })
    }
}
# The names of the parts that differ, with both values.
function Compare-Machine($want, $got) {
    foreach ($part in $want.Keys) {
        $a = Get-Text $want[$part]; $b = Get-Text $got[$part]
        if ($a -cne $b) { [ordered]@{ part = $part; expected = $a; found = $b } }
    }
}
# States such as StartPending pass by themselves.
function Wait-Machine($want) {
    for ($i = 0; $i -lt 20; $i++) {
        $got = Get-Machine
        $differences = @(Compare-Machine $want $got)
        if (-not $differences.Count) { return , @() }
        Start-Sleep -Milliseconds 500
    }
    return , $differences
}
function Get-LogText { if (Test-Path "$dir\Data\VasleshKon.log") { [IO.File]::ReadAllText("$dir\Data\VasleshKon.log") } else { '' } }

# Puts a saved state back without the code under test.
function Save-Machine([string]$to) {
    $saved = [ordered]@{ machine = Get-Machine; log = Get-LogText; hosts = [IO.File]::ReadAllBytes($hosts); folder = $(if (Test-Path $dir) { $to }) }
    $saved.rules = @(Get-OurRules | ForEach-Object { @{ Namespace = @($_.Namespace); NameServers = @($_.NameServers | ForEach-Object { "$_" }); DisplayName = $_.DisplayName; Comment = $_.Comment } })
    if ($saved.folder) {
        & robocopy.exe $dir $to /MIR /COPY:DATSO /DCOPY:DAT /R:2 /W:1 | Out-Null
        if ($LASTEXITCODE -ge 8) { throw "the program folder was not saved: $LASTEXITCODE" }
    }
    $saved
}
function Restore-Machine($saved) {
    $want = $saved.machine
    Get-OurTasks | ForEach-Object { Stop-ScheduledTask -InputObject $_ -ErrorAction SilentlyContinue; Unregister-ScheduledTask -InputObject $_ -Confirm:$false }
    if (Get-Host) { Stop-Service $name -Force -ErrorAction SilentlyContinue }
    Get-Process 'VasleshKon-service' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    for ($i = 0; $i -lt 50 -and (Get-Process 'VasleshKon-service' -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 100 }
    if (-not $want.service -and (Get-Host)) {
        & sc.exe delete $name | Out-Null
        for ($i = 0; $i -lt 50 -and (Get-Host); $i++) { Start-Sleep -Milliseconds 100 }
    }
    if ($saved.folder) {
        & robocopy.exe $saved.folder $dir /MIR /COPY:DATSO /DCOPY:DAT /R:5 /W:1 | Out-Null
        if ($LASTEXITCODE -ge 8) { throw "the program folder was not put back: $LASTEXITCODE" }
    } elseif (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
    Get-OurRules | ForEach-Object { Remove-DnsClientNrptRule -Name $_.Name -Force }
    foreach ($rule in $saved.rules) { Add-DnsClientNrptRule @rule | Out-Null }
    [IO.File]::WriteAllBytes($hosts, $saved.hosts)
    Clear-DnsClientCache
    if ($want.service) {
        if (-not (Get-Host)) {
            $made = Invoke-CimMethod -ClassName Win32_Service -MethodName Create -Arguments @{ Name = $name; DisplayName = 'VasleshKon Proxy'; PathName = $want.service.path
                ServiceType = [byte]16; ErrorControl = [byte]1; StartMode = 'Automatic'; StartName = $want.service.account; DesktopInteract = $false }
            if ($made.ReturnValue) { throw "the service was not put back: $($made.ReturnValue)" }
        }
        & sc.exe failure $name 'reset=' '86400' 'actions=' 'restart/5000/restart/15000/restart/60000' | Out-Null
        if ($want.service.state -eq 'Running') { Start-Service $name }
    }
    foreach ($task in $want.tasks) {
        Register-ScheduledTask -TaskName $task.name -Xml $task.xml | Out-Null
        if ($task.running) { Start-ScheduledTask $task.name }
    }
    $left = Wait-Machine $want
    if ($left.Count) { throw "the starting state did not come back: $(Get-Text $left)" }
}

# While a route leads into the proxy, its service has to answer. An upgrade may stop the old one
# under the old routes, so for installing only the new routes count. For removing, all count, unless
# the service was already stopped when the case began.
function Test-Routes([string]$kind, $old) {
    $text = $latin1.GetString([IO.File]::ReadAllBytes($hosts))
    $rules = @(Get-OurRules | ForEach-Object { $_.DisplayName + $_.Namespace }) -join '|'
    $route = if ($kind -eq 'install') { $text.Contains("# Installed: $date") -or ($rules -and $rules -ne $old.ruleText) } else { $old.machine.service.state -eq 'Running' -and ($text.Contains('# >>> VasleshKon BEGIN') -or [bool]$rules) }
    $owner = (Get-NetTCPConnection -State Listen -LocalAddress 127.0.0.1 -LocalPort 443 -ErrorAction SilentlyContinue).OwningProcess
    $service = Get-Host
    $serves = [bool]($owner -and $service.ProcessId -eq $owner)
    [ordered]@{ route = [bool]$route; serves = $serves; ok = (-not $route -or $serves) }
}
function Get-Leftovers {
    @(if (Test-Path "$dir\Setup\Backup") { 'Setup\Backup' }) + @(Get-ChildItem $dir -File -Force -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match '^(VasleshKon-service\.exe|service\.conf).+' } | ForEach-Object Name)
}
