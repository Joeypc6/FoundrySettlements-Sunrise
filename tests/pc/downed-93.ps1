# A downed colonist turned where it lies (#93), dot-sourced by the maintainer's game driver in a fresh superflat world.
# The drawn body and the hit boxes must agree at every turn. A downed colonist keeps its AI, unlike a raider or a
# faction's resident (`limp-93.ps1`). The pictures are judged by eye.

$evidence = Join-Path $PSScriptRoot '../evidence/downed-93'
New-Item -ItemType Directory -Force $evidence | Out-Null
. (Join-Path $PSScriptRoot 'events-common.ps1')

foreach ($c in 'difficulty normal', 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'gamemode creative') { Try-Cmd $c }
foreach ($rule in 'initial_colony_size 1', 'events_enabled false') { Note (Say "foundry config $rule") }
Go 0 -60 0
Note (Say 'foundry found Home')
Try-Cmd 'tag @e[type=foundry_settlements:colonist] add fs_old'
$said = Say 'foundry recruit'
Try-Cmd 'tag @e[type=foundry_settlements:colonist,tag=!fs_old] add fs_home'
if ($said -notmatch '(\w+) joined') { throw "Nobody joined: $said" }
$who = $Matches[1]
Ctl wait 100 | Out-Null
foreach ($leg in 'left_leg', 'right_leg') { Say "foundry body set $who $leg missing" | Out-Null }

function Marked { ((Cmd 'execute if entity @e[tag=fs_home,tag=foundry_laid_down]').chat -join ' ') -match 'Test passed' }
Check 'the colonist goes down and is marked as lying' (Wait-Until { Marked } 400 20)

Say 'foundry debug hitboxes on' | Out-Null
Cmd 'gamemode spectator' | Out-Null
foreach ($turn in 0, 90, 135) {
    Try-Cmd "execute at @e[tag=fs_home,limit=1] run tp @e[tag=fs_home,limit=1] ~ ~ ~ $turn 0"
    Ctl wait 60 | Out-Null
    $at = Entity-Pos '@e[tag=fs_home,limit=1]'
    Aim $at[0] ($at[1] + 1.2) ($at[2] + 0.05) @($at[0], $at[1], $at[2])
    Ctl wait 40 | Out-Null
    Note "turned to $turn, head and body as the server has them: $((Cmd 'data get entity @e[tag=fs_home,limit=1] Rotation').chat -join ' ')"
    Clean-Shot "downed-turn-$turn"
}
Say 'foundry debug hitboxes off' | Out-Null
Check 'the colonist is still down and marked after the turns' (Marked)
