# Writes the text of a GitHub release. With VT_API_KEY set it also scans the files on VirusTotal.
param(
    [Parameter(Mandatory)][string]$Tag,
    [Parameter(Mandatory)][string]$Files
)

$ErrorActionPreference = 'Stop'
$repository = 'atarevals/VasleshKon'
$packages = @(
    @{ File = 'VasleshKon-Windows-Setup-x64.exe'; Badge = 'Setup-x64-0078D4'; Name = 'Setup x64' }
    @{ File = 'VasleshKon-Windows-Portable-x64.zip'; Badge = 'Portable-x64-5AA9D6'; Name = 'Portable x64' }
    @{ File = 'VasleshKon-Windows-Setup-x64.msix'; Badge = 'MSIX-x64-005A9E'; Name = 'MSIX x64' }
)

function Get-Badge([string]$text, [string]$alt) { "<img src=`"https://img.shields.io/badge/${text}?style=flat-square`" alt=`"$alt`">" }

# A failed scan must not stop the release: the cell then only links to the file's page.
function Get-Scan([string]$path) {
    $page = "https://www.virustotal.com/gui/file/$((Get-FileHash $path).Hash.ToLower())"
    $badge = Get-Badge 'VirusTotal-report-8A8A8A' 'VirusTotal report'
    try {
        $headers = @{ 'x-apikey' = $env:VT_API_KEY }
        $id = (Invoke-RestMethod 'https://www.virustotal.com/api/v3/files' -Method Post -Headers $headers -Form @{ file = Get-Item $path }).data.id
        for ($i = 0; $i -lt 30; $i++) {
            Start-Sleep 20
            $scan = (Invoke-RestMethod "https://www.virustotal.com/api/v3/analyses/$id" -Headers $headers).data.attributes
            if ($scan.status -ne 'completed') { continue }
            $bad = $scan.stats.malicious + $scan.stats.suspicious
            $all = $bad + $scan.stats.undetected + $scan.stats.harmless
            $badge = $bad ? (Get-Badge "$bad%2F$all-D9A400" "$bad of $all") : (Get-Badge "Safe-0%2F$all-44CC11" "0 of $all")
            break
        }
    } catch { [Console]::Error.WriteLine("VirusTotal: $_") }
    "<a href=`"$page`">$badge</a>"
}

$rows = foreach ($package in $packages) {
    $url = "https://github.com/$repository/releases/download/$Tag/$($package.File)"
    $count = "https://img.shields.io/github/downloads/$repository/$Tag/$($package.File)?style=flat-square&label=&color=44CC11"
    $scan = if ($env:VT_API_KEY) { "<td>$(Get-Scan (Join-Path $Files $package.File))</td>" }
    $first = if ($package -eq $packages[0]) { "<td rowspan=`"$($packages.Count)`">Windows 10 / 11</td>" }
    "<tr>$first<td><a href=`"$url`">$(Get-Badge $package.Badge $package.Name)</a></td><td><img src=`"$count`" alt=`"Downloads`"></td>$scan</tr>"
}
$scanHead = if ($env:VT_API_KEY) { '<th>VirusTotal</th>' }

$changes = npx --yes git-cliff@2.14.2 --latest --strip all | Where-Object { $_ -notlike '## *' }
if ($LASTEXITCODE) { throw 'git-cliff failed.' }

@"
## Downloads

**Download for your system:**

**بر اساس سیستم عامل خود دانلود کنید:**

<table>
<tr><th>OS</th><th>Download</th><th>Downloads</th>$scanHead</tr>
$($rows -join "`n")
</table>

**Not sure?** Take **Setup**. **Portable** needs no installation and removes its changes when you close it.

**مطمئن نیستید؟** نسخهٔ **Setup** را بگیرید. نسخهٔ **Portable** نیازی به نصب ندارد و با بستن برنامه تغییراتش را برمی‌گرداند.

## What's changed

$("$($changes -join "`n")".Trim())

[Full changelog](https://github.com/$repository/blob/main/CHANGELOG.md)

<details>
<summary>Signature and checks</summary>

- The programs are signed with VasleshKon's own certificate. No public authority issued it, so Windows SmartScreen can still warn you.
- The MSIX installs only after you trust that certificate: open ``VasleshKon.cer`` → **Install Certificate** → **Local Machine** → **Trusted People**. Before you remove the MSIX, use **Uninstall** in the app, because Windows does not undo the service, hosts entries and DNS rule for it.
- GitHub records that these files were built from this repository: ``gh attestation verify <file> --repo $repository``
- ``SHA256SUMS.txt`` lists the hash of every file.

</details>
"@
