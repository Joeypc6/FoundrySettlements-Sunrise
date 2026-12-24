# Colony against colony (#85) with one player, dot-sourced by the maintainer's game driver in a fresh superflat world.
# The player's colony "Home" is raided by "Rival", a colony of another owner made by /foundry debug. At most 10 minutes.
# Not covered, needs a second client: the attacker's own messages, loot arriving at its stores, ransom between players.

function Result([string] $label, [bool] $pass) {
    Note "$(if ($pass) { 'PASS' } else { 'FAIL' }): $label"
    if (-not $pass) { $script:ok = $false }
}
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Seen([string] $words, [int] $seconds) {
    try { Ctl wait-for chat $words --timeout $seconds | Out-Null; $true } catch { $false }
}
function Health {
    $reply = (Cmd 'data get entity @s Health').chat -join ' '
    if ($reply -match '(\d+(\.\d+)?)f') { [double]::Parse($Matches[1], [cultureinfo]::InvariantCulture) } else { -1 }
}
function Ladder-Near-Wall {
    foreach ($x in 9, 10) {
        foreach ($z in -4..4) {
            if ((Block $x -60 $z).block -like 'minecraft:ladder*') { return $true }
        }
    }
    $false
}

foreach ($c in 'difficulty normal', 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'gamemode creative') { Try-Cmd $c }
foreach ($rule in 'pvp_raids_enabled true', 'pvp_allow_kidnap false', 'initial_colony_size 1', 'min_colony_distance 4', 'raid_break_blocks false') {
    Note (Say "foundry config $rule")
}

Go 0 -60 0
Note (Say 'foundry found Home')
Go 96 -60 0
Note (Say 'foundry debug colony Rival')
Go 0 -60 0
# A ring five high round the heart: the attackers cannot walk in.
foreach ($wall in '-8 -60 -8 8 -56 -8', '-8 -60 8 8 -56 8', '-8 -60 -7 -8 -56 7', '8 -60 -7 8 -56 7') { Cmd "fill $wall minecraft:stone" | Out-Null }
Note (Say 'foundry debug pvpraid Rival 2')
# A spectator is nobody's foe.
Cmd 'gamemode spectator' | Out-Null
Go 14 -48 0 90 60

Cmd 'tick sprint 500' | Out-Null
Result 'the defender is told the party has arrived' (Seen 'has arrived' 90)
Shot 'pvp85-arrived'
Result 'after the wait the defender is told of the attack' (Seen 'are attacking' 150)

$ladder = $false
foreach ($poll in 1..36) {
    if (Ladder-Near-Wall) { $ladder = $true; break }
    Ctl wait 100 | Out-Null
}
Result 'a stuck attacker puts ladders on the wall' $ladder
Shot 'pvp85-ladders'

foreach ($wall in '-8 -60 -8 8 -56 -8', '-8 -60 8 8 -56 8', '-8 -60 -7 -8 -56 7', '8 -60 -7 8 -56 7') { Try-Cmd "fill $wall minecraft:air replace minecraft:stone" }
Try-Cmd 'gamerule natural_health_regeneration false'
Go 0 -60 0 -90 0
Cmd 'gamemode survival' | Out-Null
Try-Cmd 'effect clear @s'
$before = Health
$lowest = $before
foreach ($poll in 1..120) {
    Ctl wait 10 | Out-Null
    $lowest = [math]::Min($lowest, (Health))
    if ($lowest -lt $before) { break }
}
Note "health before $before, lowest $lowest"
Result 'the attackers fight the defending player' ($before -gt 0 -and $lowest -lt $before)
Shot 'pvp85-fight'
Cmd 'gamemode creative' | Out-Null
