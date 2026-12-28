# Checks a built package inside a disposable VM: clean start, broken engine DLLs, state against the original,
# start time and memory. Start it only through run.ps1. The payload holds:
#   VasleshKon-*.zip and its .sha256   as tools\package.ps1 wrote them
#   original\                          a copy of the VasleshKon-Source top-level files
#   abi2\vk_client.dll                 a DLL of another ABI version, built on the host:
#     '#[no_mangle] pub extern "C" fn vk_abi_version() -> u32 { 2 }' |
#       rustc - --edition 2021 --crate-type cdylib --crate-name vk_client -C target-feature=+crt-static -o vk_client.dll
# Writes package.json and screenshots to C:\vm\out. The exit code is the number of failed checks.
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -or -not (Test-Path 'C:\vm\payload\original\VasleshKon.ps1')) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 3
}
$out = 'C:\vm\out'
$ps = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, System.IO.Compression.FileSystem, Accessibility
# Flutter builds its semantics tree when an accessibility client first asks. MSAA reaches it,
# the managed System.Windows.Automation client only sees the empty view.
Add-Type -ReferencedAssemblies Accessibility -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using Accessibility;
public static class Screen {
    [DllImport("oleacc.dll")] static extern int AccessibleObjectFromWindow(IntPtr h, uint id, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out object o);
    [DllImport("oleacc.dll")] static extern int AccessibleChildren(IAccessible c, int start, int n, [Out] object[] kids, out int got);
    [DllImport("user32.dll")] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string name);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    public static string[] Names(IntPtr top) {
        var list = new List<string>();
        IntPtr view = FindWindowEx(top, IntPtr.Zero, "FLUTTERVIEW", null);
        Guid iid = new Guid("618736E0-3C3D-11CF-810C-00AA00389B71"); object o = null;
        if (view != IntPtr.Zero) AccessibleObjectFromWindow(view, 0xFFFFFFFC, ref iid, out o);
        if (o != null) Walk((IAccessible)o, list, 0);
        return list.ToArray();
    }
    static void Walk(IAccessible a, List<string> list, int depth) {
        if (depth > 30) return;
        try { string n = a.get_accName(0); if (!string.IsNullOrEmpty(n)) list.Add(n); } catch { }
        int count; try { count = a.accChildCount; } catch { return; }
        if (count == 0) return;
        var kids = new object[count]; int got; AccessibleChildren(a, 0, count, kids, out got);
        for (int i = 0; i < got; i++) {
            var k = kids[i] as IAccessible;
            if (k != null) Walk(k, list, depth + 1);
            else try { string n = a.get_accName(kids[i]); if (!string.IsNullOrEmpty(n)) list.Add(n); } catch { }
        }
    }
}
'@

$checks = New-Object System.Collections.Generic.List[object]
function Add-Check([string]$name, [bool]$pass, $detail) {
    $checks.Add([ordered]@{ name = $name; pass = $pass; detail = $detail })
    [Console]::WriteLine("$(if ($pass) { 'PASS' } else { 'FAIL' }) $name")
}
function Save-Screen($app, [string]$name) {
    if ($app.process.MainWindowHandle -ne 0) { $null = [Screen]::SetForegroundWindow($app.process.MainWindowHandle) }
    Start-Sleep -Milliseconds 700
    $area = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object Drawing.Bitmap $area.Width, $area.Height
    $graphics = [Drawing.Graphics]::FromImage($image)
    $graphics.CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
    $image.Save("$out\$name.png")
    $graphics.Dispose(); $image.Dispose()
}
function Start-App([string]$folder) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $process = Start-Process -FilePath "$folder\vasleshkon.exe" -WorkingDirectory $folder -PassThru
    $null = $process.Handle   # Without this, ExitCode is empty after the process ends.
    # The runner shows its window on the first Flutter frame.
    while (-not $process.HasExited -and $process.MainWindowHandle -eq 0 -and $clock.Elapsed.TotalSeconds -lt 60) {
        Start-Sleep -Milliseconds 20; $process.Refresh()
    }
    return @{ process = $process; clock = $clock; windowMs = $clock.ElapsedMilliseconds }
}
function Get-Names($app) {
    if ($app.process.HasExited) { return @() }
    $app.process.Refresh()
    return @([Screen]::Names($app.process.MainWindowHandle))
}
function Get-Status($names) { [string]($names | Where-Object { $_ -like 'Status: *' } | Select-Object -First 1) }
# Waits for the first status that is not the loading one.
function Wait-Status($app) {
    $limit = $app.clock.Elapsed.TotalSeconds + 30
    do {
        $names = Get-Names $app
        $status = Get-Status $names
        if ($status -and $status -notlike 'Status: Checking status*') { break }
        Start-Sleep -Milliseconds 50
    } while (-not $app.process.HasExited -and $app.clock.Elapsed.TotalSeconds -lt $limit)
    return @{ status = $status; names = $names; ms = $app.clock.ElapsedMilliseconds }
}
function Stop-App($app) {
    if ($app.process.HasExited) { return "exited by itself with $($app.process.ExitCode)" }
    $null = $app.process.CloseMainWindow()
    if ($app.process.WaitForExit(15000)) { return $app.process.ExitCode }
    $app.process.Kill()
    return 'did not close'
}

