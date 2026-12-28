# W19.1: records how the original (2.7.0) and this build behave on one machine. It judges nothing.
# Start it only through run.ps1, without -Network. The payload holds original\ (a copy of
# VasleshKon-Source), package.zip (tools\package.ps1) and loopback.ps1 from tests\vm.
# Everything it talks to is in this VM: an own certificate authority, DNS over HTTPS at the
# resolvers' addresses, and a TLS server that stands for discord.com.
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -or -not (Test-Path 'C:\vm\payload\original\VasleshKon.ps1')) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 125
}

$name = 'VasleshKonProxy'
$dir = "$env:ProgramFiles\VasleshKon"
$work = 'C:\vk'
$app = "$work\original"
$package = "$work\package\VasleshKon"
$ps = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
$upstream = '203.0.113.10'
$rounds = 5
$idleSamples = 10
$sampleSeconds = 30
# An empty file named quick in the payload gives one short round, to check the script itself.
if (Test-Path 'C:\vm\payload\quick') { $rounds = 1; $idleSamples = 2; $sampleSeconds = 5 }
New-Item -ItemType Directory -Force $work | Out-Null
Copy-Item 'C:\vm\payload\original' $app -Recurse
Expand-Archive 'C:\vm\payload\package.zip' "$work\package"

$report = [ordered]@{ os = [string][Environment]::OSVersion.Version
    processors = [Environment]::ProcessorCount
    memoryBytes = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
    orders = @(); original = [ordered]@{}; ours = [ordered]@{} }
function Save-Report { [IO.File]::WriteAllText('C:\vm\out\compare.json', (ConvertTo-Json -InputObject $report -Depth 8)) }
function Add-Sample([string]$build, [string]$what, $value) {
    if (-not $report[$build].Contains($what)) { $report[$build][$what] = @() }
    $report[$build][$what] += $value
    Write-Output "$build $what $(ConvertTo-Json -InputObject $value -Compress)"
}
function Wait-For([int]$seconds, [scriptblock]$condition) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt $seconds) {
        if (& $condition) { return $true }
        Start-Sleep -Milliseconds 10
    }
    return $false
}

# ---------------------------------------------------------------- the network stand-in
. 'C:\vm\payload\loopback.ps1'
Add-LoopbackAdapter
$adapter = Get-NetAdapter | Where-Object { $_.InterfaceDescription -match 'KM-TEST' }
foreach ($address in '1.1.1.1', '1.0.0.1', $upstream) {
    New-NetIPAddress -InterfaceIndex $adapter.ifIndex -IPAddress $address -PrefixLength 32 | Out-Null
}
$ca = New-SelfSignedCertificate -Type Custom -Subject 'CN=VkBench CA' -KeyUsage CertSign -CertStoreLocation Cert:\LocalMachine\My `
    -TextExtension '2.5.29.19={critical}{text}CA=true'
$leaf = New-SelfSignedCertificate -Type Custom -Subject 'CN=discord.com' -Signer $ca -CertStoreLocation Cert:\LocalMachine\My `
    -TextExtension '2.5.29.17={text}DNS=discord.com&DNS=updates.discord.com&IPAddress=1.1.1.1&IPAddress=1.0.0.1', '2.5.29.37={text}1.3.6.1.5.5.7.3.1'
Export-Certificate -Cert $ca -FilePath "$work\ca.cer" | Out-Null
Import-Certificate -FilePath "$work\ca.cer" -CertStoreLocation Cert:\LocalMachine\Root | Out-Null

Add-Type -OutputAssembly "$work\bench.exe" -OutputType ConsoleApplication -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Net;
using System.Net.Security;
using System.Net.Sockets;
using System.Security.Authentication;
using System.Security.Cryptography.X509Certificates;
using System.Text;
using System.Threading;

public static class Bench {
    static X509Certificate2 certificate;

