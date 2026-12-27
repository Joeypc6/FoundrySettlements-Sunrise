# Effects drawn on mod mobs (#157), each beside a vanilla mob with the same effect. Elephant, Vulture, Scorpions,
# Butterflies installed. $env:MOBPICS_PART = 1 (elephant and vulture, standing and moving), 2 (scorpion, limp, bite, butterfly body)
# 4 (the bite alone) or 3 (tamed and bonded marks and the Jade line; only this part wants Jade, whose box would cover the others). Every `look-*` picture must be looked at: a pass here only says the steps ran and the log is clean.

$evidence = Join-Path $PSScriptRoot '../evidence/mob-pictures-157'
New-Item -ItemType Directory -Force $evidence | Out-Null
$part = [int] $env:MOBPICS_PART
if ($part -notin 1, 2, 3, 4) { throw 'MOBPICS_PART must be 1, 2, 3 or 4' }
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
$far = @{ 'elephant:elephant' = 5.0; 'minecraft:cow' = 3.0; 'vulture:vulture' = 3.0; 'minecraft:chicken' = 2.0; 'scorpions:scorpion' = 0.7; 'butterflies:butterfly' = 2.0; 'minecraft:horse' = 3.5; 'minecraft:spider' = 2.0 }
$wide = @{ 'elephant:elephant' = 9.0; 'vulture:vulture' = 5.5; 'scorpions:scorpion' = 2.2; 'butterflies:butterfly' = 3.0; 'minecraft:horse' = 5.0 }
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
# The debug commands act on the nearest mob, so the player stands in the one meant.
function At([string] $tag, [string] $command) {
    Cmd "execute at @e[tag=$tag,limit=1] run tp @s ~ ~ ~0.05" | Out-Null
    Ctl wait 5 | Out-Null
    try { Say $command | Out-Null } catch { Note "$tag $command failed: $_"; $failed.Add("$tag $command") }
}
function Pair([string] $mod, [string] $van, [string] $extra = 'NoAI:1b,') {
    Clear-Mobs
    $kindOf['t_mod'] = $mod; $kindOf['t_van'] = $van
    $d = $wide[$mod]
    $at['t_mod'] = @(0.0, 0.0); $at['t_van'] = @((-0.45 * $d), (-0.25 * $d))
    # A spider is many times a scorpion's size: behind it, not between it and the camera.
    if ($mod -eq 'scorpions:scorpion') { $at['t_van'] = @(-2.4, 1.6) }
    foreach ($t in 't_mod', 't_van') {
        $x, $z = $at[$t]
        Cmd ("summon {0} {1:0.00} 100 {2:0.00} {{Tags:[`"{3}`"],{4}PersistenceRequired:1b,Rotation:[-90f,0f]}}" -f $kindOf[$t], $x, $z, $t, $extra) | Out-Null
    }
    Ctl wait 20 | Out-Null
}
# One wound on both of the pair, then what each was given.
function Give([string] $modArgs, [string] $vanArgs) {
    At 't_mod' "foundry debug wound mob $modArgs"; At 't_van' "foundry debug wound mob $vanArgs"
}
function Wounds { At 't_mod' 'foundry debug wound show'; At 't_van' 'foundry debug wound show' }
# Standing marks: healthy, cut, burn, frostbite, bleeding, then a bandage over an open cut.
function Marks([string] $name, [string] $mod, [string] $van, [string] $leg) {
    try { Say "foundry health $mod" | Out-Null } catch { Note "health $mod : $_" }
    Pair $mod $van
    Look "$name-1-healthy"
    Give 'cut torso' 'cut torso'; Give 'deep_cut head' 'deep_cut head'; Wounds
    Look "$name-2-cut"
    Pair $mod $van
    Give 'deep_burn torso' 'deep_burn torso'; Wounds
    Look "$name-3-burn"
    Pair $mod $van
    Give 'deep_frost torso' 'deep_frost torso'; Give "frost $leg" "frost $leg"; Wounds
    Look "$name-4-frost"
    Pair $mod $van
    Give "bleed $leg" "bleed $leg"; Wounds
    Look "$name-5-bleed"
    Give 'cut torso' 'cut torso'; Give 'bandage torso' 'bandage torso'; Give "bandage $leg" "bandage $leg"; Wounds
    Look "$name-6-bandage"
}
# Left to itself a colonist is not caught in the time a run has, so each blow is dealt `by` the standing mob;
# the wound it leaves and whether the mob lunges are read, not assumed. Night vision keeps the pictures light.
$bite = {
    Cmd 'gamemode spectator' | Out-Null
    Clear-Mobs
    Try-Cmd 'effect give @s minecraft:night_vision 600 0 true'
    Cmd 'tp @s 0.5 100 0.5 0 0' | Out-Null
    Say 'foundry found PictureTest' | Out-Null
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $who = $Matches[1]
    $them = "@e[type=foundry_settlements:colonist,name=$who,limit=1]"
    Say "foundry priority $who haul 0" | Out-Null
    foreach ($biter in @(@('scorpions:scorpion', 'scorpion'), @('minecraft:spider', 'spider'))) {
        $kind, $name = $biter
        Try-Cmd 'kill @e[tag=t_mod]'
        Say "foundry body heal $who" | Out-Null
        Cmd "tp $them 1.2 100 0" | Out-Null
        Cmd "summon $kind -0.8 100 0 {Tags:[`"t_mod`"],NoAI:1b,PersistenceRequired:1b,Rotation:[-90f,0f]}" | Out-Null
        Cmd 'effect give @e[tag=t_mod] minecraft:resistance 60 4 true' | Out-Null
        Ctl wait 20 | Out-Null
        Cmd "tp $them 1.2 100 0" | Out-Null
        View "bite-$name-0" -0.4 101.0 -2.5 -0.4 100.3 0
        Cmd "damage $them 4 minecraft:mob_attack by @e[tag=t_mod,limit=1]" | Out-Null
        foreach ($i in 1..6) { Evidence-Shot "look-bite-$name-$i" }
        Ctl wait 40 | Out-Null
        Note "bite $name, $who after: $(Say "foundry body list $who")"
    }
    Try-Cmd 'kill @e[tag=t_mod]'
}
# Downed, killed, rot 1500, rot 2500; a bleeding leg first.
function Lying([string] $name, [string] $mod, [string] $van, [string] $leg) {
    try { Say "foundry health $mod" | Out-Null } catch { Note "health $mod : $_" }
    Pair $mod $van
    Look "$name-1-healthy"
    Give "bleed $leg" "bleed $leg"; Wounds
    Look "$name-2-bleed"
    At 't_mod' 'foundry animal down'; At 't_van' 'foundry animal down'
    Ctl wait 40 | Out-Null
    Look "$name-3-downed" -low
    foreach ($t in 't_mod', 't_van') { Cmd "damage @e[tag=$t,limit=1] 1000 minecraft:mob_attack" | Out-Null }
    Ctl wait 40 | Out-Null
    Look "$name-4-killed" -low
    foreach ($rot in 1500, 2500) {
        At 't_mod' "foundry animal rot $rot"; At 't_van' "foundry animal rot $rot"
        Ctl wait 40 | Out-Null
        Look "$name-5-rot$rot" -low
    }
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
    Run-Group 'elephant' 150 { Marks 'elephant' 'elephant:elephant' 'minecraft:cow' 'front_left_leg' }
    Run-Group 'vulture' 130 { Marks 'vulture' 'vulture:vulture' 'minecraft:chicken' 'left_leg' }

    # The elephant walks to held sugar cane and the cow to wheat, marked all over.
    Run-Group 'walking' 40 {
        Cmd 'gamemode creative' | Out-Null
        Pair 'elephant:elephant' 'minecraft:cow'
        Give 'cut torso' 'cut torso'; Give 'deep_cut head' 'deep_cut head'; Give 'bandage front_left_leg' 'bandage front_left_leg'; Wounds
        foreach ($walker in @(@('t_mod', 'sugar_cane', 'elephant'), @('t_van', 'wheat', 'cow'))) {
            $tag, $food, $name = $walker
            Cmd "tp @e[tag=$tag,limit=1] -5 100 2" | Out-Null
            Cmd "item replace entity @s weapon.mainhand with minecraft:$food" | Out-Null
            Cmd 'tp @s 2 100 2 90 15' | Out-Null
            $start = Text "data get entity @e[tag=$tag,limit=1] Pos"
            Cmd "data merge entity @e[tag=$tag,limit=1] {NoAI:0b}" | Out-Null
            Ctl wait 15 | Out-Null
            foreach ($i in 1..3) { Evidence-Shot "look-walk-$name-front-$i"; Ctl wait 5 | Out-Null }
            Note "walk $name moved: $start -> $(Text "data get entity @e[tag=$tag,limit=1] Pos")"
            Cmd "tp @e[tag=$tag,limit=1] -8 100 -8" | Out-Null
            Cmd "data merge entity @e[tag=$tag,limit=1] {NoAI:1b}" | Out-Null
            Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
        }
    }

    # Both birds flap on their way down, seen from the side.
    Run-Group 'flapping' 30 {
        Cmd 'gamemode spectator' | Out-Null
        foreach ($bird in @(@('t_mod', 'vulture:vulture', 'vulture'), @('t_van', 'minecraft:chicken', 'chicken'))) {
            $tag, $kind, $name = $bird
            Pair 'vulture:vulture' 'minecraft:chicken'
            Give 'cut torso' 'cut torso'; Give 'deep_cut head' 'deep_cut head'; Give 'bleed left_leg' 'bleed left_leg'; Wounds
            Cmd 'tp @s 0 104 -3 0 10' | Out-Null
            Cmd "tp @e[tag=$tag,limit=1] 0 108 0" | Out-Null
            Cmd "data merge entity @e[tag=$tag,limit=1] {NoAI:0b}" | Out-Null
            foreach ($i in 1..4) { Evidence-Shot "look-flap-$name-$i"; Note "flap $name $i at $(Text "data get entity @e[tag=$tag,limit=1] Pos")"; Cmd "execute at @e[tag=$tag,limit=1] run tp @s ~ ~-0.8 ~-2.5 0 5" | Out-Null }
        }
    }
} elseif ($part -eq 2) {
    Run-Group 'scorpion' 100 { Lying 'scorpion' 'scorpions:scorpion' 'minecraft:spider' 'leg_1' }

    # A walking limp: each is pushed along the same way healthy and then lame, filmed from the left side.
    Run-Group 'limp' 80 {
        foreach ($walker in @(@('t_mod', 'elephant', -2.5, 100.2, -6.0), @('t_van', 'cow', -3.5, 99.6, -3.5))) {
            $tag, $name, $cx, $cy, $cz = $walker
            foreach ($state in 'healthy', 'lame') {
                Pair 'elephant:elephant' 'minecraft:cow'
                Cmd "tp @e[tag=$(if ($tag -eq 't_mod') { 't_van' } else { 't_mod' }),limit=1] -8 100 -8" | Out-Null
                if ($state -eq 'lame') { At $tag 'foundry debug wound mob lame front_left_leg' }
                Cmd "tp @e[tag=$tag,limit=1] -6 100 0 -90 0" | Out-Null
                Cmd "tp @s $cx $cy $cz 0 3" | Out-Null
                Cmd "data merge entity @e[tag=$tag,limit=1] {NoAI:0b}" | Out-Null
                foreach ($i in 1..9) {
                    try { Cmd "data merge entity @e[tag=$tag,limit=1] {Motion:[0.3d,0.0d,0.0d]}" | Out-Null } catch { if ("$_" -notmatch 'Nothing changed') { throw } }
                    Ctl wait 2 | Out-Null
                    if ($i -ge 4) { Evidence-Shot "look-limp-$name-$state-$i" }
                }
                Note "limp $name $state ended at $(Text "data get entity @e[tag=$tag,limit=1] Pos")"
            }
        }
    }

    Run-Group 'bite' 40 $bite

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
        Note "butterfly after death: $(try { Text 'data get entity @e[tag=t_mod,limit=1] Pos' } catch { "$_" })"
        View 'butterfly-3-body' 0 100.9 -1.1 0 100.1 0
        View 'butterfly-4-body-top' 0 101.4 0.05 0 100 0
    }
}
if ($part -eq 4) { Run-Group 'bite' 40 $bite }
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
