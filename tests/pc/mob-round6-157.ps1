# The drawing lane's sixth round of mod-mob marks, shot (#157). $env:MOBR6_PART = 1 (elephant's back and head pads
# beside the cow, vulture's head pad beside a cat) or 2 (scorpion and spider with a wound on every leg, then the
# elephant's and vulture's leg marks standing and moving). 3 (the two fixed mark faults: scorpion legs, the elephant's
# light head band) with the controls beside them. Elephant, Vulture and Scorpions installed.
# Every `look-*` picture must be looked at: a pass here only says the steps ran and the log is clean.

$part = [int] $env:MOBR6_PART
if ($part -notin 1, 2, 3) { throw 'MOBR6_PART must be 1, 2 or 3' }
$failed = [Collections.Generic.List[string]]::new()

function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Merge([string] $data) {
    try { Cmd "data merge entity @e[tag=t_mod,limit=1] $data" | Out-Null } catch { if ("$_" -notmatch 'Nothing changed') { throw } }
}
function Run-Group([string] $name, [int] $need, [scriptblock] $body) {
    if ((Seconds-Left) -lt $need) { Note "group $name not run, $([int] (Seconds-Left)) s left"; $failed.Add($name); return }
    try { & $body } catch { Note "group $name stopped: $_"; $failed.Add($name) }
}
function View([string] $label, $cx, $cy, $cz, $x, $y, $z) {
    Cmd ("tp @s {0:0.00} {1:0.00} {2:0.00} facing {3:0.00} {4:0.00} {5:0.00}" -f $cx, ($cy - 1.62), $cz, $x, ($y - 1.62), $z) | Out-Null
    Ctl wait 6 | Out-Null
    Shot "look-$label"
}
# The mod mob stands at 0 100 0, its partner at (vx, vz); both face east.
function Pair([string] $mod, [string] $van, $vx = -5, $vz = -3) {
    foreach ($t in 't_mod', 't_van', 'item') {
        Try-Cmd $(if ($t -eq 'item') { 'kill @e[type=minecraft:item]' } else { "kill @e[tag=$t]" })
    }
    Ctl wait 30 | Out-Null
    Cmd "summon $mod 0 100 0 {Tags:[`"t_mod`"],NoAI:1b,PersistenceRequired:1b,Rotation:[-90f,0f]}" | Out-Null
    Cmd "summon $van $vx 100 $vz {Tags:[`"t_van`"],NoAI:1b,PersistenceRequired:1b,Rotation:[-90f,0f]}" | Out-Null
    Ctl wait 20 | Out-Null
}
# The debug commands act on the nearest mob, so the player stands in the one meant.
function At([string] $tag, [string] $command) {
    Cmd "execute at @e[tag=$tag,limit=1] run tp @s ~ ~ ~0.05" | Out-Null
    Ctl wait 5 | Out-Null
    try { Say $command | Out-Null } catch { Note "$tag $command failed: $_"; $failed.Add("$tag $command") }
}
function Give([string[]] $wounds) {
    foreach ($t in 't_mod', 't_van') {
        foreach ($w in $wounds) { At $t "foundry debug wound mob $w" }
        At $t 'foundry debug wound show'
    }
}
function Elephant-Leg([string] $label) {
    View "$label-left" 1.0 101.0 -4.2 0.8 100.7 0
    View "$label-front-left" 4.6 101.4 -2.8 1.0 100.7 -0.3
    View "cow-$label-left" -4.4 100.9 -4.8 -5.0 100.5 -3
}
function Elephant-Walk([string] $label) {
    Cmd 'tp @e[tag=t_mod,limit=1] -6 100 0 -90 0' | Out-Null
    Cmd 'tp @s -2.5 100.2 -6 0 3' | Out-Null
    Merge '{NoAI:0b}'
    foreach ($i in 1..8) {
        Merge '{Motion:[0.3d,0.0d,0.0d]}'
        Ctl wait 2 | Out-Null
        if ($i -ge 4 -and $i % 2 -eq 0) { Shot "look-$label-walk-$i"; Note "walk $i at $(Text 'data get entity @e[tag=t_mod,limit=1] Pos')" }
    }
    Merge '{NoAI:1b}'
}
function Bird-Legs([string] $label) {
    View "$label-left" 0.3 100.7 -1.5 0 100.3 0
    View "$label-front-left" 1.3 100.8 -0.9 0 100.3 0
    View "$label-chicken-front-left" -3.7 100.8 -3.9 -5 100.3 -3
}
# From the air, so the wings beat.
function Flap([string] $label) {
    foreach ($side in @(@('left', -2.5, 0), @('right', 2.5, 180))) {
        $name, $off, $yaw = $side
        Merge '{NoAI:1b}'
        Cmd 'tp @e[tag=t_mod,limit=1] 0 112 0 -90 0' | Out-Null
        Cmd "tp @s 0 110.5 $off $yaw 10" | Out-Null
        Merge '{NoAI:0b}'
        foreach ($i in 1..3) {
            Cmd "execute at @e[tag=t_mod,limit=1] run tp @s ~ ~-0.6 ~$off $yaw 5" | Out-Null
            Shot "look-$label-flap-$name-$i"
        }
    }
    Merge '{NoAI:1b}'
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty easy', 'effect give @s minecraft:resistance 600 4 true', 'gamemode spectator') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -12 100 -12 12 105 12 minecraft:air'
Cmd 'fill -16 99 -12 16 99 12 minecraft:grass_block' | Out-Null
foreach ($rule in 'animal_death_down_percent 0', 'animal_low_health_down_percent 0', 'tame_revenge_percent 0') { Say "foundry config $rule" | Out-Null }
Ctl key f1 tap | Out-Null

if ($part -eq 1) {
    Run-Group 'elephant-back' 60 {
        foreach ($wounds in @(@('frost', 'deep_frost torso'), @('band', 'cut torso', 'bandage torso'))) {
            $name = $wounds[0]
            Pair 'elephant:elephant' 'minecraft:cow'
            Give $wounds[1..($wounds.Count - 1)]
            View "eback-$name-top" 0.05 106.5 0.01 0 101.5 0
            View "eback-$name-top-left" 0.5 104.5 -4.0 0 101.8 0
            View "eback-$name-top-rear" -4.0 104.8 -1.5 0 101.8 0
            View "eback-$name-cow-top" -4.95 103.6 -2.99 -5 100.8 -3
        }
    }
    Run-Group 'elephant-head' 80 {
        foreach ($cut in 'deep_cut', 'cut') {
            Pair 'elephant:elephant' 'minecraft:cow'
            Give "$cut head", 'bandage head'
            View "ehead-$cut-front" 5.5 102.0 0.01 1.6 101.8 0
            View "ehead-$cut-front-left" 4.8 102.6 -2.4 1.6 101.8 0
            View "ehead-$cut-front-right" 4.8 102.6 2.4 1.6 101.8 0
            View "ehead-$cut-top" 2.6 105.0 0.01 2.0 101.8 0
            View "ehead-$cut-cow-front" -2.4 101.5 -3.0 -4.2 101.2 -3
            View "ehead-$cut-cow-front-left" -2.9 101.9 -4.5 -4.3 101.2 -3
        }
    }
    Run-Group 'vulture-head' 50 {
        Pair 'vulture:vulture' 'minecraft:cat' 0 -1.8
        Give 'deep_cut head', 'bandage head'
        View 'vhead-both-front' 3.0 101.4 -0.9 0.3 100.7 -0.9
        View 'vhead-both-above' 1.2 102.6 -0.9 0.2 100.6 -0.9
        View 'vhead-left' 0.45 101.2 -0.9 0.35 101.0 0
        View 'vhead-front' 1.4 101.3 0.01 0.35 101.0 0
        View 'vhead-right' 0.45 101.2 1.0 0.35 101.0 0
        View 'vhead-cat-front' 1.4 100.8 -1.79 0.35 100.45 -1.8
        View 'vhead-cat-left' 0.45 100.9 -2.8 0.35 100.45 -1.8
    }
}

if ($part -eq 2) {
    Run-Group 'scorpion-spider-legs' 100 {
        foreach ($wound in 'bleed', 'bandage') {
            # A spider is many times a scorpion's size: behind it, not between it and the camera.
            Pair 'scorpions:scorpion' 'minecraft:spider' -2.4 1.6
            if ($wound -eq 'bandage') { Give @(1..6 | ForEach-Object { "bleed leg_$_" }) }
            Give @(1..6 | ForEach-Object { "$wound leg_$_" })
            View "sc-$wound-top" 0.05 101.0 0.01 0 100.1 0
            View "sc-$wound-left" 0.15 100.45 -0.75 0 100.12 0
            View "sc-$wound-right" 0.15 100.45 0.75 0 100.12 0
            View "sp-$wound-top" -2.35 102.6 1.61 -2.4 100.3 1.6
            View "sp-$wound-left" -2.0 101.2 -0.4 -2.4 100.3 1.6
            View "sp-$wound-right" -2.0 101.2 3.6 -2.4 100.3 1.6
        }
    }
    Run-Group 'elephant-leg' 60 {
        Pair 'elephant:elephant' 'minecraft:cow'
        Give 'bleed front_left_leg', 'bandage front_left_leg'
        Elephant-Leg 'eleg'
        Elephant-Walk 'eleg'
    }
    Run-Group 'vulture-leg' 90 {
        foreach ($limb in 'left_leg', 'left_foot') {
            foreach ($wound in 'bleed', 'frost') {
                Pair 'vulture:vulture' 'minecraft:chicken'
                Give @("$wound $limb")
                Bird-Legs "v-$limb-$wound"
                if ($wound -eq 'bleed') { Give @("bandage $limb"); Bird-Legs "v-$limb-bandage" }
            }
        }
        Pair 'vulture:vulture' 'minecraft:chicken'
        Give 'cut torso', 'bandage torso', 'bleed left_leg', 'bandage left_leg'
        Flap 'v-marks'
    }
    # Where a light tended cut's pad goes on the big head: part 1 showed none on the face.
    Run-Group 'elephant-head-around' 40 {
        Pair 'elephant:elephant' 'minecraft:cow'
        Give 'cut head', 'bandage head'
        View 'ehead-around-front-high' 6.5 104.8 0.01 1.6 101.8 0
        View 'ehead-around-left' 1.8 102.2 -5.0 1.6 101.8 0
        View 'ehead-around-right' 1.8 102.2 5.0 1.6 101.8 0
        View 'ehead-around-front-left-high' 5.4 105.0 -3.6 1.4 101.8 0
        View 'ehead-around-above' 3.0 108.0 -1.5 1.4 101.8 0
    }
}

if ($part -eq 3) {
    Run-Group 'scorpion-spider-legs' 90 {
        foreach ($wound in 'bleed', 'bandage') {
            Pair 'scorpions:scorpion' 'minecraft:spider' -2.4 1.6
            if ($wound -eq 'bandage') { Give @(1..6 | ForEach-Object { "bleed leg_$_" }) }
            Give @(1..6 | ForEach-Object { "$wound leg_$_" })
            View "sc-$wound-top" 0.05 101.0 0.01 0 100.1 0
            View "sc-$wound-left" 0.15 100.45 -0.75 0 100.12 0
            View "sc-$wound-right" 0.15 100.45 0.75 0 100.12 0
            View "sp-$wound-top" -2.35 102.6 1.61 -2.4 100.3 1.6
            View "sp-$wound-left" -2.0 101.2 -0.4 -2.4 100.3 1.6
        }
    }
    Run-Group 'elephant-head' 40 {
        Pair 'elephant:elephant' 'minecraft:cow'
        Give 'cut head', 'bandage head'
        View 'ehead-front' 5.5 102.0 0.01 1.6 101.8 0
        View 'ehead-front-left' 4.8 102.6 -2.4 1.6 101.8 0
        View 'ehead-left' 1.8 102.2 -5.0 1.6 101.8 0
        View 'ehead-right' 1.8 102.2 5.0 1.6 101.8 0
        View 'ehead-cow-front' -2.4 101.5 -3.0 -4.2 101.2 -3
        View 'ehead-cow-front-left' -2.9 101.9 -4.5 -4.3 101.2 -3
    }
    Run-Group 'elephant-leg-back' 60 {
        Pair 'elephant:elephant' 'minecraft:cow'
        Give 'bleed front_left_leg', 'bandage front_left_leg'
        Elephant-Leg 'eleg'
        Elephant-Walk 'eleg'
        Pair 'elephant:elephant' 'minecraft:cow'
        Give 'cut torso', 'bandage torso'
        View 'eback-top' 0.05 106.5 0.01 0 101.5 0
        View 'eback-top-left' 0.5 104.5 -4.0 0 101.8 0
        View 'eback-cow-top' -4.95 103.6 -2.99 -5 100.8 -3
    }
    Run-Group 'vulture' 70 {
        foreach ($limb in 'left_leg', 'left_foot') {
            Pair 'vulture:vulture' 'minecraft:chicken'
            Give "bleed $limb"
            Bird-Legs "v-$limb-bleed"
            Give "bandage $limb"
            Bird-Legs "v-$limb-bandage"
        }
        Pair 'vulture:vulture' 'minecraft:cat' 0 -1.8
        Give 'deep_cut head', 'bandage head'
        View 'vhead-both-front' 3.0 101.4 -0.9 0.3 100.7 -0.9
        View 'vhead-left' 0.45 101.2 -0.9 0.35 101.0 0
        View 'vhead-front' 1.4 101.3 0.01 0.35 101.0 0
        View 'vhead-cat-front' 1.4 100.8 -1.79 0.35 100.45 -1.8
    }
}

if (-not (Test-Path -LiteralPath "$($drv.home)\logs\latest.log")) { $failed.Add('log') }
$bad = @(Select-String -LiteralPath "$($drv.home)\logs\latest.log" -Pattern 'wound layer was refused', 'renderer disabled', 'it is drawn without them')
foreach ($line in $bad) { Note "LOG $($line.Line)" }
Note ("MOBR6 part $part log lines: " + $(if ($bad.Count) { 'FAIL' } else { 'PASS' }))
Note "groups not completed: $($failed -join ', ')"
$ok = -not $bad.Count -and -not $failed.Count
