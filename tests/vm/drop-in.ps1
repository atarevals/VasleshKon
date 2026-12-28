# W15.0: swaps only VasleshKon-service.exe for the Rust build and drives both with the original scripts.
# Start it only through run.ps1. The payload holds original\ (a copy of VasleshKon-Source) and rust\vasleshkon-service.exe.
# The exit code is the number of scenarios where the two builds differ. Timings are recorded and never judged.
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -or -not (Test-Path 'C:\vm\payload\original\VasleshKon.ps1')) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 3
}
$name = 'VasleshKonProxy'
$app = 'C:\VasleshKonApp'
$dir = "$env:ProgramFiles\VasleshKon"
$exe = "$dir\VasleshKon-service.exe"
$data = "$dir\Data"
$conf = "$dir\service.conf"
$log = "$data\VasleshKon.log"
$temp = 'C:\vk'
$ps = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
New-Item -ItemType Directory $temp | Out-Null
Copy-Item 'C:\vm\payload\original' $app -Recurse

function Invoke-Original([string]$arguments) {
    $p = Start-Process $ps "-NoProfile -ExecutionPolicy Bypass -File $app\VasleshKon.ps1 $arguments" -PassThru -WindowStyle Hidden `
        -RedirectStandardOutput "$temp\out.txt" -RedirectStandardError "$temp\err.txt"
    $null = $p.Handle
    if (-not $p.WaitForExit(180000)) { $p.Kill(); $p.WaitForExit() }
    $text = ([IO.File]::ReadAllText("$temp\out.txt") + [IO.File]::ReadAllText("$temp\err.txt")).Trim() -replace 'PID \d+', 'PID <PID>'
    [ordered]@{ exitCode = $p.ExitCode; output = @($text -split "`r?`n") }
}
function Get-Host { Get-CimInstance Win32_Service -Filter "Name='$name'" }
function Get-Log { @(Get-Content $log -Encoding UTF8 -ErrorAction SilentlyContinue | ForEach-Object { $_ -replace '^\d\d:\d\d:\d\d ', '' }) }
function Get-Listening {
    $names = @{}
    Get-Process | ForEach-Object { $names[[int]$_.Id] = $_.ProcessName }
    @(Get-NetTCPConnection -State Listen | Where-Object LocalPort -in 443, 44380 | ForEach-Object { "tcp $($_.LocalAddress):$($_.LocalPort) $($names[[int]$_.OwningProcess])" }) +
        @(Get-NetUDPEndpoint | Where-Object LocalPort -eq 53 | ForEach-Object { "udp $($_.LocalAddress):$($_.LocalPort) $($names[[int]$_.OwningProcess])" }) | Sort-Object
}
function Stop-Host {
    Stop-Service $name -Force -ErrorAction SilentlyContinue
    for ($i = 0; $i -lt 100 -and (Get-Process 'VasleshKon-service' -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 100 }
}
function Clear-Data { Get-ChildItem $data -Force | Remove-Item -Force }
function Get-HostEvents([datetime]$since) {
    @(Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Service Control Manager'; StartTime = $since } -ErrorAction SilentlyContinue |
        Where-Object { $_.Message -match 'VasleshKon' -and $_.Id -notin 7036, 7040, 7045 } | ForEach-Object { $_.Id } | Sort-Object -Unique)
}

# Starts the service without the script's own checks and watches what Windows does for 12 seconds.
function Watch-Start {
    $since = Get-Date
    & sc.exe start $name | Out-Null
    $asked = $LASTEXITCODE
    $pids = @{}
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt 12) {
        $s = Get-Host
        if ($s.ProcessId) { $pids[[int]$s.ProcessId] = 1 }
        Start-Sleep -Milliseconds 100
    }
    $s = Get-Host
    [ordered]@{ startCode = $asked; state = $s.State; exitCode = $s.ExitCode; serviceExitCode = $s.ServiceSpecificExitCode
        restarted = $pids.Count -gt 1; events = @(Get-HostEvents $since); listeners = @(Get-Listening); log = @(Get-Log) }
}
# Windows may have a restart planned after a failure. Let it happen before the next scenario.
function Reset-Host($result) {
    if (7031 -in $result.events) { for ($i = 0; $i -lt 160 -and (Get-Host).State -ne 'Running'; $i++) { Start-Sleep -Milliseconds 500 } }
    Stop-Host
    Clear-Data
}
function Test-WithHolder([string]$code) {
    $holder = Start-Process $ps "-NoProfile -Command `"$code; Set-Content $temp\held 1; Start-Sleep 600`"" -PassThru -WindowStyle Hidden
    for ($i = 0; $i -lt 100 -and -not (Test-Path "$temp\held"); $i++) { Start-Sleep -Milliseconds 200 }
    $held = Test-Path "$temp\held"
    $script = Invoke-Original '-Action start -NoAppRestart'
    Stop-Host
    Clear-Data
    $result = Watch-Start
    $result.held = $held
    $result.script = $script
    Stop-Process -Id $holder.Id -Force
    Remove-Item "$temp\held" -ErrorAction SilentlyContinue
    Reset-Host $result
    $result
}

