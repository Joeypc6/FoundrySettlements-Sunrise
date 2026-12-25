# Biome titles off with Foundry (#335): ../recipes/titles-335.md. Needs -World normal; FOUNDRY_TITLES is 'with' or 'without'.

$evidence = Join-Path $PSScriptRoot '../evidence/titles-335'
New-Item -ItemType Directory -Force $evidence | Out-Null
$want = if ($env:FOUNDRY_TITLES) { $env:FOUNDRY_TITLES } else { 'with' }
if ($want -notin 'with', 'without') { throw "FOUNDRY_TITLES is 'with' or 'without', not '$want'" }
$mods = @((Get-Content -LiteralPath (Join-Path $build 'native-mods.json') -Raw | ConvertFrom-Json).libraries | ForEach-Object { $_.mod })
if ($mods -notcontains 'travelerstitles' -or ($mods -contains 'foundry_settlements') -ne ($want -eq 'with')) {
    throw "FOUNDRY_TITLES is '$want' but the build holds: $($mods -join ', ')"
}
$checks = [ordered]@{}

function Expect([string[]] $names) { foreach ($n in $names) { $checks[$n] = $false } }
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
# A title lasts about 70 ticks: a shot every 15 ticks cannot miss it.
function Watch-Shots([string] $label) {
    foreach ($i in 1..8) {
        Ctl wait 15 | Out-Null
        Shot "$label-$i"
        Copy-Item "$log.$label-$i.png" "$evidence/$label-$i.png" -Force
    }
}
function Mark-Chat {
    $mark = "mark-$([guid]::NewGuid().ToString('N').Substring(0, 8))"
    Cmd "say $mark" | Out-Null
    Ctl wait 5 | Out-Null
    $mark
}
# The chat lines newer than the mark, newest first.
function Chat-Since([string] $mark) {
    $lines = @((Ctl messages 50 | ConvertFrom-Json).chat)
    for ($i = 0; $i -lt $lines.Count; $i++) { if ($lines[$i] -match $mark) { if ($i) { return $lines[0..($i - 1)] } else { return } } }
    throw "The chat mark $mark is gone"
}
# /biometitle runs on the client and answers in chat; while titles are hidden it says who hides them, and fails.
function Biome-Reply {
    $mark = Mark-Chat
    $reply = Ctl command 'biometitle minecraft:desert' | ConvertFrom-Json
    Ctl wait 5 | Out-Null
    $lines = @(Chat-Since $mark)
    Note "biometitle: success $($reply.success), chat: $($lines -join ' | ')"
    [pscustomobject] @{ success = $reply.success -eq $true; hidden = @($lines | Where-Object { $_ -match 'Biome titles hidden by Foundry Settlements' }).Count -gt 0 }
}
# spreadplayers finds no ground in chunks that are not loaded on this engine, so go above the spot first.
function Land([int] $x, [int] $z) {
    Cmd "execute in minecraft:overworld run tp @s $x 200 $z" | Out-Null
    Ctl wait-ready | Out-Null
    Ctl wait 40 | Out-Null
    Cmd "execute in minecraft:overworld run spreadplayers $x $z 0 2 false @s" | Out-Null
    Ctl wait-ready | Out-Null
}
function Go-Biome([string] $biome) {
    $reply = (Cmd "execute in minecraft:overworld positioned 0 64 0 run locate biome minecraft:$biome").chat -join ' '
    if ($reply -notmatch '\[(-?\d+), [-~\d]+, (-?\d+)\]') { throw "No ${biome}: $reply" }
    Land ([int] $Matches[1]) ([int] $Matches[2])
}
# Leaves for another biome first and forgets the shown titles, so that the desert is new again.
function Enter-Desert([string] $label) {
    Go-Biome 'plains'
    Ctl wait 100 | Out-Null
    Ctl command 'tt_reload' | Out-Null
    Go-Biome 'desert'
    Watch-Shots $label
    ((Ctl command 'execute at @s if biome ~ ~ ~ minecraft:desert' | ConvertFrom-Json).chat -join ' ') -match 'Test passed'
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
Ctl wait 100 | Out-Null

if ($want -eq 'without') {
    Expect 'without Foundry the player enters a desert', 'without Foundry biometitle shows the title and hides nothing'
    try { $checks['without Foundry the player enters a desert'] = Enter-Desert 'desert-without-foundry' } catch { Note "group desert stopped: $_" }
    try {
        $reply = Biome-Reply
        $checks['without Foundry biometitle shows the title and hides nothing'] = $reply.success -and -not $reply.hidden
        Watch-Shots 'preview-without-foundry'
    } catch { Note "group biometitle stopped: $_" }
    Note 'Judge by eye: a biome title in desert-without-foundry-* and preview-without-foundry-*.'
} else {
    Expect 'the player enters a desert', 'biometitle says Foundry hides biome titles'
    try {
        $checks['the player enters a desert'] = Enter-Desert 'desert-with-foundry'
        $reply = Biome-Reply
        $checks['biometitle says Foundry hides biome titles'] = $reply.hidden -and -not $reply.success
    } catch { Note "group desert stopped: $_" }

    Expect 'the claim is left and entered again'
    try {
        Say 'foundry found Test' | Out-Null
        $at = (Cmd 'data get entity @s Pos').chat -join ' '
        if ($at -notmatch '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') { throw "No position: $at" }
        $home3 = "$($Matches[1]) $($Matches[2]) $($Matches[3])"
        # The claim goes by x and z, so height over unloaded ground does not matter; creative takes no fall damage.
        Cmd "tp @s $([int] [double] $Matches[1] + 200) 200 $([int] [double] $Matches[3])" | Out-Null
        Ctl wait 240 | Out-Null
        Cmd "tp @s $home3" | Out-Null
        Ctl wait-ready | Out-Null
        Watch-Shots 'entering-test'
        $checks['the claim is left and entered again'] = (Say 'foundry roster') -match 'Test'
    } catch { Note "group claim stopped: $_" }

    Expect 'the Nether is reached'
    try {
        Cmd 'execute in minecraft:the_nether run tp @s 0 80 0' | Out-Null
        Try-Cmd 'effect give @s minecraft:fire_resistance 600 0 true'
        Ctl wait-ready | Out-Null
        Watch-Shots 'nether'
        $checks['the Nether is reached'] = (Ctl status | ConvertFrom-Json).dimension -eq 'minecraft:the_nether'
    } catch { Note "group nether stopped: $_" }

    # A logout drops the request, so it must be back after a rejoin. The driver supplies $world.
    Expect 'still hidden after a rejoin, in the desert'
    try {
        Cmd 'execute in minecraft:overworld run tp @s 0 160 0' | Out-Null
        Try-Cmd 'effect give @s minecraft:slow_falling 600 0 true'
        Ctl wait-ready | Out-Null
        Ctl wait 100 | Out-Null
        Ctl pause | Out-Null
        Ctl click-button 'Save and Quit' | Out-Null
        Ctl wait-for screen title --timeout 120 | Out-Null
        Ctl open $world | Out-Null
        Ctl wait-for screen playing --timeout 120 | Out-Null
        Ctl wait-ready | Out-Null
        Ctl wait 100 | Out-Null
        $there = Enter-Desert 'desert-after-rejoin'
        $reply = Biome-Reply
        $checks['still hidden after a rejoin, in the desert'] = $there -and $reply.hidden -and -not $reply.success
    } catch { Note "group rejoin stopped: $_" }
    Note 'Judge by eye: no biome title in desert-with-foundry-* and desert-after-rejoin-*; "Entering Test" in entering-test-*; a dimension title in nether-*.'
}

Expect 'no panic or error in the full log'
try {
    $text = @(Get-Content -LiteralPath "$env:APPDATA\sunrise\logs\latest.log")
    $bad = @($text | Where-Object { $_ -cmatch '/ERROR\]|panicked' })
    $bad | Select-Object -First 10 | ForEach-Object { Note "log: $_" }
    $checks['no panic or error in the full log'] = @($text | Where-Object { $_ -match 'Sunrise|foundry|travelerstitles' }).Count -gt 0 -and $bad.Count -eq 0
} catch { Note "log: $_" }

foreach ($k in $checks.Keys) { Note ("TITLES335 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
