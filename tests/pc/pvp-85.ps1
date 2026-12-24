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
# The camp fire of the party stands outside Home's claim (one chunk around the heart).
$found = "$(Ctl find-block campfire 128)"
Note "camp fire: $found"
$at = [regex]::Match($found, '\[\s*(-?\d+)\s*,\s*(-?\d+)\s*,\s*(-?\d+)\s*\]')
$xz = if ($at.Success) { @([int] $at.Groups[1].Value, [int] $at.Groups[3].Value) } else {
    @([regex]::Match($found, '"x"\s*:\s*(-?\d+)'), [regex]::Match($found, '"z"\s*:\s*(-?\d+)') | ForEach-Object { if ($_.Success) { [int] $_.Groups[1].Value } })
}
Result 'a camp fire stands outside the claim' ($xz.Count -eq 2 -and [math]::Max([math]::Abs($xz[0]), [math]::Abs($xz[1])) -gt 16)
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

# A civilian of Home shelters while the attack is on, and the owner can rally.
Go 0 -60 0
# The name may carry a badge, so the newcomer is marked as the one colonist without the old tag.
Try-Cmd 'tag @e[type=foundry_settlements:colonist] add fs_old'
$joined = Say 'foundry recruit'
Try-Cmd 'tag @e[type=foundry_settlements:colonist,tag=!fs_old] add fs_home'
if ($joined -match '(\w+) joined') {
    $civilian = $Matches[1]
    Ctl wait 100 | Out-Null
    $sheet = Say "foundry info $civilian"
    Result 'a civilian shelters at home during the attack' ($sheet -match 'Sheltering')
} else { Result 'a civilian shelters at home during the attack' $false }
try { Note (Say 'foundry rally') } catch { Note "rally: $_" }
Go 0 -52 -14 0 30
Shot 'pvp85-boss-bar-and-flags'

# With every attacker dead the party is beaten and the defender hears it. Home's own civilian is spared.
Try-Cmd 'kill @e[type=foundry_settlements:colonist,tag=!fs_home]'
Result 'the defender is told the raiders leave with nothing' (Seen 'leaving with nothing' 90)
