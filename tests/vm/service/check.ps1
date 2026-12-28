# W08: proves the service and pipe design with a harmless service in a disposable VM.
# Start it only through run.ps1. The payload holds owner-test.exe.
# The first pass ends in a reboot. The second pass runs as a startup task, before anyone signs in.
$ErrorActionPreference = 'Stop'
if (-not (Test-Path 'C:\vm\payload\owner-test.exe')) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 3
}
$name = 'VkOwnerTest'
# Windows lets only LocalService create pipes under this prefix.
$pipe = '\\.\pipe\ProtectedPrefix\LocalService\VkOwnerTest'
$dir = "$env:ProgramFiles\VkOwnerTest"
$exe = "$dir\owner-test.exe"
$journal = "$dir\Data\journal.txt"
$work = 'C:\vk'
$saved = "$work\checks.json"
$after = [bool](Test-Path $saved)
$checks = New-Object System.Collections.Generic.List[object]

function Save-Checks { ConvertTo-Json -InputObject $checks.ToArray() -Depth 6 | Set-Content $saved -Encoding UTF8; Copy-Item $saved 'C:\vm\out\service.json' }
function Add-Check([string]$what, [bool]$ok, $detail) {
    $checks.Add([ordered]@{ check = $what; ok = $ok; detail = $detail })
    Write-Output "$(if ($ok) { 'PASS' } else { 'FAIL' }) $what"
}
$script:run = 0
function Start-Role([string]$arguments, $credential) {
    $script:run++
    $file = "$work\run-$($script:run)"
    $options = @{ FilePath = $exe; ArgumentList = $arguments; PassThru = $true; WindowStyle = 'Hidden'; WorkingDirectory = $work
        RedirectStandardOutput = "$file.out"; RedirectStandardError = "$file.err" }
    if ($credential) { $options.Credential = $credential }
    $p = Start-Process @options
    $null = $p.Handle
    [pscustomobject]@{ process = $p; file = "$file.out" }
}
function Read-Lines($role) {
    $stream = [IO.File]::Open($role.file, 'Open', 'Read', 'ReadWrite')
    $text = (New-Object IO.StreamReader $stream).ReadToEnd()
    $stream.Dispose()
    @($text -split "`r?`n" | Where-Object { $_ } | ForEach-Object { $_ | ConvertFrom-Json })
}
function Invoke-Role([string]$arguments, $credential) {
    $role = Start-Role $arguments $credential
    if (-not $role.process.WaitForExit(90000)) { $role.process.Kill(); return [pscustomobject]@{ error = 'timed out' } }
    Read-Lines $role | Select-Object -Last 1
}
function Invoke-Call([string]$id, [string]$action, [int]$revision, $credential) { Invoke-Role "call $name $pipe $id $action $revision" $credential }
function Get-Text($value) { ConvertTo-Json -InputObject $value -Compress -Depth 6 }
function Get-Host([string]$service = $name) { Get-CimInstance Win32_Service -Filter "Name='$service'" }
# The account and recovery actions are the product's.
function Add-TestService([string]$service, [string]$arguments) {
    $created = Invoke-CimMethod -ClassName Win32_Service -MethodName Create -Arguments @{
        Name = $service; DisplayName = $service; ServiceType = [byte]16; ErrorControl = [byte]1; StartMode = 'Automatic'
        PathName = "`"$exe`" $arguments"; StartName = 'NT AUTHORITY\LocalService'; DesktopInteract = $false }
    if ($created.ReturnValue) { throw "$service not created: $($created.ReturnValue)" }
    & sc.exe failure $service 'reset=' '86400' 'actions=' 'restart/5000/restart/15000/restart/60000' | Out-Null
}
function Get-Commits { @(Get-Content $journal -ErrorAction SilentlyContinue) }
# Seconds until Windows runs the service in a new process.
function Wait-NewHost([int]$oldPid, [int]$limit, [string]$service = $name) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt $limit) {
        $s = Get-Host $service
        if ($s.State -eq 'Running' -and $s.ProcessId -and $s.ProcessId -ne $oldPid) { return [Math]::Round($clock.Elapsed.TotalSeconds, 1) }
        Start-Sleep -Milliseconds 200
    }
    return -1
}

# Seconds until the watching client is connected to the current owner, whose epoch starts with its process id.
function Wait-Watcher($role) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $prefix = "$((Get-Host).ProcessId)-"
    while ($clock.Elapsed.TotalSeconds -lt 20) {
        $last = @(Read-Lines $role | Where-Object { $_.connected }) | Select-Object -Last 1
        if ($last -and $last.connected.StartsWith($prefix)) { return [Math]::Round($clock.Elapsed.TotalSeconds, 1) }
        Start-Sleep -Milliseconds 200
    }
    return -1
}

if ($after -and [Security.Principal.WindowsIdentity]::GetCurrent().User.Value -ne 'S-1-5-18') {
    # The sandbox runs its sign-in command again after the reboot. The startup task finishes the job.
    Start-Sleep 600
    exit 9
}
if ($after) {
    # ConvertFrom-Json returns the array as one object in Windows PowerShell.
    $earlier = Get-Content $saved -Raw | ConvertFrom-Json
    foreach ($c in $earlier) { $checks.Add($c) }
    for ($i = 0; $i -lt 240 -and (Get-Host).State -ne 'Running'; $i++) { Start-Sleep -Milliseconds 500 }
    $service = Get-Host
    # The sandbox signs its user in by itself, so compare when each one started.
    for ($i = 0; $i -lt 240 -and -not (Get-Process explorer -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 500 }
    $boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime
    $hostStart = (Get-Process -Id $service.ProcessId).StartTime
    $signIns = @(Get-CimInstance Win32_LogonSession | Where-Object { $_.LogonType -in 2, 10, 11 -and $_.StartTime -ge $boot } | ForEach-Object {
        $session = $_
        $user = (Get-CimAssociatedInstance $session -ResultClassName Win32_Account -ErrorAction SilentlyContinue).Name
        # The window manager and font driver accounts also count as interactive.
        if ($user) { [ordered]@{ user = $user; at = $session.StartTime } }
    } | Sort-Object { $_.at })
    $since = { param($time) [Math]::Round(($time - $boot).TotalSeconds, 1) }
    $explorer = Get-Process explorer -ErrorAction SilentlyContinue | Sort-Object StartTime | Select-Object -First 1
    $detail = [ordered]@{ state = $service.State; secondsAfterBoot = [ordered]@{ service = & $since $hostStart
        signIns = @($signIns | ForEach-Object { "$($_.user) $(& $since $_.at)" }); explorer = $(if ($explorer) { & $since $explorer.StartTime }) } }
    Add-Check 'after a reboot the service runs before sign-in' ($service.State -eq 'Running' -and $signIns.Count -and $hostStart -lt $signIns[0].at) $detail
    $commits = (Get-Commits).Count
    $r = Invoke-Call 'c1' 'start' 0
    Add-Check 'a command from before the reboot is not run twice' ($r.accepted -eq 'op1' -and (Get-Commits).Count -eq $commits) (Get-Text $r)
    Save-Checks
    $failed = @($checks | Where-Object { -not $_.ok }).Count
    [IO.File]::WriteAllText('C:\vm\out\result.tmp', "{`"exitCode`":$failed}")
    Move-Item 'C:\vm\out\result.tmp' 'C:\vm\out\result.json' -Force
    exit $failed
}

