# Ends the real setup at every step and checks that the machine is then entirely old or entirely new.
# Start it only through run.ps1. The payload holds:
#   package\       the product's package with setup-test.exe beside VasleshKon-service.exe
#   original\      a copy of VasleshKon-Source
#   common.ps1     the functions shared with restart.ps1
#   loopback.ps1   adds a network adapter, without which Windows ignores the DNS rule
#   state.txt      the starting state: clean, original, original-stopped, new or new-stopped
#   only.txt       optional, the cases to run, one per line, such as "install stage:after" or "remove *"
# Each case is one line in cases.jsonl. The exit code is the number of failed cases, at most 90.
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -or -not (Test-Path 'C:\vm\payload\package\setup-test.exe')) {
    [Console]::Error.WriteLine('This script changes the system. It runs only inside Windows Sandbox.')
    exit 125
}
$start = (Get-Content 'C:\vm\payload\state.txt' -Raw).Trim()
. 'C:\vm\payload\common.ps1'

# The starting state
. 'C:\vm\payload\loopback.ps1'
Add-LoopbackAdapter
Add-DnsClientNrptRule -Namespace '.corp.example' -NameServers '10.1.1.1' -Comment 'Company VPN' | Out-Null
[IO.File]::AppendAllText($hosts, "`r`n10.7.7.7 nas.example # mine`r`n", $latin1)
# Other services than the ones setup-test installs, or the route steps would have nothing to change.
if ($start -like 'original*') {
    $r = Invoke-Program $ps "-NoProfile -ExecutionPolicy Bypass -File $work\original\VasleshKon.ps1 -Action install -NoPrompt -NoAppRestart -Tray on -Services Discord,Wattpad"
} elseif ($start -like 'new*') { $r = Invoke-Program "$work\package\vasleshkon-cli.exe" 'install -NoPrompt -Services Discord,Wattpad' } else { $r = [pscustomobject]@{ code = 0 } }
if ($r.code) { throw "the starting state was not reached: $($r.code) $($r.text)" }
if ($start -ne 'clean') {
    [IO.File]::WriteAllText("$dir\Data\VasleshKon-strategy.txt", 'v2:split2')
    if ($start -like '*-stopped') { Stop-Service $name -Force }
    Start-Sleep 3
}
$old = Save-Machine "$work\saved-old"
$old.ruleText = @(Get-OurRules | ForEach-Object { $_.DisplayName + $_.Namespace }) -join '|'
Write-Output "start $start, service $($old.machine.service.state), tasks $(@($old.machine.tasks).Count), our rules $($old.rules.Count)"

$failed = 0
$done = 0
$used = @{}
$only = @(if (Test-Path 'C:\vm\payload\only.txt') { Get-Content 'C:\vm\payload\only.txt' | Where-Object { $_ } })
function Add-Result($result) {
    [IO.File]::AppendAllText("$out\cases.jsonl", (Get-Text $result) + "`n")
    if (-not $result.ok) { $script:failed++ }
    $script:done++
    Write-Output "$(if ($result.ok) { 'PASS' } else { 'FAIL' }) $($result.kind) $($result.die -join ' then ')$(if ($result.straight) { ', then straight again' }) $($result.problems -join '; ') ($($result.seconds) s)"
}