    public static int Main(string[] args) {
        if (args[0] == "serve") {
            var store = new X509Store(StoreName.My, StoreLocation.LocalMachine);
            store.Open(OpenFlags.ReadOnly);
            certificate = store.Certificates.Find(X509FindType.FindByThumbprint, args[1], false)[0];
            Listen("1.1.1.1", true);
            Listen("1.0.0.1", true);
            Listen(args[2], false);
            Console.WriteLine("ready");
            Thread.Sleep(Timeout.Infinite);
        }
        if (args[0] == "download") {
            var clock = Stopwatch.StartNew();
            double first;
            long got = Fetch(args[1], "/bytes/" + args[2], clock, out first);
            Console.WriteLine(string.Format(CultureInfo.InvariantCulture, "{0} {1:F2} {2:F2}", got, first, clock.Elapsed.TotalMilliseconds));
        }
        if (args[0] == "latency") {
            for (int i = 0; i < int.Parse(args[2]); i++) {
                var clock = Stopwatch.StartNew();
                double first;
                Fetch(args[1], "/bytes/1", clock, out first);
                Console.WriteLine(clock.Elapsed.TotalMilliseconds.ToString("F2", CultureInfo.InvariantCulture));
            }
        }
        return 0;
    }

    static long Fetch(string address, string path, Stopwatch clock, out double first) {
        first = 0;
        using (var client = new TcpClient()) {
            client.Connect(address, 443);
            using (var tls = new SslStream(client.GetStream(), false, delegate { return true; })) {
                tls.AuthenticateAsClient("discord.com", null, SslProtocols.Tls12, false);
                var request = Encoding.ASCII.GetBytes("GET " + path + " HTTP/1.1\r\nHost: discord.com\r\nConnection: close\r\n\r\n");
                tls.Write(request);
                tls.Flush();
                var buffer = new byte[65536];
                long total = 0;
                int read;
                while ((read = tls.Read(buffer, 0, buffer.Length)) > 0) {
                    if (total == 0) first = clock.Elapsed.TotalMilliseconds;
                    total += read;
                }
                if (total == 0) throw new IOException("no answer");
                return total;
            }
        }
    }

    static void Listen(string address, bool dns) {
        var listener = new TcpListener(IPAddress.Parse(address), 443);
        listener.Start(128);
        new Thread(delegate() {
            while (true) {
                var client = listener.AcceptTcpClient();
                ThreadPool.QueueUserWorkItem(delegate { Serve(client, dns); });
            }
        }) { IsBackground = true }.Start();
    }

    static void Serve(TcpClient client, bool dns) {
        try {
            using (client)
            using (var tls = new SslStream(client.GetStream(), false)) {
                tls.AuthenticateAsServer(certificate, false, SslProtocols.Tls12, false);
                var head = new StringBuilder();
                while (!head.ToString().EndsWith("\r\n\r\n")) {
                    int next = tls.ReadByte();
                    if (next < 0 || head.Length > 8192) return;
                    head.Append((char)next);
                }
                if (dns) Answer(tls, head.ToString());
                else Send(tls, head.ToString());
                tls.Flush();
            }
        } catch (IOException) { } catch (AuthenticationException) { } catch (SocketException) { }
    }

    static void Send(SslStream tls, string head) {
        var path = head.Split(' ')[1];
        long length = path.StartsWith("/bytes/") ? long.Parse(path.Substring(7)) : 2;
        var header = Encoding.ASCII.GetBytes("HTTP/1.1 200 OK\r\nContent-Length: " + length + "\r\nConnection: close\r\n\r\n");
        tls.Write(header, 0, header.Length);
        if (head.StartsWith("HEAD")) return;
        var block = new byte[65536];
        while (length > 0) {
            int part = (int)Math.Min(length, block.Length);
            tls.Write(block, 0, part);
            length -= part;
        }
    }

