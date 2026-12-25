# Effects drawn on mod mobs (#157), each beside a vanilla mob with the same effect. Elephant, Vulture, Scorpions,
# Butterflies and Jade installed. $env:MOBPICS_PART = 1 (elephant and vulture) or 2 (scorpion, limp, bite, no-data mob,
# signs, reload). Every `look-*` picture must be looked at: a pass here only says the steps ran and the log is clean.

$evidence = Join-Path $PSScriptRoot '../evidence/mob-pictures-157'
New-Item -ItemType Directory -Force $evidence | Out-Null
$part = [int] $env:MOBPICS_PART
if ($part -notin 1, 2) { throw 'MOBPICS_PART must be 1 or 2' }
$failed = [Collections.Generic.List[string]]::new()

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
# Picture of the pair from one side, the HUD hidden, both within 5 blocks.
function Look([string] $label) { Go 0 100 -4.5 0 18; Ctl wait 10 | Out-Null; Evidence-Shot "look-$label" }
# The debug commands act on the nearest mob, so the player stands right behind the one meant.
function At([string] $tag, [string] $command) {
    Cmd "execute at @e[tag=$tag,limit=1] run tp @s ~ ~ ~1.2" | Out-Null
    Ctl wait 5 | Out-Null
    Say $command | Out-Null
}
function Pair([string] $mod, [string] $van, [string] $extra = 'NoAI:1b,') {
    Clear-Mobs
    Cmd "summon $mod -2 100 0 {Tags:[`"t_mod`"],${extra}PersistenceRequired:1b,Rotation:[-100f,0f]}" | Out-Null
    Cmd "summon $van 2 100 0 {Tags:[`"t_van`"],${extra}PersistenceRequired:1b,Rotation:[-100f,0f]}" | Out-Null
    Ctl wait 20 | Out-Null
}
# Healthy, cut, burn, bleeding, bandage, downed, killed, rot 1500, rot 2500.
function Effects([string] $name, [string] $mod, [string] $van, [string] $modLeg, [string] $vanLeg) {
    Pair $mod $van
    Look "$name-1-healthy"
    At 't_mod' 'foundry debug wound mob cut torso'; At 't_van' 'foundry debug wound mob cut torso'
    At 't_mod' 'foundry debug wound mob deep_cut head'; At 't_van' 'foundry debug wound mob deep_cut head'
    Look "$name-2-cut"
    Pair $mod $van
    At 't_mod' 'foundry debug wound mob burn torso'; At 't_van' 'foundry debug wound mob burn torso'
    Look "$name-3-burn"
    Pair $mod $van
    At 't_mod' "foundry debug wound mob bleed $modLeg"; At 't_van' "foundry debug wound mob bleed $vanLeg"
    At 't_mod' 'foundry debug wound show'; At 't_van' 'foundry debug wound show'
    Look "$name-4-bleed"
    At 't_mod' 'foundry debug wound mob bandage torso'; At 't_van' 'foundry debug wound mob bandage torso'
    At 't_mod' "foundry debug wound mob bandage $modLeg"; At 't_van' "foundry debug wound mob bandage $vanLeg"
    Look "$name-5-bandage"
    At 't_mod' 'foundry animal down'; At 't_van' 'foundry animal down'
    Ctl wait 40 | Out-Null
    Look "$name-6-downed"
    foreach ($t in 't_mod', 't_van') { Cmd "damage @e[tag=$t,limit=1] 1000 minecraft:mob_attack" | Out-Null }
    Ctl wait 40 | Out-Null
    Look "$name-7-killed"
    At 't_mod' 'foundry animal rot 1500'; At 't_van' 'foundry animal rot 1500'
    Ctl wait 40 | Out-Null
    Look "$name-8-rot1500"
    At 't_mod' 'foundry animal rot 2500'; At 't_van' 'foundry animal rot 2500'
    Ctl wait 40 | Out-Null
    Look "$name-9-rot2500"
    At 't_mod' 'foundry animal rot 3000'; At 't_van' 'foundry animal rot 3000'
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty easy', 'effect give @s minecraft:resistance 600 4', 'gamemode creative') { Try-Cmd $c }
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
} else {
    Run-Group 'scorpion' 100 { Effects 'scorpion' 'scorpions:scorpion' 'minecraft:cow' 'leg_1' 'front_left_leg' }

    # A walking limp: both are lured by the food held, the pictures are taken on the way.
    Run-Group 'limp' 60 {
        Pair 'elephant:elephant' 'minecraft:cow' ''
        At 't_mod' 'foundry debug wound mob lame front_left_leg'; At 't_van' 'foundry debug wound mob lame front_left_leg'
        foreach ($pair in @(@('t_mod', 'sugar_cane', 'elephant'), @('t_van', 'wheat', 'cow'))) {
            $tag, $food, $name = $pair
            Cmd "tp @e[tag=$tag,limit=1] -4 100 2" | Out-Null
            Cmd "item replace entity @s weapon.mainhand with minecraft:$food" | Out-Null
            Go 4 100 2 90 15
            $start = (Text "data get entity @e[tag=$tag,limit=1] Pos")
            Ctl wait 25 | Out-Null
            foreach ($i in 1..3) { Evidence-Shot "look-limp-$name-$i"; Ctl wait 4 | Out-Null }
            Note "limp $name moved: $start -> $(Text "data get entity @e[tag=$tag,limit=1] Pos")"
            Cmd "tp @e[tag=$tag,limit=1] -8 100 -8" | Out-Null
            Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
        }
    }

    Run-Group 'bite' 40 {
        Clear-Mobs
        Go 0.5 100 0.5 0 0
        Say 'foundry found PictureTest' | Out-Null
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
        $who = $Matches[1]
        Say "foundry priority $who haul 0" | Out-Null
        Cmd "tp @e[type=foundry_settlements:colonist,name=$who,limit=1] 1.2 100 0" | Out-Null
        Cmd 'summon scorpions:scorpion -0.8 100 0 {Tags:["t_mod"],PersistenceRequired:1b,Rotation:[-90f,0f]}' | Out-Null
        Go 0 100 -3.5 0 20
        foreach ($i in 1..8) { Evidence-Shot "look-bite-$i"; Ctl wait 3 | Out-Null }
    }

    # A mob Foundry has no data for: blood when hit, a body, its own name.
    Run-Group 'no-data' 40 {
        Clear-Mobs
        Cmd 'kill @e[type=foundry_settlements:colonist]' | Out-Null
        Pair 'butterflies:butterfly' 'minecraft:chicken'
        Go -2 100 -1.8 0 15
        Evidence-Shot 'look-butterfly-1-healthy'
        foreach ($t in 't_mod', 't_van') { Cmd "damage @e[tag=$t,limit=1] 0.5 minecraft:mob_attack" | Out-Null }
        Ctl wait 4 | Out-Null
        Evidence-Shot 'look-butterfly-2-hit'
        Note "butterfly data: $(Text 'data get entity @e[tag=t_mod,limit=1] Health')"
        foreach ($t in 't_mod', 't_van') { Cmd "damage @e[tag=$t,limit=1] 1000 minecraft:mob_attack" | Out-Null }
        Ctl wait 30 | Out-Null
        Evidence-Shot 'look-butterfly-3-body'
        Ctl key f1 tap | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot 'look-butterfly-4-name'
        Ctl key f1 tap | Out-Null
    }

    # Tamed and bonded marks, and the Jade line (the HUD shows for this one).
    Run-Group 'signs' 40 {
        Say 'foundry found PictureTest2' | Out-Null
        Pair 'elephant:elephant' 'minecraft:cow'
        At 't_van' 'foundry animal tame'
        At 't_van' 'foundry animal bond'
        Look 'signs-cow'
        Ctl key f1 tap | Out-Null
        foreach ($t in 't_mod', 't_van') {
            Go $(if ($t -eq 't_mod') { -2 } else { 2 }) 100 -3 0 15
            Ctl wait 10 | Out-Null
            Evidence-Shot "look-jade-$t"
        }
        Ctl key f1 tap | Out-Null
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

$bad = @(Select-String -LiteralPath "$($drv.home)\logs\latest.log" -Pattern 'wound layer was refused', 'renderer disabled', 'it is drawn without them')
foreach ($line in $bad) { Note "LOG $($line.Line)" }
if (-not (Test-Path -LiteralPath "$($drv.home)\logs\latest.log")) { $failed.Add('log') }
Note ("MOBPICS part $part log lines: " + $(if ($bad.Count) { 'FAIL' } else { 'PASS' }))
Note "groups not completed: $($failed -join ', ')"
$ok = -not $bad.Count -and -not $failed.Count
