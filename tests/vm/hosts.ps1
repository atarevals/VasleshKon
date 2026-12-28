# Runs crates/windows/src/routing.rs on the real hosts file of a disposable VM.
# Start it only through run.ps1. The payload holds owner-test.exe. The exit code is the number of failed checks.
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -or -not (Test-Path 'C:\vm\payload\owner-test.exe')) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 3
}
$folder = "$env:SystemRoot\System32\drivers\etc"
$hosts = "$folder\hosts"
$backup = "$hosts.VasleshKon.bak"
$latin1 = [Text.Encoding]::GetEncoding(28591)
New-Item -ItemType Directory 'C:\vk' | Out-Null
Copy-Item 'C:\vm\payload\owner-test.exe' 'C:\vk'
& icacls.exe 'C:\vk' /grant '*S-1-5-32-545:(OI)(CI)M' | Out-Null
$checks = New-Object System.Collections.Generic.List[object]

function Add-Check([string]$what, [bool]$ok, $detail) {
    $checks.Add([ordered]@{ check = $what; ok = $ok; detail = $detail })
    Write-Output "$(if ($ok) { 'PASS' } else { 'FAIL' }) $what"
}
function Invoke-Hosts([string]$action, $credential) {
    $options = @{ FilePath = 'C:\vk\owner-test.exe'; ArgumentList = "hosts $action $hosts"; PassThru = $true; WindowStyle = 'Hidden'
        WorkingDirectory = 'C:\vk'; RedirectStandardOutput = 'C:\vk\out.txt'; RedirectStandardError = 'C:\vk\err.txt' }
    if ($credential) { $options.Credential = $credential }
    $p = Start-Process @options
    $null = $p.Handle
    $p.WaitForExit()
    [ordered]@{ exitCode = $p.ExitCode; output = [IO.File]::ReadAllText('C:\vk\out.txt').Trim() }
}
# The AI flag after a replacement says how Windows worked out the inherited rules. It changes none of them.
function Get-Facts {
    [ordered]@{ text = $latin1.GetString([IO.File]::ReadAllBytes($hosts)); sddl = (Get-Acl $hosts).Sddl.Replace('D:AI(', 'D:('); attributes = [string](Get-Item $hosts -Force).Attributes
        files = @(Get-ChildItem $folder -Force | ForEach-Object Name | Sort-Object) }
}
function Get-Address([string]$name) {
    Clear-DnsClientCache
    try { ([Net.Dns]::GetHostAddresses($name) | ForEach-Object { "$_" }) -join ',' } catch { 'none' }
}

$start = Get-Facts
$r = Invoke-Hosts 'apply'
$applied = Get-Facts
Add-Check 'apply writes our block' ($r.exitCode -eq 0 -and $applied.text -match '# >>> VasleshKon BEGIN' -and $applied.text.StartsWith($start.text.TrimEnd())) $r
Add-Check 'owner, group and access list stay' ($applied.sddl -ceq $start.sddl) @{ before = $start.sddl; after = $applied.sddl }
Add-Check 'attributes stay' ($applied.attributes -eq $start.attributes) @{ before = $start.attributes; after = $applied.attributes }
Add-Check 'the backup holds the first bytes and nothing else is left' ((Test-Path $backup) -and $latin1.GetString([IO.File]::ReadAllBytes($backup)) -ceq $start.text -and $applied.files.Count -eq $start.files.Count + 1) @{ files = $applied.files }
$addresses = [ordered]@{ 'discord.com' = Get-Address 'discord.com'; 'www.roblox.com' = Get-Address 'www.roblox.com'; 'www.wattpad.com' = Get-Address 'www.wattpad.com' }
Add-Check 'Windows uses the new entries' ($addresses['discord.com'] -eq '127.0.0.1' -and $addresses['www.roblox.com'] -eq '127.0.0.1' -and $addresses['www.wattpad.com'] -ne '127.0.0.1') $addresses
$written = (Get-Item $hosts).LastWriteTimeUtc
Start-Sleep 1
$r = Invoke-Hosts 'apply'
Add-Check 'a second apply writes nothing' ($r.exitCode -eq 0 -and (Get-Item $hosts).LastWriteTimeUtc -eq $written) $r
$r = Invoke-Hosts 'remove'
$removed = Get-Facts
Add-Check 'remove gives back the first bytes, owner and access list' ($r.exitCode -eq 0 -and $removed.text -ceq $start.text -and $removed.sddl -ceq $start.sddl) @{ result = $r; same = $removed.text -ceq $start.text; end = $removed.text.Substring([Math]::Max(0, $removed.text.Length - 60)) }
Add-Check 'Windows forgets the entries' ((Get-Address 'discord.com') -ne '127.0.0.1') (Get-Address 'discord.com')