    // One A record with the stand-in's address for any name, and nothing for other types.
    static void Answer(SslStream tls, string head) {
        byte[] query;
        var first = head.Split(new[] { "\r\n" }, StringSplitOptions.None)[0];
        int at = first.IndexOf("dns=");
        if (at >= 0) {
            var text = first.Substring(at + 4).Split(' ', '&')[0].Replace('-', '+').Replace('_', '/');
            query = Convert.FromBase64String(text.PadRight((text.Length + 3) / 4 * 4, '='));
        } else {
            int length = 0;
            foreach (var line in head.Split(new[] { "\r\n" }, StringSplitOptions.None))
                if (line.StartsWith("Content-Length:", StringComparison.OrdinalIgnoreCase)) length = int.Parse(line.Substring(15).Trim());
            query = new byte[length];
            for (int read = 0; read < length; ) {
                int got = tls.Read(query, read, length - read);
                if (got <= 0) return;
                read += got;
            }
        }
        int end = 12;
        while (query[end] != 0) end += query[end] + 1;
        end += 5;
        bool address = query[end - 3] == 1 && query[end - 4] == 0;
        var reply = new List<byte> { query[0], query[1], 0x81, 0x80, 0, 1, 0, (byte)(address ? 1 : 0), 0, 0, 0, 0 };
        for (int i = 12; i < end; i++) reply.Add(query[i]);
        if (address) reply.AddRange(new byte[] { 0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 203, 0, 113, 10 });
        var header = Encoding.ASCII.GetBytes("HTTP/1.1 200 OK\r\nContent-Type: application/dns-message\r\nContent-Length: " + reply.Count + "\r\nConnection: close\r\n\r\n");
        tls.Write(header, 0, header.Length);
        tls.Write(reply.ToArray(), 0, reply.Count);
    }
}
'@

$server = Start-Process "$work\bench.exe" "serve $($leaf.Thumbprint) $upstream" -PassThru -WindowStyle Hidden -RedirectStandardOutput "$work\serve.txt"
if (-not (Wait-For 30 { (Test-Path "$work\serve.txt") -and (Get-Content "$work\serve.txt" -ErrorAction SilentlyContinue) -eq 'ready' })) { throw 'the stand-in server did not start' }
function Invoke-Bench([string]$arguments) {
    $p = Start-Process "$work\bench.exe" $arguments -PassThru -WindowStyle Hidden -RedirectStandardOutput "$work\bench.txt" -RedirectStandardError "$work\bench.err"
    $null = $p.Handle
    if (-not $p.WaitForExit(300000)) { $p.Kill(); throw "bench $arguments timed out" }
    if ($p.ExitCode) { throw "bench $arguments failed: $(Get-Content "$work\bench.err" -Raw)" }
    @(Get-Content "$work\bench.txt")
}
function Measure-Download([string]$address) {
    $bytes = 209715200
    $parts = (Invoke-Bench "download $address $bytes")[0].Split(' ')
    $first = [double]$parts[1]
    $all = [double]$parts[2]
    [ordered]@{ bytes = [long]$parts[0]; msToFirstByte = $first; msTotal = $all
        megabytesPerSecond = [Math]::Round($bytes / 1MB / (($all - $first) / 1000), 1) }
}

# ---------------------------------------------------------------- the two programs
function Invoke-Program([string]$file, [string]$arguments) {
    $p = Start-Process $file $arguments -PassThru -WindowStyle Hidden -RedirectStandardOutput "$work\out.txt" -RedirectStandardError "$work\err.txt"
    $null = $p.Handle
    if (-not $p.WaitForExit(300000)) { $p.Kill(); $p.WaitForExit() }
    $text = [IO.File]::ReadAllText("$work\out.txt") + [IO.File]::ReadAllText("$work\err.txt")
    [ordered]@{ code = $p.ExitCode; text = $text }
}
$install = 'install -NoPrompt -NoAppRestart -Tray off -Mode splitsni -Services Discord,Roblox'
function Install([string]$build) {
    if ($build -eq 'original') {
        Invoke-Program $ps "-NoProfile -ExecutionPolicy Bypass -File $app\VasleshKon.ps1 -Action $install"
    } else {
        Invoke-Program "$package\vasleshkon-cli.exe" $install
    }
}
function Uninstall([string]$build) {
    if ($build -eq 'original') {
        Invoke-Program $ps "-NoProfile -ExecutionPolicy Bypass -File $app\VasleshKon.ps1 -Action uninstall -NoPrompt"
    } else {
        Invoke-Program "$package\vasleshkon-cli.exe" 'uninstall -NoPrompt'
    }
}
function Get-Listening {
    [bool]@([Net.NetworkInformation.IPGlobalProperties]::GetIPGlobalProperties().GetActiveTcpListeners() |
        Where-Object { $_.Port -eq 443 -and $_.Address.ToString() -eq '127.0.0.1' }).Count
}
function Get-ServicePid { [int](Get-CimInstance Win32_Service -Filter "Name='$name'").ProcessId }
function Stop-Ours {
    Stop-Service $name -Force -ErrorAction SilentlyContinue
    if (-not (Wait-For 60 { -not (Get-Process 'VasleshKon-service' -ErrorAction SilentlyContinue) -and -not (Get-Listening) })) { throw 'the service did not stop' }
}

