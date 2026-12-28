# Packs a finished app folder as Setup.exe (Inno Setup 6) and as an MSIX, and gives the release files their names.
param(
    [Parameter(Mandatory)][string]$App,
    [Parameter(Mandatory)][string]$Output,
    [Parameter(Mandatory)][string]$Version
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$release = (New-Item -ItemType Directory "$Output\release").FullName
Copy-Item "$Output\VasleshKon-$Version-windows-x64.zip" "$release\VasleshKon-Windows-Portable-x64.zip"

# What gets installed is not portable.
Copy-Item $App "$Output\installed" -Recurse
$App = "$Output\installed"
Remove-Item "$App\portable.txt"
$list = Get-Content "$App\MANIFEST.sha256" | Where-Object { $_ -notlike '*  portable.txt' }
[IO.File]::WriteAllText("$App\MANIFEST.sha256", ($list -join "`n") + "`n")

$iscc = @($env:ISCC, "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is missing. Install it or set ISCC to the path of ISCC.exe.' }
$makeappx = Get-Item "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $makeappx) { throw 'makeappx.exe from the Windows SDK is missing.' }

# 3.0.0-beta.2 is 3.0.0.2, and 3.0.0 has to be later than all of its betas.
if ($Version -notmatch '^(\d+\.\d+\.\d+)(?:-[a-z]+\.(\d+))?$') { throw "Use a version like 3.0.0 or 3.0.0-beta.1, not $Version." }
$numbers = "$($Matches[1]).$($Matches[2] ?? 1000)"

$sign = if ($env:VK_SIGN_PFX) { '/DSigned', "/Svk=pwsh.exe -NoProfile -File `$q$PSScriptRoot\sign.ps1`$q `$f" }
& $iscc /Qp "/DApp=$App" "/DVersion=$Version" "/DNumbers=$numbers" "/DRoot=$root" "/O$release" @sign "$PSScriptRoot\setup.iss"
if ($LASTEXITCODE) { throw "Inno Setup failed with exit code $LASTEXITCODE." }

# Windows refuses an MSIX whose publisher is not the subject of its certificate.
$publisher = 'CN=VasleshKon'
if ($env:VK_SIGN_PFX) {
    $certificate = [Security.Cryptography.X509Certificates.X509Certificate2]::new($env:VK_SIGN_PFX, $env:VK_SIGN_PASSWORD)
    $publisher = $certificate.Subject
}
$layout = "$Output\msix"
Copy-Item $App $layout -Recurse
$manifest = [IO.File]::ReadAllText("$PSScriptRoot\AppxManifest.xml")
$manifest = $manifest.Replace('{publisher}', [Security.SecurityElement]::Escape($publisher)).Replace('{version}', $numbers)
[IO.File]::WriteAllText("$layout\AppxManifest.xml", $manifest)

Add-Type -AssemblyName System.Drawing
$mark = [Drawing.Image]::FromFile("$root\app\assets\mark.png")
$orange = [Drawing.Imaging.ColorMatrix]::new()   # The mark is white; the accent colour is #FF5300.
$orange.Matrix11 = 83 / 255
$orange.Matrix22 = 0
$tint = [Drawing.Imaging.ImageAttributes]::new()
$tint.SetColorMatrix($orange)
New-Item -ItemType Directory "$layout\Assets" | Out-Null
foreach ($size in 44, 50, 150) {
    $image = [Drawing.Bitmap]::new($size, $size)
    $canvas = [Drawing.Graphics]::FromImage($image)
    $canvas.InterpolationMode = 'HighQualityBicubic'
    $edge = $size -eq 150 ? 35 : 0
    $area = [Drawing.Rectangle]::new($edge, $edge, $size - 2 * $edge, $size - 2 * $edge)
    $canvas.DrawImage($mark, $area, 0, 0, $mark.Width, $mark.Height, 'Pixel', $tint)
    $image.Save("$layout\Assets\$size.png")
    $canvas.Dispose(); $image.Dispose()
}
$mark.Dispose()

$msix = "$release\VasleshKon-Windows-Setup-x64.msix"
& $makeappx pack /o /h SHA256 /d $layout /p $msix | Out-Null
if ($LASTEXITCODE) { throw "makeappx failed with exit code $LASTEXITCODE." }
if ($env:VK_SIGN_PFX) {
    & "$PSScriptRoot\sign.ps1" $msix
    [IO.File]::WriteAllBytes("$release\VasleshKon.cer", $certificate.Export('Cert'))
}

$sums = Get-ChildItem $release -File | Sort-Object Name | ForEach-Object { "$((Get-FileHash $_).Hash.ToLower())  $($_.Name)" }
[IO.File]::WriteAllText("$release\SHA256SUMS.txt", ($sums -join "`n") + "`n")
Write-Host "Wrote $release."