# --- 1. Extract, verify and start without developer tools --------------------------------------------

$zip = @(Get-ChildItem C:\vm\payload -Filter *.zip)[0]
$root = 'C:\vk ' + (-join [char[]](0x062A, 0x0633, 0x062A)) + ' ' + (-join [char[]](0x6D4B, 0x8BD5)) + ' ' + [char]0x00FC + ' folder'
[IO.Compression.ZipFile]::ExtractToDirectory($zip.FullName, $root)
Copy-Item -LiteralPath $zip.FullName -Destination $root
$lines = @(Get-Content -LiteralPath ($zip.FullName -replace '\.zip$', '.sha256') | Where-Object { $_ })
$bad = @(foreach ($line in $lines) {
    $hash, $path = $line -split '  ', 2
    if (-not (Test-Path -LiteralPath "$root\$path") -or (Get-FileHash -LiteralPath "$root\$path").Hash -ne $hash) { $path }
})
$files = @(Get-ChildItem -LiteralPath $root -Recurse -File -Force).Count
Add-Check 'sha256 manifest matches every extracted file' (-not $bad -and $files -eq $lines.Count) ([ordered]@{
    zip = $zip.Name; zipSha256 = (Get-FileHash -LiteralPath $zip.FullName).Hash; lines = $lines.Count; files = $files; wrong = $bad })

$env:PATH = "$env:SystemRoot\system32;$env:SystemRoot;$env:SystemRoot\System32\Wbem"
$tools = @('cargo', 'rustc', 'flutter', 'dart', 'git', 'cl', 'cmake', 'msbuild', 'protoc' |
    Where-Object { Get-Command $_ -ErrorAction SilentlyContinue })
Add-Check 'no developer tools on PATH' (-not $tools) ([ordered]@{
    path = $env:PATH; found = $tools; systemVcRuntime = (Test-Path "$env:SystemRoot\System32\vcruntime140.dll") })
$appFolder = "$root\VasleshKon"

# --- 4. Start time and working set, measured before anything else has run the app --------------------

