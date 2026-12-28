# W15.3: the tray icon in a disposable VM, with a stand-in service and a stand-in app.
# Start it only through tests\vm\run.ps1. The payload holds vasleshkon-service.exe.
$ErrorActionPreference = 'Stop'
$payload = 'C:\vm\payload\vasleshkon-service.exe'
if (-not (Test-Path $payload)) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 3
}

$app = 'C:\vk\app'
$opened = 'C:\vk\opened.txt'
# Setup puts the whole app in App; until then a stand-in sits there.
New-Item -ItemType Directory -Force "$app\App" | Out-Null
Copy-Item $payload "$app\VasleshKon-service.exe"
$checks = New-Object System.Collections.Generic.List[object]
function Save-Checks { ConvertTo-Json -InputObject $checks.ToArray() -Depth 4 | Set-Content 'C:\vm\out\tray.json' -Encoding UTF8 }
function Add-Check([string]$what, [bool]$ok, $detail) {
    $checks.Add([ordered]@{ check = $what; ok = $ok; detail = [string]$detail })
    Write-Output "$(if ($ok) { 'PASS' } else { 'FAIL' }) $what"
    Save-Checks
}
function Wait-For([int]$seconds, [scriptblock]$condition) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt $seconds) {
        if (& $condition) { return $true }
        Start-Sleep -Milliseconds 250
    }
    return $false
}

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class Shell {
    [StructLayout(LayoutKind.Sequential)]
    public struct IconId { public uint cbSize; public IntPtr hWnd; public uint uID; public Guid guidItem; }
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int left, top, right, bottom; }
    [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref IconId id, out Rect where);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string name);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint x, uint y, uint data, UIntPtr extra);
    public static bool HasIcon(IntPtr window) {
        var id = new IconId { cbSize = (uint)Marshal.SizeOf(typeof(IconId)), hWnd = window, uID = 1 };
        Rect where;
        return Shell_NotifyIconGetRect(ref id, out where) == 0;
    }
}
'@
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

# A service that only runs until told to stop, under the product's name, and an app that leaves a mark.
Add-Type -OutputAssembly 'C:\vk\idle.exe' -OutputType ConsoleApplication -ReferencedAssemblies System.ServiceProcess -TypeDefinition @'
public class Idle : System.ServiceProcess.ServiceBase {
    public static void Main() { Run(new Idle()); }
    private readonly System.Net.Sockets.TcpListener listener = new System.Net.Sockets.TcpListener(System.Net.IPAddress.Loopback, 443);
    protected override void OnStart(string[] args) { listener.Start(); }
    protected override void OnStop() { listener.Stop(); }
}
'@
Add-Type -OutputAssembly "$app\App\vasleshkon.exe" -OutputType WindowsApplication -TypeDefinition @'
public static class App {
    public static void Main(string[] args) { System.IO.File.WriteAllText(@"C:\vk\opened.txt", args.Length == 0 ? "opened" : args[0]); }
}
'@
New-Service -Name VasleshKonProxy -BinaryPathName 'C:\vk\idle.exe' -StartupType Manual | Out-Null
Start-Service VasleshKonProxy
Set-Content "$app\service.conf" -Value "mode=auto`r`nservices=Discord`r`ndns=auto`r`nbridge=on`r`ntray=on`r`nlog=normal" -Encoding Ascii

# Discord is installed and the bridge listens, so the tray should restore the update address.
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\Discord" | Out-Null
$bridge = New-Object Net.Sockets.TcpListener([Net.IPAddress]::Loopback, 44380)
$bridge.Start()

# As setup registers it: at the user's own rights, with no console.
$action = New-ScheduledTaskAction -Execute "$app\VasleshKon-service.exe" -Argument '--tray' -WorkingDirectory $app
$user = [Security.Principal.WindowsIdentity]::GetCurrent().Name
$principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
Register-ScheduledTask -TaskName 'VasleshKon Tray' -Action $action -Principal $principal | Out-Null
Start-ScheduledTask -TaskName 'VasleshKon Tray'

# A plain $null would reach Windows as an empty title, which matches nothing.
function Get-Window { [Shell]::FindWindowW('VasleshKonTray', [NullString]::Value) }
function Get-Trays { @(Get-Process -Name 'VasleshKon-service' -ErrorAction SilentlyContinue) }
$started = Wait-For 60 { $w = Get-Window; $w -ne [IntPtr]::Zero -and [Shell]::HasIcon($w) }
Add-Check 'the task starts the tray and its icon is there' $started (Get-Trays).Count
$consoles = @(Get-CimInstance Win32_Process -Filter "Name='conhost.exe' AND ParentProcessId=$((Get-Trays)[0].Id)")
Add-Check 'it has no console' ($consoles.Count -eq 0) "conhost children: $($consoles.Count)"

