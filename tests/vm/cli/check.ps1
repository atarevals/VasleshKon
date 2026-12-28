# Runs every console action of VasleshKon.ps1 and then of the package's VasleshKon.bat on one offline
# machine, and compares exit codes, statusjson and end states step by step. Then what only the
# rewrite promises: Ctrl+C during install, and clearlog refusing a link.
# Start it only through run.ps1. The payload holds:
#   ctrlc.txt      optional, present to run only the Ctrl+C cases
#   package\       the VasleshKon folder extracted from a package built by tools\package.ps1
#   original\      a copy of VasleshKon-Source
#   common.ps1     from tests\vm\setup
#   loopback.ps1   from tests\vm, so that Windows honors the DNS rule without a network
# Writes cli.json to C:\vm\out. The exit code is the number of failed checks, at most 90.
# Not proven here: the menu's UAC prompt, which Windows Sandbox cannot show.
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -or -not (Test-Path 'C:\vm\payload\package\VasleshKon.bat')) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 125
}
. 'C:\vm\payload\common.ps1'
. 'C:\vm\payload\loopback.ps1'
Add-LoopbackAdapter
$app = 'C:\My Apps\VasleshKon'
Copy-Item 'C:\vm\payload\package' $app -Recurse

$checks = New-Object System.Collections.Generic.List[object]
function Add-Check([string]$check, [bool]$pass, $detail) {
    $checks.Add([ordered]@{ name = $check; pass = $pass; detail = $detail })
    [Console]::WriteLine("$(if ($pass) { 'PASS' } else { 'FAIL' }) $check")
}

function Invoke-Original([string]$arguments) {
    Invoke-Program $ps "-NoProfile -ExecutionPolicy Bypass -File $work\original\VasleshKon.ps1 $arguments"
}
function Invoke-Rewrite([string]$arguments) {
    Invoke-Program $env:ComSpec "/s /c `"`"$app\VasleshKon.bat`" $arguments <nul`""
}

# What a person would notice afterwards. The installed files differ by design and are not compared.
function Get-State {
    $machine = Get-Machine
    $owner = Get-NetTCPConnection -State Listen -LocalPort 443 -ErrorAction SilentlyContinue | Select-Object -First 1
    [ordered]@{
        service = $machine.service
        hosts = $machine.hosts -replace '# Installed: \d{4}-\d\d-\d\d \d\d:\d\d', '# Installed: <time>'
        hostsSddl = $machine.hostsSddl
        rules = $machine.rules
        tasks = @($machine.tasks | ForEach-Object { "$($_.name) running=$($_.running)" })
        systemDns = @(Get-DnsClientServerAddress -AddressFamily IPv4 | Where-Object ServerAddresses |
            Sort-Object InterfaceAlias | ForEach-Object { "$($_.InterfaceAlias): $($_.ServerAddresses -join ',')" })
        port443 = $(if ($owner) { (Get-Process -Id $owner.OwningProcess).ProcessName } else { '' })
        installed = Test-Path "$dir\VasleshKon-service.exe"
    }
}

$steps = @(
    @('status-fresh', '-Action status'), @('log-fresh', '-Action log'), @('install', '-Action install -NoPrompt -NoAppRestart'),
    @('status', 'status'), @('log', '-Action log'), @('stop', '-Action stop -NoAppRestart'),
    @('status-stopped', '-Action status'), @('start', '-Action start -NoAppRestart'), @('test', '-Action test'),
    @('cfdns', '-Action cfdns'), @('resetdns', '-Action resetdns'), @('fixdiscord', '-Action fixdiscord'),
    @('clearlog', '-Action clearlog'), @('bad-value', '-Action install -Mode fast -NoPrompt'), @('unknown-option', '-Nope'),
    @('uninstall', '-Action uninstall'), @('status-removed', '-Action status'))

