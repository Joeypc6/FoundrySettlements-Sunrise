# Marks on moving mod mobs (#157): the elephant pushed along so its legs swing, the vulture flapping as it falls,
# each with a head cut, a torso cut and a bandaged leg, filmed from both sides. Elephant and Vulture installed.
# Every `look-*` picture must be looked at: a pass here only says the steps ran.

function Text([string] $c) { (Cmd $c).chat -join ' ' }
# Fails with "Nothing changed" when the value is already there, as with a push not yet used up.
function Merge([string] $data) {
    try { Cmd "data merge entity @e[tag=t_mod,limit=1] $data" | Out-Null } catch { if ("$_" -notmatch 'Nothing changed') { throw } }
}
function At([string] $command) {
    Cmd 'execute at @e[tag=t_mod,limit=1] run tp @s ~ ~ ~1.2' | Out-Null
    Ctl wait 5 | Out-Null
    Say $command | Out-Null
}
function Mark([string] $kind, [string] $leg) {
    foreach ($t in 'kill @e[tag=t_mod]') { try { Cmd $t | Out-Null } catch { Note "setup: $_" } }
    Cmd "summon $kind -8 100 0 {Tags:[`"t_mod`"],NoAI:1b,PersistenceRequired:1b,Rotation:[-90f,0f]}" | Out-Null
    Ctl wait 20 | Out-Null
    foreach ($a in 'cut torso', 'deep_cut head', "bleed $leg", "bandage $leg") { At "foundry debug wound mob $a" }
    At 'foundry debug wound show'
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty easy', 'effect give @s minecraft:resistance 600 4 true', 'gamemode spectator') { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Cmd 'fill -20 99 -12 20 99 12 minecraft:grass_block' | Out-Null
Ctl key f1 tap | Out-Null

Mark 'elephant:elephant' 'front_left_leg'
Cmd 'tp @e[tag=t_mod] -6 100 0 -90 0' | Out-Null
Cmd 'tp @s -5 101 -5 0 8' | Out-Null
Ctl wait 10 | Out-Null
Shot 'look-walk-still-left'
foreach ($side in @(@('left', -6.5, 0), @('right', 6.5, 180))) {
    $name, $z, $yaw = $side
    Cmd 'tp @e[tag=t_mod] -6 100 0 -90 0' | Out-Null
    Cmd "tp @s -2 101 $z $yaw 3" | Out-Null
    Merge '{NoAI:0b}'
    foreach ($i in 1..10) {
        Merge '{Motion:[0.3d,0.0d,0.0d]}'
        Ctl wait 2 | Out-Null
        if ($i -ge 4 -and $i % 2 -eq 0) { Shot "look-walk-$name-$i"; Note "walk $name $i at $(Text 'data get entity @e[tag=t_mod,limit=1] Pos')" }
    }
    Merge '{NoAI:1b}'
}

Mark 'vulture:vulture' 'left_leg'
foreach ($side in @(@('left', -2.5, 0), @('right', 2.5, 180))) {
    $name, $off, $yaw = $side
    Merge '{NoAI:1b}'
    Cmd 'tp @e[tag=t_mod] 0 112 0 -90 0' | Out-Null
    Cmd "tp @s 0 110.5 $off $yaw 10" | Out-Null
    Merge '{NoAI:0b}'
    foreach ($i in 1..4) {
        Cmd "execute at @e[tag=t_mod,limit=1] run tp @s ~ ~-0.6 ~$off $yaw 5" | Out-Null
        Shot "look-flap-$name-$i"
        Note "flap $name $i at $(Text 'data get entity @e[tag=t_mod,limit=1] Pos') facing $(Text 'data get entity @e[tag=t_mod,limit=1] Rotation')"
    }
}
$ok = $true