# ---------------------------------------------------------------- the window
Add-Type -AssemblyName Accessibility, UIAutomationClient, UIAutomationTypes
# Flutter shows its page only to the older accessibility interface (as tests\vm\window does).
Add-Type -ReferencedAssemblies Accessibility -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using Accessibility;
public static class Reader {
    [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr w, uint which);
    [DllImport("oleacc.dll")] static extern int AccessibleObjectFromWindow(IntPtr w, uint id, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out object o);
    [DllImport("oleacc.dll")] static extern int AccessibleChildren(IAccessible a, int start, int count, [Out] object[] kids, out int got);
    public static List<string> Read(IntPtr view) {
        var list = new List<string>(); var iid = new Guid("618736e0-3c3d-11cf-810c-00aa00389b71"); object o;
        if (AccessibleObjectFromWindow(view, 0xFFFFFFFC, ref iid, out o) == 0) Walk((IAccessible)o, 0, 0, list);
        return list;
    }
    static void Walk(IAccessible a, object child, int depth, List<string> list) {
        string name = null;
        try { name = a.get_accName(child); } catch { }
        if (!string.IsNullOrEmpty(name)) list.Add(name.Replace("\n", " / "));
        if (!(child is int && (int)child == 0) || depth > 30) return;
        int n = 0; try { n = a.accChildCount; } catch { }
        if (n == 0) return;
        var kids = new object[n]; int got; AccessibleChildren(a, 0, n, kids, out got);
        for (var i = 0; i < got; i++) { var kid = kids[i] as IAccessible; if (kid != null) Walk(kid, 0, depth + 1, list); else Walk(a, kids[i], depth + 1, list); }
    }
}
public static class Job {
    [DllImport("kernel32.dll")] public static extern IntPtr CreateJobObjectW(IntPtr security, IntPtr name);
    [DllImport("kernel32.dll")] public static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
    [DllImport("kernel32.dll")] static extern bool TerminateJobObject(IntPtr job, uint code);
    [DllImport("kernel32.dll")] static extern bool QueryInformationJobObject(IntPtr job, int kind, IntPtr info, int size, IntPtr got);
    public static void Kill(IntPtr job) { TerminateJobObject(job, 1); }
    // Processor time of every process the job ever held, in milliseconds.
    public static double Cpu(IntPtr job) {
        var info = Marshal.AllocHGlobal(48);
        try {
            if (!QueryInformationJobObject(job, 1, info, 48, IntPtr.Zero)) return -1;
            return (Marshal.ReadInt64(info, 0) + Marshal.ReadInt64(info, 8)) / 10000.0;
        } finally { Marshal.FreeHGlobal(info); }
    }
    public static List<int> Processes(IntPtr job) {
        var found = new List<int>();
        var info = Marshal.AllocHGlobal(8 + 8 * 256);
        try {
            if (QueryInformationJobObject(job, 3, info, 8 + 8 * 256, IntPtr.Zero))
                for (int i = 0; i < Marshal.ReadInt32(info, 4); i++) found.Add((int)Marshal.ReadInt64(info, 8 + 8 * i));
        } finally { Marshal.FreeHGlobal(info); }
        return found;
    }
}
'@
$statuses = '(Running|Stopped|Not installed|Repair needed)'
# Starts the window and returns it with the milliseconds until it names a status.
function Start-Window([string]$build) {
    $job = [Job]::CreateJobObjectW([IntPtr]::Zero, [IntPtr]::Zero)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    if ($build -eq 'original') {
        $p = Start-Process $ps "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File $app\VasleshKon-gui.ps1" -PassThru
    } else {
        $folder = $package
        if (Test-Path "$dir\App\vasleshkon.exe") { $folder = "$dir\App" }
        $p = Start-Process "$folder\vasleshkon.exe" -PassThru
    }
    [void][Job]::AssignProcessToJobObject($job, $p.Handle)
    $seen = $null
    while (-not $seen -and $clock.Elapsed.TotalSeconds -lt 90) {
        if ($build -eq 'original') {
            $root = [Windows.Automation.AutomationElement]::RootElement
            $own = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ProcessIdProperty, $p.Id)
            $window = $root.FindFirst([Windows.Automation.TreeScope]::Children, $own)
            if ($window) {
                $all = $window.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)
                $seen = @($all | ForEach-Object { $_.Current.Name }) -match "^$statuses$" | Select-Object -First 1
            }
        } else {
            $p.Refresh()
            if ($p.MainWindowHandle -ne 0) {
                $view = [Reader]::GetWindow($p.MainWindowHandle, 5)
                $seen = @([Reader]::Read($view)) -match "^Status: $statuses" | Select-Object -First 1
            }
        }
        if (-not $seen) { Start-Sleep -Milliseconds 50 }
    }
    if (-not $seen) { throw "$build window showed no status" }
    [ordered]@{ job = $job; ms = $clock.ElapsedMilliseconds; status = [string]$seen }
}
function Stop-Window($window) { [Job]::Kill($window.job); Start-Sleep 2 }