function Invoke-Phase([string]$phase, [scriptblock]$invoke) {
    $results = [ordered]@{}
    foreach ($step in $steps) {
        $name, $arguments = $step
        $r = & $invoke $arguments
        Start-Sleep 2
        $status = & $invoke '-Action statusjson'
        $json = $null
        try { $json = $status.text | ConvertFrom-Json } catch { }
        $results[$name] = [ordered]@{ arguments = $arguments; exit = $r.code; text = $r.text; statusExit = $status.code; status = $json; state = Get-State }
        [Console]::WriteLine("$phase $name exit $($r.code)")
        if ($name -eq 'clearlog' -and $phase -eq 'rewrite') { Test-LinkedLog }
    }
    $results
}

# clearlog empties a file with administrator rights where the service account may write.
function Test-LinkedLog {
    $log = "$dir\Data\VasleshKon.log"
    $canary = "$work\canary.txt"
    [IO.File]::WriteAllText($canary, 'keep me')
    # Not $name: inside a phase that is the step.
    Stop-Service VasleshKonProxy -Force
    Start-Sleep 2
    if (Test-Path $log) { Move-Item $log "$log.saved" }
    New-Item -ItemType SymbolicLink -Path $log -Target $canary | Out-Null
    $r = Invoke-Rewrite '-Action clearlog'
    $kept = [IO.File]::ReadAllText($canary)
    Add-Check 'clearlog refuses a link and leaves its target alone' ($r.code -eq 1 -and $kept -eq 'keep me') ([ordered]@{ exit = $r.code; text = $r.text; target = $kept })
    (Get-Item $log -Force).Delete()
    if (Test-Path "$log.saved") { Move-Item "$log.saved" $log }
    Start-Service VasleshKonProxy
    Start-Sleep 3
}

$clean = Get-State
$hostsBytes = [IO.File]::ReadAllBytes($hosts)
function Test-Clean([string]$when) {
    $differences = @(Compare-Machine $clean (Get-State))
    Add-Check "the machine is clean $when" (-not $differences.Count) $differences
    if ($differences.Count) {
        [IO.File]::WriteAllBytes($hosts, $hostsBytes)
        Get-OurRules | ForEach-Object { Remove-DnsClientNrptRule -Name $_.Name -Force }
    }
}

$original = $null
$rewrite = $null
if (-not (Test-Path 'C:\vm\payload\ctrlc.txt')) {
    $original = Invoke-Phase 'original' { param($a) Invoke-Original $a }
    Test-Clean 'after the original'
    $rewrite = Invoke-Phase 'rewrite' { param($a) Invoke-Rewrite $a }
    Test-Clean 'after the rewrite'

    # The original never sees a single DNS rule of its own, so it reports dns false (ARCHITECTURE.md, B-002).
    function Get-Differences($a, $b, [string]$step) {
        if ($a.exit -ne $b.exit -and -not ($step -eq 'unknown-option' -and $a.exit -eq 0 -and $b.exit -eq 1)) {
            "exit code $($a.exit) became $($b.exit)"
        }
        foreach ($d in @(Compare-Machine $a.state $b.state)) { "$($d.part): $($d.expected) became $($d.found)" }
        if (-not $a.status -or -not $b.status) { 'statusjson could not be read'; return }
        foreach ($p in $a.status.PSObject.Properties) {
            $x = Get-Text $p.Value; $y = Get-Text $b.status.($p.Name)
            if ($x -cne $y -and -not ($p.Name -eq 'dns' -and -not $p.Value -and $b.status.dns)) { "statusjson $($p.Name): $x became $y" }
        }
        if ($step -like 'status*') {
            $rows = { param($text) @($text -split "`r?`n" | ForEach-Object { $_.Trim() } | Where-Object { $_ -and $_ -notlike 'Cloudflare DNS rule*' }) -join "`n" }
            $x = & $rows $a.text; $y = & $rows $b.text
            if ($x -cne $y) { "status printed:`n$x`nbecame:`n$y" }
        }
    }
    foreach ($step in $steps) {
        $name = $step[0]
        $differences = @(Get-Differences $original[$name] $rewrite[$name] $name)
        Add-Check "$name matches the original" (-not $differences.Count) $differences
    }
}