$second = Start-Process "$app\VasleshKon-service.exe" -ArgumentList '--tray' -PassThru
$null = $second.Handle
$left = $second.WaitForExit(15000)
Add-Check 'a second tray of the session exits at once' ($left -and $second.ExitCode -eq 0 -and (Get-Trays).Count -eq 1) "exited=$left count=$((Get-Trays).Count)"

$toml = "$env:LOCALAPPDATA\Discord\launcher_settings.toml"
$repaired = Wait-For 30 { (Test-Path $toml) -and (Get-Content $toml -Raw) -match '127\.0\.0\.1:44380' }
Add-Check 'with the bridge listening it restores the update address' $repaired ''
$bridge.Stop()

# The icon's own messages: WM_APP + 1 carries the mouse event.
function Send-Icon([int]$mouse) { [void][Shell]::PostMessageW((Get-Window), 0x8001, [IntPtr]1, [IntPtr]$mouse) }
function Get-Menu {
    $condition = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ClassNameProperty, '#32768')
    [Windows.Automation.AutomationElement]::RootElement.FindFirst([Windows.Automation.TreeScope]::Children, $condition)
}
function Get-Items($menu) {
    # A menu that never opened fails its check instead of ending the script.
    if (-not $menu) { return @() }
    $condition = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::MenuItem)
    @($menu.FindAll([Windows.Automation.TreeScope]::Descendants, $condition))
}
function Open-Menu {
    Send-Icon 0x205
    $null = Wait-For 15 { $null -ne (Get-Menu) }
    Get-Menu
}
# A real click in the middle of the item, as a user makes it.
function Select-Item($item) {
    if (-not $item) { return }
    $box = $item.Current.BoundingRectangle
    [void][Shell]::SetCursorPos([int]($box.X + $box.Width / 2), [int]($box.Y + $box.Height / 2))
    Start-Sleep -Milliseconds 300
    [Shell]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
    [Shell]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
}
function Invoke-Item([string]$name) {
    Select-Item (Get-Items (Open-Menu) | Where-Object { $_.Current.Name -eq $name })
}
# Why the app did not open: the tray says so in a message box.
function Get-Trouble {
    $box = [Shell]::FindWindowW('#32770', 'VasleshKon')
    if ($box -eq [IntPtr]::Zero) { return 'no message box' }
    $element = [Windows.Automation.AutomationElement]::FromHandle($box)
    $all = $element.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)
    "message box: $(@($all | ForEach-Object { $_.Current.Name }) -join ' / ')"
}

$items = Get-Items (Open-Menu)
$names = @($items | ForEach-Object { "$($_.Current.Name):$($_.Current.IsEnabled)" }) -join ' | '
Add-Check 'the menu shows the state and the three choices' ($names -eq 'Service running:False | Open VasleshKon:True | Advanced settings:True | Exit:True') $names
if ($items.Count -gt 1) { Select-Item $items[1] }
$ok = Wait-For 20 { Test-Path $opened }
Add-Check 'Open VasleshKon opens the app' $ok $(if ($ok) { '' } else { Get-Trouble })
Remove-Item $opened -ErrorAction SilentlyContinue
Send-Icon 0x202
$ok = Wait-For 20 { Test-Path $opened }
Add-Check 'a click opens the app' $ok $(if ($ok) { '' } else { Get-Trouble })

$before = (Get-Trays).Id
Stop-Process -Name explorer -Force
Start-Sleep 3
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
$back = Wait-For 90 { [Shell]::HasIcon((Get-Window)) }
Add-Check 'the icon comes back after Explorer restarts' ($back -and (Get-Trays).Id -eq $before) "count=$((Get-Trays).Count)"

$items = Get-Items (Open-Menu)
$item = $items | Where-Object { $_.Current.Name -eq 'Exit' }
Select-Item $item
$asked = Wait-For 20 { (Get-Content $opened -ErrorAction SilentlyContinue) -eq '--exit' }
$seen = "items=$($items.Count) at=$($item.Current.BoundingRectangle) menuLeft=$($null -ne (Get-Menu)) trays=$((Get-Trays).Count) service=$((Get-Service VasleshKonProxy).Status)"
Add-Check 'Exit asks the app first and waits for confirmation' ($asked -and (Get-Trays).Count -eq 1 -and (Get-Service VasleshKonProxy).Status -eq 'Running') $seen

exit $(if ($checks | Where-Object { -not $_.ok }) { 1 } else { 0 })
