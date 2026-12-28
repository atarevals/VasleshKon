# W11.3: the DNS rule and system DNS, compared with the original's cmdlets and scripts, without internet.
# Start it only through run.ps1. The payload holds dns-test.exe and original\ (a copy of VasleshKon-Source).
# The exit code is the number of failed checks.
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -or -not (Test-Path 'C:\vm\payload\dns-test.exe')) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 3
}
$work = 'C:\vk'
New-Item -ItemType Directory -Force $work | Out-Null
Copy-Item 'C:\vm\payload\dns-test.exe' $work
Copy-Item 'C:\vm\payload\original' "$work\app" -Recurse
$ps = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
# The original keeps its backup beside its script, so both programs use the same file.
$backup = "$work\app\VasleshKon-sysdns.json"
$script:failed = 0
function Invoke-Program([string]$file, [string]$arguments) {
    $p = Start-Process $file $arguments -PassThru -WindowStyle Hidden -RedirectStandardOutput "$work\out.txt" -RedirectStandardError "$work\err.txt"
    $null = $p.Handle
    if (-not $p.WaitForExit(120000)) { $p.Kill(); $p.WaitForExit() }
    [pscustomobject]@{ code = $p.ExitCode; text = ([IO.File]::ReadAllText("$work\out.txt") + [IO.File]::ReadAllText("$work\err.txt")).Trim() }
}
function Invoke-Test([string]$arguments) { Invoke-Program "$work\dns-test.exe" $arguments }
function Invoke-Original([string]$action) { Invoke-Program $ps "-NoProfile -ExecutionPolicy Bypass -File $work\app\VasleshKon.ps1 -Action $action" }
function Add-Check([string]$what, [bool]$ok, $detail) {
    Write-Output "$(if ($ok) { 'PASS' } else { 'FAIL' }) $what"
    if (-not $ok) { $script:failed++; Write-Output "     $detail" }
}
function Get-Ours { @(Get-DnsClientNrptRule -ErrorAction SilentlyContinue | Where-Object Comment -eq 'VasleshKon') }
function Test-Foreign { @(Get-DnsClientNrptRule | Where-Object { $_.Comment -eq 'Company VPN' -and $_.Namespace -eq '.corp.example' -and $_.NameServers -eq '10.1.1.1' }).Count -eq 1 }
# The call in the original's Set-DnsRules.
function Add-OriginalRule { Add-DnsClientNrptRule -Namespace 'discord.com', '.discord.com' -NameServers '127.53.53.53' -Comment 'VasleshKon' -DisplayName 'VasleshKon:Discord' | Out-Null }

# A rule of someone else, which must survive everything below.
Add-DnsClientNrptRule -Namespace '.corp.example' -NameServers '10.1.1.1' -Comment 'Company VPN' | Out-Null

$set = Invoke-Test 'set-rules Discord,Roblox'
$rules = @(Get-Ours)   # A single CIM object has no Count in Windows PowerShell.
Add-Check 'one rule, as the original writes it' ($set.code -eq 0 -and $rules.Count -eq 1 -and
    $rules[0].DisplayName -eq 'VasleshKon:Discord,Roblox' -and $rules[0].NameServers -eq '127.53.53.53' -and
    $rules[0].Namespace -contains 'discord.com' -and $rules[0].Namespace -contains '.roblox.com') "$($set.text) $($rules | Out-String)"
$again = Invoke-Test 'set-rules Discord'
Add-Check 'a new selection replaces it' (@(Get-Ours).Count -eq 1 -and @(Get-Ours)[0].DisplayName -eq 'VasleshKon:Discord') $again.text
$listed = Invoke-Test 'rules'
Add-Check 'our reader sees both rules' ($listed.text -match 'VasleshKon:Discord' -and $listed.text -match 'Company VPN') $listed.text
$removed = Invoke-Test 'remove-rules'
Add-Check 'removal leaves only the foreign rule' ($removed.text -eq '[]' -and @(Get-Ours).Count -eq 0 -and (Test-Foreign)) $removed.text