# Ctrl+C reaches every program on a console, so a helper attaches to the installer's and sends it.
# The helper compiles first and then waits, because the whole setup takes a few seconds.
$sender = "$work\ctrlc.ps1"
[IO.File]::WriteAllText($sender, @'
param([string]$ready, [string]$go)
Add-Type -Name Console -Namespace Vk -MemberDefinition '
[DllImport("kernel32.dll")] public static extern bool FreeConsole();
[DllImport("kernel32.dll")] public static extern bool AttachConsole(uint id);
[DllImport("kernel32.dll")] public static extern bool SetConsoleCtrlHandler(System.IntPtr handler, bool add);
[DllImport("kernel32.dll")] public static extern bool GenerateConsoleCtrlEvent(uint e, uint group);'
[IO.File]::WriteAllText($ready, 'ready')
for ($i = 0; $i -lt 12000 -and -not (Test-Path $go); $i++) { Start-Sleep -Milliseconds 10 }
if (-not (Test-Path $go)) { exit 3 }
[void][Vk.Console]::FreeConsole()
if (-not [Vk.Console]::AttachConsole([uint32][IO.File]::ReadAllText($go))) { exit 1 }
[void][Vk.Console]::SetConsoleCtrlHandler([IntPtr]::Zero, $true)
if (-not [Vk.Console]::GenerateConsoleCtrlEvent(0, 0)) { exit 2 }
Start-Sleep 1
'@)
function Read-Shared([string]$path) {
    if (-not (Test-Path $path)) { return '' }
    $stream = New-Object IO.FileStream $path, 'Open', 'Read', 'ReadWrite'
    try { (New-Object IO.StreamReader $stream).ReadToEnd() } finally { $stream.Dispose() }
}
function Test-Cancel([string]$heading, [string]$tag) {
    $ready = "$work\$tag.ready"
    $go = "$work\$tag.go"
    $printed = "$work\$tag.txt"
    $helper = Start-Process $ps "-NoProfile -ExecutionPolicy Bypass -File $sender -ready $ready -go $go" -PassThru -WindowStyle Hidden
    $null = $helper.Handle
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not (Test-Path $ready) -and -not $helper.HasExited -and $clock.Elapsed.TotalSeconds -lt 60) { Start-Sleep -Milliseconds 100 }
    $p = Start-Process $env:ComSpec "/s /c `"`"$app\VasleshKon.bat`" -Action install -NoPrompt -NoAppRestart <nul >`"$printed`" 2>&1`"" -PassThru -WindowStyle Hidden
    $null = $p.Handle
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not $p.HasExited -and $clock.Elapsed.TotalSeconds -lt 60 -and -not (Read-Shared $printed).Contains($heading)) { Start-Sleep -Milliseconds 5 }
    [IO.File]::WriteAllText("$go.tmp", [string]$p.Id)
    Move-Item "$go.tmp" $go
    $sent = if ($helper.WaitForExit(60000)) { $helper.ExitCode } else { $helper.Kill(); -1 }
    $exited = $p.WaitForExit(180000)
    if (-not $exited) { $p.Kill() }
    $text = Read-Shared $printed
    Start-Sleep 3
    $left = @(Compare-Machine $clean (Get-State))
    Add-Check "Ctrl+C at '$heading' cancels and restores" `
        ($sent -eq 0 -and $exited -and $p.ExitCode -ne 0 -and $text.Contains('Setup was cancelled') -and -not $left.Count) `
        ([ordered]@{ sent = $sent; exit = $(if ($exited) { $p.ExitCode }); text = $text; differences = $left })
    if ($left.Count) {
        $null = Invoke-Rewrite '-Action uninstall'
        [IO.File]::WriteAllBytes($hosts, $hostsBytes)
    }
}
Test-Cancel '# Windows service' 'service'
Test-Cancel '# Routing' 'routing'

$failed = @($checks | Where-Object { -not $_.pass }).Count
$result = [ordered]@{
    os = [string][Environment]::OSVersion.Version
    notProven = 'The UAC prompt of the menu: Windows Sandbox cannot show it.'
    checks = $checks
    original = $original
    rewrite = $rewrite
}
[IO.File]::WriteAllText("$out\cli.json", (ConvertTo-Json -InputObject $result -Depth 8))
exit [Math]::Min($failed, 90)
