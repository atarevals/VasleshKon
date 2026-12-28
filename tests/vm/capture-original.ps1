# Runs the original product inside a disposable VM and records its output, exit codes and machine state.
# After every step it also compares the original statusjson with the Rust one, in compare.json.
# Start it only through run.ps1. The payload holds original\ (a copy of VasleshKon-Source) and rust\vasleshkon-service.exe.
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -or -not (Test-Path 'C:\vm\payload\original\VasleshKon.ps1')) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 3
}
$out = 'C:\vm\out'
$app = 'C:\VasleshKonApp'
$installed = "$env:ProgramFiles\VasleshKon"
$ps = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
$hosts = "$env:SystemRoot\System32\drivers\etc\hosts"
Copy-Item 'C:\vm\payload\original' $app -Recurse
Copy-Item 'C:\vm\payload\rust' 'C:\rust' -Recurse

function Get-Files([string]$root) {
    if (-not (Test-Path -LiteralPath $root)) { return @() }
    @(Get-ChildItem -LiteralPath $root -Recurse -File -Force | ForEach-Object {
        $_.FullName.Substring($root.Length + 1).Replace('\', '/') } | Sort-Object)
}

function Get-Sddl([string]$path) { if (Test-Path -LiteralPath $path) { (Get-Acl -LiteralPath $path).Sddl } else { $null } }

function Get-State {
    $service = Get-CimInstance Win32_Service -Filter "Name='VasleshKonProxy'"
    $names = @{}
    Get-Process | ForEach-Object { $names[[int]$_.Id] = $_.ProcessName }
    [ordered]@{
        service = $(if ($service) { [ordered]@{
            state = $service.State; startMode = $service.StartMode; account = $service.StartName; path = $service.PathName
            displayName = $service.DisplayName
            recovery = (@(& sc.exe qfailure VasleshKonProxy) -join "`n").Trim()
            sddl = (@(& sc.exe sdshow VasleshKonProxy) -join '').Trim()
        } })
        tasks = @(Get-ScheduledTask | Where-Object TaskName -like 'VasleshKon*' | Sort-Object TaskName | ForEach-Object { [ordered]@{
            name = $_.TaskName; state = [string]$_.State; xml = (Export-ScheduledTask -TaskName $_.TaskName -TaskPath $_.TaskPath)
        } })
        # Latin-1 maps every byte to one character, so this text is the exact file.
        hosts = $(if (Test-Path $hosts) { [IO.File]::ReadAllText($hosts, [Text.Encoding]::GetEncoding(28591)) })
        hostsBackup = Test-Path "$hosts.VasleshKon.bak"
        hostsSddl = Get-Sddl $hosts
        nrpt = @(Get-DnsClientNrptRule | ForEach-Object { [ordered]@{
            namespace = @($_.Namespace); servers = @($_.NameServers | ForEach-Object { "$_" }); comment = $_.Comment; displayName = $_.DisplayName } })
        acl = [ordered]@{
            install = Get-Sddl $installed; data = Get-Sddl "$installed\Data"
            exe = Get-Sddl "$installed\VasleshKon-service.exe"; config = Get-Sddl "$installed\service.conf"
        }
        config = $(if (Test-Path "$installed\service.conf") { [IO.File]::ReadAllText("$installed\service.conf") })
        installedFiles = @(Get-Files $installed)
        appFiles = @(Get-Files $app | Where-Object { $_ -notmatch '/' })
        processes = @(Get-Process | Where-Object ProcessName -like 'VasleshKon*' | Sort-Object SessionId | ForEach-Object { [ordered]@{ name = $_.ProcessName; session = $_.SessionId } })
        tcp = @(Get-NetTCPConnection -State Listen | ForEach-Object { [ordered]@{ address = $_.LocalAddress; port = $_.LocalPort; process = $names[[int]$_.OwningProcess] } } |
            Where-Object { $_.port -in 53, 80, 443, 44380 -or $_.process -like 'VasleshKon*' })
        udp = @(Get-NetUDPEndpoint | ForEach-Object { [ordered]@{ address = $_.LocalAddress; port = $_.LocalPort; process = $names[[int]$_.OwningProcess] } } |
            Where-Object { $_.port -eq 53 -or $_.process -like 'VasleshKon*' })
    }
}

$comparisons = New-Object System.Collections.Generic.List[object]
# Windows PowerShell gives a single rule no Count, so the original never sees its only DNS rule. Rust tells the truth.
$expected = @{
    "DNS rule with comment 'VasleshKon'" = 'dns: original Boolean false, rust Boolean true'
    "DNS rule with comment 'VasleshKon', ordinary user" = 'dns: original Boolean false, rust Boolean true'
}
# Both sides run as the current user, one after the other, with no change in between.
$compareStatus = {
    param([string]$ps, [string]$app, [string]$work)
    function Get-Shape([string]$text) {
        try { $value = $text | ConvertFrom-Json } catch { return $null }
        foreach ($p in $value.PSObject.Properties) {
            [pscustomobject]@{ name = $p.Name; type = $(if ($null -eq $p.Value) { 'null' } else { $p.Value.GetType().Name }); value = (ConvertTo-Json -Compress -InputObject $p.Value) }
        }
    }
    $result = [ordered]@{ elevated = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators') }
    $sides = [ordered]@{
        original = @($ps, "-NoProfile -ExecutionPolicy Bypass -File $app\VasleshKon.ps1 -Action statusjson")
        rust = @('C:\rust\vasleshkon-service.exe', 'statusjson')
    }
    foreach ($side in $sides.Keys) {
        $p = Start-Process -FilePath $sides[$side][0] -ArgumentList $sides[$side][1] -PassThru -WindowStyle Hidden `
            -RedirectStandardOutput "$work\$side.out" -RedirectStandardError "$work\$side.err"
        $null = $p.Handle
        if (-not $p.WaitForExit(120000)) { $p.Kill(); $p.WaitForExit() }
        $result[$side] = [ordered]@{ exitCode = $p.ExitCode; stdout = [IO.File]::ReadAllText("$work\$side.out"); stderr = [IO.File]::ReadAllText("$work\$side.err") }
    }
    $a = @(Get-Shape $result.original.stdout); $b = @(Get-Shape $result.rust.stdout)
    $mismatches = @()
    if ($result.original.exitCode -ne $result.rust.exitCode) { $mismatches += "exit code: original $($result.original.exitCode), rust $($result.rust.exitCode)" }
    if (($a.name -join ',') -cne ($b.name -join ',')) { $mismatches += "field order: original $($a.name -join ','), rust $($b.name -join ',')" }
    foreach ($x in $a) {
        $y = $b | Where-Object name -ceq $x.name
        if ($y -and ($x.type -cne $y.type -or $x.value -cne $y.value)) { $mismatches += "$($x.name): original $($x.type) $($x.value), rust $($y.type) $($y.value)" }
    }
    $result.fields = $a.Count
    $result.sameText = $result.original.stdout.Trim() -ceq $result.rust.stdout.Trim()
    $result.mismatches = $mismatches
    return $result
}
function Compare-Status([string]$name) {
    $result = & $compareStatus $ps $app $env:TEMP
    $comparisons.Add([ordered]@{ after = $name; result = $result })
    Write-Output "  compare $name fields $($result.fields) same text $($result.sameText) mismatches $($result.mismatches.Count)"
}
# Sandbox gives even a limited task the full administrator token, so the unelevated run needs an ordinary user.
$password = ConvertTo-SecureString "Vm-$([guid]::NewGuid())" -AsPlainText -Force
New-LocalUser -Name 'vkuser' -Password $password | Out-Null
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member 'vkuser'
$ordinary = New-Object Management.Automation.PSCredential 'vkuser', $password
function Compare-StatusOrdinary([string]$name) {
    $work = 'C:\Users\Public\vk-ordinary'
    New-Item -ItemType Directory -Force $work | Out-Null
    & icacls.exe $work /grant '*S-1-5-32-545:(OI)(CI)M' | Out-Null
    Get-ChildItem $work | Remove-Item
    Set-Content "$work\run.ps1" "`$r = & {$compareStatus} '$ps' '$app' '$work'`n`$r | ConvertTo-Json -Depth 6 | Set-Content '$work\result.json' -Encoding UTF8" -Encoding UTF8
    $p = Start-Process -FilePath $ps -Credential $ordinary -WorkingDirectory $work -PassThru -WindowStyle Hidden `
        -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $work\run.ps1"
    $null = $p.Handle
    if (-not $p.WaitForExit(240000)) { $p.Kill() }
    $result = $(if (Test-Path "$work\result.json") { Get-Content "$work\result.json" -Raw | ConvertFrom-Json } else { [ordered]@{ mismatches = @('the ordinary user run returned nothing') } })
    $comparisons.Add([ordered]@{ after = "$name, ordinary user"; result = $result })
    Write-Output "  compare $name as ordinary user: elevated $($result.elevated) fields $($result.fields) same text $($result.sameText) mismatches $(@($result.mismatches).Count)"
}
$steps = New-Object System.Collections.Generic.List[object]
function Invoke-Step([string]$name, [string]$arguments) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process -FilePath $ps -PassThru -WindowStyle Hidden -WorkingDirectory $app `
        -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $app\VasleshKon.ps1 $arguments" `
        -RedirectStandardOutput "$out\step.out" -RedirectStandardError "$out\step.err"
    $null = $p.Handle
    $exited = $p.WaitForExit(180000)
    if (-not $exited) { $p.Kill(); $p.WaitForExit() }
    $clock.Stop()
    $text = [IO.File]::ReadAllText("$out\step.out")
    $json = $null
    if ($arguments -like '*statusjson*') { try { $json = $text | ConvertFrom-Json } catch { } }
    $steps.Add([ordered]@{
        name = $name; arguments = $arguments; timedOut = -not $exited; exitCode = $(if ($exited) { $p.ExitCode }); milliseconds = $clock.ElapsedMilliseconds
        stdout = $text; stderr = [IO.File]::ReadAllText("$out\step.err"); json = $json; after = Get-State
    })
    Write-Output "$name exit $($p.ExitCode) in $($clock.ElapsedMilliseconds) ms"
    Compare-Status $name
}

$before = Get-State
Invoke-Step 'status-fresh' '-Action statusjson'
Invoke-Step 'install' '-Action install -NoPrompt'
Invoke-Step 'status-installed' '-Action statusjson'
Compare-StatusOrdinary 'status-installed'
# Without a network the original adds its DNS rule, fails its own check and removes it again. Add one by hand.
foreach ($comment in 'VasleshKon', 'someone else') {
    Add-DnsClientNrptRule -Namespace 'discord.com', '.discord.com' -NameServers '127.53.53.53' -Comment $comment -DisplayName 'VasleshKon:Discord' | Out-Null
    Compare-Status "DNS rule with comment '$comment'"
    if ($comment -eq 'VasleshKon') { Compare-StatusOrdinary "DNS rule with comment '$comment'" }
    Get-DnsClientNrptRule | ForEach-Object { Remove-DnsClientNrptRule -Name $_.Name -Force }
}
Compare-Status 'DNS rules removed'
Invoke-Step 'install-again' '-Action install -NoPrompt'
Invoke-Step 'stop' '-Action stop'
Invoke-Step 'status-stopped' '-Action statusjson'
Invoke-Step 'start' '-Action start'
Invoke-Step 'stop-for-conflict' '-Action stop'
$listener = Start-Process $ps -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile -Command "$l = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 443); $l.Start(); Start-Sleep 600"'
for ($i = 0; $i -lt 40 -and -not (Get-NetTCPConnection -State Listen -LocalPort 443 -ErrorAction SilentlyContinue | Where-Object OwningProcess -eq $listener.Id); $i++) { Start-Sleep -Milliseconds 500 }
Invoke-Step 'status-port-busy' '-Action statusjson'
Invoke-Step 'install-port-busy' '-Action install -NoPrompt'
Stop-Process -Id $listener.Id -Force
Start-Sleep 1
Invoke-Step 'start-after-conflict' '-Action start'
Invoke-Step 'uninstall' '-Action uninstall'
Invoke-Step 'status-removed' '-Action statusjson'

$raw = [ordered]@{
    environment = [ordered]@{
        os = [string][Environment]::OSVersion.Version; edition = (Get-CimInstance Win32_OperatingSystem).Caption
        powershell = [string]$PSVersionTable.PSVersion; is64Bit = [Environment]::Is64BitProcess
        elevated = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators')
        user = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
        adaptersUp = @(Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object Status -eq 'Up').Count
    }
    before = $before
    steps = $steps
} | ConvertTo-Json -Depth 12
$unexpected = 0
foreach ($c in $comparisons) {
    $c.expected = [string]$expected[$c.after]
    if ((@($c.result.mismatches) -join '; ') -cne $c.expected -or $c.result.fields -ne 17) { $unexpected++; Write-Output "UNEXPECTED after $($c.after): $(@($c.result.mismatches) -join '; ')" }
}
[IO.File]::WriteAllText("$out\compare.json", (($comparisons | ConvertTo-Json -Depth 8) -replace 'PID \d+', 'PID <PID>'))
Remove-Item "$out\step.out", "$out\step.err"
[IO.File]::WriteAllText("$out\raw.json", $raw)

# Only values that change from run to run are masked.
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.AccountDomainSid.Value
$clean = $raw.Replace($sid, '<MACHINE-SID>') -replace [regex]::Escape($env:COMPUTERNAME), '<MACHINE>' `
    -replace '(# Installed: )\d{4}-\d\d-\d\d \d\d:\d\d', '$1<TIME>' -replace '\d{4}-\d\d-\d\d[T ]\d\d:\d\d(:\d\d)?(\.\d+)?(Z|[+-]\d\d:\d\d)?', '<TIME>' `
    -replace 'PID \d+', 'PID <PID>'
[IO.File]::WriteAllText("$out\capture.json", $clean)
exit $unexpected
