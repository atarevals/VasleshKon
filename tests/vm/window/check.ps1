# W15.5: installs, stops, starts and removes by pressing the buttons of the real window, and interrupts it.
# Start it only through run.ps1. The payload holds package.zip, original\ (a copy of VasleshKon-Source), common.ps1
# and an empty package\ folder. Sandbox shows no UAC prompt, so accepting or declining one is not tested here.
# The exit code is the number of failed checks.
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -or -not (Test-Path 'C:\vm\payload\package.zip')) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 125
}
. 'C:\vm\payload\common.ps1'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, Accessibility
# The window as a screen reader sees it. UI Automation shows nothing for Flutter, the older interface does.
Add-Type -ReferencedAssemblies Accessibility -TypeDefinition @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using Accessibility;
public class Node { public string Name; public bool Enabled; public IAccessible Owner; public object Child; public void Press() { Owner.accDoDefaultAction(Child); } }
public static class Reader {
    [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr w, uint which);
    [DllImport("oleacc.dll")] static extern int AccessibleObjectFromWindow(IntPtr w, uint id, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out object o);
    [DllImport("oleacc.dll")] static extern int AccessibleChildren(IAccessible a, int start, int count, [Out] object[] kids, out int got);
    public static List<Node> Read(IntPtr view) {
        var list = new List<Node>(); var iid = new Guid("618736e0-3c3d-11cf-810c-00aa00389b71"); object o;
        if (AccessibleObjectFromWindow(view, 0xFFFFFFFC, ref iid, out o) == 0) Walk((IAccessible)o, 0, 0, list);
        return list;
    }
    static void Walk(IAccessible a, object child, int depth, List<Node> list) {
        string name = null; int state = 0;
        try { name = a.get_accName(child); } catch { }
        try { state = Convert.ToInt32(a.get_accState(child)); } catch { }
        if (!string.IsNullOrEmpty(name)) list.Add(new Node { Name = name.Replace("\n", " / "), Enabled = (state & 1) == 0, Owner = a, Child = child });
        if (!(child is int && (int)child == 0) || depth > 30) return;
        int n = 0; try { n = a.accChildCount; } catch { }
        if (n == 0) return;
        var kids = new object[n]; int got; AccessibleChildren(a, 0, n, kids, out got);
        for (var i = 0; i < got; i++) { var kid = kids[i] as IAccessible; if (kid != null) Walk(kid, 0, depth + 1, list); else Walk(a, kids[i], depth + 1, list); }
    }
}
"@
$script:failed = 0
$script:window = $null
$script:view = [IntPtr]::Zero

function Get-Elements { @([Reader]::Read($script:view)) }
function Get-Names { @(Get-Elements | ForEach-Object { $_.Name + $(if (-not $_.Enabled) { ' (off)' }) }) }
function Add-Check([string]$what, [bool]$ok, $detail) {
    Write-Output "$(if ($ok) { 'PASS' } else { 'FAIL' }) $what"
    if ($ok) { return }
    $script:failed++
    Write-Output "     $detail"
    Write-Output "     window: $((Get-Names) -join ' | ')"
    $size = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object Drawing.Bitmap $size.Width, $size.Height
    [Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $image.Size)
    $image.Save("$out\failed-$($script:failed).png")
}
function Open-Window([string]$folder) {
    $script:window = Start-Process "$folder\vasleshkon.exe" -PassThru
    for ($i = 0; $i -lt 100; $i++) { Start-Sleep -Milliseconds 200; $script:window.Refresh(); if ($script:window.MainWindowHandle -ne 0) { break } }
    $script:view = [Reader]::GetWindow($script:window.MainWindowHandle, 5)
    # The first question makes Flutter build its tree.
    for ($i = 0; $i -lt 20 -and -not @(Get-Names | Where-Object { $_ -match '^Status / Tab' }).Count; $i++) { Start-Sleep 1 }
    if ($i -eq 20) { throw "the window cannot be read: $((Get-Names) -join ' | ')" }
}

