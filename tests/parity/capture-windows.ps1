# Runs the original Windows code on fake inputs and records what it does.
#   .\capture-windows.ps1          rewrite tests\fixtures\windows\*.json
#   .\capture-windows.ps1 -Check   fail if a fixture differs from the original's behavior
# Only --check-config, extracted functions and offline members of the compiled proxy run. Init, Run, Diagnose and
# Tune never do. Sockets are 127.0.0.1 on ephemeral ports only. Nothing resolves a name or reads the real hosts
# file, registry or profile.
param(
    [switch]$Check,
    [string]$Source = (Join-Path $PSScriptRoot '..\..\..\VasleshKon-Source'),
    [string]$Fixtures = (Join-Path $PSScriptRoot '..\fixtures\windows'),
    [string]$Scratch = 'E:\AI\Claude\Temp\vk-w03'
)
$ErrorActionPreference = 'Stop'

# The original runs under Windows PowerShell 5.1, so the capture must too.
if ($PSVersionTable.PSEdition -eq 'Core') {
    & "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -STA -ExecutionPolicy Bypass -File $PSCommandPath `
        -Source $Source -Fixtures $Fixtures -Scratch $Scratch $(if ($Check) { '-Check' })
    exit $LASTEXITCODE
}
Add-Type -AssemblyName PresentationFramework

$Source = (Resolve-Path -LiteralPath $Source).Path
$null = New-Item -ItemType Directory -Force -Path $Scratch
$latin1 = [Text.Encoding]::GetEncoding(28591)
$utf8 = New-Object Text.UTF8Encoding $false
$captured = [ordered]@{}

# --- Helpers -------------------------------------------------------------------------------------

function Get-SourceHash([string]$name) { (Get-FileHash -LiteralPath (Join-Path $Source $name) -Algorithm SHA256).Hash }

# Exact source text of named functions and top-level constants.
function Get-SourceText([string]$file, [string[]]$functions, [string[]]$constants = @()) {
    $tokens = $null; $errors = $null
    $ast = [Management.Automation.Language.Parser]::ParseFile((Join-Path $Source $file), [ref]$tokens, [ref]$errors)
    if ($errors.Count) { throw "$file does not parse: $($errors[0].Message)" }
    foreach ($name in $constants) {
        $hit = @($ast.EndBlock.Statements | Where-Object {
            $_ -is [Management.Automation.Language.AssignmentStatementAst] -and
            $_.Left -is [Management.Automation.Language.VariableExpressionAst] -and $_.Left.VariablePath.UserPath -eq $name })
        if ($hit.Count -ne 1) { throw "Expected one `$$name in $file, found $($hit.Count)." }
        $hit[0].Extent.Text
    }
    foreach ($name in $functions) {
        $hit = @($ast.FindAll({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq $name }, $true))
        if ($hit.Count -ne 1) { throw "Expected one function $name in $file, found $($hit.Count)." }
        $hit[0].Extent.Text
    }
}

# One case per line keeps fixture diffs readable.
function Add-Fixture([string]$name, [string[]]$files, [string]$about, [object[]]$cases) {
    $dupes = @($cases | Group-Object { $_.name } -CaseSensitive | Where-Object { $_.Count -gt 1 })
    if ($dupes.Count) { throw "$name has duplicate case names: $($dupes.Name -join ', ')" }
    $hashes = [ordered]@{}
    foreach ($f in $files) { $hashes[$f] = Get-SourceHash $f }
    $rows = @($cases | ForEach-Object { '    ' + (ConvertTo-Json -InputObject $_ -Compress -Depth 8) })
    $captured["$name.json"] = "{`n  ""about"": $(ConvertTo-Json $about),`n  ""sourceSha256"": $(ConvertTo-Json $hashes -Compress),`n" +
        "  ""cases"": [`n$($rows -join ",`n")`n  ]`n}`n"
}

function Get-Base64([byte[]]$bytes) { [Convert]::ToBase64String($bytes) }

# --- Service configuration: real exit codes from the compiled original -----------------------------

