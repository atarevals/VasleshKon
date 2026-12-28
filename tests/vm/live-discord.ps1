# Live test over the real connection, only inside Windows Sandbox and only with the owner's approval.
# Compares direct access, the original service and the Rust service, then installs and starts Discord.
# Start it through run.ps1 -Network. Payload: source\ (the original) and rust\vasleshkon-service.exe.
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
$failed = 0
$reached = 0

function Say([string]$text) { Write-Output "$(Get-Date -Format HH:mm:ss) $text" }

function Get-Country { (@(curl.exe -s -m 20 https://www.cloudflare.com/cdn-cgi/trace) -match '^loc=') -replace '^loc=', '' }

function Invoke-Original([string]$name, [string]$arguments) {
    $p = Start-Process $ps -PassThru -WindowStyle Hidden -WorkingDirectory $app -RedirectStandardOutput "$out\$name.txt" `
        -RedirectStandardError "$out\$name.err.txt" -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File $app\VasleshKon.ps1 $arguments"
    $null = $p.Handle
    if (-not $p.WaitForExit(300000)) { $p.Kill(); Say "$name timed out"; $script:failed++; return }
    Say "$name exit $($p.ExitCode)"
}

# Three requests each, because a filtered connection often fails only sometimes.
function Test-Sites([string]$phase) {
    $sites = 'https://discord.com/', 'https://updates.discord.com/', 'https://gateway.discord.gg/', 'https://cdn.discordapp.com/',
        'https://stable.dl2.discordapp.net/', 'https://www.roblox.com/', 'https://auth.roblox.com/', 'https://www.wattpad.com/'
    $script:reached = 0
    foreach ($site in $sites) {
        $results = foreach ($i in 1..3) {
            $r = curl.exe -s -o NUL -m 20 -w '%{http_code}/%{time_total}' $site
            "$r(curl $LASTEXITCODE)"
        }
        if (@($results | Where-Object { $_ -notmatch '^000' }).Count -eq 3) { $script:reached++ }
        Say "$phase $site $($results -join ' ')"
    }
    Say "$phase reached $script:reached of $($sites.Count) every time"
}

function Save-Screen([string]$name) {
    try {
        Add-Type -AssemblyName System.Windows.Forms, System.Drawing
        $area = [Windows.Forms.Screen]::PrimaryScreen.Bounds
        $image = New-Object Drawing.Bitmap $area.Width, $area.Height
        [Drawing.Graphics]::FromImage($image).CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
        $image.Save("$out\$name.png")
    } catch { Say "no screenshot: $($_.Exception.Message)" }
}

function Save-Logs([string]$phase) {
    Copy-Item "$dir\Data\VasleshKon.log" "$out\$phase-service.log" -ErrorAction SilentlyContinue
    Say "$phase saved method: $(Get-Content "$dir\Data\VasleshKon-strategy.txt" -ErrorAction SilentlyContinue)"
}

function Stop-Discord { Get-Process Discord -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue }

Add-Type -Namespace Vk -Name Window -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
'@

# The updater is about 300 pixels wide and an error box 560. Only the real window is this large.
function Get-DiscordWindow {
    foreach ($p in Get-Process Discord -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 }) {
        $rect = New-Object Vk.Window+Rect
        if ([Vk.Window]::GetWindowRect($p.MainWindowHandle, [ref]$rect)) {
            [pscustomobject]@{ title = $p.MainWindowTitle; width = $rect.Right - $rect.Left; height = $rect.Bottom - $rect.Top }
        }
    }
}

# Waits for the real window, then keeps a screenshot and the logs. Discord is not touched before that.
function Wait-Discord([string]$phase, [int]$minutes) {
    $start = Get-Date
    $ready = $false
    while (-not $ready -and ((Get-Date) - $start).TotalMinutes -lt $minutes) {
        Start-Sleep 3
        $windows = @(Get-DiscordWindow)
        $ready = @($windows | Where-Object { $_.width -ge 800 -and $_.height -ge 450 }).Count -gt 0
        # Discord's own error box. Nothing comes after it.
        if (@($windows | Where-Object { $_.title -ceq 'discord' }).Count) { break }
    }
    $seconds = [int]((Get-Date) - $start).TotalSeconds
    Start-Sleep 30
    $seen = (Get-DiscordWindow | ForEach-Object { "$($_.title) $($_.width)x$($_.height)" }) -join ' | '
    Say "$phase Discord main window: $ready after $seconds s, windows: $seen"
    if (-not $ready) { $script:failed++ }
    Save-Screen "$phase-discord"
    New-Item -ItemType Directory -Force "$out\$phase-discord-logs" | Out-Null
    Get-ChildItem "$env:APPDATA\discord\logs", "$env:LOCALAPPDATA\Discord" -Filter *.log -ErrorAction SilentlyContinue |
        Copy-Item -Destination "$out\$phase-discord-logs" -ErrorAction SilentlyContinue
}

# A complete installation as a user does it, with every update coming through the proxy.
function Install-Discord([string]$phase) {
    Stop-Discord
    Start-Sleep 3
    Remove-Item "$env:LOCALAPPDATA\Discord", "$env:APPDATA\discord" -Recurse -Force -ErrorAction SilentlyContinue
    $setup = "$env:TEMP\DiscordSetup-$phase.exe"
    $r = curl.exe -s -L -m 900 -o $setup -w '%{http_code} %{size_download} bytes %{time_total} s' 'https://discord.com/api/downloads/distributions/app/installers/latest?channel=stable&platform=win&arch=x64'
    $signature = Get-AuthenticodeSignature $setup
    Say "$phase Discord download $r, signature $($signature.Status) $($signature.SignerCertificate.Subject.Split(',')[0])"
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Discord') { $script:failed++; return }
    Start-Process $setup
    Wait-Discord "$phase-install" 10
}

function Restart-Discord([string]$phase) {
    $update = "$env:LOCALAPPDATA\Discord\Update.exe"
    if (-not (Test-Path $update)) { Say "$phase Discord is not installed"; $script:failed++; return }
    Stop-Discord
    Start-Sleep 3
    Start-Process $update -ArgumentList '--processStart Discord.exe'
    Wait-Discord "$phase-restart" 5
}

for ($i = 0; $i -lt 30 -and -not (Get-NetIPConfiguration | Where-Object IPv4DefaultGateway); $i++) { Start-Sleep 2 }
$country = Get-Country
if (-not $country) {
    # The host's DNS relay does not always answer inside the VM.
    $adapter = Get-NetIPConfiguration | Where-Object IPv4DefaultGateway | Select-Object -First 1
    foreach ($server in '1.1.1.1', '8.8.8.8', '9.9.9.9') {
        Set-DnsClientServerAddress -InterfaceIndex $adapter.InterfaceIndex -ServerAddresses $server
        Clear-DnsClientCache
        $country = Get-Country
        if ($country) { Say "VM DNS set to $server"; break }
    }
}
Say "country $country"
if ("$country" -ne 'IR') { Say 'Not confirmed to be in Iran, so nothing was installed.'; exit 10 }
# Sites that are filtered in Iran. If they open, a VPN still carries this traffic. Ping would not tell.
$open = 0
foreach ($site in 'https://x.com/', 'https://www.instagram.com/', 'https://www.facebook.com/') {
    $r = curl.exe -s -o NUL -m 15 -w '%{http_code}' $site
    Say "filter check $site -> $r (curl $LASTEXITCODE)"
    if ($r -ne '000') { $open++ }
}
$plain = curl.exe -s -o NUL -m 15 -w '%{http_code}' https://www.microsoft.com/
Say "filter check https://www.microsoft.com/ -> $plain"
if ($open -or $plain -eq '000') { Say 'This is not a plain filtered connection, so nothing was installed.'; exit 11 }

Copy-Item C:\vm\payload\source $app -Recurse
Test-Sites 'direct'

Invoke-Original 'original-install' '-Action install -NoPrompt -NoAppRestart -Services Discord,Roblox,Wattpad -Tray off'
Copy-Item "$dir\VasleshKon-service.exe" "$app\original-service.exe"
$programs = @{ original = "$app\original-service.exe"; rust = 'C:\vm\payload\rust\vasleshkon-service.exe' }
# Whoever comes second may profit from the first, so a second run with this file turns the order round.
$order = if (Test-Path C:\vm\payload\rust-first) { 'rust', 'original' } else { 'original', 'rust' }
Say "order: $($order -join ', ')"
$results = @{}
foreach ($phase in $order) {
    Stop-Discord
    Invoke-Original "$phase-stop" '-Action stop'
    Copy-Item $programs[$phase] "$dir\VasleshKon-service.exe" -Force
    # Each one has to find its own method and starts with its own log.
    Remove-Item "$dir\Data\VasleshKon-strategy.txt", "$dir\Data\VasleshKon.log" -ErrorAction SilentlyContinue
    Clear-DnsClientCache
    Invoke-Original "$phase-start" '-Action start -NoAppRestart'
    $same = (Get-FileHash $programs[$phase]).Hash -eq (Get-FileHash "$dir\VasleshKon-service.exe").Hash
    Say "$phase program in place: $same"
    if (-not $same) { $failed++ }
    Start-Sleep 40
    Invoke-Original "$phase-status" '-Action statusjson'
    # Runs the --diagnose role of the program under test.
    Invoke-Original "$phase-test" '-Action test'
    Test-Sites $phase
    $results[$phase] = $reached
    Install-Discord $phase
    # Discord did not exist when the service started, so its settings are written now.
    Invoke-Original "$phase-settings" '-Action start -NoAppRestart'
    Restart-Discord $phase
    Save-Logs $phase
}
if ($results.rust -lt $results.original) { $failed++ }
Say "failed checks: $failed"
exit $failed
