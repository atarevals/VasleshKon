# W10.2: the Windows side of preflight against services this script creates, in a disposable VM.
# Start it only through tests\vm\run.ps1. The payload holds control.exe, the test binary of
# crates/windows/tests/control.rs (cargo test -p vk-windows --test control --no-run).
$ErrorActionPreference = 'Stop'
$tests = 'C:\vm\payload\control.exe'
if (-not (Test-Path $tests)) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 3
}

$work = 'C:\vk'
New-Item -ItemType Directory -Force $work | Out-Null
$checks = New-Object System.Collections.Generic.List[object]
function Add-Check([string]$what, [bool]$ok, $detail) {
    $checks.Add([ordered]@{ check = $what; ok = $ok; detail = [string]$detail })
    Write-Output "$(if ($ok) { 'PASS' } else { 'FAIL' }) $what"
}

# A service that does nothing but run until told to stop. With "hang" it ignores the request.
Add-Type -OutputAssembly "$work\idle.exe" -OutputType ConsoleApplication -ReferencedAssemblies System.ServiceProcess -TypeDefinition @'
public class Idle : System.ServiceProcess.ServiceBase {
    static bool hang;
    static bool slow;
    protected override void OnStart(string[] args) { if (slow) System.Threading.Thread.Sleep(8000); }
    protected override void OnStop() {
        if (hang) System.Threading.Thread.Sleep(120000);
        if (slow) System.Threading.Thread.Sleep(5000);
    }
    public static void Main(string[] args) {
        hang = args.Length > 0 && args[0] == "hang";
        slow = args.Length > 0 && args[0] == "slow";
        Run(new Idle());
    }
}
'@

function New-Idle([string]$name, [string]$start, [string[]]$dependsOn = @(), [string]$argument = '') {
    $options = @{ Name = $name; BinaryPathName = "`"$work\idle.exe`" $argument".Trim(); StartupType = $start }
    if ($dependsOn) { $options.DependsOn = $dependsOn }
    New-Service @options | Out-Null
}
function Get-Idle([string]$name) { Get-CimInstance Win32_Service -Filter "Name='$name'" }
function Invoke-Test([string]$name) {
    $output = & $tests --ignored --exact $name 2>&1 | Out-String
    Add-Check $name ($LASTEXITCODE -eq 0 -and $output -match '1 passed') $output
}

New-Idle VkPreflightConflict Automatic
New-Idle VkPreflightOwner Automatic
New-Idle VkPreflightDisabled Manual
New-Idle VkPreflightBase Manual
New-Idle VkPreflightDependent Manual @('VkPreflightBase')
New-Idle VkPreflightHang Manual @() hang
New-Idle VkPreflightDenied Automatic
foreach ($name in 'Conflict', 'Owner', 'Disabled', 'Dependent', 'Hang', 'Denied') { Start-Service "VkPreflight$name" }
# Running, but already disabled: making it manual would undo the user's choice.
Set-Service VkPreflightDisabled -StartupType Disabled
$before = Get-Idle VkPreflightConflict

Invoke-Test vm_stop_and_disable
$after = Get-Idle VkPreflightConflict
Add-Check 'a conflict is stopped and disabled' ($after.State -eq 'Stopped' -and $after.StartMode -eq 'Disabled') "$($after.State) $($after.StartMode)"
Add-Check 'only its start type changed' ($after.PathName -eq $before.PathName -and $after.StartName -eq $before.StartName -and $after.DisplayName -eq $before.DisplayName) $after.PathName

Invoke-Test vm_stop_and_make_manual
$owner = Get-Idle VkPreflightOwner
$disabled = Get-Idle VkPreflightDisabled
Add-Check 'an automatic port owner becomes manual' ($owner.State -eq 'Stopped' -and $owner.StartMode -eq 'Manual') "$($owner.State) $($owner.StartMode)"
Add-Check 'a disabled one stays disabled' ($disabled.State -eq 'Stopped' -and $disabled.StartMode -eq 'Disabled') "$($disabled.State) $($disabled.StartMode)"

# A service still starting refuses the stop (1061); one someone else is stopping is on its way.
New-Idle VkPreflightStarting Manual @() slow
New-Idle VkPreflightStopping Manual @() slow
Start-Service VkPreflightStopping
& sc.exe stop VkPreflightStopping | Out-Null
& sc.exe start VkPreflightStarting | Out-Null
$states = "$((Get-Idle VkPreflightStarting).State), $((Get-Idle VkPreflightStopping).State)"
Add-Check 'one service is starting and one is stopping' ($states -eq 'Start Pending, Stop Pending') $states
Invoke-Test vm_a_service_that_is_starting_or_stopping_is_waited_for
Add-Check 'both are stopped' ((Get-Service VkPreflightStarting).Status -eq 'Stopped' -and (Get-Service VkPreflightStopping).Status -eq 'Stopped') (Get-Service VkPreflightStarting).Status

Invoke-Test vm_dependents_and_a_hang_are_reported
Add-Check 'a service with dependents and its dependent both keep running' ((Get-Service VkPreflightBase).Status -eq 'Running' -and (Get-Service VkPreflightDependent).Status -eq 'Running') (Get-Service VkPreflightDependent).Status

# An ordinary user may change neither a service nor someone else's process.
$password = ConvertTo-SecureString "Vk!$([guid]::NewGuid().ToString('N'))" -AsPlainText -Force
New-LocalUser vkplain -Password $password | Out-Null
Add-LocalGroupMember -Group 'Users' -Member vkplain
Copy-Item $tests "$env:PUBLIC\control.exe"
# A SYSTEM process: a secondary logon shares this session's logon SID, so our own would not do.
# Another user's process starts with the machine's variables, not ours.
[Environment]::SetEnvironmentVariable('VK_SYSTEM_PID', "$((Get-Idle VkPreflightDenied).ProcessId)", 'Machine')
$run = Start-Process "$env:PUBLIC\control.exe" -ArgumentList '--ignored --exact vm_an_ordinary_user_is_told_why' `
    -Credential (New-Object pscredential 'vkplain', $password) -WorkingDirectory $env:PUBLIC `
    -RedirectStandardOutput "$work\denied.out" -RedirectStandardError "$work\denied.err" -PassThru -Wait
$denied = Get-Content "$work\denied.out" -Raw
Add-Check 'without elevation every change reports access denied' ($run.ExitCode -eq 0 -and $denied -match '1 passed') $denied
$kept = Get-Idle VkPreflightDenied
Add-Check 'and nothing changed' ($kept.State -eq 'Running' -and $kept.StartMode -eq 'Auto') "$($kept.State) $($kept.StartMode)"

ConvertTo-Json -InputObject $checks.ToArray() -Depth 4 | Set-Content 'C:\vm\out\preflight.json' -Encoding UTF8
exit $(if ($checks | Where-Object { -not $_.ok }) { 1 } else { 0 })
