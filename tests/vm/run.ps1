#Requires -Version 7
# Run one script in a disposable Windows Sandbox and exit with its exit code.
# 124: the script timed out. 125: the harness failed. 126: a sandbox VM is still active, before or after the run.
param(
    [Parameter(Mandatory)][string]$Script,
    [string]$Payload = '',
    [string]$Results = "E:\AI\Claude\Temp\vk-vm\$([guid]::NewGuid().ToString('N'))",
    [int]$TimeoutSeconds = 600,
    [int]$LockTimeoutSeconds = 3600,
    [int]$IdleTimeoutSeconds = 180,
    [switch]$Network   # Real internet through the host. Off unless the owner approved the test.
)
$ErrorActionPreference = 'Stop'

$lease = 'E:\AI\Cache\vk\sandbox-lease.txt'   # ID of the VM this harness owns, written before the VM starts.

function Write-Vm([string]$message) { [Console]::Error.WriteLine("vm: $message") }

function Invoke-Wsb([string[]]$Arguments, [int]$Seconds = 120) {
    $info = [Diagnostics.ProcessStartInfo]::new((Get-Command wsb.exe -CommandType Application).Source)
    $info.RedirectStandardOutput = $info.RedirectStandardError = $true
    foreach ($a in $Arguments) { $info.ArgumentList.Add($a) }
    $p = [Diagnostics.Process]::Start($info)
    $stdout = $p.StandardOutput.ReadToEndAsync()
    $stderr = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit($Seconds * 1000)) { throw "wsb $($Arguments[0]) did not return in $Seconds seconds." }
    if ($p.ExitCode) { throw "wsb $($Arguments[0]) failed with $($p.ExitCode): $($stdout.Result) $($stderr.Result)" }
    return $stdout.Result
}

function Get-SandboxIds { @((Invoke-Wsb 'list', '--raw' | ConvertFrom-Json).WindowsSandboxEnvironments | ForEach-Object { [string]$_.Id }) }

# WindowsSandboxServer is left out: it is the VM manager, outlives idle VMs and starts with every wsb command.
# vmmemWindowsSandbox is the VM itself and stays when the manager dies and wsb no longer lists the VM.
function Get-ActiveSandbox {
    $names = 'vmmemWindowsSandbox', 'WindowsSandbox', 'WindowsSandboxClient', 'WindowsSandboxRemoteSession'
    @(Get-Process -Name $names -ErrorAction SilentlyContinue | ForEach-Object { "$($_.ProcessName) (PID $($_.Id))" }) +
        @(Get-SandboxIds | ForEach-Object { "sandbox $_" })
}

function Wait-SandboxIdle([int]$Seconds) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (@(Get-ActiveSandbox).Count) {
        if ($clock.Elapsed.TotalSeconds -ge $Seconds) { return $false }
        # The window can outlive its VM. With no VM left it shows nothing, so ask it to close.
        if (-not (Get-Process vmmemWindowsSandbox -ErrorAction SilentlyContinue) -and -not @(Get-SandboxIds).Count) {
            Get-Process WindowsSandboxRemoteSession -ErrorAction SilentlyContinue | ForEach-Object { $null = $_.CloseMainWindow() }
        }
        Start-Sleep -Seconds 1
    }
    return $true
}

# Stops only the VM with this ID. Never kill processes here: killing the manager orphans the VM.
function Stop-OwnedSandbox([string]$id) {
    if (@(Get-SandboxIds) -contains $id) { Invoke-Wsb 'stop', '--id', $id, '--raw' | Out-Null }
    if (-not (Wait-SandboxIdle $IdleTimeoutSeconds)) { return $false }
    Remove-Item -LiteralPath $lease -ErrorAction SilentlyContinue
    return $true
}