# Attributes and an explicit access rule that someone set on purpose
[IO.File]::WriteAllBytes($hosts, $latin1.GetBytes($start.text))
& icacls.exe $hosts /grant '*S-1-5-19:(R)' | Out-Null
(Get-Item $hosts).Attributes = 'ReadOnly, Hidden, System'
$before = Get-Facts
$r = Invoke-Hosts 'apply'
$after = Get-Facts
Add-Check 'a read-only, hidden file keeps its flags and its own access rule' ($r.exitCode -eq 0 -and $after.text -cne $before.text -and $after.attributes -eq $before.attributes -and $after.sddl -ceq $before.sddl) @{ result = $r; before = $before.attributes; after = $after.attributes; sddlBefore = $before.sddl; sddlAfter = $after.sddl }
$r = Invoke-Hosts 'remove'
$after = Get-Facts
Add-Check 'remove keeps them too' ($r.exitCode -eq 0 -and $after.text -ceq $before.text -and $after.attributes -eq $before.attributes -and $after.sddl -ceq $before.sddl) $r
(Get-Item $hosts -Force).Attributes = 'Normal'

# Writes that must fail and change nothing
$password = ConvertTo-SecureString "Vm-$([guid]::NewGuid())" -AsPlainText -Force
New-LocalUser -Name 'vkuser' -Password $password | Out-Null
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member 'vkuser'
$before = Get-Facts
$r = Invoke-Hosts 'apply' (New-Object Management.Automation.PSCredential 'vkuser', $password)
$after = Get-Facts
Add-Check 'an ordinary user is refused and nothing changes' ($r.exitCode -ne 0 -and $r.output -match 'Blocked' -and (ConvertTo-Json $after) -ceq (ConvertTo-Json $before)) $r
foreach ($share in 'None', 'Read') {
    $held = [IO.File]::Open($hosts, 'Open', 'Read', $share)
    $r = Invoke-Hosts 'apply'
    $held.Dispose()
    $after = Get-Facts
    Add-Check "a file held by another program (sharing $share) is refused and nothing changes" ($r.exitCode -ne 0 -and $r.output -match 'Blocked' -and (ConvertTo-Json $after) -ceq (ConvertTo-Json $before)) $r
}
$r = Invoke-Hosts 'apply'
Add-Check 'it works again once the file is free' ($r.exitCode -eq 0 -and (Get-Facts).text -match 'VasleshKon BEGIN') $r
$null = Invoke-Hosts 'remove'

Remove-Item $hosts -Force
$r = Invoke-Hosts 'apply'
$created = Get-Facts
Add-Check 'a missing file is created and used' ($r.exitCode -eq 0 -and (Get-Address 'discord.com') -eq '127.0.0.1') @{ result = $r; sddl = $created.sddl; attributes = $created.attributes }
Add-Check 'the backup still holds the first bytes' ($latin1.GetString([IO.File]::ReadAllBytes($backup)) -ceq $start.text) $null

[IO.File]::WriteAllText('C:\vm\out\hosts.json', (ConvertTo-Json -InputObject $checks.ToArray() -Depth 6))
exit @($checks | Where-Object { -not $_.ok }).Count