# The name of the first element that matches, or nothing after the time is up.
function Wait-Name([string]$pattern, [int]$seconds) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt $seconds) {
        $found = Get-Names | Where-Object { $_ -match $pattern } | Select-Object -First 1
        if ($found) { return $found }
        Start-Sleep -Milliseconds 200
    }
}
function Press([string]$pattern, [int]$seconds = 20) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt $seconds) {
        # The last one belongs to a dialog, which is above the page.
        $target = Get-Elements | Where-Object { $_.Name -match $pattern -and $_.Enabled } | Select-Object -Last 1
        if ($target) { $target.Press(); return }
        Start-Sleep -Milliseconds 100
    }
    throw "there is nothing to press like $pattern`: $((Get-Names) -join ' | ')"
}
function Get-Helpers { @(Get-CimInstance Win32_Process -Filter "Name='VasleshKon-service.exe'" | Where-Object CommandLine -match '--setup' | ForEach-Object ProcessId) }
function Wait-NoHelper([int]$seconds) { for ($i = 0; $i -lt $seconds * 5 -and @(Get-Helpers).Count; $i++) { Start-Sleep -Milliseconds 200 }; -not @(Get-Helpers).Count }
# Waits for the moment when the setup is in the middle of its work.
function Wait-Journal([string]$text) {
    for ($i = 0; $i -lt 2000; $i++) {
        try { if ([IO.File]::ReadAllText("$dir\Setup\journal.txt").Contains($text)) { return $true } } catch { }
        Start-Sleep -Milliseconds 10
    }
    $false
}
# new: everything in place. old: nothing installed. Anything else is a mixture.
function Get-Outcome {
    $service = Get-Host
    $block = $latin1.GetString([IO.File]::ReadAllBytes($hosts)).Contains('# >>> VasleshKon BEGIN')
    $serves = [bool](Get-NetTCPConnection -State Listen -LocalAddress 127.0.0.1 -LocalPort 443 -ErrorAction SilentlyContinue | Where-Object OwningProcess -eq $service.ProcessId)
    $open = (Test-Path "$dir\Setup\journal.txt") -and -not [IO.File]::ReadAllText("$dir\Setup\journal.txt").TrimEnd().EndsWith('closed;')
    $tasks = @(Get-OurTasks).Count
    $facts = "service $($service.State), hosts block $block, serves $serves, tasks $tasks, journal open $open"
    if (-not $open -and $service.State -eq 'Running' -and $block -and $serves -and $tasks) { return "new ($facts)" }
    if (-not $open -and -not $service -and -not $block -and -not $tasks -and -not @(Get-OurRules).Count) { return "old ($facts)" }
    "mixed ($facts)"
}
function Remove-All { if (Get-Host) { $null = Invoke-Program "$from\vasleshkon-cli.exe" 'uninstall -NoPrompt' }; if ((Get-Outcome) -notlike 'old*') { throw "not clean before the next case: $(Get-Outcome)" } }

Expand-Archive 'C:\vm\payload\package.zip' "$work\download"
$from = "$work\download\VasleshKon"

