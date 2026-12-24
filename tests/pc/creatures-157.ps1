# Sunrise Creatures (#157), dot-sourced by the maintainer's game driver in -Mode scenario with Elephant, Vulture,
# Scorpions and Butterflies installed. The elephant is offered sugar cane thrown in the player's name, which is
# how its own mod tames it.

$evidence = Join-Path $PSScriptRoot '../evidence/creatures-157'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Wait-Until([scriptblock] $done, [int] $limit) {
    foreach ($poll in 1..$limit) {
        if (& $done) { return $true }
        Ctl wait 2 | Out-Null
    }
    $false
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty easy', 'effect give @s minecraft:resistance 600 4', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -12 100 -12 12 106 12 minecraft:air'
Try-Cmd 'fill -12 99 -12 12 99 12 minecraft:grass_block'
foreach ($kind in 'elephant:elephant', 'vulture:vulture', 'scorpions:scorpion', 'butterflies:butterfly') { Try-Cmd "kill @e[type=$kind]" }
Say 'foundry found CreatureTest' | Out-Null
$joined = Say 'foundry recruit'
if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
$name = $Matches[1]
$uuid = ((Cmd 'data get entity @s UUID').chat -join ' ')
if ($uuid -notmatch '\[I;\s*([-\d,\s]+)\]') { throw "No player UUID: $uuid" }
$me = "[I;$($Matches[1] -replace '\s','')]"

# a: an elephant its own mod tames is in the colony's pen list, owned once.
Cmd 'summon elephant:elephant 6 100 0' | Out-Null
$listed = $false
foreach ($try in 1..40) {
    Try-Cmd "execute at @e[type=elephant:elephant,limit=1] run summon minecraft:item ~ ~ ~ {Item:{id:`"minecraft:sugar_cane`",count:1},Thrower:$me}"
    Ctl wait 10 | Out-Null
    $list = Say 'foundry animals'
    if ($list -match '(?i)elephant[^\r\n]*\[tamed') { $listed = $true; break }
}
Note (Say 'foundry animals')
Note ((Cmd 'data get entity @e[type=elephant:elephant,limit=1]').chat -join ' ')
$checks['tamed elephant in the pen list'] = $listed
Cmd 'tp @s 5 100 0' | Out-Null
$info = Say 'foundry animal info'
Note $info
$checks['elephant is penned and left to its own mod'] = $info -match 'tameable false' -and $info -match 'pen true' -and $info -match 'own_taming creature:friend'
Evidence-Shot '10-elephant'

# b: the vulture keeps its own taming.
Try-Cmd 'kill @e[type=elephant:elephant]'
Cmd 'tp @s -8 100 -8' | Out-Null
Cmd 'summon vulture:vulture -8 100 -7' | Out-Null
Ctl wait 20 | Out-Null
$info = Say 'foundry animal info'
Note $info
$checks['vulture keeps its own taming'] = $info -match 'kind vulture:vulture' -and $info -match 'tameable false' -and $info -match 'own_taming creature:friend'
Evidence-Shot '20-vulture'

# c: a scorpion near a colonist is a threat to the guard.
Try-Cmd 'kill @e[type=vulture:vulture]'
Say "foundry priority $name guard 1" | Out-Null
Say "foundry needs $name 100 100" | Out-Null
Cmd 'tp @s 0 108 0' | Out-Null
Try-Cmd 'setblock 0 107 0 minecraft:glass'
Cmd 'execute at @e[type=foundry_settlements:colonist,limit=1] run summon scorpions:scorpion ~3 ~ ~' | Out-Null
$checks['guard gets the fight job for the scorpion'] = Wait-Until { (Say 'foundry roster') -match '(?i)Fight a [^|]*scorpion' } 60
Note (Say 'foundry roster')
Evidence-Shot '30-scorpion'

# d: butterflies are in no colony list.
Try-Cmd 'kill @e[type=scorpions:scorpion]'
Cmd 'tp @s 0 101 0' | Out-Null
Cmd 'summon butterflies:butterfly 2 101 0' | Out-Null
Ctl wait 120 | Out-Null
$list = Say 'foundry animals'
Note $list
$checks['butterflies are in no colony list'] = $list -notmatch '(?i)butterfl|moth'

$ok = $true
foreach ($check in $checks.GetEnumerator()) {
    Note "CREATURES157 $($check.Key) $(if ($check.Value) { 'PASS' } else { 'FAIL' })"
    if (-not $check.Value) { $ok = $false }
}
