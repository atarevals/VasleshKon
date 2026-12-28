# Compares long-lived connections through the original and the Rust service on a filtered line.
# Only inside Windows Sandbox and only with the owner's approval. Same payload as live-discord.ps1.
# Opens Discord's public sign-in socket, waits for its greeting and asks for heartbeats. No account.
$ErrorActionPreference = 'Continue'
$ProgressPreference = 'SilentlyContinue'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -or -not (Test-Path C:\vm\payload\source\VasleshKon.ps1)) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 3
}
$out = 'C:\vm\out'
$app = 'C:\VasleshKonApp'
$dir = "$env:ProgramFiles\VasleshKon"
$ps = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
$rounds = 4
$connections = 15

function Say([string]$text) { Write-Output "$(Get-Date -Format HH:mm:ss) $text" }

function Invoke-Original([string]$name, [string]$arguments) {
    $p = Start-Process $ps -PassThru -WindowStyle Hidden -WorkingDirectory $app -RedirectStandardOutput "$out\$name.txt" `
        -RedirectStandardError "$out\$name.err.txt" -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $app\VasleshKon.ps1 $arguments"
    $null = $p.Handle
    if (-not $p.WaitForExit(300000)) { $p.Kill(); Say "$name timed out"; return }
    if ($p.ExitCode) { Say "$name exit $($p.ExitCode)" }
}

function Wait-Task($task, [int]$milliseconds) {
    try { return $task.Wait($milliseconds) -and -not $task.IsFaulted } catch { return $false }
}

function Receive-Text($socket, [int]$milliseconds) {
    $buffer = New-Object 'ArraySegment[byte]' (, (New-Object byte[] 8192))
    $task = $socket.ReceiveAsync($buffer, [Threading.CancellationToken]::None)
    if (-not (Wait-Task $task $milliseconds)) { return $null }
    [Text.Encoding]::UTF8.GetString($buffer.Array, 0, $task.Result.Count)
}

# Returns where one connection stopped: ok, or the step that got no answer within ten seconds.
function Test-Socket {
    $socket = New-Object Net.WebSockets.ClientWebSocket
    $socket.Options.SetRequestHeader('Origin', 'https://discord.com')
    try {
        $connect = $socket.ConnectAsync([Uri]'wss://remote-auth-gateway.discord.gg/?v=2', [Threading.CancellationToken]::None)
        if (-not (Wait-Task $connect 20000)) { return 'connect' }
        if ((Receive-Text $socket 10000) -notmatch 'hello') { return 'hello' }
        $message = New-Object 'ArraySegment[byte]' (, [Text.Encoding]::UTF8.GetBytes('{"op":"heartbeat"}'))
        foreach ($beat in 1..3) {
            $send = $socket.SendAsync($message, [Net.WebSockets.WebSocketMessageType]::Text, $true, [Threading.CancellationToken]::None)
            if (-not (Wait-Task $send 10000)) { return "send $beat" }
            if ((Receive-Text $socket 10000) -notmatch 'heartbeat_ack') { return "heartbeat $beat" }
            Start-Sleep -Milliseconds 700
        }
        'ok'
    } finally { $socket.Dispose() }
}

[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
[Net.ServicePointManager]::DefaultConnectionLimit = 50
for ($i = 0; $i -lt 30 -and -not (Get-NetIPConfiguration | Where-Object IPv4DefaultGateway); $i++) { Start-Sleep 2 }
$adapter = Get-NetIPConfiguration | Where-Object IPv4DefaultGateway | Select-Object -First 1
Set-DnsClientServerAddress -InterfaceIndex $adapter.InterfaceIndex -ServerAddresses 1.1.1.1
Clear-DnsClientCache
$country = (@(curl.exe -s -m 20 https://www.cloudflare.com/cdn-cgi/trace) -match '^loc=') -replace '^loc=', ''
Say "country $country"
if ("$country" -ne 'IR') { Say 'Not confirmed to be in Iran, so nothing was installed.'; exit 10 }

Copy-Item C:\vm\payload\source $app -Recurse
Invoke-Original 'install' '-Action install -NoPrompt -NoAppRestart -Services Discord,Roblox,Wattpad -Tray off'
Copy-Item "$dir\VasleshKon-service.exe" "$app\original-service.exe"
$programs = @{ original = "$app\original-service.exe"; rust = 'C:\vm\payload\rust\vasleshkon-service.exe' }
$results = @{ original = @(); rust = @() }
foreach ($round in 1..$rounds) {
    # Changing the order every round spreads what the line does over both.
    foreach ($phase in $(if ($round % 2) { 'rust', 'original' } else { 'original', 'rust' })) {
        Invoke-Original "$round-$phase-stop" '-Action stop'
        Copy-Item $programs[$phase] "$dir\VasleshKon-service.exe" -Force
        # Both use the same method, so only the programs differ.
        Set-Content "$dir\Data\VasleshKon-strategy.txt" 'v9:split2' -NoNewline -Encoding Ascii
        Remove-Item "$dir\Data\VasleshKon.log" -ErrorAction SilentlyContinue
        Invoke-Original "$round-$phase-start" '-Action start -NoAppRestart'
        Start-Sleep 15
        $found = @(foreach ($i in 1..$connections) { Test-Socket })
        $results[$phase] += $found
        $bad = ($found | Where-Object { $_ -ne 'ok' }) -join ', '
        Say "round $round $phase ok $(@($found -eq 'ok').Count) of $connections $bad"
        Copy-Item "$dir\Data\VasleshKon.log" "$out\$round-$phase.log" -ErrorAction SilentlyContinue
    }
}
foreach ($phase in 'original', 'rust') {
    $groups = ($results[$phase] | Group-Object | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Count)" }) -join ' '
    Say "total $phase $groups"
}
exit 0