$samples = @(foreach ($i in 1..5) {
    $app = Start-App $appFolder
    $shown = Wait-Status $app
    Start-Sleep 5
    $app.process.Refresh()
    $sample = [ordered]@{ run = $i; windowMs = $app.windowMs; statusMs = $shown.ms
                          workingSetBytes = $app.process.WorkingSet64; privateBytes = $app.process.PrivateMemorySize64; status = $shown.status }
    if ($i -eq 1) {
        Save-Screen $app 'fresh'
        $title = $app.process.MainWindowTitle
        $alive = -not $app.process.HasExited
    }
    $sample.exit = Stop-App $app
    Start-Sleep 2
    $sample
})
Add-Check 'starts from a path with spaces and non-Latin characters, shows Not installed' `
    ($alive -and $samples[0].status -like 'Status: Not installed.*') ([ordered]@{ folder = $appFolder; title = $title; status = $samples[0].status; screen = 'fresh.png' })
Add-Check 'closing the window exits 0' (-not @($samples | Where-Object { "$($_.exit)" -ne '0' })) (@($samples | ForEach-Object { $_.exit }))

# --- 2. Broken engine DLLs ---------------------------------------------------------------------------

$variants = [ordered]@{
    missing   = @{ change = { param($dll) Remove-Item -LiteralPath $dll }; remedy = 'Protection history|extract|download|reinstall' }
    wrongabi  = @{ change = { param($dll) Copy-Item C:\vm\payload\abi2\vk_client.dll -Destination $dll -Force }; remedy = 'version|extract|download|reinstall' }
    truncated = @{ change = { param($dll)
                       $bytes = [IO.File]::ReadAllBytes($dll); $half = New-Object byte[] ([int]($bytes.Length / 2))
                       [Array]::Copy($bytes, $half, $half.Length); [IO.File]::WriteAllBytes($dll, $half) }
                   remedy = 'extract|download|reinstall' }
}
foreach ($name in $variants.Keys) {
    $folder = "$root\$name"
    Copy-Item -LiteralPath $appFolder -Destination $folder -Recurse
    & $variants[$name].change "$folder\vk_client.dll"
    $app = Start-App $folder
    $shown = Wait-Status $app
    # The controller retries with a growing delay, so watch a few rounds for a state it cannot know.
    $seen = New-Object System.Collections.Generic.List[string]
    for ($i = 0; $i -lt 24; $i++) {
        $names = Get-Names $app
        $status = Get-Status $names
        if ($status -and -not $seen.Contains($status)) { $seen.Add($status) }
        Start-Sleep -Milliseconds 500
    }
    $alive = -not $app.process.HasExited
    Save-Screen $app "dll-$name"
    $exit = Stop-App $app
    $detail = [ordered]@{ statuses = $seen; names = $names; exit = $exit; screen = "dll-$name.png" }
    Add-Check "$name DLL: no crash" ($alive -and "$exit" -eq '0') $detail
    Add-Check "$name DLL: never a false status" ($seen.Count -gt 0 -and -not @($seen | Where-Object { $_ -notmatch '^Status: (Checking status|Could not read status)\.' })) $seen
    Add-Check "$name DLL: message says what fixes it" ([bool](@($names) -match $variants[$name].remedy) -and @($names) -contains 'Try again') $names
}

# --- 3. State against the installed original ---------------------------------------------------------

$original = 'C:\VasleshKonApp'
Copy-Item C:\vm\payload\original $original -Recurse
function Invoke-Original([string]$name, [string]$action) {
    $p = Start-Process -FilePath $ps -PassThru -WindowStyle Hidden -WorkingDirectory $original `
        -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $original\VasleshKon.ps1 -Action $action" `
        -RedirectStandardOutput "$out\$name.txt" -RedirectStandardError "$out\$name.err.txt"
    $null = $p.Handle
    if (-not $p.WaitForExit(180000)) { $p.Kill(); throw "$name timed out." }
    return $p.ExitCode
}
function Get-OriginalStatus([string]$name) {
    $null = Invoke-Original $name 'statusjson'
    Get-Content "$out\$name.txt" -Raw | ConvertFrom-Json
}
function Test-State([string]$label, [string]$expected, [bool]$proxy) {
    $status = Get-OriginalStatus "status-$label"
    $app = Start-App $appFolder
    $shown = Wait-Status $app
    Save-Screen $app $label
    Add-Check "shows $expected, as the original reports" `
        ($shown.status -like "Status: $expected.*" -and $status.proxy -eq $proxy -and $status.task -and $status.hosts) `
        ([ordered]@{ app = $shown.status; names = $shown.names; original = $status; screen = "$label.png" })
    return $app
}
$code = Invoke-Original 'install' 'install -NoPrompt'
Add-Check 'original installs' ($code -eq 0) "exit $code, output in install.txt"
$app = Test-State 'running' 'Running' $true
$code = Invoke-Original 'stop' 'stop'
Start-Sleep 15
$after = Get-Status (Get-Names $app)
Save-Screen $app 'open-after-stop'
# Recorded, not judged: the original window also reads status only when it opens and after its own actions.
$openAfterStop = [ordered]@{ stopExit = $code; app = $after; original = (Get-OriginalStatus 'status-open'); screen = 'open-after-stop.png' }
$null = Stop-App $app
$app = Test-State 'stopped' 'Stopped' $false
$null = Stop-App $app

$crashes = @(Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Application Error', 'Application Hang' } -ErrorAction SilentlyContinue |
    Where-Object { $_.Message -match 'vasleshkon' } | ForEach-Object { $_.Message })
Add-Check 'no crash or hang in the event log' (-not $crashes) $crashes

$os = Get-CimInstance Win32_OperatingSystem
$result = [ordered]@{
    environment = [ordered]@{ os = $os.Version; edition = $os.Caption; user = 'WDAGUtilityAccount, full administrator'
                              processors = [Environment]::ProcessorCount; memoryBytes = [int64]$os.TotalVisibleMemorySize * 1024; gpu = 'vGPU off' }
    note = 'Run 1 is the first launch after extraction, runs 2 to 5 are relaunches with a warm file cache. statusMs includes the accessibility query.'
    samples = $samples
    openAfterStop = $openAfterStop
    checks = $checks
}
[IO.File]::WriteAllText("$out\package.json", (ConvertTo-Json -InputObject $result -Depth 6))
exit @($checks | Where-Object { -not $_.pass }).Count