# 1. Everything from the window, through one helper
Open-Window $from
$seen = Wait-Name '^Status: Not installed' 40
Add-Check 'the window shows that nothing is installed' ([bool]$seen) $seen
Press '^Install$'
$seen = Wait-Name '^Status: Running' 90
$first = @(Get-Helpers)
Add-Check 'Install works from the window' ($seen -and (Get-Outcome) -like 'new*') "$seen, $(Get-Outcome)"
Add-Check 'one helper does the work' ($first.Count -eq 1) "helpers $($first -join ', ')"
Press '^Stop$'
$seen = Wait-Name '^Status: Stopped' 40
Add-Check 'Stop works from the window' ($seen -and (Get-Host).State -eq 'Stopped') "$seen, $((Get-Host).State)"
Press '^Start$'
$seen = Wait-Name '^Status: Running' 40
Add-Check 'Start works from the window' ($seen -and (Get-Outcome) -like 'new*') "$seen, $(Get-Outcome)"
Press '^Settings / Tab'
Press '^Maintenance'
Press '^Uninstall VasleshKon'
$null = Wait-Name 'This removes the proxy' 10
Press '^Uninstall$'
for ($i = 0; $i -lt 300 -and (Get-Outcome) -notlike 'old*'; $i++) { Start-Sleep -Milliseconds 200 }
Add-Check 'Remove works from the window' ((Get-Outcome) -like 'old*') (Get-Outcome)
Press '^Status / Tab'
$seen = Wait-Name '^Status: Not installed' 30
Add-Check 'the window shows the removal' ([bool]$seen) $seen
$last = @(Get-Helpers)
Add-Check 'the same helper served all four' ($last.Count -eq 1 -and $last[0] -eq $first[0]) "first $($first -join ', '), last $($last -join ', ')"
$null = $script:window.CloseMainWindow()
$gone = $script:window.WaitForExit(15000)
Add-Check 'the window closes and the helper ends with it' ($gone -and (Wait-NoHelper 15)) "closed $gone, helpers $((Get-Helpers) -join ', ')"
if (-not $gone) { $script:window.Kill() }

# 2. The helper dies in the middle of an install
Remove-All
Open-Window $from
$null = Wait-Name '^Status: Not installed' 40
Press '^Install$'
$middle = Wait-Journal 'step replace-program'
Get-Helpers | ForEach-Object { Stop-Process -Id $_ -Force }
Add-Check 'the helper was ended in the middle' ($middle -and -not @(Get-Helpers).Count) "journal seen $middle"
$seen = Wait-Name 'connection was lost before your request was confirmed' 30
Add-Check 'the window says that it is unconfirmed' ([bool]$seen) $seen
$button = Wait-Name '^(Repair|Install)$' 40
Write-Output "after the death: $(Wait-Name '^Status: ' 5); button $button; $(Get-Outcome)"
if ($button) { Press "^$button$" }
$seen = Wait-Name '^Status: Running' 90
Add-Check 'Repair works afterwards' ($button -eq 'Repair' -and $seen -and (Get-Outcome) -like 'new*') "button $button, $seen, $(Get-Outcome)"
$null = $script:window.CloseMainWindow()
if (-not $script:window.WaitForExit(15000)) { $script:window.Kill() }
$null = Wait-NoHelper 15

# 3. The window goes away in the middle of an install: first asked to close, then ended
Remove-All
Open-Window $from
$null = Wait-Name '^Status: Not installed' 40
Press '^Install$'
$middle = Wait-Journal 'step stage'
$null = $script:window.CloseMainWindow()
$seen = Wait-Name 'Still working' 10
Add-Check 'a window that is working does not close' ($middle -and $seen -and -not $script:window.HasExited) "journal seen $middle, $seen, closed $($script:window.HasExited)"
for ($i = 0; $i -lt 450 -and (Get-Outcome) -notlike 'new*'; $i++) { Start-Sleep -Milliseconds 200 }
Add-Check 'and the install finishes' ((Get-Outcome) -like 'new*') (Get-Outcome)
$script:window.Kill()
$null = Wait-NoHelper 15

Remove-All
Open-Window $from
$null = Wait-Name '^Status: Not installed' 40
Press '^Install$'
$middle = Wait-Journal 'step stage'
$script:window.Kill()
$ended = Wait-NoHelper 90
$outcome = Get-Outcome
Add-Check 'if the window is ended, the install finishes or is undone, and the helper ends' ($middle -and $ended -and $outcome -notlike 'mixed*') "journal seen $middle, helper ended $ended, $outcome"
Write-Output "after the window was ended: $outcome"
exit $script:failed
