# Signs files with the certificate in VK_SIGN_PFX (a .pfx path) and VK_SIGN_PASSWORD.
param([Parameter(Mandatory)][string[]]$Path)

$ErrorActionPreference = 'Stop'
$signtool = Get-Item "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $signtool) { throw 'signtool.exe from the Windows SDK is missing.' }

foreach ($file in $Path) {
    # The timestamp server fails now and then. Without a timestamp the signature ends with the certificate.
    for ($try = 1; ; $try++) {
        & $signtool sign /q /fd sha256 /f $env:VK_SIGN_PFX /p $env:VK_SIGN_PASSWORD /tr http://timestamp.digicert.com /td sha256 $file
        if (-not $LASTEXITCODE) { break }
        if ($try -eq 4) { throw "Signing $file failed with exit code $LASTEXITCODE." }
        Start-Sleep (5 * $try)
    }
}