function Get-DnsAnswer([string]$question, [int]$type) {
    $bytes = New-Object System.Collections.Generic.List[byte]
    $bytes.AddRange([byte[]](0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0))
    foreach ($label in $question.Split('.')) { $bytes.Add([byte]$label.Length); $bytes.AddRange([Text.Encoding]::ASCII.GetBytes($label)) }
    $bytes.AddRange([byte[]](0, 0, $type, 0, 1))
    $client = New-Object Net.Sockets.UdpClient
    try {
        $client.Client.ReceiveTimeout = 5000
        $client.Connect('127.53.53.53', 53)
        $null = $client.Send($bytes.ToArray(), $bytes.Count)
        $from = New-Object Net.IPEndPoint ([Net.IPAddress]::Any), 0
        [BitConverter]::ToString($client.Receive([ref]$from))
    } catch { "no answer: $($_.Exception.InnerException.SocketErrorCode)" } finally { $client.Close() }
}

# What the service account itself can write, tried by a task that runs as that account.
function Test-Writable {
    Set-Content "$temp\write.cmd" "@echo off`r`necho x> `"$dir\probe.txt`"`r`necho x> `"$exe.probe`"`r`necho x> `"$data\probe.txt`"" -Encoding ASCII
    Register-ScheduledTask -TaskName 'drop-in-write' -Force -Action (New-ScheduledTaskAction -Execute 'cmd.exe' -Argument "/c $temp\write.cmd") `
        -Principal (New-ScheduledTaskPrincipal -UserId 'NT AUTHORITY\LOCAL SERVICE' -LogonType ServiceAccount) | Out-Null
    Start-ScheduledTask 'drop-in-write'
    for ($i = 0; $i -lt 50 -and -not (Test-Path "$data\probe.txt"); $i++) { Start-Sleep -Milliseconds 200 }
    Start-Sleep 1
    $result = [ordered]@{ install = Test-Path "$dir\probe.txt"; besideProgram = Test-Path "$exe.probe"; data = Test-Path "$data\probe.txt" }
    Unregister-ScheduledTask 'drop-in-write' -Confirm:$false
    Remove-Item "$data\probe.txt" -ErrorAction SilentlyContinue
    $result
}

function Test-Basics {
    $r = [ordered]@{}
    $r.start = Invoke-Original '-Action start -NoAppRestart'
    $r.status = Invoke-Original '-Action statusjson'
    $r.listeners = Get-Listening
    $service = Get-Host
    $owner = Get-CimInstance Win32_Process -Filter "ProcessId=$($service.ProcessId)" | Invoke-CimMethod -MethodName GetOwner
    $r.account = "$($service.StartName) / $($owner.Domain)\$($owner.User)"
    $r.dns = [ordered]@{
        'discord.com A' = Get-DnsAnswer 'discord.com' 1; 'latency.discord.media A' = Get-DnsAnswer 'latency.discord.media' 1
        'example.com A' = Get-DnsAnswer 'example.com' 1; 'discord.com AAAA' = Get-DnsAnswer 'discord.com' 28; 'mixed case A' = Get-DnsAnswer 'DISCORD.com' 1
    }
    $r.stop = Invoke-Original '-Action stop'
    $r.stoppedStatus = Invoke-Original '-Action statusjson'
    $r.stoppedListeners = Get-Listening
    $r.startAgain = Invoke-Original '-Action start -NoAppRestart'
    $r.statusAgain = Invoke-Original '-Action statusjson'
    Stop-Host
    $r.log = @(Get-Log)
    Clear-Data
    $r
}

function Test-Build([string]$build) {
    $r = Test-Basics
    $r.writable = Test-Writable

    # Forget earlier failures, so that both builds are due after 5 seconds.
    Start-Service $name
    & sc.exe failure $name 'reset=' '1' 'actions=' 'restart/5000/restart/15000/restart/60000' | Out-Null
    Start-Sleep 3
    $old = (Get-Host).ProcessId
    Stop-Process -Id $old -Force
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do { Start-Sleep -Milliseconds 100; $s = Get-Host } until (($s.State -eq 'Running' -and $s.ProcessId -ne $old) -or $clock.Elapsed.TotalSeconds -gt 90)
    $timing[$build] = [ordered]@{ secondsToRestartAfterKill = [Math]::Round($clock.Elapsed.TotalSeconds, 1) }
    Start-Sleep 1
    $r.afterKill = [ordered]@{ state = $s.State; listeners = Get-Listening }
    & sc.exe failure $name 'reset=' '86400' 'actions=' 'restart/5000/restart/15000/restart/60000' | Out-Null
    Stop-Host
    Clear-Data

    $r.port443Taken = Test-WithHolder '$l = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 443); $l.Start()'
    $r.port53Taken = Test-WithHolder '$u = [Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new([Net.IPAddress]::Parse(''127.53.53.53''), 53))'
    $r.bridgePortTaken = Test-WithHolder '$l = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 44380); $l.Start()'

    $good = [IO.File]::ReadAllBytes($conf)
    foreach ($case in @(@('confUnknownMode', "mode=nope`r`nservices=Discord`r`n"), @('confEmpty', ''))) {
        [IO.File]::WriteAllText($conf, $case[1])
        $result = Watch-Start
        [IO.File]::WriteAllBytes($conf, $good)
        Reset-Host $result
        $r[$case[0]] = $result
    }

    # Not with icacls /deny: it also takes the denied rights out of the existing grant, for good.
    $acl = Get-Acl $data
    $sddl = $acl.Sddl
    $deny = [Security.AccessControl.FileSystemAccessRule]::new([Security.Principal.SecurityIdentifier]'S-1-5-19',
        'CreateFiles, AppendData, WriteAttributes, WriteExtendedAttributes, Delete, DeleteSubdirectoriesAndFiles', 'ContainerInherit, ObjectInherit', 'None', 'Deny')
    $acl.AddAccessRule($deny)
    Set-Acl $data $acl
    $r.readOnlyData = Watch-Start
    $acl = Get-Acl $data
    $null = $acl.RemoveAccessRuleSpecific($deny)
    Set-Acl $data $acl
    if ((Get-Acl $data).Sddl -cne $sddl) { throw "Data permissions were not put back: $((Get-Acl $data).Sddl) instead of $sddl" }
    Reset-Host $r.readOnlyData
    $r
}

function Measure-Starts {
    foreach ($i in 1..5) {
        Stop-Host
        $clock = [Diagnostics.Stopwatch]::StartNew()
        & sc.exe start $name | Out-Null
        $network = [Net.NetworkInformation.IPGlobalProperties]::GetIPGlobalProperties()
        while (-not @($network.GetActiveTcpListeners() | Where-Object Port -eq 443).Count -and $clock.Elapsed.TotalSeconds -lt 60) { Start-Sleep -Milliseconds 5 }
        $ready = $clock.ElapsedMilliseconds
        Start-Sleep 10
        $p = Get-Process -Id (Get-Host).ProcessId
        $before = $p.TotalProcessorTime
        Start-Sleep 120
        $p.Refresh()
        [ordered]@{ msToListening = $ready; idleCpuMsOver120s = ($p.TotalProcessorTime - $before).TotalMilliseconds; cpuMsSinceStart = $p.TotalProcessorTime.TotalMilliseconds
            workingSetBytes = $p.WorkingSet64; privateBytes = $p.PrivateMemorySize64; threads = $p.Threads.Count }
    }
}

# What the Rust build has to give, made from what the original gave. These are the only accepted differences.
function Get-Expected([string]$key, $old) {
    $started = '[+] VasleshKon 2.7.0 started'
    $renamed = { param($lines) , @($lines | ForEach-Object { $_.Replace($started, '[+] VasleshKon 3.0.0-dev started') }) }
    if ($key -eq 'log') { return & $renamed $old }
    if ($old -isnot [Collections.IDictionary] -or -not $old.Contains('log')) { return $old }
    $new = [ordered]@{}
    foreach ($field in $old.Keys) { $new[$field] = $old[$field] }
    $new.log = & $renamed $old.log
    # A failed start tells Windows so. The original reports a clean stop.
    if ($key -in 'port443Taken', 'port53Taken', 'confUnknownMode', 'confEmpty') { $new.exitCode = 1064; $new.events = @(7023) }
    switch ($key) {
        # The original says it started and then fails.
        'port53Taken' { $new.log = @($old.log | Where-Object { -not $_.StartsWith($started) }) }
        # The original does not say what is wrong.
        'confUnknownMode' { $new.log = @('[!] Service ' + [char]0xB7 + ' Invalid value for mode: "nope".') }
        'confEmpty' { $new.log = @('[!] Service ' + [char]0xB7 + ' Missing setting: mode.') }
    }
    return $new
}
$results = [ordered]@{}
$timing = [ordered]@{}
$install = Invoke-Original '-Action install -NoPrompt -NoAppRestart -Tray off'
Write-Output "install exit $($install.exitCode)"
if ($install.exitCode) { $install.output; exit 125 }
Stop-Host
Copy-Item $exe "$temp\original.exe"
Copy-Item 'C:\vm\payload\rust\vasleshkon-service.exe' "$temp\rust.exe"

foreach ($build in 'original', 'rust') {
    Stop-Host
    Clear-Data
    Copy-Item "$temp\$build.exe" $exe -Force   # Writes into the existing file, which keeps its permissions.
    Write-Output "$build scenarios"
    $results[$build] = Test-Build $build
    # Adds 22 minutes. Put an empty file named measure in the payload to get them.
    if (Test-Path 'C:\vm\payload\measure') { Write-Output "$build timing"; $timing[$build].starts = @(Measure-Starts) }
    Stop-Host
}
Clear-Data
Copy-Item "$temp\original.exe" $exe -Force
Write-Output 'original again'
$results.restored = Test-Basics
$uninstall = Invoke-Original '-Action uninstall'

$differences = @()
foreach ($key in $results.original.Keys) {
    $a = ConvertTo-Json -InputObject (Get-Expected $key $results.original[$key]) -Depth 8 -Compress
    $b = ConvertTo-Json -InputObject $results.rust[$key] -Depth 8 -Compress
    if ($a -cne $b) { $differences += [ordered]@{ scenario = $key; original = $results.original[$key]; rust = $results.rust[$key] } }
}
$restoredSame = $true
foreach ($key in $results.restored.Keys) {
    if ((ConvertTo-Json -InputObject $results.restored[$key] -Depth 8 -Compress) -cne (ConvertTo-Json -InputObject $results.original[$key] -Depth 8 -Compress)) { $restoredSame = $false; Write-Output "RESTORED differs: $key" }
}
$report = [ordered]@{ os = [string][Environment]::OSVersion.Version; install = $install; differences = $differences; restoredSame = $restoredSame; uninstall = $uninstall; results = $results; timing = $timing }
[IO.File]::WriteAllText('C:\vm\out\drop-in.json', (ConvertTo-Json -InputObject $report -Depth 10))
$differences | ForEach-Object { Write-Output "DIFFERENT $($_.scenario)" }
Write-Output "scenarios $($results.original.Count) different $($differences.Count) restored same $restoredSame uninstall exit $($uninstall.exitCode)"
exit $differences.Count
