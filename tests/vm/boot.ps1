# Runs inside the sandbox at sign-in. result.json is the done marker, so it is written last.
$out = 'C:\vm\out'
if (Test-Path C:\vm\in\network.txt) {
    for ($i = 0; $i -lt 15 -and -not (Get-NetIPConfiguration | Where-Object IPv4DefaultGateway); $i++) { Start-Sleep 2 }
    if (-not (Get-NetIPConfiguration | Where-Object IPv4DefaultGateway)) {
        # No address from the host's switch, so take one in its network. This changes only the VM.
        $gateway, $prefix = (Get-Content C:\vm\in\network.txt) -split ' '
        $adapter = Get-NetAdapter | Where-Object Status -eq 'Up' | Select-Object -First 1
        New-NetIPAddress -InterfaceIndex $adapter.ifIndex -IPAddress ($gateway -replace '\d+$', '250') -PrefixLength $prefix -DefaultGateway $gateway | Out-Null
        Set-DnsClientServerAddress -InterfaceIndex $adapter.ifIndex -ServerAddresses '1.1.1.1', '8.8.8.8'
        Start-Sleep 5
    }
}
$ps = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
$p = Start-Process -FilePath $ps -PassThru -WindowStyle Hidden `
    -ArgumentList '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File C:\vm\in\script.ps1' `
    -RedirectStandardOutput "$out\stdout.txt" -RedirectStandardError "$out\stderr.txt"
$null = $p.Handle   # Without this, ExitCode is empty after the process ends.
$p.WaitForExit()
[IO.File]::WriteAllText("$out\result.tmp", (@{ exitCode = $p.ExitCode } | ConvertTo-Json -Compress))
Move-Item "$out\result.tmp" "$out\result.json"