function Get-Configuration([string]$in, [string]$out) {
    $folders = @(@($in, 'C:\vm\in', 'true'), @($out, 'C:\vm\out', 'false'))
    if ($Payload) { $folders += , @((Resolve-Path -LiteralPath $Payload).ProviderPath, 'C:\vm\payload', 'true') }
    $mapped = foreach ($f in $folders) {
        $hostPath = [Security.SecurityElement]::Escape([IO.Path]::GetFullPath($f[0]))
        "<MappedFolder><HostFolder>$hostPath</HostFolder><SandboxFolder>$($f[1])</SandboxFolder><ReadOnly>$($f[2])</ReadOnly></MappedFolder>"
    }
    $networking = "<Networking>$($Network ? 'Enable' : 'Disable')</Networking>"
    $off = foreach ($n in 'VGpu', 'AudioInput', 'VideoInput', 'ClipboardRedirection', 'PrinterRedirection') { "<$n>Disable</$n>" }
    $command = 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\vm\in\boot.ps1'
    "<Configuration>$networking$(-join $off)<MappedFolders>$(-join $mapped)</MappedFolders><LogonCommand><Command>$command</Command></LogonCommand></Configuration>"
}

$mutex = [Threading.Mutex]::new($false, 'Global\VasleshKon-WindowsSandbox')
$locked = $false
$id = ''
$code = 125
try {
    if ((Test-Path -LiteralPath $Results) -and @(Get-ChildItem -LiteralPath $Results -Force).Count) {
        throw "the results folder is not empty: $Results"
    }
    $in = Join-Path $Results 'in'
    $out = Join-Path $Results 'out'
    New-Item -ItemType Directory -Path $in, $out | Out-Null
    Copy-Item -LiteralPath $Script -Destination (Join-Path $in 'script.ps1')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'boot.ps1') -Destination $in
    if ($Network) {
        # boot.ps1 uses this when the VM gets no address of its own, which a VPN on the host can cause.
        $switch = Get-NetIPAddress -InterfaceAlias 'vEthernet (Default Switch)' -AddressFamily IPv4 | Select-Object -First 1
        Set-Content -LiteralPath (Join-Path $in 'network.txt') "$($switch.IPAddress) $($switch.PrefixLength)"
    }
    $configuration = Get-Configuration $in $out

    try { $locked = $mutex.WaitOne($LockTimeoutSeconds * 1000) }
    catch [Threading.AbandonedMutexException] { $locked = $true }   # The previous run was killed. Its lease is handled below.
    if (-not $locked) { throw "another run held the sandbox for more than $LockTimeoutSeconds seconds." }

    if (Test-Path -LiteralPath $lease) {
        Write-Vm 'an earlier run did not finish. Stopping the sandbox it started.'
        $null = Stop-OwnedSandbox (Get-Content -LiteralPath $lease -Raw).Trim()
    }
    if (-not (Wait-SandboxIdle $IdleTimeoutSeconds)) {
        $code = 126
        throw "not starting. Still active: $((Get-ActiveSandbox) -join ', ')"
    }

    New-Item -ItemType Directory -Force (Split-Path $lease) | Out-Null
    $id = [guid]::NewGuid().ToString()
    Set-Content -LiteralPath $lease $id
    Write-Host "vm: sandbox $id, results in $Results"
    Invoke-Wsb 'start', '--id', $id, '--config', $configuration, '--raw' 300 | Out-Null
    # The logon command runs only once a desktop session is connected.
    Start-Process -FilePath (Get-Command wsb.exe -CommandType Application).Source -ArgumentList 'connect', '--id', $id -WindowStyle Hidden

    $done = Join-Path $out 'result.json'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not (Test-Path -LiteralPath $done)) {
        if ($clock.Elapsed.TotalSeconds -ge $TimeoutSeconds) { $code = 124; throw "no result after $TimeoutSeconds seconds." }
        if (@(Get-SandboxIds) -notcontains $id) { throw 'the sandbox closed before it returned a result.' }
        Start-Sleep -Seconds 1
    }
    $code = [int](Get-Content -LiteralPath $done -Raw | ConvertFrom-Json).exitCode
} catch {
    Write-Vm $_.Exception.Message
} finally {
    if ($id) {
        $stopped = $false
        try { $stopped = Stop-OwnedSandbox $id } catch { Write-Vm $_.Exception.Message }
        if (-not $stopped) {
            Write-Vm "sandbox $id did not shut down. The run itself ended with $code."
            $code = 126
        }
    }
    if ($locked) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
}
exit $code
