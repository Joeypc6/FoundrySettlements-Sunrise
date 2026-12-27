# The drawing faults of mobpics-7, shot again (#157): leg and foot marks on the right limb, marks across the
# back, head bandages on the skin. $env:MOBFIX_PART = 1 (all, elephant and vulture beside cow and chicken) or
# 2 (elephant leg bandage only, standing and walking: one more game start). Elephant and Vulture installed.
# MOBFIX_PART = 3: the leg again, then torso marks from every side and the heads from further off.
# Every `look-*` picture must be looked at: a pass here only says the steps ran and the log is clean.

$part = [int] $env:MOBFIX_PART
if ($part -notin 1, 2, 3) { throw 'MOBFIX_PART must be 1, 2 or 3' }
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
# The mod mob stands at 0 100 0, its vanilla partner behind and to its left; both face east.
function Pair([string] $mod, [string] $van) {
    foreach ($t in 't_mod', 't_van', 'item') {
        Try-Cmd $(if ($t -eq 'item') { 'kill @e[type=minecraft:item]' } else { "kill @e[tag=$t]" })
    }
    Cmd "summon $mod 0 100 0 {Tags:[`"t_mod`"],NoAI:1b,PersistenceRequired:1b,Rotation:[-90f,0f]}" | Out-Null
    Cmd "summon $van -5 100 -3 {Tags:[`"t_van`"],NoAI:1b,PersistenceRequired:1b,Rotation:[-90f,0f]}" | Out-Null
    Ctl wait 20 | Out-Null
}
function At([string] $tag, [string] $command) {
    Cmd "execute at @e[tag=$tag,limit=1] run tp @s ~ ~ ~1.2" | Out-Null
    Ctl wait 5 | Out-Null
    try { Say $command | Out-Null } catch { Note "$tag $command failed: $_"; $failed.Add("$tag $command") }
}
function Give([string[]] $wounds) {
    foreach ($t in 't_mod', 't_van') {
        foreach ($w in $wounds) { At $t "foundry debug wound mob $w" }
        At $t 'foundry debug wound show'
    }
}
# Left is north (-z) of a mob facing east.
function Elephant-Legs([string] $label) {
    View "$label-left" 1.0 101.0 -4.2 0.8 100.7 0
    View "$label-front-left" 4.6 101.4 -2.8 1.0 100.7 -0.3
    View "$label-low" 2.2 100.5 -3.0 0.8 100.6 -0.3
    View "cow-$label-left" -4.4 100.9 -4.8 -5.0 100.5 -3
}
function Elephant-Walk([string] $label) {
    Cmd 'tp @e[tag=t_mod,limit=1] -6 100 0 -90 0' | Out-Null
    Cmd 'tp @s -2.5 100.2 -6 0 3' | Out-Null
    Merge '{NoAI:0b}'
    foreach ($i in 1..10) {
        Merge '{Motion:[0.3d,0.0d,0.0d]}'
        Ctl wait 2 | Out-Null
        if ($i -ge 4 -and $i % 2 -eq 0) { Shot "look-$label-walk-$i"; Note "walk $i at $(Text 'data get entity @e[tag=t_mod,limit=1] Pos')" }
    }
    Merge '{NoAI:1b}'
}
function Bird-Legs([string] $label) {
    foreach ($t in @(@('vulture', 0, 0), @('chicken', -5, -3))) {
        $who, $x, $z = $t
        View "$label-$who-left" ($x + 0.3) 100.7 ($z - 1.5) $x 100.3 $z
        View "$label-$who-front-left" ($x + 1.3) 100.8 ($z - 0.9) $x 100.3 $z
        View "$label-$who-top" ($x + 0.05) 102.4 ($z + 0.01) $x 100.4 $z
    }
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty easy', 'effect give @s minecraft:resistance 600 4 true', 'gamemode spectator') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -12 100 -12 12 105 12 minecraft:air'
Cmd 'fill -16 99 -12 16 99 12 minecraft:grass_block' | Out-Null
foreach ($rule in 'animal_death_down_percent 0', 'animal_low_health_down_percent 0', 'tame_revenge_percent 0') { Say "foundry config $rule" | Out-Null }
Ctl key f1 tap | Out-Null

Run-Group 'elephant-leg' 60 {
    Pair 'elephant:elephant' 'minecraft:cow'
    Give 'bleed front_left_leg', 'bandage front_left_leg'
    Elephant-Legs 'eleg-bandage'
    Elephant-Walk 'eleg-bandage'
}

if ($part -eq 1) {
    Run-Group 'vulture-leg' 110 {
        foreach ($limb in 'left_leg', 'left_foot') {
            Pair 'vulture:vulture' 'minecraft:chicken'
            Give @("bleed $limb")
            Bird-Legs "v-$limb-bleed"
            Give @("bandage $limb")
            Bird-Legs "v-$limb-bandage"
            Pair 'vulture:vulture' 'minecraft:chicken'
            Give @("frost $limb")
            Bird-Legs "v-$limb-frost"
        }
    }
    Run-Group 'elephant-back' 50 {
        Pair 'elephant:elephant' 'minecraft:cow'
        Give @('deep_frost torso')
        View 'eback-frost-top' 0.05 106.5 0.01 0 101.5 0
        View 'eback-frost-top-left' 0.5 104.5 -4.0 0 101.8 0
        View 'eback-frost-cow-top' -4.95 103.6 -2.99 -5 100.8 -3
        Pair 'elephant:elephant' 'minecraft:cow'
        Give 'cut torso', 'bandage torso'
        View 'eback-band-top' 0.05 106.5 0.01 0 101.5 0
        View 'eback-band-top-left' 0.5 104.5 -4.0 0 101.8 0
        View 'eback-band-top-right' 0.5 104.5 4.0 0 101.8 0
        View 'eback-band-cow-top' -4.95 103.6 -2.99 -5 100.8 -3
    }
    Run-Group 'elephant-head' 40 {
        Pair 'elephant:elephant' 'minecraft:cow'
        Give 'deep_cut head', 'bandage head'
        foreach ($s in @(@('left', -1), @('right', 1))) {
            $side, $k = $s
            View "ehead-$side-front" 4.8 102.6 (2.4 * $k) 1.6 101.8 0
            View "ehead-$side-side" 1.8 102.2 (4.2 * $k) 1.6 101.9 0
        }
        View 'ehead-front' 5.5 102.0 0.01 1.6 101.8 0
        View 'ehead-top' 2.2 105.0 0.01 1.8 101.8 0
    }
    Run-Group 'vulture-head' 30 {
        Pair 'vulture:vulture' 'minecraft:chicken'
        Give 'deep_cut head', 'bandage head'
        foreach ($s in @(@('left', -1), @('right', 1))) {
            $side, $k = $s
            View "vhead-$side-front" 1.4 101.4 (0.8 * $k) 0.35 101.0 0
            View "vhead-$side-side" 0.45 101.2 (1.3 * $k) 0.35 101.0 0
        }
        View 'vhead-top' 0.4 102.2 0.01 0.35 100.9 0
    }
    Run-Group 'torso' 40 {
        foreach ($wound in 'cut', 'deep_burn') {
            Pair 'elephant:elephant' 'minecraft:cow'
            Give @("$wound torso")
            View "torso-$wound-elephant-left" 0.8 102.2 -4.8 0 101.5 0
            View "torso-$wound-elephant-right" 0.8 102.2 4.8 0 101.5 0
            View "torso-$wound-cow-left" -4.4 101.4 -5.2 -5 100.8 -3
            Pair 'vulture:vulture' 'minecraft:chicken'
            Give @("$wound torso")
            View "torso-$wound-vulture-left" 0.4 101.2 -2.2 0 100.7 0
            View "torso-$wound-vulture-right" 0.4 101.2 2.2 0 100.7 0
            View "torso-$wound-chicken-left" -4.6 101.0 -4.5 -5 100.4 -3
        }
    }
}

if ($part -eq 3) {
    Run-Group 'torso-all' 90 {
        foreach ($wound in 'cut', 'deep_burn') {
            Pair 'elephant:elephant' 'minecraft:cow'
            Give @("$wound torso")
            View "t-$wound-e-left" 0.8 102.2 -4.8 0 101.5 0
            View "t-$wound-e-right" 0.8 102.2 4.8 0 101.5 0
            View "t-$wound-e-front" 6.5 102.5 0.01 0 101.5 0
            View "t-$wound-e-rear" -6.5 102.5 0.01 0 101.5 0
            View "t-$wound-e-top" 0.05 107.5 0.01 0 101.5 0
            View "t-$wound-e-top-left" 0.5 105.5 -4.5 0 101.8 0
            View "t-$wound-e-under" 0.8 100.2 -3.0 0 101.8 0
            View "t-$wound-cow-top" -4.95 103.6 -2.99 -5 100.8 -3
            Pair 'vulture:vulture' 'minecraft:chicken'
            Give @("$wound torso")
            View "t-$wound-v-front" 3.2 101.6 0.01 0 100.7 0
            View "t-$wound-v-rear" -3.0 101.6 0.01 0 100.7 0
            View "t-$wound-v-top" 0.05 103.8 0.01 0 100.7 0
            View "t-$wound-v-low" 0.6 100.2 -2.4 0 100.8 0
        }
    }
    Run-Group 'heads-far' 40 {
        Pair 'elephant:elephant' 'minecraft:cow'
        Give 'deep_cut head', 'bandage head'
        View 'h-e-left' 6.5 103.2 -3.8 2.0 101.9 0
        View 'h-e-right' 6.5 103.2 3.8 2.0 101.9 0
        View 'h-e-top' 3.0 108.5 0.01 2.0 101.8 0
        View 'h-cow-left' -3.0 101.9 -4.6 -4.3 101.2 -3
        Pair 'vulture:vulture' 'minecraft:chicken'
        Give 'deep_cut head', 'bandage head'
        View 'h-v-left' 2.6 101.8 -1.2 1.4 101.2 0
        View 'h-v-right' 2.6 101.8 1.2 1.4 101.2 0
        View 'h-v-side' 1.5 101.4 -1.8 1.4 101.2 0
        View 'h-v-top' 1.5 103.0 0.01 1.4 101.0 0
    }
}

if (-not (Test-Path -LiteralPath "$($drv.home)\logs\latest.log")) { $failed.Add('log') }
$bad = @(Select-String -LiteralPath "$($drv.home)\logs\latest.log" -Pattern 'wound layer was refused', 'renderer disabled', 'it is drawn without them')
foreach ($line in $bad) { Note "LOG $($line.Line)" }
Note ("MOBFIX part $part log lines: " + $(if ($bad.Count) { 'FAIL' } else { 'PASS' }))
Note "groups not completed: $($failed -join ', ')"
$ok = -not $bad.Count -and -not $failed.Count
