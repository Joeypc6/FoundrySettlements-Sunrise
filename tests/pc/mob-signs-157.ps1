# #157: the signs on a mod mob beside a vanilla one: Jade lines (wild, downed, tamed, bonded, provoked, rotting), bond
# hearts and rot dust. Elephant, Vulture, Scorpions, Butterflies and Jade installed. One run within 10 minutes. Every
# `look-*` picture must be looked at: a pass here only says the steps ran.

$evidence = Join-Path $PSScriptRoot '../evidence/mob-signs-157'
New-Item -ItemType Directory -Force $evidence | Out-Null
$failed = [Collections.Generic.List[string]]::new()

function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Run-Group([string] $name, [int] $need, [scriptblock] $body) {
    if ((Seconds-Left) -lt $need) { Note "group $name not run, $([int] (Seconds-Left)) s left"; $failed.Add($name); return }
    try { & $body } catch { Note "group $name stopped: $_"; $failed.Add($name) }
}
# A killed animal stays as a body with its tags: it is moved off and untagged before the next one.
function Clear-Mobs {
    foreach ($t in 't_mod', 't_van') {
        Try-Cmd "kill @e[tag=$t]"
        Try-Cmd "tp @e[tag=$t] 40 100 40"
        Try-Cmd "tag @e[tag=$t] remove $t"
    }
    Ctl wait 25 | Out-Null
    Try-Cmd 'kill @e[type=minecraft:item]'
}
function Tamed([string] $tag) {
    try { (Text "execute if entity @e[tag=$tag,tag=foundry.tamed]") -match 'count: 1' } catch { if ("$_" -match 'Test failed') { return $false }; throw }
}
$mid = @{ 'elephant:elephant' = 1.5; 'minecraft:cow' = 0.8; 'scorpions:scorpion' = 0.15; 'minecraft:spider' = 0.4; 'minecraft:wolf' = 0.5; 'butterflies:butterfly' = 0.2 }
$back = @{ 'elephant:elephant' = 4.2; 'minecraft:cow' = 2.6; 'scorpions:scorpion' = 1.6; 'minecraft:spider' = 2.4; 'minecraft:wolf' = 2.2; 'butterflies:butterfly' = 1.2 }
# Far enough back to see what rises above the body (hearts, rot dust); Jade does not reach from there.
$farMid = @{ 'elephant:elephant' = 3.0; 'minecraft:cow' = 1.5; 'scorpions:scorpion' = 0.5; 'minecraft:spider' = 1.0 }
$farBack = @{ 'elephant:elephant' = 7.8; 'minecraft:cow' = 4.5; 'scorpions:scorpion' = 2.2; 'minecraft:spider' = 4.0 }
$kindOf = @{}
# The vanilla one stands far enough to the side that its box never covers the mod one.
function Summon-One([string] $tag, [string] $kind) {
    $kindOf[$tag] = $kind
    $x = if ($tag -eq 't_mod') { 0.0 } else { -9.0 }
    Cmd ("summon {0} {1:0.00} 100 0 {{Tags:[`"{2}`"],NoAI:1b,PersistenceRequired:1b,Rotation:[-90f,0f]}}" -f $kind, $x, $tag) | Out-Null
    Ctl wait 10 | Out-Null
}
function Pair([string] $mod, [string] $van) { Clear-Mobs; Summon-One 't_mod' $mod; Summon-One 't_van' $van }
# Stands in front of one and looks at it, eyes 1.62 above the floor, so Jade names what is under the crosshair.
function Face([string] $tag, [double] $h = -1, [switch] $far) {
    if ((Text "data get entity @e[tag=$tag,limit=1] Pos") -notmatch '\[(-?[\d.]+)d, -?[\d.]+d, (-?[\d.]+)d\]') { throw "No $tag" }
    $x = [double] $Matches[1]; $z = [double] $Matches[2]
    if ($h -lt 0) { $h = $mid[$kindOf[$tag]] }
    $d = $back[$kindOf[$tag]]
    if ($far) { $h = $farMid[$kindOf[$tag]]; $d = $farBack[$kindOf[$tag]] }
    Cmd ("tp @s {0:0.00} 100 {1:0.00} facing {2:0.00} {3:0.00} {4:0.00}" -f $x, ($z - $d), $x, (100 + $h - 1.62), $z) | Out-Null
    Ctl wait 8 | Out-Null
}
function View([string] $label, [string] $tag, [double] $h = -1, [switch] $far) {
    Face $tag $h -far:$far
    Evidence-Shot "look-$label"
}
# The debug commands act on the nearest mob, so the player stands in the one meant.
function At([string] $tag, [string] $command) {
    Cmd "execute at @e[tag=$tag,limit=1] run tp @s ~ ~ ~0.05" | Out-Null
    Ctl wait 5 | Out-Null
    try { Note "$tag $command -> $(Say $command)" } catch { Note "$tag $command failed: $_"; $failed.Add("$tag $command") }
}
function Both([string] $label) {
    foreach ($t in 't_mod', 't_van') { View "$label-$($kindOf[$t] -replace '.*:')" $t }
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty easy', 'effect give @s minecraft:resistance 600 4 true', 'gamemode creative') { Try-Cmd $c }
try { Ctl options-set chatOpacity 0 | Out-Null } catch { Note "setup: $_" }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -16 100 -12 8 106 12 minecraft:air'
Cmd 'fill -16 99 -12 8 99 12 minecraft:grass_block' | Out-Null
Say 'foundry found SignTest' | Out-Null
foreach ($rule in 'animal_downed_seconds 300', 'animal_death_down_percent 0', 'animal_low_health_down_percent 0', 'tame_revenge_percent 0') { Say "foundry config $rule" | Out-Null }
if ((Text 'data get entity @s UUID') -notmatch '\[I;\s*([-\d,\s]+)\]') { throw 'No player UUID' }
$me = "[I;$($Matches[1] -replace '\s')]"

Run-Group 'wild-and-downed' 90 {
    foreach ($pair in @(@('elephant:elephant', 'minecraft:cow'), @('scorpions:scorpion', 'minecraft:spider'))) {
        Pair $pair[0] $pair[1]
        Both 'wild'
        At 't_mod' 'foundry animal down'; At 't_van' 'foundry animal down'
        Ctl wait 40 | Out-Null
        foreach ($t in 't_mod', 't_van') { View "downed-$($kindOf[$t] -replace '.*:')" $t 0.3 }
    }
}

# Looking at an untouched wild animal shows its card and saves nothing for it.
function Has-Saved([string] $tag) {
    try { (Text "execute if data entity @e[tag=$tag,limit=1] `"sunrise:attachments`".foundry_settlements.animal") -match 'passed' } catch { if ("$_" -match 'Test failed') { return $false }; throw }
}
$noSave = 'a look at an untouched wild animal saves nothing for it'
Run-Group 'no-card' 60 {
    Pair 'minecraft:wolf' 'butterflies:butterfly'
    View 'wild-wolf' 't_mod'; View 'wild-butterfly' 't_van'
    $looked = -not (Has-Saved 't_mod') -and -not (Has-Saved 't_van')
    At 't_mod' 'foundry animal down'
    Ctl wait 20 | Out-Null
    $control = Has-Saved 't_mod'
    Note "saved after the looks: $(-not $looked), saved after down: $control"
    Note "SIGNS157 $noSave $(if ($looked -and $control) { 'PASS' } else { 'FAIL' })"
    if (-not ($looked -and $control)) { $failed.Add($noSave) }
    Clear-Mobs
    $kindOf['t_mod'] = 'minecraft:wolf'
    Cmd 'summon minecraft:wolf 0 100 0 {Tags:["t_mod"],NoAI:1b,PersistenceRequired:1b,Rotation:[-90f,0f],Owner:[I;1,2,3,4]}' | Out-Null
    Ctl wait 10 | Out-Null
    View 'pet-wolf-new' 't_mod'
    # The hunger pass saves data for a pet within 200 ticks; its card must stay without a wildness line then too.
    Ctl wait 220 | Out-Null
    Note "the pet has saved data: $(Has-Saved 't_mod')"
    View 'pet-wolf' 't_mod'
}

# Bond hearts live under a second, so the camera is in place (within the command's 8 blocks) before the bond.
function Bond([string] $tag) {
    Face $tag -far
    try { Note "$tag bond -> $(Say 'foundry animal bond')" } catch { Note "$tag bond failed: $_"; $failed.Add("$tag bond") }
    Ctl wait 2 | Out-Null
    Evidence-Shot "look-hearts-$($kindOf[$tag] -replace '.*:')"
}
Run-Group 'tamed-and-bonded' 100 {
    Pair 'elephant:elephant' 'minecraft:cow'
    # The elephant is tamed by its own mod (sugar cane thrown in the player's name) and adopted.
    foreach ($try in 1..40) {
        Cmd "execute at @e[tag=t_mod,limit=1] run summon minecraft:item ~ ~ ~ {Item:{id:`"minecraft:sugar_cane`",count:1},Thrower:$me}" | Out-Null
        Ctl wait 10 | Out-Null
        if (Tamed 't_mod') { break }
    }
    Note "elephant adopted: $(Wait-Until { Tamed 't_mod' } 300 20)"
}
Run-Group 'tamed-and-bonded-2' 80 {
    At 't_van' 'foundry animal tame'
    foreach ($t in 't_mod', 't_van') { Bond $t }
    Ctl wait 10 | Out-Null
    Both 'tamed'
    Pair 'scorpions:scorpion' 'minecraft:spider'
    foreach ($t in 't_mod', 't_van') { At $t 'foundry animal tame'; Bond $t }
    Ctl wait 10 | Out-Null
    Both 'tamed'
}

# The madness event takes one wild animal near the camp, so each kind stands there alone.
Run-Group 'provoked' 60 {
    foreach ($kind in 'elephant:elephant', 'minecraft:cow', 'scorpions:scorpion', 'minecraft:spider') {
        Clear-Mobs
        Summon-One 't_mod' $kind
        try { Note "insanity $kind -> $(Say 'foundry event insanity')" } catch { Note "insanity $kind failed: $_"; $failed.Add("insanity $kind") }
        Ctl wait 20 | Out-Null
        View "mad-$($kind -replace '.*:')" 't_mod'
    }
}

Run-Group 'rot' 90 {
    foreach ($pair in @(@('elephant:elephant', 'minecraft:cow'), @('scorpions:scorpion', 'minecraft:spider'))) {
        Pair $pair[0] $pair[1]
        At 't_mod' 'foundry animal down'; At 't_van' 'foundry animal down'
        Ctl wait 20 | Out-Null
        foreach ($t in 't_mod', 't_van') { Cmd "damage @e[tag=$t,limit=1] 1000 minecraft:mob_attack" | Out-Null }
        Ctl wait 20 | Out-Null
        At 't_mod' 'foundry animal rot 1500'; At 't_van' 'foundry animal rot 1500'
        Ctl wait 100 | Out-Null
        foreach ($i in 1..2) {
            foreach ($t in 't_mod', 't_van') { View "rot$i-$($kindOf[$t] -replace '.*:')" $t 0.5 -far:($i -eq 2) }
        }
    }
}

Note "groups not completed: $($failed -join ', ')"
$ok = -not $failed.Count