# ---------------------------------------------------------------- idle
# Every half minute: processor time used since the last look, and memory, of all the processes.
function Measure-Idle([string]$build, [string]$what, [int[]]$singles, $job) {
    function Get-Cpu {
        $total = 0.0
        foreach ($id in $singles) { $total += (Get-Process -Id $id).TotalProcessorTime.TotalMilliseconds }
        if ($job) { $total += [Job]::Cpu($job) }
        $total
    }
    Start-Sleep 30
    $before = Get-Cpu
    foreach ($i in 1..$idleSamples) {
        Start-Sleep $sampleSeconds
        $now = Get-Cpu
        $ids = @($singles)
        if ($job) { $ids += @([Job]::Processes($job)) }
        $processes = @($ids | ForEach-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue })
        Add-Sample $build $what ([ordered]@{ cpuMs = [Math]::Round($now - $before, 1)
                workingSetBytes = ($processes | Measure-Object WorkingSet64 -Sum).Sum
                privateBytes = ($processes | Measure-Object PrivateMemorySize64 -Sum).Sum
                processes = $processes.Count })
        $before = $now
    }
    Save-Report
}

function Get-FolderBytes([string]$folder) { [long](Get-ChildItem $folder -Recurse -File -Force | Measure-Object Length -Sum).Sum }

