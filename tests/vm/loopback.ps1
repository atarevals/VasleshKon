# Adds Microsoft's loopback adapter, which needs no hardware, to a VM without a network. Dot-source it from the payload.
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
function Add-LoopbackAdapter {
    [Loopback]::Add("$env:SystemRoot\INF\netloop.inf")
    for ($i = 0; $i -lt 60; $i++) {
        $adapter = Get-NetAdapter | Where-Object { $_.InterfaceDescription -match 'KM-TEST' -and $_.Status -eq 'Up' }
        if ($adapter) { break }
        Start-Sleep -Milliseconds 500
    }
    if (-not $adapter) { throw 'the test adapter did not come up' }
    New-NetIPAddress -InterfaceIndex $adapter.ifIndex -IPAddress '10.9.9.1' -PrefixLength 24 -DefaultGateway '10.9.9.254' | Out-Null
    Set-DnsClientServerAddress -InterfaceIndex $adapter.ifIndex -ServerAddresses '10.9.9.9'
    Start-Sleep 5   # Windows first checks that nobody else has the address.
}
