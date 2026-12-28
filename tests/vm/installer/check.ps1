# Installs, updates and removes the release packages. Start it only through run.ps1; the payload is the release folder.
# The exit code is the number of failed checks.
if ($env:USERNAME -ne 'WDAGUtilityAccount') { [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.'); exit 125 }
$ErrorActionPreference = 'Continue'
$files = 'C:\vm\payload'
$base = "$env:ProgramFiles\VasleshKon"
$app = "$base\App"
$hosts = "$env:SystemRoot\System32\drivers\etc\hosts"
$script:failed = 0

function Add-Check([string]$what, [bool]$ok, $detail) {
    Write-Output "$(if ($ok) { 'PASS' } else { 'FAIL' }) $what"
    if (-not $ok) { $script:failed++; Write-Output "     $detail" }
}
function Invoke-Program([string]$file, [string[]]$arguments) { (Start-Process $file $arguments -Wait -PassThru).ExitCode }
function Get-State { "$((Get-Service VasleshKonProxy -ErrorAction SilentlyContinue).Status)" }
function Test-Hosts { [bool](Select-String -Path $hosts -Pattern 'VasleshKon BEGIN' -Quiet) }
$silent = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/LOG=C:\vm\out\setup.log'

$code = Invoke-Program "$files\VasleshKon-Windows-Setup-x64.exe" $silent
Add-Check 'Setup places the app and changes nothing else' ($code -eq 0 -and (Test-Path "$app\vasleshkon.exe") -and -not (Get-State) -and -not (Test-Hosts)) "exit $code, service '$(Get-State)'"
Add-Check 'Setup adds a Start menu entry' (Test-Path "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\VasleshKon.lnk") ''

$code = Invoke-Program "$app\vasleshkon-cli.exe" 'install', '-NoPrompt'
Add-Check 'Install works from the folder of Setup' ($code -eq 0 -and (Get-State) -eq 'Running' -and (Test-Hosts)) "exit $code, service '$(Get-State)'"

$code = Invoke-Program "$files\VasleshKon-Windows-Setup-x64.exe" $silent
Add-Check 'Setup updates a running installation' ($code -eq 0 -and (Get-State) -eq 'Running') "exit $code, service '$(Get-State)'"

$remove = Get-Item "$base\Setup files\unins*.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
$code = if ($remove) { Invoke-Program $remove.FullName '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' } else { 'no uninstaller' }
Start-Sleep 5
Add-Check 'The uninstaller removes the service, the hosts entries and the app' ($code -eq 0 -and -not (Get-State) -and -not (Test-Hosts) -and -not (Test-Path $app)) "exit $code, service '$(Get-State)', left: $((Get-ChildItem $base -Recurse -Force -ErrorAction SilentlyContinue).FullName -join ', ')"

Import-Certificate "$files\VasleshKon.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
$problem = ''
try { Add-AppxPackage "$files\VasleshKon-Windows-Setup-x64.msix" -ErrorAction Stop } catch { $problem = "$_" }
$package = Get-AppxPackage AtaRevals.VasleshKon
Add-Check 'The MSIX installs' ([bool]$package) $problem
if ($package) {
    Start-Process "shell:AppsFolder\$($package.PackageFamilyName)!VasleshKon"
    Start-Sleep 15
    Add-Type -AssemblyName System.Drawing, System.Windows.Forms
    Add-Type -Namespace W -Name U -MemberDefinition '[StructLayout(LayoutKind.Sequential)] public struct R { public int L,T,Rt,B; } [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r); [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h); [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);'
    function Save-Screen([string]$name) {
        $size = [Windows.Forms.Screen]::PrimaryScreen.Bounds
        $image = New-Object Drawing.Bitmap $size.Width, $size.Height
        [Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $image.Size)
        $image.Save("C:\vm\out\$name.png")
    }
    $window = Get-Process vasleshkon -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1
    Add-Check 'The MSIX app opens' ([bool]$window) 'no window'
    Save-Screen 'msix-open'
    if ($window) {
        # The Install button below the logo.
        $r = New-Object W.U+R; [void][W.U]::GetWindowRect($window.MainWindowHandle, [ref]$r)
        [void][W.U]::SetForegroundWindow($window.MainWindowHandle)
        [void][W.U]::SetCursorPos(($r.L + $r.Rt) / 2, $r.T + ($r.B - $r.T) * 0.826); Start-Sleep 1
        [W.U]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [W.U]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
        for ($i = 0; $i -lt 60 -and (Get-State) -ne 'Running'; $i++) { Start-Sleep 1 }
        Start-Sleep 3
        Save-Screen 'msix-installed'
        Add-Check 'Install works from the MSIX' ((Get-State) -eq 'Running' -and (Test-Hosts)) "service '$(Get-State)', $((Get-ChildItem $app -ErrorAction SilentlyContinue).Count) files"
    }
}
exit $script:failed