# ---------------------------------------------------------------- the rounds
foreach ($round in 1..$rounds) {
    if ($round % 2) { $order = 'original', 'ours' } else { $order = 'ours', 'original' }
    $report.orders += , $order
    foreach ($build in $order) {
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $done = Install $build
        $ms = $clock.ElapsedMilliseconds
        if ($done.code) { $done.text; throw "$build install exited with $($done.code)" }
        Add-Sample $build 'installMs' $ms
        if (-not (Wait-For 60 { Get-Listening })) { throw "$build does not listen after install" }

        Stop-Ours
        $clock = [Diagnostics.Stopwatch]::StartNew()
        & sc.exe start $name | Out-Null
        if (-not (Wait-For 60 { Get-Listening })) { throw "$build did not start listening" }
        Add-Sample $build 'serviceStartMs' $clock.ElapsedMilliseconds

        Start-Sleep 3
        $null = Invoke-Bench 'latency 127.0.0.1 1'
        $latencies = @(Invoke-Bench 'latency 127.0.0.1 30' | ForEach-Object { [double]::Parse($_, [Globalization.CultureInfo]::InvariantCulture) })
        Add-Sample $build 'latencyMs' @($latencies)
        Add-Sample $build 'download' (Measure-Download '127.0.0.1')
        Add-Sample $build 'downloadDirect' (Measure-Download $upstream)

        $window = Start-Window $build
        Add-Sample $build 'windowColdStartMs' $window.ms
        Stop-Window $window

        if ($round -eq 1) {
            Add-Sample $build 'installedBytes' (Get-FolderBytes $dir)
            if ($build -eq 'original') {
                Add-Sample $build 'downloadedBytes' (Get-FolderBytes 'C:\vm\payload\original')
            } else {
                Add-Sample $build 'downloadedBytes' (Get-Item 'C:\vm\payload\package.zip').Length
                Add-Sample $build 'extractedBytes' (Get-FolderBytes $package)
            }
            $service = Get-ServicePid
            Measure-Idle $build 'idleService' @($service) $null
            $exe = "$dir\VasleshKon-service.exe"
            $tray = Start-Process $exe '--tray' -PassThru
            $window = Start-Window $build
            Measure-Idle $build 'idleServiceWindowTray' @($service, $tray.Id) $window.job
            Stop-Window $window
            $tray.Kill()
        }

        # As tests\vm\drop-in: forget earlier failures, so that both are due after five seconds.
        & sc.exe failure $name 'reset=' '1' 'actions=' 'restart/5000/restart/15000/restart/60000' | Out-Null
        Start-Sleep 3
        $old = Get-ServicePid
        Stop-Process -Id $old -Force
        $clock = [Diagnostics.Stopwatch]::StartNew()
        if (-not (Wait-For 90 { -not (Get-Listening) })) { throw "$build still listens after it was killed" }
        if (-not (Wait-For 90 { Get-Listening })) { throw "$build did not come back" }
        Add-Sample $build 'recoveryMs' $clock.ElapsedMilliseconds

        $clock = [Diagnostics.Stopwatch]::StartNew()
        $done = Uninstall $build
        $ms = $clock.ElapsedMilliseconds
        if ($done.code) { $done.text; throw "$build uninstall exited with $($done.code)" }
        Add-Sample $build 'uninstallMs' $ms
        if (-not (Wait-For 60 { -not (Get-Service $name -ErrorAction SilentlyContinue) })) { throw "$build left its service" }
        Save-Report
    }
}

# Median and range of every series of plain numbers, so the table can be read off the file.
function Get-Summary($values) {
    $sorted = @($values | Sort-Object)
    $middle = [int][Math]::Floor($sorted.Count / 2)
    $median = $sorted[$middle]
    if ($sorted.Count % 2 -eq 0) { $median = ($sorted[$middle - 1] + $sorted[$middle]) / 2 }
    [ordered]@{ n = $sorted.Count; median = [Math]::Round($median, 2); min = $sorted[0]; max = $sorted[-1] }
}
$summary = [ordered]@{}
foreach ($build in 'original', 'ours') {
    $r = $report[$build]
    $s = [ordered]@{}
    foreach ($what in 'installMs', 'uninstallMs', 'serviceStartMs', 'windowColdStartMs', 'recoveryMs', 'installedBytes', 'downloadedBytes') {
        $s[$what] = Get-Summary $r[$what]
    }
    $s.latencyMs = Get-Summary @($r.latencyMs | ForEach-Object { $_ })
    foreach ($kind in 'download', 'downloadDirect') {
        $s["$kind MBps"] = Get-Summary @($r[$kind] | ForEach-Object { $_.megabytesPerSecond })
    }
    foreach ($kind in 'idleService', 'idleServiceWindowTray') {
        foreach ($field in 'cpuMs', 'workingSetBytes', 'privateBytes') {
            $s["$kind $field"] = Get-Summary @($r[$kind] | ForEach-Object { $_[$field] })
        }
    }
    $summary[$build] = $s
}
$report.summary = $summary
Save-Report
$server.Kill()
Write-Output 'measured'