foreach ($kind in 'install', 'remove') {
    if ($only.Count -and -not @($only -like "$kind *").Count) { continue }
    # What "new" is: the end of an undisturbed run. Two of them have to agree.
    $new = $null
    foreach ($i in 1, 2) {
        Restore-Machine $old
        $r = Invoke-Setup "run $kind --installed `"$date`""
        if ($r.code) { throw "an undisturbed $kind failed with $($r.code): $($r.text)" }
        Start-Sleep 2
        $machine = Get-Machine
        if ($new -and @(Compare-Machine $new $machine).Count) { throw "two undisturbed runs differ: $(Get-Text @(Compare-Machine $new $machine))" }
        $new = $machine
        if ($start -ne 'clean' -and ($new.hosts -ceq $old.machine.hosts -or (Get-Text $new.rules) -ceq (Get-Text $old.machine.rules))) { throw "the undisturbed $kind changed no route, so the cases would prove nothing about them" }
        if ($i -eq 1) { Write-Output "undisturbed $kind, our rules $(@(Get-OurRules).Count): $($r.text -replace '\s+', ' ')" }
    }

    # Each case: where to die, once or twice, and which state has to follow.
    $steps = (Invoke-Setup "steps $kind").text | ConvertFrom-Json
    $cases = @()
    foreach ($point in 'before', 'after') { $cases += , @('old', "begin:$point") }
    foreach ($step in $steps) { foreach ($point in 'before', 'after', 'torn') { $cases += , @($(if ($step.committed) { 'new' } else { 'old' }), "$($step.step):$point") } }
    # The journal line is the commit point: half a line is none.
    foreach ($point in 'before', 'after', 'torn') { $cases += , @($(if ($point -eq 'after') { 'new' } else { 'old' }), "committed:$point") }
    foreach ($point in 'before', 'after', 'torn') { $cases += , @('new', "closed:$point") }
    # Dying again while the first death is being undone.
    $last = @($steps | Where-Object { -not $_.committed })[-1].step
    foreach ($step in $steps | Where-Object { -not $_.committed -and $_.step -notin 'back-up', 'start-service', 'confirm-ready' }) {
        foreach ($point in 'before', 'after') { $cases += , @('old', "${last}:after", "undo-$($step.step):$point") }
    }
    # The line "undoing" is written only when the commit line cannot be saved, so no case gets there.
    foreach ($second in 'closed:before', 'closed:after', 'closed:torn') { $cases += , @('old', "${last}:after", $second) }

    # What a user does: no separate repair, the same thing again at once.
    foreach ($step in 'replace-program', 'start-service', $last, 'stop-owner' | Select-Object -Unique | Where-Object { $_ -in $steps.step }) { $cases += , @('straight', "${step}:after") }

    foreach ($case in $cases) {
        $expected, $deaths = $case
        $deaths = @($deaths)
        $straight = $expected -eq 'straight'
        if ($straight) { $expected = 'new' }
        $title = "$kind $($deaths -join ' ')$(if ($straight) { ' straight' })"
        $chosen = @($only | Where-Object { $title -like $_ })
        if ($only.Count -and -not $chosen.Count) { continue }
        $chosen | ForEach-Object { $used[$_] = 1 }
        $clock = [Diagnostics.Stopwatch]::StartNew()
        Restore-Machine $old
        $sampler = $null
        if ($straight) { $script:trace = "$out\trace-$($done + 1)-calls.txt"; $sampler = Start-Sampler "$out\trace-$($done + 1)-service.txt"; Add-Trace $title }
        $want = if ($expected -eq 'old') { $old.machine } else { $new }
        $problems = @()
        $texts = @()
        foreach ($death in $deaths) {
            $r = Invoke-Setup "run $kind --installed `"$date`" --die $death"
            $texts += "$($r.code): $($r.text)"
            if ($r.code -ne 99) { $problems += "$death ended with $($r.code) instead of dying" }
            $routes = Test-Routes $kind $old
            if (-not $routes.ok) { $problems += "after $death a route leads to nothing" }
        }
        $r = Invoke-Setup "$(if ($straight) { "run $kind" } else { 'resume' }) --installed `"$date`""
        $texts += "$($r.code), service $((Get-Host).State): $($r.text)"
        $differences = Wait-Machine $want
        if ($differences.Count) { $problems += "not entirely ${expected}: $(@($differences | ForEach-Object { $_.part }) -join ', ')" }
        # 1 says that what the user asked for did not happen. With nothing open there is nothing to say.
        $code = if ($expected -eq 'new' -or $deaths[-1] -in 'begin:before', 'closed:after') { 0 } else { 1 }
        if ($r.code -ne $code) { $problems += "resume ended with $($r.code) instead of $code" }
        if ($expected -eq 'old' -and $start -eq 'clean' -and (Test-Path $dir)) {
            $stay = @(Get-ChildItem $dir -Recurse -Force | ForEach-Object { $_.FullName.Substring($dir.Length + 1) } | Where-Object { $_ -notin 'Setup', 'Setup\journal.txt' })
            if ($stay.Count) { $problems += "stayed after the rollback: $($stay -join ', ')" }
        }
        if ((Test-Path "$dir\Setup\journal.txt") -and -not [IO.File]::ReadAllText("$dir\Setup\journal.txt").TrimEnd().EndsWith('closed;')) { $problems += 'the journal is still open' }
        $leftovers = @(Get-Leftovers)
        if ($leftovers.Count) { $problems += "left behind: $($leftovers -join ', ')" }
        if ($kind -eq 'remove' -and $expected -eq 'new' -and (Test-Path "$dir\Setup")) { $problems += 'the Setup folder is still there' }
        if (-not (Get-LogText).StartsWith($old.log)) { $problems += 'the log lost lines' }
        $r = Invoke-Setup "resume --installed `"$date`""
        $texts += "second resume, service $((Get-Host).State): $($r.code): $($r.text)"
        if ($r.code -or (Wait-Machine $want).Count) { $problems += "a second resume was not a no-op: $($r.code)" }
        # Whatever happened, doing it again undisturbed has to work.
        $r = Invoke-Setup "run $kind --installed `"$date`""
        $texts += "new $kind, service $((Get-Host).State): $($r.code): $($r.text)"
        $again = Wait-Machine $new
        if ($r.code -or $again.Count) { $problems += "a new $kind ended with $($r.code) and differs in: $(@($again | ForEach-Object { $_.part }) -join ', ')" }
        foreach ($line in 'did not start again', 'Setup could not finish') { if ($texts -match $line) { $problems += "a message says: $line" } }
        if ($sampler) { Add-Trace "problems: $($problems -join '; ')"; $script:trace = ''; Stop-Process -Id $sampler.Id -Force }
        Add-Result ([ordered]@{ kind = $kind; die = @($deaths); straight = $straight; expected = $expected; ok = -not $problems.Count; problems = $problems; seconds = [Math]::Round($clock.Elapsed.TotalSeconds, 1)
            differences = $(if ($problems.Count) { $differences }); output = $(if ($problems.Count) { $texts }) })
    }
}
if ($used.Count -ne $only.Count) { throw "no such case: $(@($only | Where-Object { -not $used[$_] }) -join ', ')" }
Write-Output "$done cases, $failed failed"
exit [Math]::Min($failed, 90)