# Setup
New-Item -ItemType Directory $work, $dir, "$dir\Data" | Out-Null
Copy-Item 'C:\vm\payload\owner-test.exe' $exe
Copy-Item $PSCommandPath "$work\check.ps1"
& icacls.exe "$dir\Data" /grant '*S-1-5-19:(OI)(CI)M' | Out-Null
& icacls.exe $work /grant '*S-1-5-32-545:(OI)(CI)M' | Out-Null
$credentials = @{}
foreach ($user in 'vkallowed', 'vkwrong') {
    $password = ConvertTo-SecureString "Vm-$([guid]::NewGuid())" -AsPlainText -Force
    New-LocalUser -Name $user -Password $password | Out-Null
    Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $user
    $credentials[$user] = New-Object Management.Automation.PSCredential $user, $password
}
$allowedSid = (Get-LocalUser 'vkallowed').SID.Value
$ownerSid = [regex]::Match((& sc.exe showsid $name) -join ' ', 'S-1-5-80-[\d-]+').Value
Add-TestService $name "service $name $pipe `"$journal`" $ownerSid S-1-5-32-544 $allowedSid"
& sc.exe sidtype $name unrestricted | Out-Null
Start-Service $name
$first = Get-Host
Add-Check 'the service runs as LocalService' ($first.State -eq 'Running' -and $first.StartName -match 'LocalService') $first.StartName

# Two clients, events and duplicates
$admin = Start-Role "watch $name $pipe"
$ordinary = Start-Role "watch $name $pipe" $credentials.vkallowed
Start-Sleep 2
$r = Invoke-Call 'c1' 'start' 0 $credentials.vkallowed
Start-Sleep 1
$seen = @($admin, $ordinary | ForEach-Object { @(Read-Lines $_ | Where-Object { $_.event -eq 'op1' }).Count })
Add-Check 'two clients see one change' ($r.accepted -eq 'op1' -and ($seen -join ',') -eq '1,1') @{ reply = Get-Text $r; events = $seen }
$r = Invoke-Call 'c1' 'start' 0
Add-Check 'a repeated command keeps its result' ($r.accepted -eq 'op1' -and (Get-Commits).Count -eq 1) (Get-Text $r)
$r = Invoke-Call 'c1' 'stop' 1
Add-Check 'a reused id with another request is refused' ($r.failure -eq 'ERROR_CODE_DUPLICATE_ID' -and (Get-Commits).Count -eq 1) (Get-Text $r)
$r = Invoke-Call 'c2' 'stop' 0
Add-Check 'a stale revision is refused' ($r.failure -eq 'ERROR_CODE_STALE_REVISION' -and (Get-Commits).Count -eq 1) (Get-Text $r)

# Callers that must not get in or must not stay
$r = Invoke-Call 'w1' 'start' 1 $credentials.vkwrong
Add-Check 'another user is refused by Windows' ($r.error -eq 'this user may not call the service' -and (Get-Commits).Count -eq 1) (Get-Text $r)
$r = Invoke-Role "stale $name $pipe"
Add-Check 'another protocol version is refused' ($r.failure -eq 'ERROR_CODE_INCOMPATIBLE_VERSION') (Get-Text $r)
$r = Invoke-Role "half $name $pipe"
Add-Check 'a silent client is dropped' ($r.closed -and $r.after_ms -ge 4000 -and $r.after_ms -lt 10000) (Get-Text $r)
$blocked = Start-Role "blocked $name $pipe"
Start-Sleep 2
$during = Invoke-Call 'd1' 'refresh' 0
$memory = (Get-Process -Id (Get-Host).ProcessId).PrivateMemorySize64
$null = $blocked.process.WaitForExit(90000)
$r = Read-Lines $blocked | Select-Object -Last 1
Add-Check 'a client that stops reading is cut off and others still work' ($r.cut_off_after_ms -and $during.snapshot) @{ blocked = Get-Text $r; other = Get-Text $during; hostPrivateBytes = $memory }
$ordinary.process.Kill()
Start-Sleep 1
$r = Invoke-Call 'd2' 'refresh' 0
Add-Check 'a client that disappears does no harm' ([bool]$r.snapshot) (Get-Text $r)

# One owner, and servers that only look like it
$r = Invoke-Role "fake $pipe"
Add-Check 'an administrator cannot open a second pipe owner' ($r.error -and -not $r.fake) (Get-Text $r)
$impostor = Start-Role 'fake \\.\pipe\VkImpostor' $credentials.vkwrong
Start-Sleep 1
$r = Invoke-Role "call $name \\.\pipe\VkImpostor i1 start 1"
$null = $impostor.process.WaitForExit(10000)
$heard = Read-Lines $impostor | Select-Object -Last 1
Add-Check 'a client sends nothing to an impostor' ($r.error -match 'is not the service' -and $heard.received_bytes -eq 0) @{ client = Get-Text $r; impostor = Get-Text $heard }
Stop-Service $name
$byUser = Invoke-Role "fake $pipe" $credentials.vkwrong
$byAdmin = Start-Role "fake $pipe"
Start-Sleep 1
$adminLine = Read-Lines $byAdmin | Select-Object -Last 1
$startError = ''
if (-not $byAdmin.process.HasExited) { try { Start-Service $name -ErrorAction Stop } catch { $startError = $_.Exception.Message }; $byAdmin.process.Kill() }
Add-Check 'an ordinary user cannot take the name while the service is stopped' ([bool]$byUser.error) @{ ordinary = Get-Text $byUser; administrator = Get-Text $adminLine; startWhileTaken = $startError }
Start-Service $name
Add-Check 'the service starts again once the name is free' ((Get-Host).State -eq 'Running') (Get-Host).State

# Crash after the commit but before the reply, then two plain crashes.
# Restarting the service cleared nothing: Windows counts failures for a day, so start from a clean count.
& sc.exe failure $name 'reset=' '0' 'actions=' 'restart/5000/restart/15000/restart/60000' | Out-Null
& sc.exe failure $name 'reset=' '86400' 'actions=' 'restart/5000/restart/15000/restart/60000' | Out-Null
$back = @(Wait-Watcher $admin)
$old = (Get-Host).ProcessId
$r = Invoke-Call 'crash-1' 'stop' 1
$waited = @(Wait-NewHost $old 90)
$commits = (Get-Commits).Count
$again = Invoke-Call 'crash-1' 'stop' 1
Add-Check 'a command that crashed before its reply is not run twice' ($r.error -and $again.accepted -eq 'op2' -and $commits -eq 2 -and (Get-Commits).Count -eq 2) @{ first = Get-Text $r; again = Get-Text $again; commits = $commits }
foreach ($limit in 60, 120) {
    $back += Wait-Watcher $admin
    $old = (Get-Host).ProcessId
    Stop-Process -Id $old -Force
    $waited += Wait-NewHost $old $limit
}
Add-Check 'Windows restarts the service after 5, 15 and 60 seconds' ($waited[0] -ge 4 -and $waited[0] -lt 12 -and $waited[1] -ge 14 -and $waited[1] -lt 25 -and $waited[2] -ge 59 -and $waited[2] -lt 75) @{ seconds = $waited }
$back += Wait-Watcher $admin
$lines = @(Read-Lines $admin)
# The client waits at most 5 seconds between tries.
Add-Check 'a client reconnects by itself after a stop and three crashes' (@($back | Where-Object { $_ -lt 0 -or $_ -gt 7 }).Count -eq 0) @{ secondsAfterRunning = $back; lines = @($lines | ForEach-Object { Get-Text $_ }) }
$admin.process.Kill()

# A failure before the service is ready must stay stopped. One after it must be repaired.
# Each case has its own service, so each sees its first failure.
foreach ($kind in 'error', 'panic') {
    $service = "VkFailBefore-$kind"
    Add-TestService $service "fail $service before $kind"
    $refused = ''
    try { Start-Service $service -ErrorAction Stop } catch { $refused = $_.Exception.Message }
    $seen = 0
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt 10) { if ((Get-Host $service).ProcessId) { $seen++ }; Start-Sleep -Milliseconds 100 }
    $s = Get-Host $service
    Add-Check "a failed start stays stopped ($kind)" ($refused -and $s.State -eq 'Stopped' -and $s.ExitCode -eq 1064 -and $seen -eq 0) @{ startError = $refused; state = $s.State; exitCode = $s.ExitCode; laterSightings = $seen }

    $service = "VkFailAfter-$kind"
    Add-TestService $service "fail $service after $kind"
    Start-Service $service
    $old = (Get-Host $service).ProcessId
    # It lives for 2 seconds and Windows waits 5 more.
    $seconds = Wait-NewHost $old 30 $service
    Add-Check "a failure after the start is restarted ($kind)" ($old -and $seconds -ge 5 -and $seconds -lt 12) @{ firstProcess = $old; seconds = $seconds }
    & sc.exe config $service 'start=' disabled | Out-Null
}
Save-Checks

$action = New-ScheduledTaskAction -Execute "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -Argument "-NoProfile -ExecutionPolicy Bypass -File $work\check.ps1"
Register-ScheduledTask -TaskName 'VkOwnerTestAfterReboot' -Action $action -Trigger (New-ScheduledTaskTrigger -AtStartup) -User 'NT AUTHORITY\SYSTEM' -RunLevel Highest | Out-Null
Write-Output 'restarting the VM'
& shutdown.exe /r /t 0
Start-Sleep 600
exit 9