$cs = 'VasleshKon-proxy.cs', 'VasleshKon-service.cs'
$build = Join-Path $Scratch ('build-' + (($cs | ForEach-Object { (Get-SourceHash $_).Substring(0, 12) }) -join '-'))
$exe = Join-Path $build 'VasleshKon-service.exe'
# Same references as Install-ProxyService.
$refs = 'System', 'System.Core', 'System.ServiceProcess', 'System.Windows.Forms', 'System.Drawing', 'System.Security'
if (-not (Test-Path -LiteralPath $exe)) {
    $null = New-Item -ItemType Directory -Force -Path $build
    $cs | ForEach-Object { Copy-Item -LiteralPath (Join-Path $Source $_) -Destination $build -Force }
    $log = & "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /noconfig /target:winexe "/out:$exe" `
        @($refs | ForEach-Object { "/r:$_.dll" }) @($cs | ForEach-Object { Join-Path $build $_ })
    if ($LASTEXITCODE -ne 0) { throw "csc failed:`n$($log -join "`n")" }
}

function Get-ConfigExit([string]$path) {
    # Without both arguments the program would try to run as a service.
    if (-not $path) { throw 'A config path is required.' }
    $info = New-Object Diagnostics.ProcessStartInfo $exe, "--check-config `"$path`""
    $info.UseShellExecute = $false; $info.CreateNoWindow = $true
    $p = [Diagnostics.Process]::Start($info)
    if (-not $p.WaitForExit(15000)) { $p.Kill(); throw "Timed out on $path" }
    if ($p.ExitCode -notin 0, 2) { throw "Unexpected exit $($p.ExitCode) on $path" }
    return $p.ExitCode
}
$confFile = Join-Path $Scratch 'case.conf'
$missing = Join-Path $Scratch 'does-not-exist'
function Test-ConfigBytes([byte[]]$bytes) { [IO.File]::WriteAllBytes($confFile, $bytes); Get-ConfigExit $confFile }

$base = "mode=auto`nservices=Discord,Roblox"
# The first seven are recorded in ARCHITECTURE.md. Their results are asserted below.
$known = [ordered]@{
    'known: minimal automatic'   = $base, 0
    'known: explicit options'    = "mode=split2`nservices=Wattpad`ndns=quad9`nbridge=off`ntray=off`nlog=problems", 0
    'known: duplicate service'   = "mode=auto`nservices=Discord,Discord", 2
    'known: lowercase service'   = "mode=auto`nservices=discord", 2
    'known: empty service'       = "mode=auto`nservices=", 2
    'known: duplicate dns'       = "$base`ndns=auto`ndns=quad9", 2
    'known: extra key'           = "$base`nextra=1", 2
}
$texts = [ordered]@{}
foreach ($k in $known.Keys) { $texts[$k] = $known[$k][0] }
foreach ($v in 'auto', 'splitsni', 'split2', 'tlsrec', 'tlsrecmid', 'tlsrec2', 'oob2', 'oob', 'oobmid', 'oobdis', 'disoob', 'disoobsni', 'splitdis',
               'oobtls', 'disordersni', 'disordertls', 'disorder', 'recfrag', 'multi', 'frag', 'bogus', 'Auto', 'SplitSNI', '', ' auto', 'auto ') {
    $texts["mode=[$v]"] = "mode=$v`nservices=Discord"
}
$options = [ordered]@{
    dns    = 'auto', 'cloudflare', 'google', 'adguard', 'quad9', 'bogus', 'Cloudflare', '', 'auto '
    bridge = 'on', 'off', 'true', 'ON', '', 'off '
    tray   = 'on', 'off', 'true', 'ON', '', 'off '
    log    = 'normal', 'problems', 'verbose', 'Normal', '', 'problems '
}
foreach ($k in $options.Keys) { foreach ($v in $options[$k]) { $texts["$k=[$v]"] = "$base`n$k=$v" } }
foreach ($v in 'Discord', 'Roblox', 'Wattpad', 'Wattpad,Roblox,Discord', 'Discord,Roblox,Wattpad', 'Discord, Roblox', 'Discord,', ',Discord',
               'Discord,,Roblox', 'Discord;Roblox', 'Steam', 'Discord,Steam', 'Roblox,Discord,Roblox') {
    $texts["services=[$v]"] = "mode=auto`nservices=$v"
}
foreach ($k in 'mode', 'services', 'bridge', 'tray', 'log') {
    $v = @{ mode = 'auto'; services = 'Discord,Roblox'; bridge = 'on'; tray = 'on'; log = 'normal' }[$k]
    $texts["duplicate key $k"] = "$base`n$(if ($k -in 'mode', 'services') { '' } else { "$k=$v`n" })$k=$v"
}
$texts['missing mode'] = 'services=Discord'
$texts['missing services'] = 'mode=auto'
$texts['keys in reverse order'] = "log=normal`ntray=on`nbridge=on`ndns=auto`nservices=Discord`nmode=auto"
$texts['empty file'] = ''
$texts['trailing LF'] = "$base`n"
$texts['CRLF line endings'] = "mode=auto`r`nservices=Discord,Roblox`r`n"
$texts['CR line endings'] = "mode=auto`rservices=Discord,Roblox`r"
$texts['blank line between'] = "mode=auto`n`nservices=Discord"
$texts['two trailing LF'] = "$base`n`n"
$texts['comment line'] = "# comment`n$base"
$texts['comment containing equals'] = "# a=b`n$base"
$texts['line without equals'] = "$base`ndns"
$texts['line starting with equals'] = "$base`n=auto"
$texts['spaces around equals'] = "mode = auto`nservices = Discord"
$texts['leading space in key'] = " mode=auto`nservices=Discord"
$texts['uppercase key'] = "Mode=auto`nservices=Discord"
$texts['second equals in value'] = "$base`ndns=auto=quad9"
$texts['NUL in value'] = "$base`ndns=auto`0"

$raw = [ordered]@{}
foreach ($k in $texts.Keys) { $raw[$k] = $utf8.GetBytes($texts[$k]) }
$raw['UTF-8 BOM'] = [byte[]](0xEF, 0xBB, 0xBF) + $utf8.GetBytes($base)
$raw['UTF-16 LE BOM'] = [byte[]](0xFF, 0xFE) + [Text.Encoding]::Unicode.GetBytes($base)
$raw['UTF-16 LE without BOM'] = [Text.Encoding]::Unicode.GetBytes($base)
$raw['invalid UTF-8 in value'] = $utf8.GetBytes("$base`ndns=auto") + [byte[]](0xFF)

$cases = @(foreach ($k in $raw.Keys) {
    [ordered]@{ name = $k; input = $utf8.GetString($raw[$k]); inputB64 = (Get-Base64 $raw[$k]); exit = (Test-ConfigBytes $raw[$k]) }
})
$cases += [ordered]@{ name = 'missing file'; input = $null; inputB64 = $null; exit = (Get-ConfigExit $missing) }
foreach ($c in $cases) {
    if ($known.Contains($c.name) -and $c.exit -ne $known[$c.name][1]) { throw "$($c.name) returned $($c.exit), ARCHITECTURE.md records $($known[$c.name][1])." }
}
Add-Fixture 'config' $cs 'VasleshKon-service.exe --check-config <file>. inputB64 is authoritative, input is its UTF-8 view.' $cases

# --- Extracted PowerShell functions ----------------------------------------------------------------

$main = 'VasleshKon.ps1'; $install = 'VasleshKon-service-install.ps1'; $gui = 'VasleshKon-gui.ps1'
$text = @(
    Get-SourceText $main ('Get-InstalledServices', 'Resolve-Services', 'Read-Hosts', 'Hosts-Active', 'Remove-Block', 'Remove-ForeignEntries', 'Edit-LauncherSettings',
        'Write-DiscordSettingsJson', 'Set-DiscordUpdateSettings', 'Restore-DiscordUpdateSettings') `
        ('HostsEnc', 'Begin', 'End', 'UpdateBridgePort', 'UpdateBridgeUrl', 'ServiceDomains', 'AllServices')
    Get-SourceText $install ('Get-ServiceOption', 'Resolve-ServiceOption', 'Get-ServiceConfigLines') ('ServiceOptionDefaults')
    Get-SourceText $gui ('Is-Installed', 'Show-Status', 'Set-State', 'Update-Buttons', 'Update-Map', 'Set-Busy', 'Get-Selected', 'Get-Settings',
        'Get-ChangedSettings', 'Get-Mode', 'Get-Choice', 'Set-Choice') ('Modes', 'DnsChoices')
) -join "`n"
. ([scriptblock]::Create($text))

# Every path the extracted functions can reach points into scratch.
$HostsPath = Join-Path $Scratch 'case-hosts'
$ServiceConf = $missing
$ServiceDir = $missing
$fakeRule = $null
function Get-DnsRules { if ($fakeRule) { [pscustomobject]@{ DisplayName = $fakeRule } } }

# --- Service selection -----------------------------------------------------------------------------

function Set-FakeInstall([string]$conf, [string]$hosts, [string]$rule) {
    if ($conf) { [IO.File]::WriteAllText($confFile, $conf, [Text.Encoding]::ASCII); $script:ServiceConf = $confFile } else { $script:ServiceConf = $missing }
    [IO.File]::WriteAllText($HostsPath, $hosts, $HostsEnc)
    $script:fakeRule = $rule
}
function Get-SelectionCase([string]$name, [string]$given, [string]$conf = '', [string]$hosts = '', [string]$rule = '') {
    Set-FakeInstall $conf $hosts $rule
    $script:Services = $given
    $case = [ordered]@{ name = $name; services = $given; conf = $conf; hosts = $hosts; dnsRule = $rule
                        installed = [string[]]@(Get-InstalledServices); resolved = $null; error = $null }
    try { $case.resolved = [string[]]@(Resolve-Services) } catch { $case.error = $_.Exception.Message }
    return $case
}
$given = @(
    'Discord', 'Roblox', 'Wattpad'
    'Discord,Roblox', 'Roblox,Discord', 'Discord,Wattpad', 'Wattpad,Discord', 'Roblox,Wattpad', 'Wattpad,Roblox'
    'Discord,Roblox,Wattpad', 'Discord,Wattpad,Roblox', 'Roblox,Discord,Wattpad', 'Roblox,Wattpad,Discord', 'Wattpad,Discord,Roblox', 'Wattpad,Roblox,Discord'
    'Wattpad,discord,Discord', 'DISCORD', 'Discord , Roblox', 'Discord,,Roblox', 'Discord,', ',Discord', ',', ' ', ' Discord', 'Discord ', 'Discord Roblox', 'Discord;Roblox'
    'Steam', 'Discord,Steam', 'Steam,Epic', 'steam,Discord,STEAM'
)
$block = "$Begin`r`n# Services: {0}`r`n127.0.0.1`tdiscord.com`r`n$End`r`n"
$cases = @(
    foreach ($g in $given) { Get-SelectionCase "given [$g]" $g }
    Get-SelectionCase 'given wins over installed' 'Wattpad' "mode=auto`r`nservices=Discord`r`n"
    Get-SelectionCase 'first install uses defaults' ''
    Get-SelectionCase 'config' '' "mode=auto`r`nservices=Wattpad,Discord`r`n"
    Get-SelectionCase 'config ignores case' '' "mode=auto`r`nservices=discord`r`n"
    Get-SelectionCase 'config drops unknown names' '' "mode=auto`r`nservices=Steam,Roblox`r`n"
    Get-SelectionCase 'config with only unknown names' '' "mode=auto`r`nservices=Steam`r`n"
    Get-SelectionCase 'config with empty services' '' "mode=auto`r`nservices=`r`n" ($block -f 'Wattpad')
    Get-SelectionCase 'config without services falls through to hosts' '' "mode=auto`r`n" ($block -f 'Wattpad')
    Get-SelectionCase 'config wins over hosts and rule' '' "services=Roblox`r`n" ($block -f 'Discord') 'VasleshKon:Wattpad'
    Get-SelectionCase 'hosts' '' '' ($block -f 'Roblox,Discord')
    Get-SelectionCase 'hosts with spaces' '' '' ($block -f 'Discord, Wattpad')
    Get-SelectionCase 'hosts wins over rule' '' '' ($block -f 'Discord') 'VasleshKon:Wattpad'
    Get-SelectionCase 'hosts with unknown name' '' '' ($block -f 'Steam')
    Get-SelectionCase 'services line outside a block' '' '' "# Services: Wattpad`r`n"
    Get-SelectionCase 'marker without services line' '' '' "$Begin`r`n127.0.0.1`tdiscord.com`r`n$End`r`n" 'VasleshKon:Wattpad'
    Get-SelectionCase 'rule' '' '' '' 'VasleshKon:Wattpad,Discord'
    Get-SelectionCase 'rule without service names' '' '' '' 'VasleshKon'
    Get-SelectionCase 'rule with unknown name' '' '' '' 'VasleshKon:Steam'
)
Add-Fixture 'selection' @($main) 'Get-InstalledServices and Resolve-Services. services is the -Services argument, dnsRule the NRPT rule display name. Empty means absent.' $cases

# --- Hosts text ------------------------------------------------------------------------------------

$written = "$Begin`r`n# Services: Discord`r`n# Installed: 2026-01-01 00:00`r`n127.0.0.1`tdiscord.com`r`n127.0.0.1`tgateway.discord.gg`r`n$End`r`n"
$persian = -join [char[]](0x0633, 0x0644, 0x0627, 0x0645)
$hosts = [ordered]@{
    'empty'                                 = ''
    'only line endings'                     = "`r`n`r`n"
    'unrelated only'                        = "# Windows hosts`r`n10.0.0.1`tnas.local`r`n"
    'unrelated only, LF'                    = "# Windows hosts`n10.0.0.1`tnas.local`n"
    'no final line ending'                  = "10.0.0.1`tnas.local"
    'extra blank lines at end'              = "10.0.0.1`tnas.local`r`n`r`n`r`n"
    'block only'                            = $written
    'block at end as written by setup'      = "10.0.0.1`tnas.local`r`n`r`n$written"
    'block at start'                        = "$($written)10.0.0.1`tnas.local`r`n"
    'block in middle'                       = "10.0.0.1`ta.local`r`n$($written)10.0.0.2`tb.local`r`n"
    'block in middle, LF'                   = "10.0.0.1`ta.local`n$($written)10.0.0.2`tb.local`n".Replace("`r`n", "`n")
    'two blocks'                            = "10.0.0.1`ta.local`r`n$($written)10.0.0.2`tb.local`r`n$written"
    'begin without end'                     = "10.0.0.1`ta.local`r`n$Begin`r`n127.0.0.1`tdiscord.com`r`n10.0.0.2`tb.local`r`n"
    'end without begin'                     = "10.0.0.1`ta.local`r`n$End`r`n"
    'begin without end, then a full block'  = "$Begin`r`n10.0.0.1`ta.local`r`n$written"
    'marker with different case'            = $written.ToLower()
    'managed name only'                     = "0.0.0.0`tdiscord.com`r`n10.0.0.1`tnas.local`r`n"
    'mixed line, managed name first'        = "127.0.0.1`tdiscord.com nas.local`r`n10.0.0.1`tkeep.local`r`n"
    'mixed line, managed name last'         = "10.0.0.1`tnas.local`tprinter.local discord.com`r`n"
    'mixed line with comment'               = "10.0.0.1`tnas.local discord.com # my nas`r`n"
    'managed name in inline comment'        = "10.0.0.1`tnas.local # not discord.com`r`n"
    'managed name in comment line'          = "# 127.0.0.1`tdiscord.com`r`n"
    'comment without space'                 = "10.0.0.1`tnas.local#discord.com`r`n127.0.0.1`tdiscord.com#x`r`n"
    'uppercase name'                        = "0.0.0.0`tDISCORD.COM`r`n"
    'leading spaces'                        = "   0.0.0.0   discord.com   `r`n   10.0.0.1   nas.local   `r`n"
    'IPv6 address'                          = "::1`tdiscord.com`r`n::1`tlocalhost`r`n"
    'unlisted subdomain'                    = "0.0.0.0`tother.discord.com`r`n"
    'suffix lookalike'                      = "0.0.0.0`tnotdiscord.com`r`n"
    'trailing dot'                          = "0.0.0.0`tdiscord.com.`r`n"
    'service not selected'                  = "0.0.0.0`twww.wattpad.com`r`n"
    'managed name without address'          = "discord.com`r`n"
    'three managed lines'                   = "0.0.0.0`tdiscord.com`r`n0.0.0.0`tdiscord.gg`n10.0.0.1`tnas.local`r`n0.0.0.0`tcdn.discordapp.com"
    'mixed line plus old block'             = "10.0.0.1`tnas.local discord.com`r`n`r`n$written"
}
$raw = [ordered]@{}
foreach ($k in $hosts.Keys) { $raw[$k] = $latin1.GetBytes($hosts[$k]) }
$raw['Latin-1 bytes'] = $latin1.GetBytes("10.0.0.1`tnas.local # caf$([char]0xE9)`r`n$written")
$raw['UTF-8 comment without BOM'] = $utf8.GetBytes("10.0.0.1`tnas.local # $persian`r`n$written")
$raw['UTF-8 comment with BOM'] = [byte[]](0xEF, 0xBB, 0xBF) + $utf8.GetBytes("10.0.0.1`tnas.local # $persian`r`n$written")

$domains = [string[]]$ServiceDomains['Discord']
# The bytes Write-Hosts would save, and their Latin-1 view.
function Add-Saved($result, [string]$text) {
    $bytes = $HostsEnc.GetBytes($text)
    $result.text = $latin1.GetString($bytes); $result.b64 = Get-Base64 $bytes
    return $result
}
$cases = @(foreach ($k in $raw.Keys) {
    [IO.File]::WriteAllBytes($HostsPath, $raw[$k])
    $noBlock = Remove-Block (Read-Hosts)
    $foreign = Remove-ForeignEntries (Read-Hosts) $domains
    $both = Remove-ForeignEntries (Remove-Block (Read-Hosts)) $domains
    [ordered]@{
        name = $k; input = $latin1.GetString($raw[$k]); inputB64 = (Get-Base64 $raw[$k]); active = [bool](Hosts-Active)
        removeBlock = (Add-Saved ([ordered]@{}) $noBlock)
        removeForeign = (Add-Saved ([ordered]@{ removed = $foreign.Removed }) $foreign.Text)
        installOutside = (Add-Saved ([ordered]@{ removed = $both.Removed }) $both.Text)
    }
})
Add-Fixture 'hosts' @($main) ('Hosts-Active, Remove-Block and Remove-ForeignEntries with the Discord domains. installOutside is both in setup order. ' +
    'b64 fields are the bytes Write-Hosts would save, text fields their Latin-1 view.') $cases

# --- Settings lines --------------------------------------------------------------------------------

function Get-SettingsCase([string]$name, [string[]]$selected, [string]$conf = '', [hashtable]$given = @{}) {
    Set-FakeInstall $conf '' ''
    $case = [ordered]@{ name = $name; selected = $selected; conf = $conf }
    foreach ($k in 'Mode', 'Dns', 'Bridge', 'Tray', 'LogLevel') {
        $value = if ($given.ContainsKey($k)) { $given[$k] } elseif ($k -eq 'Mode') { 'auto' } else { '' }
        Set-Variable -Scope Script -Name $k -Value $value
        $case[$k.ToLower()] = $value
    }
    $case.lines = [string[]]@(Get-ServiceConfigLines $selected)
    # Setup saves these lines with WriteAllLines in ASCII.
    [IO.File]::WriteAllLines($confFile, $case.lines, [Text.Encoding]::ASCII)
    $case.savedB64 = Get-Base64 ([IO.File]::ReadAllBytes($confFile))
    $case.checkExit = Get-ConfigExit $confFile
    return $case
}
$saved = "mode=split2`r`nservices=Discord`r`ndns=google`r`nbridge=off`r`ntray=off`r`nlog=problems`r`n"
$both = 'Discord', 'Roblox'
$cases = @(
    Get-SettingsCase 'fresh defaults' $both
    Get-SettingsCase 'fresh with every option' @('Wattpad') '' @{ Mode = 'frag'; Dns = 'quad9'; Bridge = 'off'; Tray = 'off'; LogLevel = 'problems' }
    Get-SettingsCase 'saved options carry forward, saved mode does not' $both $saved
    Get-SettingsCase 'saved mode repeated by caller' $both $saved @{ Mode = 'split2' }
    foreach ($o in @{ Dns = 'auto' }, @{ Bridge = 'on' }, @{ Tray = 'on' }, @{ LogLevel = 'normal' }) {
        Get-SettingsCase "override $($o.Keys) only" $both $saved $o
    }
    Get-SettingsCase 'legacy config without options' $both "mode=auto`r`nservices=Discord`r`n"
    Get-SettingsCase 'saved empty value' $both "mode=auto`r`nservices=Discord`r`ndns=`r`n"
    Get-SettingsCase 'saved invalid value' $both "mode=auto`r`nservices=Discord`r`ndns=bogus`r`n"
    Get-SettingsCase 'saved duplicate value uses the first' $both "dns=google`r`ndns=quad9`r`n"
    Get-SettingsCase 'saved uppercase key' $both "DNS=google`r`n"
    Get-SettingsCase 'no services' @()
)
Add-Fixture 'settings' (@($install) + $cs) 'Get-ServiceConfigLines. savedB64 is the file setup writes, checkExit is what the compiled service says about it.' $cases

# --- Discord launcher TOML -------------------------------------------------------------------------

$null = [Reflection.Assembly]::LoadFrom($exe)
$ours = "new_update_endpoint = `"$UpdateBridgeUrl`"`n"
$toml = [ordered]@{
    'empty'                          = ''
    'other keys, LF'                 = "theme = `"dark`"`nlevel = 2`n"
    'other keys, CRLF'               = "theme = `"dark`"`r`nlevel = 2`r`n"
    'other keys, no final newline'   = 'theme = "dark"'
    'table'                          = "[window]`r`nwidth = 800`r`n"
    'managed only'                   = $ours
    'managed first'                  = "$($ours)theme = `"dark`"`n"
    'managed first, CRLF'            = "new_update_endpoint = `"$UpdateBridgeUrl`"`r`ntheme = `"dark`"`r`n"
    'managed last, no final newline' = "theme = `"dark`"`nnew_update_endpoint = `"$UpdateBridgeUrl`""
    'managed without final slash'    = "new_update_endpoint = `"http://127.0.0.1:44380`"`ntheme = `"dark`"`n"
    'managed with old path'          = "new_update_endpoint = `"http://127.0.0.1:44380/old/`"`n"
    'managed, single quotes'         = "new_update_endpoint = '$UpdateBridgeUrl'`n"
    'managed with comment'           = "new_update_endpoint = `"$UpdateBridgeUrl`" # added by setup`ntheme = `"dark`"`n"
    'managed, indented and tight'    = " `tnew_update_endpoint=`"$UpdateBridgeUrl`"`n"
    'other local port, same prefix'  = "new_update_endpoint = `"http://127.0.0.1:443801/`"`n"
    'default URL'                    = "new_update_endpoint = `"https://updates.discord.com/`"`ntheme = `"dark`"`n"
    'default URL, no slash, case'    = "new_update_endpoint = `"HTTPS://Updates.Discord.com`"`n"
    'default URL after other keys'   = "theme = `"dark`"`r`nnew_update_endpoint = `"https://updates.discord.com/`"`r`nlevel = 2`r`n"
    'custom URL'                     = "new_update_endpoint = `"https://updates.example.test/`"`ntheme = `"dark`"`n"
    'custom localhost name'          = "new_update_endpoint = `"http://localhost:44380/`"`n"
    'empty value'                    = "new_update_endpoint = `"`"`n"
    'unquoted value'                 = "new_update_endpoint = 5`ntheme = `"dark`"`n"
    'unterminated value'             = "new_update_endpoint = `"http://127.0.0.1:44380/`n"
    'commented key'                  = "# new_update_endpoint = `"https://updates.example.test/`"`n"
    'quoted key'                     = "`"new_update_endpoint`" = `"https://updates.example.test/`"`n"
    'longer key'                     = "new_update_endpoint_v2 = `"https://updates.example.test/`"`n"
    'dotted key'                     = "new_update_endpoint.url = `"https://updates.example.test/`"`n"
    'key inside a table'             = "[updates]`nnew_update_endpoint = `"https://updates.discord.com/`"`n"
    'custom key inside a table'      = "[updates]`nnew_update_endpoint = `"https://updates.example.test/`"`n"
    'managed then custom'            = "$($ours)new_update_endpoint = `"https://updates.example.test/`"`n"
    'managed twice'                  = "$ours$ours"
    'non-ASCII value'                = "name = `"$persian`"`n"
}
function Get-EditResult($result) {
    if ($null -eq $result) { return $null }
    return [ordered]@{ text = [string]$result; b64 = (Get-Base64 $utf8.GetBytes($result)) }
}
$cases = @(foreach ($k in $toml.Keys) {
    [ordered]@{
        name = $k; input = $toml[$k]; inputB64 = (Get-Base64 $utf8.GetBytes($toml[$k]))
        bridgeOn = (Get-EditResult (Edit-LauncherSettings $toml[$k] $true))
        bridgeOff = (Get-EditResult (Edit-LauncherSettings $toml[$k] $false))
        addEndpoint = (Get-EditResult ([VasleshKonDiscordSettings]::AddEndpoint($toml[$k], $UpdateBridgeUrl)))
    }
})
Add-Fixture 'launcher-toml' (@($main) + $cs) 'Edit-LauncherSettings with the bridge on and off, and AddEndpoint from the tray. null means leave the file alone.' $cases

# --- Status page -----------------------------------------------------------------------------------

function Brush([string]$hex) { $hex }
function Icon([int]$code) { 'U+{0:X4}' -f $code }
function Update-Last { }
function Set-Route([string]$name, [string]$state) { $script:route[$name] = $state }
$win = [pscustomobject]@{ Cursor = $null }
$win | Add-Member ScriptMethod FindResource { param($name) $name }

# Real radio buttons, because Set-Choice relies on WPF clearing the previous one.
function New-Choices($items) {
    $panel = New-Object Windows.Controls.StackPanel
    foreach ($i in $items) {
        $rb = New-Object Windows.Controls.RadioButton
        $rb.Tag = $i[0]; $rb.IsChecked = $i[0] -eq 'auto'
        $null = $panel.Children.Add($rb)
    }
    return $panel
}
# Initial values match the XAML.
function New-Ui {
    $u = @{}
    foreach ($n in 'StateBadge', 'StateIcon', 'StateText', 'StateSub', 'ModeVal', 'DnsVal', 'CfDnsSub', 'CfDnsBtn', 'TaskVal', 'BridgeVal', 'ProblemText',
                   'ProblemBox', 'CbDiscord', 'CbRoblox', 'CbWattpad', 'SwBridge', 'SwTray', 'SwLog', 'InstallBtn', 'PowerBtn', 'UninstallBtn', 'ApplyBtn',
                   'SetHint', 'FixDiscordBtn', 'TestBtn', 'ClearLogBtn', 'ResetSetBtn', 'BackBtn') {
        $u[$n] = [pscustomobject]@{ Text = ''; Content = ''; Style = ''; Background = ''; Visibility = 'Collapsed'; IsEnabled = $true
                                    IsChecked = $n -in 'CbDiscord', 'CbRoblox', 'SwBridge', 'SwTray' }
    }
    $u.ApplyBtn.IsEnabled = $false
    $u.InstallBtn.Content = 'Install'; $u.InstallBtn.Style = 'Primary'
    $u.PowerBtn.Content = 'Start'; $u.PowerBtn.Style = 'Btn'
    $u.ModePanel = New-Choices $Modes
    $u.DnsPanel = New-Choices $DnsChoices
    return $u
}
$installed = [ordered]@{
    services = @('Discord', 'Roblox'); hosts = $true; dns = $true; sysdns = $false; proxy = $true; portbusy = ''; task = $true; taskexists = $true; taskproblem = ''
    mode = 'auto'; learned = ''; dnspref = 'auto'; bridge = $true; bridgeset = 'on'; tray = 'on'; loglevel = 'normal'; conflicts = @()
}
# status: fields changed from $installed. draft: what the user changes on screen after the status arrives.
function Get-StatusCase([string]$name, [hashtable]$status = @{}, [hashtable]$draft = @{}, [bool]$busy = $false) {
    $json = [ordered]@{}
    # Assign directly: an if expression would unroll empty and one-item arrays.
    foreach ($k in $installed.Keys) { $json[$k] = $installed[$k]; if ($status.ContainsKey($k)) { $json[$k] = $status[$k] } }
    $script:ui = New-Ui; $script:route = [ordered]@{}; $script:firstStatus = $true; $script:busy = $false; $script:status = $null
    if ($busy) { Set-Busy $true }
    Show-Status (ConvertTo-Json $json -Compress | ConvertFrom-Json)
    if ($draft.Count) {
        if ($draft.ContainsKey('services')) { foreach ($n in 'Discord', 'Roblox', 'Wattpad') { $ui["Cb$n"].IsChecked = $draft.services -contains $n } }
        if ($draft.ContainsKey('mode')) { Set-Choice $ui.ModePanel $draft.mode }
        if ($draft.ContainsKey('dnspref')) { Set-Choice $ui.DnsPanel $draft.dnspref }
        if ($draft.ContainsKey('bridgeset')) { $ui.SwBridge.IsChecked = $draft.bridgeset -eq 'on' }
        if ($draft.ContainsKey('tray')) { $ui.SwTray.IsChecked = $draft.tray -eq 'on' }
        if ($draft.ContainsKey('loglevel')) { $ui.SwLog.IsChecked = $draft.loglevel -eq 'problems' }
        Update-Buttons
    }
    $map = [ordered]@{}
    foreach ($k in $route.Keys) { $map[$k.ToLower()] = $route[$k] }
    return [ordered]@{
        name = $name; status = $json; draft = $(if ($draft.Count) { $draft } else { $null }); busy = $busy
        installed = (Is-Installed); headline = $ui.StateText.Text; sub = $ui.StateSub.Text; icon = $ui.StateIcon.Text; color = $ui.StateBadge.Background
        buttons = [ordered]@{
            install = [ordered]@{ text = $ui.InstallBtn.Content; style = $ui.InstallBtn.Style; enabled = [bool]$ui.InstallBtn.IsEnabled }
            power = [ordered]@{ text = $ui.PowerBtn.Content; style = $ui.PowerBtn.Style; enabled = [bool]$ui.PowerBtn.IsEnabled }
            uninstall = [ordered]@{ enabled = [bool]$ui.UninstallBtn.IsEnabled }
            apply = [ordered]@{ enabled = [bool]$ui.ApplyBtn.IsEnabled }
            fixDiscord = [ordered]@{ enabled = [bool]$ui.FixDiscordBtn.IsEnabled }
        }
        settingsHint = $ui.SetHint.Text; map = $map
        details = [ordered]@{ mode = $ui.ModeVal.Text; dns = $ui.DnsVal.Text; systemDns = $ui.CfDnsSub.Text; systemDnsButton = $ui.CfDnsBtn.Content
                              startup = $ui.TaskVal.Text; bridge = $ui.BridgeVal.Text }
        problem = $(if ($ui.ProblemBox.Visibility -eq 'Visible') { $ui.ProblemText.Text } else { $null })
    }
}
$bools = $true, $false
$fresh = @{ services = @(); hosts = $false; dns = $false; proxy = $false; task = $false; taskexists = $false; bridge = $false; mode = '' }
$cases = @(
    foreach ($task in $bools) { foreach ($h in $bools) { foreach ($d in $bools) { foreach ($te in $bools) { foreach ($p in $bools) {
        $row = [ordered]@{ task = $task; hosts = $h; dns = $d; taskexists = $te; proxy = $p }
        $name = 'row ' + (($row.Keys | ForEach-Object { "$_=$([int]$row[$_])" }) -join ' ')
        $change = @{ bridge = $p }; foreach ($k in $row.Keys) { $change[$k] = $row[$k] }
        Get-StatusCase $name $change
    } } } } }
    Get-StatusCase 'fresh machine' $fresh
    $proxyOnly = $fresh.Clone(); $proxyOnly.proxy = $true
    Get-StatusCase 'fresh machine with a running proxy' $proxyOnly
    Get-StatusCase 'one service' @{ services = @('Wattpad'); bridge = $false }
    Get-StatusCase 'three services' @{ services = @('Discord', 'Roblox', 'Wattpad') }
    Get-StatusCase 'installed without services' @{ services = @() }
    Get-StatusCase 'automatic with learned method' @{ learned = 'split2' }
    Get-StatusCase 'manual method' @{ mode = 'oob2'; learned = 'split2' }
    Get-StatusCase 'system DNS' @{ sysdns = $true }
    Get-StatusCase 'hosts route only' @{ dns = $false }
    Get-StatusCase 'DNS route only' @{ hosts = $false }
    Get-StatusCase 'bridge off in settings' @{ bridge = $false; bridgeset = 'off' }
    Get-StatusCase 'bridge down' @{ bridge = $false }
    Get-StatusCase 'every saved option differs from default' @{ mode = 'frag'; dnspref = 'quad9'; bridgeset = 'off'; bridge = $false; tray = 'off'; loglevel = 'problems' }
    Get-StatusCase 'saved method unknown to the panel' @{ mode = 'bogus' }
    Get-StatusCase 'one conflict' @{ conflicts = @('GoodbyeDPI') }
    Get-StatusCase 'two conflicts hide a busy port' @{ conflicts = @('GoodbyeDPI', 'Zapret'); portbusy = 'nginx' }
    Get-StatusCase 'port busy, installed' @{ proxy = $false; bridge = $false; portbusy = 'nginx' }
    $busyPort = $fresh.Clone(); $busyPort.portbusy = 'nginx'
    Get-StatusCase 'port busy, not installed' $busyPort
    Get-StatusCase 'draft adds a service' @{} @{ services = @('Discord', 'Roblox', 'Wattpad') }
    Get-StatusCase 'draft removes a service' @{} @{ services = @('Roblox') }
    Get-StatusCase 'draft clears every service' @{} @{ services = @() }
    Get-StatusCase 'draft adds a service while stopped' @{ proxy = $false; bridge = $false } @{ services = @('Discord', 'Roblox', 'Wattpad') }
    foreach ($o in @{ mode = 'frag' }, @{ dnspref = 'google' }, @{ bridgeset = 'off' }, @{ tray = 'off' }, @{ loglevel = 'problems' }) {
        Get-StatusCase "draft changes $($o.Keys)" @{} $o
    }
    Get-StatusCase 'draft setting before install' $fresh @{ mode = 'frag' }
    Get-StatusCase 'saved services in another order' @{ services = @('Roblox', 'Discord') }
    Get-StatusCase 'busy' @{} @{} $true
)
Add-Fixture 'status' @($gui) ('Show-Status, Is-Installed, Update-Buttons and Update-Map. The 32 row cases cross task, hosts, dns, taskexists and proxy. ' +
    'draft is applied after the status arrives.') $cases

# --- Proxy members that need no network ------------------------------------------------------------

$proxy = [VasleshKonProxy]
$private = [Reflection.BindingFlags]'NonPublic,Static'
function Get-ProxyField([string]$name) {
    $field = $proxy.GetField($name, $private)
    if (-not $field) { throw "No field $name" }
    return $field
}
function Invoke-Proxy([string]$name, [object[]]$arguments) {
    $method = $proxy.GetMethod($name, $private)
    if (-not $method) { throw "No method $name" }
    return , $method.Invoke($null, $arguments)
}
# A null log path keeps the proxy's logger silent.
(Get-ProxyField 'LogPath').SetValue($null, $null)
$strategies = [string[]](Get-ProxyField 'Strategies').GetValue($null)

# --- Learning --------------------------------------------------------------------------------------

function Get-Index([string]$strategy) {
    $i = [Array]::IndexOf($strategies, $strategy)
    if ($i -lt 0) { throw "No strategy $strategy" }
    return $i
}
$cases = @(
    for ($i = 0; $i -lt $strategies.Count; $i++) {
        [ordered]@{ name = "score $($strategies[$i])"; fn = 'score'; index = $i; strategy = $strategies[$i]; ms = 100
                    score = (Invoke-Proxy 'StrategyScore' @($i, 100)); recheck = (Invoke-Proxy 'ShouldRecheck' @($i)) }
    }
    foreach ($ms in 0, -1, -2) {
        [ordered]@{ name = "score frag $ms ms"; fn = 'score'; index = (Get-Index 'frag'); strategy = 'frag'; ms = $ms
                    score = (Invoke-Proxy 'StrategyScore' @((Get-Index 'frag'), $ms)); recheck = (Invoke-Proxy 'ShouldRecheck' @((Get-Index 'frag'))) }
    }
    $pairs = @(
        @('equal scores, same method', 'split2', 100, 'split2', 100), @('equal scores, two methods', 'splitsni', 100, 'split2', 100),
        @('equal scores through a penalty', 'oob', 75, 'split2', 100), @('39 better', 'splitsni', 61, 'split2', 100),
        @('40 better', 'splitsni', 60, 'split2', 100), @('41 better', 'splitsni', 59, 'split2', 100), @('worse', 'splitsni', 200, 'split2', 100),
        @('oob penalty, 40 better', 'oob', 35, 'split2', 100), @('oob penalty, 41 better', 'oob', 34, 'split2', 100),
        @('penalised current, 40 better', 'split2', 90, 'frag', 100), @('penalised current, 41 better', 'split2', 89, 'frag', 100),
        @('candidate failed', 'splitsni', -1, 'split2', 100), @('current failed', 'splitsni', 100, 'split2', -1),
        @('candidate unreachable', 'splitsni', -2, 'frag', 100), @('zero ms', 'splitsni', 0, 'split2', 41))
    foreach ($p in $pairs) {
        $a = Get-Index $p[1]; $b = Get-Index $p[3]
        [ordered]@{ name = "prefer: $($p[0])"; fn = 'prefer'; candidate = $a; candidateMs = $p[2]; current = $b; currentMs = $p[4]
                    result = (Invoke-Proxy 'PreferMeasured' @($a, $p[2], $b, $p[4])) }
    }

    # expiresIn is HostDeadUntil relative to now in seconds, or "min", "max" or null for no timestamp.
    $hostDead = (Get-ProxyField 'HostDead').GetValue($null)
    $hostUntil = (Get-ProxyField 'HostDeadUntil').GetValue($null)
    $deadRows = @(
        @('not yet expired', $true, 86400, 'a.example', 3), @('expired one day ago', $true, -86400, 'a.example', 3),
        @('expired one second ago', $true, -1, 'a.example', 3), @('earliest timestamp', $true, 'min', 'a.example', 3),
        @('latest timestamp', $true, 'max', 'a.example', 3), @('no timestamp never expires', $true, $null, 'a.example', 3),
        @('other method', $true, 86400, 'a.example', 2), @('other host', $true, 86400, 'b.example', 3),
        @('host names are case sensitive', $true, 86400, 'A.example', 3), @('nothing recorded', $false, $null, 'a.example', 3),
        @('expired timestamp without methods', $false, -1, 'a.example', 3))
    foreach ($fn in 'IsDeadForHost', 'ExpireHostFailures') {
        foreach ($r in $deadRows) {
            $hostDead.Clear(); $hostUntil.Clear()
            if ($r[1]) { $set = [Collections.Generic.HashSet[int]]::new(); $null = $set.Add(1); $null = $set.Add(3); $hostDead['a.example'] = $set }
            if ($null -ne $r[2]) {
                $hostUntil['a.example'] = if ($r[2] -eq 'min') { [DateTime]::MinValue } elseif ($r[2] -eq 'max') { [DateTime]::MaxValue }
                                          else { [DateTime]::UtcNow.AddSeconds($r[2]) }
            }
            $arguments = if ($fn -eq 'IsDeadForHost') { @($r[3], $r[4]) } else { @($r[3]) }
            $result = Invoke-Proxy $fn $arguments
            [ordered]@{ name = "${fn}: $($r[0])"; fn = $fn; dead = [int[]]@(if ($r[1]) { 1; 3 }); expiresIn = $r[2]
                        host = $r[3]; method = $(if ($fn -eq 'IsDeadForHost') { $r[4] }); result = $(if ($fn -eq 'IsDeadForHost') { $result })
                        deadKept = $hostDead.ContainsKey('a.example'); timestampKept = $hostUntil.ContainsKey('a.example') }
        }
    }
    $hostDead.Clear(); $hostUntil.Clear()

    $attempts = @(
        @('no methods', @(), 3, 0), @('no addresses', @(0, 1), 0, 0), @('negative address count', @(0), -1, 0),
        @('one address', @(0, 1, 2), 1, 0), @('two addresses', @(5, 1, 2), 2, 0), @('two addresses from the second', @(5, 1, 2), 2, 1),
        @('five addresses', @(7, 3), 5, 4), @('nine addresses are capped at five turns', @(7, 3), 9, 0), @('start wraps past the end', @(7, 3), 9, 7),
        @('start beyond the address count', @(7, 3), 3, 10), @('more methods than addresses', @(0, 1, 2, 3), 3, 2),
        @('duplicate and native update methods', @(-2, -3, 1, 1), 2, 0))
    foreach ($a in $attempts) {
        $list = [Collections.Generic.List[int]]::new()
        foreach ($m in $a[1]) { $list.Add($m) }
        $plan = Invoke-Proxy 'UpdateAttempts' @($list, $a[2], $a[3])
        [ordered]@{ name = "attempts: $($a[0])"; fn = 'attempts'; methods = [int[]]$a[1]; addresses = $a[2]; start = $a[3]
                    plan = (@($plan | ForEach-Object { "$($_[0])@$($_[1])" }) -join ' ') }
    }

    $learned = Get-ProxyField 'Learned'
    $statePath = Get-ProxyField 'StatePath'
    $stateTime = Get-ProxyField 'stateTime'
    $stateFile = Join-Path $Scratch 'case-strategy.txt'
    $stamp = [DateTime]::new(2026, 1, 1, 0, 0, 0, [DateTimeKind]::Utc)
    # fileB64 null means no file. cached means the file's write time was already seen.
    function Get-LoadCase([string]$name, $bytes, [bool]$cached = $false) {
        if (Test-Path -LiteralPath $stateFile) { Remove-Item -LiteralPath $stateFile -Force }
        if ($null -ne $bytes) { [IO.File]::WriteAllBytes($stateFile, [byte[]]$bytes); [IO.File]::SetLastWriteTimeUtc($stateFile, $stamp) }
        $statePath.SetValue($null, $stateFile)
        $stateTime.SetValue($null, $(if ($cached) { $stamp } else { [DateTime]::MinValue }))
        $learned.SetValue($null, 5)
        $null = Invoke-Proxy 'LoadLearned' @()
        [ordered]@{ name = "load: $name"; fn = 'load'; before = 5; cached = $cached
                    file = $(if ($null -ne $bytes) { $utf8.GetString([byte[]]$bytes) }); fileB64 = $(if ($null -ne $bytes) { Get-Base64 $bytes })
                    after = $learned.GetValue($null); timeRemembered = ($stateTime.GetValue($null) -eq $stamp) }
    }
    Get-LoadCase 'missing file' $null
    $contents = [ordered]@{
        'saved method' = 'v9:split2'; 'first method' = 'v9:splitsni'; 'last method' = 'v9:frag'; 'trailing line ending' = "v9:split2`r`n"
        'surrounding whitespace' = " `tv9:split2 `n`n"; 'empty' = ''; 'version only' = 'v9:'; 'older version' = 'v8:split2'; 'uppercase version' = 'V9:split2'
        'uppercase method' = 'v9:Split2'; 'unknown method' = 'v9:bogus'; 'space after version' = 'v9: split2'; 'two lines' = "v9:split2`nv9:frag"
        'trailing NUL' = "v9:split2`0"
    }
    foreach ($k in $contents.Keys) { Get-LoadCase $k ($utf8.GetBytes($contents[$k])) }
    Get-LoadCase 'UTF-8 BOM' ([byte[]](0xEF, 0xBB, 0xBF) + $utf8.GetBytes('v9:split2'))
    Get-LoadCase 'UTF-16 LE BOM' ([byte[]](0xFF, 0xFE) + [Text.Encoding]::Unicode.GetBytes('v9:split2'))
    Get-LoadCase 'all NUL after an interrupted write' ([byte[]]::new(9))
    Get-LoadCase 'unchanged write time is not read again' ($utf8.GetBytes('v9:split2')) $true

    foreach ($r in @(@('new file', 1, $null), @('same method again', 5, 'v9:oob2'), @('overwrites longer content', 0, "v9:disordersni`r`nextra"),
                     @('last method', 18, $null))) {
        if (Test-Path -LiteralPath $stateFile) { Remove-Item -LiteralPath $stateFile -Force }
        if ($null -ne $r[2]) { [IO.File]::WriteAllText($stateFile, $r[2], $utf8) }
        $statePath.SetValue($null, $stateFile); $stateTime.SetValue($null, [DateTime]::MinValue); $learned.SetValue($null, 5)
        $null = Invoke-Proxy 'SaveLearned' @($r[1])
        [ordered]@{ name = "save: $($r[0])"; fn = 'save'; before = 5; existing = $r[2]; index = $r[1]; after = $learned.GetValue($null)
                    savedB64 = (Get-Base64 ([IO.File]::ReadAllBytes($stateFile)))
                    timeRemembered = ($stateTime.GetValue($null) -eq [IO.File]::GetLastWriteTimeUtc($stateFile)) }
    }
    # A directory stands in for a state file that cannot be written.
    $statePath.SetValue($null, $Scratch); $stateTime.SetValue($null, [DateTime]::MinValue); $learned.SetValue($null, 5)
    $null = Invoke-Proxy 'SaveLearned' @(1)
    [ordered]@{ name = 'save: unwritable path changes memory only'; fn = 'save'; before = 5; existing = $null; index = 1
                after = $learned.GetValue($null); savedB64 = $null; timeRemembered = $false }
)
Add-Fixture 'learning' $cs ('StrategyScore, ShouldRecheck, PreferMeasured, IsDeadForHost, ExpireHostFailures, UpdateAttempts, LoadLearned and SaveLearned. ' +
    'Methods are indexes into the strategy list, plan entries are method@address.') $cases

# --- Update bridge routes, manifest rewriting and SNI ----------------------------------------------

function Get-RouteCase([string]$name, $target) {
    $upstream = $null; $path = $null; $rewrite = $false
    $argument = if ($null -eq $target) { [NullString]::Value } else { [string]$target }
    $ok = [VasleshKonProxy]::ParseUpdateBridgeRoute($argument, [ref]$upstream, [ref]$path, [ref]$rewrite)
    [ordered]@{ name = "route: $name"; fn = 'route'; target = $target; ok = $ok; host = $upstream; path = $path; rewriteManifest = $rewrite }
}
$manifest = '/distributions/app/manifests/latest'
$routes = [ordered]@{
    'manifest' = $manifest; 'manifest with query' = "$($manifest)?channel=stable&platform=win"; 'distributions root' = '/distributions/'
    'download' = '/_dl/dl.discordapp.net/distro/app.full.distro'; 'download root' = '/_dl/dl2.discordapp.net/'
    'download stable' = '/_dl/stable.dl2.discordapp.net/a'; 'download canary' = '/_dl/canary.dl2.discordapp.net/a'
    'download ptb' = '/_dl/ptb.dl2.discordapp.net/a'; 'download host in upper case' = '/_dl/DL2.DiscordApp.NET/A?B=C'
    'download keeps a double slash' = '/_dl/dl2.discordapp.net//other.test/a'; 'encoded dots pass' = '/distributions/%2e%2e/secret'
    'empty' = ''; 'no leading slash' = 'distributions/a'; 'absolute URL' = 'https://updates.discord.com/distributions/a'
    'root' = '/'; 'other path' = '/api/v9'; 'distributions without slash' = '/distributions'; 'distributions in upper case' = '/Distributions/a'
    'double leading slash' = '//distributions/a'; 'parent segment' = '/distributions/../a'; 'two dots inside a name' = '/distributions/a..b'
    'two dots in the query' = "$($manifest)?v=1..2"; 'backslash' = '/distributions/a\b'; 'space' = '/distributions/a b'
    'tab' = "/distributions/a`tb"; 'CR LF' = "/distributions/a`r`nHost: other.test"; 'NUL' = "/distributions/a`0"; 'DEL' = "/distributions/a$([char]127)"
    'non-ASCII' = "/distributions/$persian"; 'download without host' = '/_dl/'; 'download with empty host' = '/_dl//a'
    'download host without path' = '/_dl/dl2.discordapp.net'; 'download unlisted host' = '/_dl/cdn.discordapp.com/a'
    'download lookalike host' = '/_dl/dl2.discordapp.net.other.test/a'; 'download host with port' = '/_dl/dl2.discordapp.net:443/a'
    'download host with user info' = '/_dl/user@dl2.discordapp.net/a'; 'download host with trailing dot' = '/_dl/dl2.discordapp.net./a'
    'length 2048' = '/distributions/' + ('a' * 2033); 'length 2049' = '/distributions/' + ('a' * 2034)
}
$hostUrls = @('dl2.discordapp.net', 'stable.dl2.discordapp.net', 'canary.dl2.discordapp.net', 'ptb.dl2.discordapp.net', 'dl.discordapp.net' |
    ForEach-Object { """https://$_/distro/a""" })
$bodies = [ordered]@{
    'every allowed host' = '{' + ($hostUrls -join ',') + '}'
    'repeated host' = 'https://dl2.discordapp.net/a https://dl2.discordapp.net/b'; 'host inside a query' = 'https://x.test/?u=https://dl2.discordapp.net/a'
    'unlisted host' = '{"url":"https://cdn.discordapp.com/a"}'; 'http stays' = 'http://dl2.discordapp.net/a'
    'upper case stays' = 'https://DL2.discordapp.net/a'; 'explicit port stays' = 'https://dl2.discordapp.net:443/a'
    'no path slash stays' = '"https://dl2.discordapp.net"'; 'escaped slashes stay' = 'https:\/\/dl2.discordapp.net\/a'
    'empty' = ''; 'no URLs' = '{"version":1}'; 'non-ASCII kept' = "$persian https://dl.discordapp.net/$persian"
}
function Get-RewriteCase([string]$name, $body, [int]$port) {
    $argument = if ($null -eq $body) { [NullString]::Value } else { [string]$body }
    [ordered]@{ name = "rewrite: $name"; fn = 'rewrite'; input = $body; port = $port; output = [VasleshKonProxy]::RewriteManifestUrls($argument, $port) }
}

function Get-Block16([byte[]]$data) { [byte[]](($data.Length -shr 8), ($data.Length -band 255)) + $data }
function Get-Extension([int]$type, [byte[]]$data) { [byte[]](($type -shr 8), ($type -band 255)) + (Get-Block16 $data) }
function Get-NameExtension([byte[]]$name, [int]$nameType = 0) {
    Get-Extension 0 (Get-Block16 ([byte[]]@($nameType) + (Get-Block16 $name)))
}
function Get-Hello([byte[]]$extensions, [int]$sessionLength = 0, [switch]$NoExtensionBlock, [int]$handshake = 1) {
    $body = [byte[]](3, 3) + [byte[]](0..31) + [byte[]]@($sessionLength) + [byte[]]::new($sessionLength) + (Get-Block16 ([byte[]](0x13, 1))) + [byte[]](1, 0)
    if (-not $NoExtensionBlock) { $body += Get-Block16 $extensions }
    [byte[]]($handshake, 0, ($body.Length -shr 8), ($body.Length -band 255)) + $body
}
function Read-Sni([byte[]]$bytes) {
    $arguments = [object[]]::new(3); $arguments[0] = $bytes
    $result = Invoke-Proxy 'ParseSni' $arguments
    return @{ result = $result; nameOffset = $arguments[1]; nameLen = $arguments[2] }
}
function Get-SniCase([string]$name, [byte[]]$bytes) {
    $read = Read-Sni $bytes
    [ordered]@{ name = "sni: $name"; fn = 'sni'; inputB64 = (Get-Base64 $bytes); result = $read.result; nameOffset = $read.nameOffset; nameLen = $read.nameLen }
}
function Get-Host-Name([string]$text) { Get-NameExtension ($utf8.GetBytes($text)) }
$discord = Get-Host-Name 'discord.com'
$other = Get-Extension 43 ([byte[]](2, 3, 4))
$valid = [byte[]](Get-Hello ($discord + $other))
$hellos = [ordered]@{
    'valid' = $valid; 'valid with session id' = (Get-Hello $discord 32); 'name after another extension' = (Get-Hello ($other + $discord))
    'mixed case is lowered' = (Get-Hello (Get-Host-Name 'Gateway.Discord.GG'))
    'trailing dot' = (Get-Hello (Get-Host-Name 'discord.com.'))
    'underscore' = (Get-Hello (Get-Host-Name 'a_b.discord.com'))
    'non-ASCII name' = (Get-Hello (Get-Host-Name "$persian.com"))
    'empty name' = (Get-Hello (Get-Host-Name ''))
    'name of 253' = (Get-Hello (Get-Host-Name ('a' * 253)))
    'name of 254' = (Get-Hello (Get-Host-Name ('a' * 254)))
    'other name type' = (Get-Hello (Get-NameExtension ($utf8.GetBytes('discord.com')) 1))
    'other name type, then a host name' = (Get-Hello ((Get-NameExtension ($utf8.GetBytes('x')) 1) + $discord))
    'two names, first wins' = (Get-Hello ($discord + (Get-Host-Name 'roblox.com')))
    'no SNI' = (Get-Hello $other); 'empty extension list' = (Get-Hello ([byte[]]@())); 'no extension block' = (Get-Hello @() -NoExtensionBlock)
    'not a ClientHello' = (Get-Hello $discord -handshake 2)
    'with a TLS record header' = [byte[]](22, 3, 1, 0, $valid.Length) + $valid
    'empty input' = [byte[]]@(); 'type byte only' = [byte[]]@(1)
    'truncated before extensions' = [byte[]]$valid[0..43]; 'truncated inside the SNI header' = [byte[]]$valid[0..50]
    'truncated inside the name' = [byte[]]$valid[0..60]; 'truncated after the name' = [byte[]]$valid[0..($valid.Length - $other.Length - 1)]
}
# Every prefix of a valid hello, so the port matches the exact point where the name becomes readable.
$readable = @(for ($n = 0; $n -le $valid.Length; $n++) {
    $prefix = [byte[]]::new($n); [Array]::Copy($valid, $prefix, $n)
    if ($null -ne (Read-Sni $prefix).result) { $n }
})
$cases = @(
    foreach ($k in $routes.Keys) { Get-RouteCase $k $routes[$k] }
    Get-RouteCase 'null' $null
    foreach ($k in $bodies.Keys) { Get-RewriteCase $k $bodies[$k] 44380 }
    Get-RewriteCase 'other port' 'https://dl2.discordapp.net/a' 50000
    Get-RewriteCase 'zero port' 'https://dl2.discordapp.net/a' 0
    Get-RewriteCase 'negative port' 'https://dl2.discordapp.net/a' -1
    Get-RewriteCase 'null' $null 44380
    foreach ($k in $hellos.Keys) { Get-SniCase $k $hellos[$k] }
    [ordered]@{ name = 'sni: every prefix of the valid hello'; fn = 'sniPrefixes'; inputB64 = (Get-Base64 $valid)
                readableLengths = [int[]]$readable }
)
Add-Fixture 'bridge' $cs ('ParseUpdateBridgeRoute, RewriteManifestUrls and ParseSni. ParseSni takes the handshake message without the TLS record header. ' +
    'nameOffset is -1 when no name entry was reached.') $cases

# --- Discord desktop settings ----------------------------------------------------------------------

function Ok([string]$t) { $script:said.Add($t) }
# Warning text holds the scratch path and a localized message, so only the fact is kept.
function Info([string]$t) { $script:warned = $true }
$settingsDir = Join-Path $Scratch 'case-discord'
$null = New-Item -ItemType Directory -Force -Path $settingsDir
$settingsFile = Join-Path $settingsDir 'settings.json'
$settingsTmp = "$settingsFile.VasleshKon.tmp"
# initial: file text, raw bytes, or null for no file. ops: on = bridge ready, off = bridge not ready, restore.
# edit:<text> stands for the user or Discord rewriting the file between two runs.
function Get-DiscordCase([string]$name, $initial, [string[]]$ops, [switch]$ReadOnly) {
    foreach ($f in $settingsFile, $settingsTmp) { if (Test-Path -LiteralPath $f) { [IO.File]::SetAttributes($f, 'Normal'); Remove-Item -LiteralPath $f -Force } }
    $bytes = $null
    if ($initial -is [byte[]]) { $bytes = $initial } elseif ($null -ne $initial) { $bytes = $utf8.GetBytes([string]$initial) }
    if ($null -ne $bytes) { [IO.File]::WriteAllBytes($settingsFile, $bytes) }
    if ($ReadOnly) { [IO.File]::SetAttributes($settingsFile, 'ReadOnly') }
    $steps = @(foreach ($op in $ops) {
        $script:said = [Collections.Generic.List[string]]::new(); $script:warned = $false
        $before = $null; if (Test-Path -LiteralPath $settingsFile) { $before = Get-Base64 ([IO.File]::ReadAllBytes($settingsFile)) }
        if ($op -eq 'on') { Set-DiscordUpdateSettings -UseBridge $true -SettingsPaths @($settingsFile) }
        elseif ($op -eq 'off') { Set-DiscordUpdateSettings -UseBridge $false -SettingsPaths @($settingsFile) }
        elseif ($op -eq 'restore') { Restore-DiscordUpdateSettings -SettingsPaths @($settingsFile) }
        elseif ($op.StartsWith('edit:')) { [IO.File]::WriteAllText($settingsFile, $op.Substring(5), $utf8) }
        else { throw "Unknown op $op" }
        $text = $null; $b64 = $null
        if (Test-Path -LiteralPath $settingsFile) { $after = [IO.File]::ReadAllBytes($settingsFile); $text = $utf8.GetString($after); $b64 = Get-Base64 $after }
        [ordered]@{ op = $op; changed = ($b64 -cne $before); text = $text; b64 = $b64
                    message = ($script:said -join "`n"); warned = $script:warned; tmpLeft = (Test-Path -LiteralPath $settingsTmp) }
    })
    if ($ReadOnly) { [IO.File]::SetAttributes($settingsFile, 'Normal') }
    $case = [ordered]@{ name = $name; input = $null; inputB64 = $null; readOnly = [bool]$ReadOnly; steps = $steps }
    if ($null -ne $bytes) { $case.input = $utf8.GetString($bytes); $case.inputB64 = Get-Base64 $bytes }
    return $case
}
$deadline = 'DESKTOP_TTI_UPDATE_CHECK_DEADLINE_MS'
$endpoint = 'NEW_UPDATE_ENDPOINT'
$marker = 'VasleshKon_MANAGED_UPDATE'
$custom = "{""$endpoint"":""https://updates.example.test/"",""theme"":""dark""}"
$mine = "{""$endpoint"":""$UpdateBridgeUrl"",""$deadline"":20000}"
$user = '{"theme":"dark","WINDOW_BOUNDS":{"x":10,"y":20},"list":[1],"empty":[],"flag":false,"none":null,"big":12345678901,"ratio":1.5,"since":"2026-01-02T03:04:05Z","html":"<a&b>''"}'
$cycle = 'on', 'on', 'off', 'restore'
$cases = @(
    Get-DiscordCase 'missing file, bridge on' $null @('on', 'restore')
    Get-DiscordCase 'missing file, bridge off creates it' $null @('off', 'restore')
    Get-DiscordCase 'missing file, restore' $null @('restore')
    Get-DiscordCase 'empty file' '' @('on', 'restore')
    Get-DiscordCase 'whitespace file' " `r`n" @('on')
    Get-DiscordCase 'whitespace file, restore' " `r`n" @('restore')
    Get-DiscordCase 'empty object, full cycle' '{}' $cycle
    Get-DiscordCase 'empty object, bridge off then on' '{}' @('off', 'on', 'off')
    Get-DiscordCase 'user settings are kept' $user $cycle
    Get-DiscordCase 'user edit between runs is kept' $user @('on', "edit:{""$endpoint"":""$UpdateBridgeUrl"",""$deadline"":8000,""$marker"":true,""theme"":""light"",""added"":1}", 'off', 'restore')
    Get-DiscordCase 'custom URL is never replaced' $custom $cycle
    Get-DiscordCase 'default URL' "{""$endpoint"":""https://updates.discord.com/""}" $cycle
    Get-DiscordCase 'default URL without slash, other case' "{""$endpoint"":""HTTPS://Updates.Discord.com""}" @('on', 'restore')
    Get-DiscordCase 'default URL, bridge off' "{""$endpoint"":""https://updates.discord.com/""}" @('off', 'restore')
    Get-DiscordCase 'old bridge path' "{""$endpoint"":""http://127.0.0.1:44380/old/""}" @('on', 'off')
    Get-DiscordCase 'bridge URL without slash' "{""$endpoint"":""http://127.0.0.1:44380""}" @('on', 'restore')
    Get-DiscordCase 'localhost name is custom' "{""$endpoint"":""http://localhost:44380/""}" @('on', 'restore')
    Get-DiscordCase 'null URL' "{""$endpoint"":null}" @('on', 'restore')
    Get-DiscordCase 'key in another case' '{"new_update_endpoint":"https://updates.example.test/"}' @('on', 'restore')
    Get-DiscordCase 'own deadline, default URL' "{""$deadline"":20000}" $cycle
    Get-DiscordCase 'own deadline, bridge URL, restore only' $mine @('restore')
    Get-DiscordCase 'own deadline on a bridge URL is taken over' $mine @('on', 'on', 'restore')
    Get-DiscordCase 'own deadline on a bridge URL, then bridge off' $mine @('on', 'off')
    Get-DiscordCase 'deadline changed after setup' '{}' @('on', "edit:{""$deadline"":30000,""$marker"":true}", 'on')
    Get-DiscordCase 'deadline changed after setup, then restore' '{}' @('on', "edit:{""$deadline"":30000,""$marker"":true}", 'restore')
    Get-DiscordCase 'zero deadline' "{""$deadline"":0}" @('on', 'restore')
    Get-DiscordCase 'negative deadline' "{""$deadline"":-1}" @('off')
    Get-DiscordCase 'text deadline' "{""$deadline"":""soon""}" @('on', 'off')
    Get-DiscordCase 'marker as the string false' "{""$deadline"":20000,""$marker"":""false""}" @('restore')
    Get-DiscordCase 'marker false' "{""$deadline"":20000,""$marker"":false}" @('on', 'restore')
    Get-DiscordCase 'nesting deeper than ten' '{"a":{"b":{"c":{"d":{"e":{"f":{"g":{"h":{"i":{"j":{"k":{"l":"deep"}}}}}}}}}}}}' @('on', 'restore')
    Get-DiscordCase 'malformed JSON' '{"theme":"dark",' $cycle
    Get-DiscordCase 'comment in JSON' "{`n// note`n""theme"":""dark""}" @('on', 'restore')
    Get-DiscordCase 'keys differing only in case' '{"a":1,"A":2}' @('on', 'restore')
    Get-DiscordCase 'top-level array' '[{"theme":"dark"}]' @('on', 'restore')
    Get-DiscordCase 'top-level null' 'null' @('on', 'restore')
    Get-DiscordCase 'top-level string' '"dark"' @('on', 'restore')
    Get-DiscordCase 'UTF-8 BOM and non-ASCII' ([byte[]]([byte[]](0xEF, 0xBB, 0xBF) + $utf8.GetBytes("{""name"":""$persian""}"))) @('on', 'restore')
    Get-DiscordCase 'ANSI bytes' ($latin1.GetBytes("{""name"":""caf$([char]0xE9)""}")) @('on')
    Get-DiscordCase 'read-only file' '{}' @('on') -ReadOnly
    Get-DiscordCase 'read-only managed file, restore' "{""$endpoint"":""$UpdateBridgeUrl""}" @('restore') -ReadOnly
)
Add-Fixture 'discord-settings' @($main) ('Set-DiscordUpdateSettings (on, off) and Restore-DiscordUpdateSettings on one synthetic settings.json. ' +
    'b64 is the file after each step. edit:<text> is an outside rewrite between steps.') $cases

# --- ClientHello wire plans over loopback ----------------------------------------------------------

# A scratch copy of the same sources logs each Socket.Send call. The receiver cannot see TCP send boundaries,
# and only two statements send during SendHello, so both get a logger after them and nothing else changes.
$trace = Join-Path $Scratch 'trace'
$null = New-Item -ItemType Directory -Force -Path $trace
$traced = [IO.File]::ReadAllText((Join-Path $Source 'VasleshKon-proxy.cs'))
foreach ($hook in @(
        @('int n = s.Send(b, off, len, SocketFlags.None);', ' VkTrace.Add(n, false, s.Ttl == 1);'),
        @('s.Send(tmp, 0, len + 1, SocketFlags.OutOfBand);', ' VkTrace.Add(len + 1, true, s.Ttl == 1);'))) {
    if ([regex]::Matches($traced, [regex]::Escape($hook[0])).Count -ne 1) { throw "Expected one '$($hook[0])'." }
    $traced = $traced.Replace($hook[0], $hook[0] + $hook[1])
}
[IO.File]::WriteAllText((Join-Path $trace 'proxy.cs'), $traced)
[IO.File]::WriteAllText((Join-Path $trace 'recorder.cs'), @'
public static class VkTrace
{
    public static readonly System.Collections.Generic.List<int[]> Sends = new System.Collections.Generic.List<int[]>();
    public static void Add(int length, bool urgent, bool lowTtl) { Sends.Add(new int[] { length, urgent ? 1 : 0, lowTtl ? 1 : 0 }); }
}
'@)
$traceDll = Join-Path $trace 'VasleshKon-traced.dll'
$log = & "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /noconfig /target:library "/out:$traceDll" `
    @($refs | ForEach-Object { "/r:$_.dll" }) (Join-Path $trace 'proxy.cs') (Join-Path $trace 'recorder.cs') (Join-Path $build 'VasleshKon-service.cs')
if ($LASTEXITCODE -ne 0) { throw "csc failed:`n$($log -join "`n")" }
$traceAssembly = [Reflection.Assembly]::LoadFrom($traceDll)
$sends = $traceAssembly.GetType('VkTrace', $true).GetField('Sends').GetValue($null)
$originalSend = $proxy.GetMethod('SendHello', $private)
$tracedSend = $traceAssembly.GetType('VasleshKonProxy', $true).GetMethod('SendHello', $private)

function New-Listener {
    $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
    $listener.Start()
    return $listener
}
# Sends one hello to a loopback peer. inline keeps the urgent byte in the stream instead of setting it aside.
function Get-Received($method, [string]$strategy, [byte[]]$hdr, [byte[]]$body, [int]$nameOff, [int]$nameLen, [bool]$inline) {
    $listener = New-Listener
    $client = [Net.Sockets.Socket]::new([Net.Sockets.AddressFamily]::InterNetwork, [Net.Sockets.SocketType]::Stream, [Net.Sockets.ProtocolType]::Tcp)
    $server = $null
    try {
        $client.NoDelay = $true; $client.SendTimeout = 5000
        $client.Connect([Net.IPAddress]::Loopback, $listener.LocalEndpoint.Port)
        $server = $listener.AcceptSocket(); $server.ReceiveTimeout = 5000
        if ($inline) { $server.SetSocketOption([Net.Sockets.SocketOptionLevel]::Socket, [Net.Sockets.SocketOptionName]::OutOfBandInline, $true) }
        $arguments = [object[]]::new(6)
        $arguments[0] = $client; $arguments[1] = $strategy; $arguments[2] = $hdr; $arguments[3] = $body; $arguments[4] = $nameOff; $arguments[5] = $nameLen
        $null = $method.Invoke($null, $arguments)
        $client.Shutdown([Net.Sockets.SocketShutdown]::Send)
        $stream = [IO.MemoryStream]::new(); $buffer = [byte[]]::new(4096)
        while (($n = $server.Receive($buffer)) -gt 0) { $stream.Write($buffer, 0, $n) }
        $urgent = $null
        if (-not $inline) {
            $one = [byte[]]::new(1)
            # Winsock rejects the call when no urgent byte is waiting.
            try { if ($server.Receive($one, 0, 1, [Net.Sockets.SocketFlags]::OutOfBand) -eq 1) { $urgent = Get-Base64 $one } }
            catch [Net.Sockets.SocketException] { }
        }
        return @{ bytes = $stream.ToArray(); urgent = $urgent }
    } finally {
        $client.Close(); if ($server) { $server.Close() }; $listener.Stop()
    }
}

$long = Get-Host-Name 'gateway.discord.gg'
$padding = 512 - (Get-Hello $long 32).Length - 4
$samples = [ordered]@{
    'short, discord.com' = $valid
    '512 bytes, gateway.discord.gg' = [byte[]](Get-Hello ($long + (Get-Extension 21 ([byte[]]::new($padding)))) 32)
}
$cases = @(foreach ($sample in $samples.Keys) {
    $body = [byte[]]$samples[$sample]
    $hdr = [byte[]](22, 3, 1, ($body.Length -shr 8), ($body.Length -band 255))
    $read = Read-Sni $body
    foreach ($strategy in $strategies + 'plain' + 'packed') {
        $plain = Get-Received $originalSend $strategy $hdr $body $read.nameOffset $read.nameLen $false
        $inline = Get-Received $originalSend $strategy $hdr $body $read.nameOffset $read.nameLen $true
        $sends.Clear()
        $logged = Get-Received $tracedSend $strategy $hdr $body $read.nameOffset $read.nameLen $true
        $total = 0; foreach ($s in $sends) { $total += $s[0] }
        if ((Get-Base64 $logged.bytes) -cne (Get-Base64 $inline.bytes) -or $total -ne $inline.bytes.Length) { throw "$strategy trace does not match the original." }
        [ordered]@{ name = "$strategy, $sample"; strategy = $strategy; hdrB64 = (Get-Base64 $hdr); bodyB64 = (Get-Base64 $body)
                    nameOffset = $read.nameOffset; nameLen = $read.nameLen
                    receivedB64 = (Get-Base64 $plain.bytes); urgentB64 = $plain.urgent; inlineB64 = (Get-Base64 $inline.bytes)
                    sends = [int[]]@($sends | ForEach-Object { $_[0] })
                    urgentSends = [int[]]@(for ($i = 0; $i -lt $sends.Count; $i++) { if ($sends[$i][1]) { $i } })
                    lowTtlSends = [int[]]@(for ($i = 0; $i -lt $sends.Count; $i++) { if ($sends[$i][2]) { $i } }) }
    }
})
Add-Fixture 'wire-plans' $cs ('SendHello to a loopback peer. receivedB64 is the normal stream and urgentB64 the byte set aside, inlineB64 is both in send order. ' +
    'sends lists Socket.Send lengths, logged by a scratch copy whose received bytes match the original. A receiver cannot see those boundaries. ' +
    'urgentSends end in the urgent byte, lowTtlSends go out with TTL 1 and still arrive on loopback. Delays between sends are not recorded.') $cases

# --- Local DNS answers -----------------------------------------------------------------------------

function Get-Question([string[]]$labels, [int]$type = 1, [int]$class = 1) {
    $bytes = [Collections.Generic.List[byte]]::new()
    foreach ($label in $labels) { $raw = $utf8.GetBytes($label); $bytes.Add($raw.Length); $bytes.AddRange($raw) }
    $bytes.AddRange([byte[]](0, ($type -shr 8), ($type -band 255), ($class -shr 8), ($class -band 255)))
    return , $bytes.ToArray()
}
function Get-Query([string]$name, [int]$type = 1, [int]$flags = 0x0100, [int]$questions = 1, [int]$class = 1) {
    [byte[]](0x12, 0x34, ($flags -shr 8), ($flags -band 255), 0, $questions, 0, 0, 0, 0, 0, 0) + (Get-Question ($name.Split('.')) $type $class)
}
function Get-DnsCase([string]$name, [byte[]]$query, $services = $null, [int]$length = -1) {
    if ($length -lt 0) { $length = $query.Length }
    (Get-ProxyField 'SelectedServices').SetValue($null, [string[]]$services)
    $arguments = [object[]]::new(2); $arguments[0] = $query; $arguments[1] = $length
    $answer = Invoke-Proxy 'AnswerDns' $arguments
    $case = [ordered]@{ name = $name; services = $services; queryB64 = (Get-Base64 $query); length = $length; answerB64 = $null; rcode = $null; answers = $null }
    if ($null -ne $answer) { $case.answerB64 = Get-Base64 $answer; $case.rcode = $answer[3] -band 15; $case.answers = [int]$answer[7] }
    return $case
}
$a = Get-Query 'discord.com'
$opt = [byte[]](0, 0, 41, 16, 0, 0, 0, 0, 0, 0, 0)
$withOpt = [byte[]]($a + $opt); $withOpt[11] = 1
$compressed = [byte[]](0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0xC0, 12, 0, 1, 0, 1)
$oneLabel = [byte[]](0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0) + (Get-Question @('discord.com'))
$overrun = [byte[]]$a.Clone(); $overrun[12] = 63
$buffer = [byte[]]::new(512); [Array]::Copy($a, $buffer, $a.Length)
$cases = @(
    foreach ($name in 'discord.com', 'gateway.discord.gg', 'DisCord.COM', 'discord.media', 'latency.discord.media', 'Latency.Discord.Media',
                      'www.roblox.com', 'blox.com', 'www.wattpad.com', 'discord-attachments-uploads-prd.storage.googleapis.com') {
        Get-DnsCase "A $name" (Get-Query $name)
    }
    foreach ($name in 'example.com', 'notdiscord.com', 'discord.com.example.test', 'storage.googleapis.com', 'com') { Get-DnsCase "A out of scope $name" (Get-Query $name) }
    foreach ($type in @(@('AAAA', 28), @('HTTPS', 65), @('TXT', 16), @('CNAME', 5), @('MX', 15), @('ANY', 255))) {
        Get-DnsCase "$($type[0]) discord.com" (Get-Query 'discord.com' $type[1])
        Get-DnsCase "$($type[0]) out of scope" (Get-Query 'example.com' $type[1])
    }
    Get-DnsCase 'AAAA latency.discord.media' (Get-Query 'latency.discord.media' 28)
    Get-DnsCase 'class CHAOS is answered like Internet' (Get-Query 'discord.com' 1 0x0100 1 3)
    Get-DnsCase 'recursion not desired' (Get-Query 'discord.com' 1 0)
    Get-DnsCase 'opcode and other flags are dropped' (Get-Query 'discord.com' 1 0x7F7F)
    Get-DnsCase 'response bit set' (Get-Query 'discord.com' 1 0x8180)
    Get-DnsCase 'zero question count' (Get-Query 'discord.com' 1 0x0100 0)
    Get-DnsCase 'two question count' (Get-Query 'discord.com' 1 0x0100 2)
    Get-DnsCase 'EDNS record is dropped' $withOpt
    Get-DnsCase 'trailing bytes are dropped' ([byte[]]($a + [byte[]](1, 2, 3)))
    Get-DnsCase 'query in a 512 byte buffer' $buffer $null $a.Length
    Get-DnsCase 'root name' ([byte[]](0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1))
    Get-DnsCase 'dot inside one label' $oneLabel
    Get-DnsCase 'NUL after the name' (Get-Query "discord.com$([char]0)")
    Get-DnsCase 'non-ASCII label' (Get-Query "$persian.discord.com")
    Get-DnsCase 'compression pointer' $compressed
    Get-DnsCase 'label longer than the packet' $overrun
    Get-DnsCase 'empty' ([byte[]]@())
    Get-DnsCase '16 bytes' ([byte[]]$a[0..15])
    Get-DnsCase 'name not terminated' ([byte[]]$a[0..23])
    Get-DnsCase 'type missing' ([byte[]]$a[0..24])
    Get-DnsCase 'class half missing' ([byte[]]$a[0..($a.Length - 2)])
    Get-DnsCase 'Roblox only, Discord refused' $a @('Roblox')
    Get-DnsCase 'Roblox only, Roblox answered' (Get-Query 'www.roblox.com') @('Roblox')
    Get-DnsCase 'Roblox only, latency refused' (Get-Query 'latency.discord.media') @('Roblox')
    Get-DnsCase 'Discord only, Wattpad refused' (Get-Query 'www.wattpad.com') @('Discord')
)
(Get-ProxyField 'SelectedServices').SetValue($null, $null)
Add-Fixture 'dns-answers' $cs ('AnswerDns. answerB64 null means no reply. services null means every service. Voice hosts under discord.media are left out ' +
    'for A queries, except latency.discord.media, because answering them resolves names.') $cases

# --- Update bridge refusals ------------------------------------------------------------------------

# Safety net: empty cached addresses for every bridge host, so a request that slipped past the checks
# could neither resolve nor connect. It would answer 502, which fails the capture.
$cache = (Get-ProxyField 'Cache').GetValue($null)
$entryType = $proxy.GetNestedType('CacheEntry', [Reflection.BindingFlags]'NonPublic')
foreach ($name in @('updates.discord.com') + [string[]](Get-ProxyField 'AllowedDlHosts').GetValue($null)) {
    $entry = [Activator]::CreateInstance($entryType, $true)
    $entry.Ips = [string[]]@(); $entry.Expires = [DateTime]::MaxValue
    $cache[$name] = $entry
}
$handler = $proxy.GetMethod('HandleUpdateBridgeClient', $private)
function Get-BridgeCase([string]$name, [string]$request) {
    $listener = New-Listener
    $client = [Net.Sockets.TcpClient]::new()
    $reply = [IO.MemoryStream]::new(); $reset = $false
    try {
        $client.Connect([Net.IPAddress]::Loopback, $listener.LocalEndpoint.Port)
        $server = $listener.AcceptTcpClient()
        $bytes = $latin1.GetBytes($request)
        $stream = $client.GetStream(); $stream.ReadTimeout = 5000
        $stream.Write($bytes, 0, $bytes.Length)
        $client.Client.Shutdown([Net.Sockets.SocketShutdown]::Send)
        $arguments = [object[]]::new(2); $arguments[0] = $server; $arguments[1] = 44380
        $null = $handler.Invoke($null, $arguments)
        $buffer = [byte[]]::new(4096)
        try { while (($n = $stream.Read($buffer, 0, $buffer.Length)) -gt 0) { $reply.Write($buffer, 0, $n) } }
        catch [IO.IOException] {
            if ($_.Exception.InnerException.SocketErrorCode -ne 'ConnectionReset') { throw }
            $reset = $true
        }
    } finally { $client.Close(); $listener.Stop() }
    $text = $latin1.GetString($reply.ToArray())
    if ($text -and $text -notmatch '^HTTP/1\.1 (400|403|405) ') { throw "$name was not refused: $text" }
    [ordered]@{ name = $name; requestB64 = (Get-Base64 $bytes); reply = $text; reset = $reset }
}
$ok = '/distributions/app/manifests/latest'
$end = " HTTP/1.1`r`n`r`n"
# A request line of exactly $length characters with a refused path.
function Get-Line([int]$length) { 'GET /' + ('a' * ($length - 14)) + ' HTTP/1.1' }
$headers = -join (1..63 | ForEach-Object { "X-$($_): 1`r`n" })
$cases = @(
    Get-BridgeCase 'nothing sent' ''
    Get-BridgeCase 'empty request line' "`r`n"
    Get-BridgeCase 'one word' "GET`r`n"
    Get-BridgeCase 'two words' "GET $ok`r`n"
    Get-BridgeCase 'two words, headers left unread' "GET $ok`r`nHost: a`r`n`r`n"
    Get-BridgeCase 'tab separated' "GET`t$ok`tHTTP/1.1`r`n`r`n"
    foreach ($method in 'POST', 'PUT', 'DELETE', 'OPTIONS', 'CONNECT', 'TRACE', 'PATCH', 'post', 'GETX') { Get-BridgeCase "method $method" "$method $ok$end" }
    Get-BridgeCase 'method is checked before the path' "POST /api$end"
    Get-BridgeCase 'method checked after the headers' "POST $ok HTTP/1.1`r`nHost: a`r`nContent-Length: 0`r`n`r`n"
    Get-BridgeCase 'request body left unread' "POST $ok HTTP/1.1`r`nContent-Length: 3`r`n`r`nabc"
    Get-BridgeCase 'lowercase get, refused path' "get /api$end"
    Get-BridgeCase 'HEAD refused path still has a body' "HEAD /api$end"
    foreach ($path in '/', '/api/v9/gateway', '*', 'http://updates.discord.com/distributions/a', '/distributions/../a', '/distributions\a',
                      '/_dl/example.test/a', '/_dl/dl2.discordapp.net', '/distributions') {
        Get-BridgeCase "path $path" "GET $path$end"
    }
    Get-BridgeCase 'double space after the method' "GET  $ok$end"
    Get-BridgeCase 'LF line endings' "GET /api HTTP/1.1`n`n"
    Get-BridgeCase 'request line without a line ending' 'GET /api HTTP/1.1'
    Get-BridgeCase 'header without a colon' "GET /api HTTP/1.1`r`nnonsense`r`n`r`n"
    Get-BridgeCase 'request line 4094 characters, CRLF' "$(Get-Line 4094)`r`n`r`n"
    Get-BridgeCase 'request line 4095 characters, CRLF' "$(Get-Line 4095)`r`n`r`n"
    Get-BridgeCase 'request line 4095 characters, LF' "$(Get-Line 4095)`n`n"
    Get-BridgeCase 'request line 4096 characters, LF' "$(Get-Line 4096)`n`n"
    Get-BridgeCase 'header 4094 characters' "POST $ok HTTP/1.1`r`nX: $('a' * 4091)`r`n`r`n"
    Get-BridgeCase 'header 4095 characters on a refused method' "POST $ok HTTP/1.1`r`nX: $('a' * 4092)`r`n`r`n"
    Get-BridgeCase 'header 4095 characters on an accepted route' "GET $ok HTTP/1.1`r`nX: $('a' * 4092)`r`n`r`n"
    Get-BridgeCase '63 headers' "POST $ok HTTP/1.1`r`n$headers`r`n"
    Get-BridgeCase '64 headers leave the blank line unread' "POST $ok HTTP/1.1`r`n$($headers)X-64: 1`r`n`r`n"
)
$cache.Clear()
Add-Fixture 'bridge-errors' $cs ('HandleUpdateBridgeClient on loopback, only for requests refused before any upstream connection. The client sends requestB64 ' +
    'and closes its sending side. An empty reply means the connection closed without one, reset means the client saw a connection reset.') $cases

# --- Write or compare ------------------------------------------------------------------------------

$bad = 0
if (-not $Check) { $null = New-Item -ItemType Directory -Force -Path $Fixtures }
foreach ($name in $captured.Keys) {
    $path = Join-Path $Fixtures $name
    if (-not $Check) { [IO.File]::WriteAllText($path, $captured[$name], $utf8); "wrote $name"; continue }
    if (-not (Test-Path -LiteralPath $path)) { "MISSING $name"; $bad++; continue }
    $have = [IO.File]::ReadAllText($path)
    if ($have -ceq $captured[$name]) { "ok $name"; continue }
    $bad++
    $a = $have -split "`n"; $b = $captured[$name] -split "`n"
    for ($i = 0; $i -lt [Math]::Max($a.Count, $b.Count) -and $a[$i] -ceq $b[$i]; $i++) { }
    "DIFFERS $name line $($i + 1)`n  fixture:  $($a[$i])`n  original: $($b[$i])"
}
if ($bad) { "$bad fixture(s) do not match the original."; exit 1 }
exit 0
