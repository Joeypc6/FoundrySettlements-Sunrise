# Biome titles off with Foundry (#335), dot-sourced by the maintainer's game driver in -Mode scenario with
# Traveler's Titles 0.7.0. Run once with Foundry and once without. Titles are drawn only, so shots are judged by eye.

$evidence = Join-Path $PSScriptRoot '../evidence/titles-335'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
# A title lasts about 70 ticks: a shot every 15 ticks cannot miss it.
function Watch-Shots([string] $label) {
    foreach ($i in 1..8) {
        Ctl wait 15 | Out-Null
        Shot "$label-$i"
        Copy-Item "$log.$label-$i.png" "$evidence/$label-$i.png" -Force
    }
}
function Biome-Reply { try { (Cmd 'biometitle').chat -join ' ' } catch { "$_" } }
function Go-Desert([string] $label) {
    $reply = (Cmd 'execute in minecraft:overworld positioned 0 64 0 run locate biome minecraft:desert').chat -join ' '
    if ($reply -notmatch '\[(-?\d+), [-~\d]+, (-?\d+)\]') { throw "No desert: $reply" }
    Cmd "execute in minecraft:overworld run spreadplayers $($Matches[1]) $($Matches[2]) 0 2 false @s" | Out-Null
    Watch-Shots $label
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
$foundry = $true
try { Cmd 'help foundry' | Out-Null } catch { $foundry = $false }
Ctl wait 100 | Out-Null

Go-Desert $(if ($foundry) { 'desert-with-foundry' } else { 'desert-without-foundry' })
$reply = Biome-Reply
Note $reply
if (-not $foundry) {
    $checks['without Foundry nothing is hidden'] = $reply -notmatch 'hidden by Foundry'
} else {
    $checks['biometitle names Foundry'] = $reply -match 'Biome titles hidden by Foundry Settlements'
    Say 'foundry found Test' | Out-Null
    $home0 = (Cmd 'data get entity @s Pos').chat -join ' '
    if ($home0 -notmatch '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') { throw "No position: $home0" }
    $x = [int] [double] $Matches[1]
    $z = [int] [double] $Matches[3]
    Cmd "spreadplayers $($x + 200) $z 0 2 false @s" | Out-Null
    Ctl wait 240 | Out-Null
    Cmd "spreadplayers $x $z 0 2 false @s" | Out-Null
    Watch-Shots 'entering-test'

    Cmd 'execute in minecraft:the_nether run tp @s 0 80 0' | Out-Null
    Try-Cmd 'effect give @s minecraft:fire_resistance 600 0 true'
    Ctl wait-ready | Out-Null
    Watch-Shots 'nether'
    Cmd "execute in minecraft:overworld run tp @s $x 120 $z" | Out-Null
    Try-Cmd 'effect give @s minecraft:slow_falling 60 0 true'
    Ctl wait-ready | Out-Null
    Ctl wait 100 | Out-Null

    # A logout drops the request, so it must be back after a rejoin. The driver supplies $world.
    Ctl pause | Out-Null
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 120 | Out-Null
    Ctl open $world | Out-Null
    Ctl wait-for screen playing --timeout 120 | Out-Null
    Ctl wait 100 | Out-Null
    Go-Desert 'desert-after-rejoin'
    $checks['still hidden after a rejoin'] = (Biome-Reply) -match 'Biome titles hidden by Foundry Settlements'
    Note 'Judge by eye: no biome title in desert-*; "Entering Test" in entering-test; a dimension title in nether.'
}

$ok = $true
foreach ($check in $checks.GetEnumerator()) {
    Note "TITLES335 $($check.Key) $(if ($check.Value) { 'PASS' } else { 'FAIL' })"
    if (-not $check.Value) { $ok = $false }
}
