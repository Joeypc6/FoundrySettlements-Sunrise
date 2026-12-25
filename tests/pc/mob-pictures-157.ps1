# Effects drawn on mod mobs (#157), each beside a vanilla mob with the same effect. Elephant, Vulture, Scorpions,
# Butterflies installed. $env:MOBPICS_PART = 1 (elephant and vulture), 2 (scorpion, limp, bite, no-data mob, reload)
# or 3 (tamed and bonded marks and the Jade line; only this part wants Jade, whose box would cover the others). Every `look-*` picture must be looked at: a pass here only says the steps ran and the log is clean.

$evidence = Join-Path $PSScriptRoot '../evidence/mob-pictures-157'
New-Item -ItemType Directory -Force $evidence | Out-Null
$part = [int] $env:MOBPICS_PART
if ($part -notin 1, 2, 3) { throw 'MOBPICS_PART must be 1, 2 or 3' }
$failed = [Collections.Generic.List[string]]::new()

function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Run-Group([string] $name, [int] $need, [scriptblock] $body) {
    if ((Seconds-Left) -lt $need) { Note "group $name not run, $([int] (Seconds-Left)) s left"; $failed.Add($name); return }
    try { & $body } catch { Note "group $name stopped: $_"; $failed.Add($name) }
}
function Clear-Mobs {
    foreach ($t in 't_mod', 't_van') { Try-Cmd "kill @e[tag=$t]" }
    Try-Cmd 'kill @e[type=minecraft:item]'
}
# How high the middle of each is, how far its close views are and how far the view of both is.
$mid = @{ 'elephant:elephant' = 1.5; 'minecraft:cow' = 0.8; 'vulture:vulture' = 0.7; 'minecraft:chicken' = 0.4; 'scorpions:scorpion' = 0.15; 'butterflies:butterfly' = 0.3; 'minecraft:horse' = 1.0; 'minecraft:spider' = 0.4 }
$far = @{ 'elephant:elephant' = 5.0; 'minecraft:cow' = 3.0; 'vulture:vulture' = 3.0; 'minecraft:chicken' = 2.0; 'scorpions:scorpion' = 1.2; 'butterflies:butterfly' = 2.0; 'minecraft:horse' = 3.5; 'minecraft:spider' = 2.0 }
$wide = @{ 'elephant:elephant' = 9.0; 'vulture:vulture' = 5.5; 'scorpions:scorpion' = 4.5; 'butterflies:butterfly' = 3.0; 'minecraft:horse' = 5.0 }
$kindOf = @{}
$at = @{}
# A camera whose eyes stand at (cx, cy, cz), looking at (x, y, z); /tp turns from the feet, hence both offsets.
function View([string] $label, $cx, $cy, $cz, $x, $y, $z) {
    Cmd ("tp @s {0:0.00} {1:0.00} {2:0.00} facing {3:0.00} {4:0.00} {5:0.00}" -f $cx, ($cy - 1.62), $cz, $x, ($y - 1.62), $z) | Out-Null
    Ctl wait 6 | Out-Null
    Evidence-Shot "look-$label"
}
# Both from the side with the vanilla one in front, then each alone. Lying bodies (-low): also from just above the
# ground and the leg side. Marks: left, right, front, rear and straight above, so none on a far side is missed.
function Look([string] $label, [switch] $low) {
    $d = $wide[$kindOf['t_mod']]; $h = 100 + $mid[$kindOf['t_mod']]
    View "$label-side" (-0.1 * $d) ($h + 0.12 * $d) (-$d) (-0.1 * $d) ($h - 0.3) 0
    if ($low) {
        View "$label-low" (-0.1 * $d) 100.35 (-$d) (-0.1 * $d) 100.8 0
        # A skeleton's legs point to the far side.
        View "$label-legs" (-0.1 * $d) ($h + 0.3 * $d) (0.85 * $d) (-0.1 * $d) 100.5 0
    }
    foreach ($t in 't_mod', 't_van') {
        $x, $z = $at[$t]; $h = 100 + $mid[$kindOf[$t]]; $d = $far[$kindOf[$t]]; $who = $t.Substring(2)
        $poses = @(@('left', ($x + 0.2 * $d), ($h + 0.2 * $d), ($z - 0.96 * $d)), @('right', ($x + 0.2 * $d), ($h + 0.2 * $d), ($z + 0.96 * $d)))
        if (-not $low) {
            $poses += , @('front', ($x + $d), ($h + 0.2 * $d), ($z + 0.01))
            $poses += , @('rear', ($x - $d), ($h + 0.2 * $d), ($z + 0.01))
            $poses += , @('top', ($x + 0.05), ($h + $d), ($z + 0.01))
        }
        foreach ($pose in $poses) {
            $view, $cx, $cy, $cz = $pose
            View "$label-$who-$view" $cx $cy $cz $x $h $z
        }
    }
}
# The debug commands act on the nearest mob, so the player stands right behind the one meant.
function At([string] $tag, [string] $command) {
    Cmd "execute at @e[tag=$tag,limit=1] run tp @s ~ ~ ~1.2" | Out-Null
    Ctl wait 5 | Out-Null
    try { Say $command | Out-Null } catch { Note "$tag $command failed: $_"; $failed.Add("$tag $command") }
}
function Pair([string] $mod, [string] $van, [string] $extra = 'NoAI:1b,') {
    Clear-Mobs
    $kindOf['t_mod'] = $mod; $kindOf['t_van'] = $van
    $d = $wide[$mod]
    $at['t_mod'] = @(0.0, 0.0); $at['t_van'] = @((-0.45 * $d), (-0.25 * $d))
    foreach ($t in 't_mod', 't_van') {
        $x, $z = $at[$t]
        Cmd ("summon {0} {1:0.00} 100 {2:0.00} {{Tags:[`"{3}`"],{4}PersistenceRequired:1b,Rotation:[-90f,0f]}}" -f $kindOf[$t], $x, $z, $t, $extra) | Out-Null
    }
    Ctl wait 20 | Out-Null
}
# Healthy, cut, burn, bleeding, bandage, downed, killed, rot 1500, rot 2500.
function Effects([string] $name, [string] $mod, [string] $van, [string] $modLeg, [string] $vanLeg) {
    try { Say "foundry health $mod" | Out-Null } catch { Note "health $mod : $_" }
    Pair $mod $van
    Look "$name-1-healthy"
    At 't_mod' 'foundry debug wound mob cut torso'; At 't_van' 'foundry debug wound mob cut torso'
    At 't_mod' 'foundry debug wound mob deep_cut head'; At 't_van' 'foundry debug wound mob deep_cut head'
    At 't_mod' 'foundry debug wound show'; At 't_van' 'foundry debug wound show'
    Look "$name-2-cut"
    Pair $mod $van
    At 't_mod' 'foundry debug wound mob burn torso'; At 't_van' 'foundry debug wound mob burn torso'
    At 't_mod' 'foundry debug wound show'; At 't_van' 'foundry debug wound show'
    Look "$name-3-burn"
    Pair $mod $van
    At 't_mod' "foundry debug wound mob bleed $modLeg"; At 't_van' "foundry debug wound mob bleed $vanLeg"
    At 't_mod' 'foundry debug wound show'; At 't_van' 'foundry debug wound show'
    Look "$name-4-bleed"
    # A bandage is drawn over an open wound only, so the torso gets one first.
    At 't_mod' 'foundry debug wound mob cut torso'; At 't_van' 'foundry debug wound mob cut torso'
    At 't_mod' 'foundry debug wound mob bandage torso'; At 't_van' 'foundry debug wound mob bandage torso'
    At 't_mod' "foundry debug wound mob bandage $modLeg"; At 't_van' "foundry debug wound mob bandage $vanLeg"
    At 't_mod' 'foundry debug wound show'; At 't_van' 'foundry debug wound show'
    Look "$name-5-bandage"
    At 't_mod' 'foundry animal down'; At 't_van' 'foundry animal down'
    Ctl wait 40 | Out-Null
    Look "$name-6-downed" -low
    foreach ($t in 't_mod', 't_van') { Cmd "damage @e[tag=$t,limit=1] 1000 minecraft:mob_attack" | Out-Null }
    Ctl wait 40 | Out-Null
    Look "$name-7-killed" -low
    At 't_mod' 'foundry animal rot 1500'; At 't_van' 'foundry animal rot 1500'
    Ctl wait 40 | Out-Null
    Look "$name-8-rot1500" -low
    At 't_mod' 'foundry animal rot 2500'; At 't_van' 'foundry animal rot 2500'
    Ctl wait 40 | Out-Null
    Look "$name-9-rot2500" -low
    At 't_mod' 'foundry animal rot 3000'; At 't_van' 'foundry animal rot 3000'
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty easy', 'effect give @s minecraft:resistance 600 4 true', 'gamemode spectator') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -12 100 -12 12 105 12 minecraft:air'
Cmd 'fill -12 99 -12 12 99 12 minecraft:grass_block' | Out-Null
Say 'foundry config animal_downed_seconds 300' | Out-Null
foreach ($rule in 'animal_death_down_percent 0', 'animal_low_health_down_percent 0', 'tame_revenge_percent 0') { Say "foundry config $rule" | Out-Null }
Ctl key f1 tap | Out-Null

if ($part -eq 1) {
    Run-Group 'elephant' 100 { Effects 'elephant' 'elephant:elephant' 'minecraft:cow' 'front_left_leg' 'front_left_leg' }
    Run-Group 'vulture' 100 { Effects 'vulture' 'vulture:vulture' 'minecraft:chicken' 'left_leg' 'left_leg' }
    Run-Group 'horse bones' 40 {
        Pair 'minecraft:horse' 'minecraft:cow'
        foreach ($t in 't_mod', 't_van') { Cmd "damage @e[tag=$t,limit=1] 1000 minecraft:mob_attack" | Out-Null }
        Ctl wait 40 | Out-Null
        At 't_mod' 'foundry animal rot 2500'; At 't_van' 'foundry animal rot 2500'
        Ctl wait 40 | Out-Null
        Look 'horse-rot2500' -low
    }
} elseif ($part -eq 2) {
    Run-Group 'scorpion' 100 { Effects 'scorpion' 'scorpions:scorpion' 'minecraft:spider' 'leg_1' 'leg_1' }

    # A walking limp: both are lured by the food held, the pictures are taken on the way.
    Run-Group 'limp' 60 {
        Cmd 'gamemode creative' | Out-Null
        Pair 'elephant:elephant' 'minecraft:cow' ''
        At 't_mod' 'foundry debug wound mob lame front_left_leg'; At 't_van' 'foundry debug wound mob lame front_left_leg'
        foreach ($pair in @(@('t_mod', 'sugar_cane', 'elephant'), @('t_van', 'wheat', 'cow'))) {
            $tag, $food, $name = $pair
            Cmd "tp @e[tag=$tag,limit=1] -4 100 2" | Out-Null
            Cmd "item replace entity @s weapon.mainhand with minecraft:$food" | Out-Null
            Cmd 'tp @s 4 100 2 90 15' | Out-Null
            $start = (Text "data get entity @e[tag=$tag,limit=1] Pos")
            Ctl wait 25 | Out-Null
            foreach ($i in 1..3) { Evidence-Shot "look-limp-$name-$i"; Ctl wait 4 | Out-Null }
            Note "limp $name moved: $start -> $(Text "data get entity @e[tag=$tag,limit=1] Pos")"
            Cmd "tp @e[tag=$tag,limit=1] -8 100 -8" | Out-Null
            Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
        }
    }

    Run-Group 'bite' 40 {
        Cmd 'gamemode spectator' | Out-Null
        Clear-Mobs
        Cmd 'tp @s 0.5 100 0.5 0 0' | Out-Null
        Say 'foundry found PictureTest' | Out-Null
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
        $who = $Matches[1]
        Say "foundry priority $who haul 0" | Out-Null
        Cmd "tp @e[type=foundry_settlements:colonist,name=$who,limit=1] 1.2 100 0" | Out-Null
        foreach ($biter in @(@('scorpions:scorpion', 'scorpion'), @('minecraft:spider', 'spider'))) {
            $kind, $name = $biter
            Try-Cmd 'kill @e[tag=t_mod]'
            Cmd "tp @e[type=foundry_settlements:colonist,name=$who,limit=1] 1.2 100 0" | Out-Null
            Cmd "summon $kind -0.8 100 0 {Tags:[`"t_mod`"],PersistenceRequired:1b,Rotation:[-90f,0f]}" | Out-Null
            View "bite-$name-0" 0 101.2 -2.5 0 100.4 0
            foreach ($i in 1..8) { Evidence-Shot "look-bite-$name-$i"; Ctl wait 3 | Out-Null }
        }
    }

    # A mob Foundry has no data for: blood when hit, a body, its own name.
    Run-Group 'no-data' 40 {
        Clear-Mobs
        Cmd 'kill @e[type=foundry_settlements:colonist]' | Out-Null
        Pair 'butterflies:butterfly' 'minecraft:chicken'
        View "butterfly-0-close" 0 101.2 -2 0 100.8 0
        Evidence-Shot 'look-butterfly-1-healthy'
        foreach ($t in 't_mod', 't_van') { Cmd "damage @e[tag=$t,limit=1] 0.5 minecraft:mob_attack" | Out-Null }
        Ctl wait 4 | Out-Null
        Evidence-Shot 'look-butterfly-2-hit'
        Note "butterfly data: $(Text 'data get entity @e[tag=t_mod,limit=1] Health')"
        foreach ($t in 't_mod', 't_van') { Cmd "damage @e[tag=$t,limit=1] 1000 minecraft:mob_attack" | Out-Null }
        Ctl wait 30 | Out-Null
        Evidence-Shot 'look-butterfly-3-body'
    }

    Run-Group 'reload' 60 {
        Pair 'elephant:elephant' 'minecraft:cow'
        At 't_mod' 'foundry debug wound mob cut torso'; At 't_van' 'foundry debug wound mob cut torso'
        Look 'reload-1-before'
        Ctl key f3 down | Out-Null; Ctl key t tap | Out-Null; Ctl key f3 up | Out-Null
        Ctl wait 300 | Out-Null
        Look 'reload-2-after'
    }
}
if ($part -eq 3) {
    # Tamed and bonded marks, and the Jade line (the HUD shows for this one).
    Run-Group 'signs' 40 {
        Say 'foundry found PictureTest2' | Out-Null
        Pair 'elephant:elephant' 'minecraft:cow'
        At 't_van' 'foundry animal tame'
        At 't_van' 'foundry animal bond'
        Look 'signs'
        Ctl key f1 tap | Out-Null
        foreach ($t in 't_mod', 't_van') {
            $x, $z = $at[$t]
            View "jade-$t-view" $x 101.6 ($z - 3) $x (100 + $mid[$kindOf[$t]]) $z
        }
        Ctl key f1 tap | Out-Null
    }

    Run-Group 'name' 20 {
        Clear-Mobs
        Cmd 'summon butterflies:butterfly 0 101 0 {Tags:["t_mod"],NoAI:1b,PersistenceRequired:1b}' | Out-Null
        Ctl wait 20 | Out-Null
        Ctl key f1 tap | Out-Null
        View 'butterfly-name' 0 101.3 -1.5 0 101.1 0
        Ctl key f1 tap | Out-Null
    }
}

foreach ($line in @(Select-String -LiteralPath "$($drv.home)\logs\latest.log" -Pattern 'no health data for')) { Note "LOG $($line.Line)" }
$bad = @(Select-String -LiteralPath "$($drv.home)\logs\latest.log" -Pattern 'wound layer was refused', 'renderer disabled', 'it is drawn without them')
foreach ($line in $bad) { Note "LOG $($line.Line)" }
if (-not (Test-Path -LiteralPath "$($drv.home)\logs\latest.log")) { $failed.Add('log') }
Note ("MOBPICS part $part log lines: " + $(if ($bad.Count) { 'FAIL' } else { 'PASS' }))
Note "groups not completed: $($failed -join ', ')"
$ok = -not $bad.Count -and -not $failed.Count