$null = Invoke-Test 'set-rules Wattpad'
$count = @(Get-Ours).Count
Get-Ours | ForEach-Object { Remove-DnsClientNrptRule -Name $_.Name -Force }
Add-Check 'the original can remove our rule' ($count -eq 1 -and @(Get-Ours).Count -eq 0 -and (Test-Foreign)) "rules before: $count"
Add-OriginalRule
$removed = Invoke-Test 'remove-rules'
Add-Check 'we can remove the rule of the original' ($removed.code -eq 0 -and $removed.text -eq '[]' -and @(Get-Ours).Count -eq 0 -and (Test-Foreign)) $removed.text
Add-OriginalRule
$replaced = Invoke-Test 'set-rules Roblox'
Add-Check 'we can replace the rule of the original' ($replaced.code -eq 0 -and @(Get-Ours).Count -eq 1 -and @(Get-Ours)[0].DisplayName -eq 'VasleshKon:Roblox' -and (Test-Foreign)) $replaced.text
$null = Invoke-Test 'remove-rules'

# System DNS
$none = Invoke-Test "cloudflare $backup"
Add-Check 'without an active adapter nothing is changed' ($none.text -eq 'NoAdapter' -and -not (Test-Path $backup)) $none.text

# The sandbox has no adapter without a network. Windows brings a driver for one that needs no hardware.
Add-Type @'
using System; using System.ComponentModel; using System.Runtime.InteropServices; using System.Text;
public static class Loopback {
    [StructLayout(LayoutKind.Sequential)] struct Info { public int Size; public Guid Class; public uint Instance; public IntPtr Reserved; }
    [DllImport("setupapi.dll", SetLastError = true)] static extern IntPtr SetupDiCreateDeviceInfoList(ref Guid c, IntPtr w);
    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool SetupDiCreateDeviceInfoW(IntPtr s, string n, ref Guid c, string d, IntPtr w, int f, ref Info i);
    [DllImport("setupapi.dll", SetLastError = true)] static extern bool SetupDiSetDeviceRegistryPropertyW(IntPtr s, ref Info i, int p, byte[] b, int n);
    [DllImport("setupapi.dll", SetLastError = true)] static extern bool SetupDiCallClassInstaller(int f, IntPtr s, ref Info i);
    [DllImport("newdev.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool UpdateDriverForPlugAndPlayDevicesW(IntPtr w, string id, string inf, int f, out bool reboot);
    static void Check(bool ok, string step) { if (!ok) throw new Exception(step + ": " + new Win32Exception(Marshal.GetLastWin32Error()).Message); }
    public static void Add(string inf) {
        Guid net = new Guid("4d36e972-e325-11ce-bfc1-08002be10318"); const string id = "*MSLOOP"; bool reboot;
        IntPtr set = SetupDiCreateDeviceInfoList(ref net, IntPtr.Zero);
        Info info = new Info(); info.Size = Marshal.SizeOf(typeof(Info));
        Check(SetupDiCreateDeviceInfoW(set, "Net", ref net, null, IntPtr.Zero, 1, ref info), "create");
        byte[] ids = Encoding.Unicode.GetBytes(id + "\0\0");
        Check(SetupDiSetDeviceRegistryPropertyW(set, ref info, 1, ids, ids.Length), "name");
        Check(SetupDiCallClassInstaller(0x19, set, ref info), "register");
        Check(UpdateDriverForPlugAndPlayDevicesW(IntPtr.Zero, id, inf, 1, out reboot), "driver");
    }
}
'@
[Loopback]::Add("$env:SystemRoot\INF\netloop.inf")
for ($i = 0; $i -lt 60 -and -not ($adapter = Get-NetAdapter | Where-Object { $_.InterfaceDescription -match 'KM-TEST' -and $_.Status -eq 'Up' }); $i++) { Start-Sleep -Milliseconds 500 }
if (-not $adapter) { throw 'the test adapter did not come up' }
$lan = 'Test LAN'   # The original skips adapters with Loopback in their name.
$adapter | Rename-NetAdapter -NewName $lan
$index = $adapter.ifIndex
New-NetIPAddress -InterfaceIndex $index -IPAddress '10.9.9.1' -PrefixLength 24 -DefaultGateway '10.9.9.254' | Out-Null
New-NetIPAddress -InterfaceIndex $index -IPAddress '1.1.1.1' -PrefixLength 32 | Out-Null
Start-Sleep 5   # Windows first checks that nobody else has the addresses.
$own = '10.9.9.9', '10.9.9.8'
function Get-V4 { (Get-DnsClientServerAddress -InterfaceIndex $index -AddressFamily IPv4).ServerAddresses -join ',' }
# Empty when the servers are automatic.
function Get-ByHand { [string](Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\$($adapter.InterfaceGuid)").NameServer }
function Reset-Lan { Set-DnsClientServerAddress -InterfaceIndex $index -ServerAddresses $own; Remove-Item $backup -ErrorAction SilentlyContinue }
Add-Check 'the test adapter is up' ((Get-NetAdapter -Name $lan).HardwareInterface) (Invoke-Test 'adapters').text

# The single call that everything below depends on, compared with Windows' own cmdlet.
function Get-Family([string]$family) { (Get-DnsClientServerAddress -InterfaceIndex $index -AddressFamily $family).ServerAddresses -join ',' }
function Test-ByHand([string]$stack) { [bool](Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Services\$stack\Parameters\Interfaces\$($adapter.InterfaceGuid)").NameServer }
Set-DnsClientServerAddress -InterfaceIndex $index -ResetServerAddresses
foreach ($f in @(@('v4', 'IPv4', 'Tcpip', '10.9.9.5', '10.9.9.6 10.9.9.7'), @('v6', 'IPv6', 'Tcpip6', 'fd00:9::5', 'fd00:9::6 fd00:9::7'))) {

    foreach ($step in @(@('set', $f[3]), @('change', $f[4]), @('reset', ''))) {
        $r = Invoke-Test "servers $($adapter.InterfaceGuid) $($f[0]) $($step[1])".Trim()
        $now = Get-Family $f[1]
        $byHand = Test-ByHand $f[2]
        $ok = if ($step[1]) { $byHand -and $now -eq ($step[1] -replace ' ', ',') } else { -not $byHand }
        Add-Check "$($step[0]) $($f[1]) servers, as Windows' cmdlet sees them" ($r.code -eq 0 -and $ok) "exit $($r.code): $($r.text); servers $now; by hand $byHand"
    }
}

# Windows resets both families, whichever one is asked for. restore depends on that: it resets first and sets afterwards.
foreach ($f in @(@('v6', 'IPv6', 'IPv4', '10.9.9.5', 'fd00:9::5'), @('v4', 'IPv4', 'IPv6', 'fd00:9::5', '10.9.9.5'))) {
    $seen = foreach ($tool in 'ours', 'windows') {
        Set-DnsClientServerAddress -InterfaceIndex $index -ResetServerAddresses
        Set-DnsClientServerAddress -InterfaceIndex $index -ServerAddresses $f[4]
        Set-DnsClientServerAddress -InterfaceIndex $index -ServerAddresses $f[3]
        $before = "$(Get-Family 'IPv4') / $(Get-Family 'IPv6')"
        if ($tool -eq 'ours') { $r = Invoke-Test "servers $($adapter.InterfaceGuid) $($f[0])" }
        else { Get-DnsClientServerAddress -InterfaceIndex $index -AddressFamily $f[1] | Set-DnsClientServerAddress -ResetServerAddresses }
        [pscustomobject]@{ byHand = (Test-ByHand 'Tcpip') -or (Test-ByHand 'Tcpip6'); text = "$tool before $before after $(Get-Family 'IPv4') / $(Get-Family 'IPv6')" }
    }
    Add-Check "resetting $($f[1]) also resets $($f[2]), as Windows' own cmdlet does" ($r.code -eq 0 -and -not $seen[0].byHand -and -not $seen[1].byHand) "$($r.text); $($seen[0].text); $($seen[1].text)"
}

Reset-Lan
$r = Invoke-Test "cloudflare $backup"
Add-Check 'an unanswered change is undone' ($r.text -eq 'NotAnswering { unrestored: [] }' -and (Get-V4) -eq ($own -join ',') -and -not (Test-Path $backup)) "$($r.text) $(Get-V4)"

Reset-Lan
Set-DnsClientServerAddress -InterfaceIndex $index -ServerAddresses '1.1.1.1', '1.0.0.1'
[IO.File]::WriteAllText($backup, 'not json')
$r = Invoke-Test "restore $backup"
Add-Check 'a damaged backup is an error and is kept' ($r.code -ne 0 -and $r.text -match 'damaged' -and (Test-Path $backup) -and (Get-V4) -eq '1.1.1.1,1.0.0.1') "$($r.code) $($r.text)"
$items = @(@{ ifIndex = 9999; name = 'Gone'; v4 = @('10.8.8.8'); v6 = @() }, @{ ifIndex = $index; name = $lan; v4 = $own; v6 = @() })
[IO.File]::WriteAllText($backup, (ConvertTo-Json -InputObject $items -Depth 4))
$r = Invoke-Test "restore $backup"
Add-Check 'a partial restore is an error that names the adapter and keeps the backup' ($r.code -ne 0 -and $r.text -match 'Gone: the adapter is gone' -and (Test-Path $backup) -and (Get-V4) -eq ($own -join ',')) "$($r.code) $($r.text) $(Get-V4)"
Remove-Item $backup
Set-DnsClientServerAddress -InterfaceIndex $index -ServerAddresses '1.1.1.1', '1.0.0.1'
$r = Invoke-Test "restore $backup"
Add-Check 'without a backup Cloudflare goes back to automatic' ($r.code -eq 0 -and (Get-ByHand) -eq '') "$($r.code) $($r.text) $(Get-ByHand)"

# Now something answers at 1.1.1.1, so the change stays.
Set-Content "$work\answer.ps1" @'
$u = New-Object Net.Sockets.UdpClient (New-Object Net.IPEndPoint ([Net.IPAddress]::Parse('1.1.1.1')), 53)
Set-Content C:\vk\answering 1
while ($true) {
    $from = New-Object Net.IPEndPoint ([Net.IPAddress]::Any), 0
    try { $q = $u.Receive([ref]$from) } catch { continue }
    $p = 12; while ($q[$p]) { $p += $q[$p] + 1 }
    $a = $q[0..($p + 4)]; $a[2] = 0x81; $a[3] = 0x80; $a[6] = 0; $a[8] = $a[9] = $a[10] = $a[11] = 0
    $isA = $q[$p + 2] -eq 1; $a[7] = [int]$isA
    if ($isA) { $a += 0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 10, 9, 9, 1 }
    $null = $u.Send([byte[]]$a, $a.Count, $from)
}
'@
$answer = Start-Process $ps "-NoProfile -ExecutionPolicy Bypass -File $work\answer.ps1" -PassThru -WindowStyle Hidden
for ($i = 0; $i -lt 100 -and -not (Test-Path "$work\answering"); $i++) { Start-Sleep -Milliseconds 200 }

Reset-Lan
$r = Invoke-Test "cloudflare $backup"
Add-Check 'Cloudflare is in use and the backup is written' ($r.text -match '^Set .*failed: \[\]' -and (Get-V4) -eq '1.1.1.1,1.0.0.1' -and (Test-Path $backup)) "$($r.text) $(Get-V4)"
$first = if (Test-Path $backup) { [IO.File]::ReadAllText($backup) }
$null = Invoke-Test "cloudflare $backup"
Add-Check 'doing it twice keeps the first backup' ($first -and [IO.File]::ReadAllText($backup) -ceq $first) $first
$r = Invoke-Test "restore $backup"
Add-Check 'restore brings the servers back and removes the backup' ($r.code -eq 0 -and (Get-V4) -eq ($own -join ',') -and -not (Test-Path $backup)) "$($r.text) $(Get-V4)"

Reset-Lan
Set-DnsClientServerAddress -InterfaceIndex $index -ResetServerAddresses
$null = Invoke-Test "cloudflare $backup"
$during = Get-V4
$r = Invoke-Test "restore $backup"
Add-Check 'automatic servers become automatic again' ($during -eq '1.1.1.1,1.0.0.1' -and $r.code -eq 0 -and (Get-ByHand) -eq '') "$during $($r.text) $(Get-ByHand)"

Reset-Lan
$null = Invoke-Test "cloudflare $backup"
$during = Get-V4
$r = Invoke-Original 'resetdns'
Add-Check 'the original restores from our backup' ($during -eq '1.1.1.1,1.0.0.1' -and $r.code -eq 0 -and (Get-V4) -eq ($own -join ',') -and -not (Test-Path $backup)) "$during $($r.text) $(Get-V4)"
Reset-Lan
$o = Invoke-Original 'cfdns'
$during = Get-V4
$written = Test-Path $backup
$r = Invoke-Test "restore $backup"
Add-Check 'we restore from the backup of the original' ($during -eq '1.1.1.1,1.0.0.1' -and $written -and $r.code -eq 0 -and (Get-V4) -eq ($own -join ',') -and -not (Test-Path $backup)) "$($o.text) $during $($r.text) $(Get-V4)"

Add-Check 'the foreign rule survived everything' (Test-Foreign) (Get-DnsClientNrptRule | Out-String)
Stop-Process -Id $answer.Id -Force
exit $script:failed
