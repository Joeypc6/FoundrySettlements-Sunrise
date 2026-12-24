# Animals (#362 rows 116-127, 134, 135; hunger #42; the replay of the #830 egg and shorn-sheep fixes; the animal window
# items left from #364; miners and nests from #395), dot-sourced by the maintainer's game driver in -Mode scenario.
# Fresh world, op player, window of at least 854x480. At most 10 minutes. Screenshots named `look-*` must be looked at.

$evidence = Join-Path $PSScriptRoot '../evidence/animals-362'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$chest = '-6 100 -6'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Close-Screen { Ctl close | Out-Null; Ctl wait 10 | Out-Null }
function Read-Data([string] $what) { try { (Cmd "data get $what").chat -join ' ' } catch { "$_" } }
function Tagged([string] $tag, [string] $path) { Read-Data "entity @e[tag=$tag,limit=1] $path" }
function Exists([string] $selector) { try { (Cmd "execute if entity $selector").chat -join ' ' -match 'passed' } catch { $false } }
function Is-Block([string] $pos, [string] $block) { try { (Cmd "execute if block $pos $block").chat -join ' ' -match 'passed' } catch { $false } }
function Chest-Count([string] $item) {
    $total = 0
    foreach ($entry in [regex]::Matches((Read-Data "block $chest"), "\{[^{}]*`"minecraft:$item`"[^{}]*\}")) {
        if ($entry.Value -match 'count: (\d+)') { $total += [int] $Matches[1] }
    }
    $total
}
function Beside([double] $x, [double] $z) { Cmd "tp @s $x 100 $($z - 2) 0 30" | Out-Null; Ctl wait 10 | Out-Null }
function Animal([string] $command) { $answer = Say "foundry animal $command"; Note "animal ${command}: $answer"; $answer }
function Press([string] $button) { $answer = Say "foundry debug press $button"; Note "press ${button}: $answer"; $answer -match 'Pressed' }
function Summon([string] $kind, [double] $x, [double] $z, [string] $tag, [string] $extra = '') {
    Cmd "summon minecraft:$kind $x 100 $z {Tags:[`"$tag`"]$extra}" | Out-Null
    Ctl wait 5 | Out-Null
}
function Use-On([string] $type, [switch] $Sneak) {
    $near = @((Ctl entities 6 "minecraft:$type" | ConvertFrom-Json).entities | Sort-Object distance)
    if (-not $near.Count) { Note "no $type near"; return }
    Ctl look-at entity $near[0].id | Out-Null
    if ($Sneak) { Ctl key shift down | Out-Null; Ctl wait 5 | Out-Null }
    Ctl interact-entity $near[0].id | Out-Null
    Ctl wait 10 | Out-Null
    if ($Sneak) { Ctl key shift up | Out-Null }
}
function Hold([string] $item) { if ($item) { Cmd "item replace entity @s weapon.mainhand with minecraft:$item 16" | Out-Null } else { Try-Cmd 'clear @s' } }
function Wait-Until([int] $polls, [scriptblock] $done) {
    foreach ($poll in 1..$polls) { if (& $done) { return $true }; Ctl wait 20 | Out-Null }
    $false
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty easy', 'effect give @s minecraft:resistance 600 4 true', 'effect give @s minecraft:regeneration 600 4 true', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
foreach ($y in 100, 104) { Try-Cmd "fill -30 $y -30 30 $($y + 3) 30 minecraft:air" }
Try-Cmd 'fill -30 99 -30 30 99 30 minecraft:stone'
Try-Cmd 'kill @e[type=minecraft:item]'

# The pasture, fenced, with a sheep and a chicken in it.
foreach ($wall in '-17 100 -5 -9 100 -5', '-17 100 3 -9 100 3', '-17 100 -4 -17 100 2', '-9 100 -4 -9 100 2') { Cmd "fill $wall minecraft:oak_fence" | Out-Null }
Cmd 'setblock -9 100 -1 minecraft:oak_fence_gate[facing=east]' | Out-Null
Cmd 'fill -16 99 -4 -10 99 2 minecraft:grass_block' | Out-Null
Cmd "setblock $chest minecraft:chest" | Out-Null
$stock = 'shears', 'bucket 4', 'wheat 64', 'bread 32', 'stone_pickaxe', 'iron_axe'
for ($slot = 0; $slot -lt $stock.Count; $slot++) { Cmd "item replace block $chest container.$slot with minecraft:$($stock[$slot])" | Out-Null }
Cmd 'setblock -4 100 8 foundry_settlements:butcher_table' | Out-Null

Go 0.5 100 0.5 0 0
Say 'foundry found AnimalTest' | Out-Null
Say 'foundry learn outpost' | Out-Null
$names = @()
foreach ($i in 1..3) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $names += $Matches[1]
}
foreach ($n in $names) { Say "foundry priority $n haul 0" | Out-Null }
Say "foundry priority $($names[0]) ranch 1" | Out-Null
Say "foundry priority $($names[1]) cook 1" | Out-Null
Say "foundry priority $($names[2]) mine 1" | Out-Null
Say "foundry skill set $($names[0]) ranch 20" | Out-Null
Say "foundry zone stockpile $chest $chest" | Out-Null
Say 'foundry zone pasture -16 100 -4 -10 100 2' | Out-Null
foreach ($rule in 'player_tame_skill 20', 'tame_revenge_percent 0', 'animal_downed_seconds 15', 'animal_death_down_percent 0', 'animal_low_health_down_percent 0') { Say "foundry config $rule" | Out-Null }

# Row 116: what the data says about a cow.
Summon 'cow' 20 0 't_down' ',NoAI:1b'
Beside 20 0
$checks['116 a cow is tameable by data'] = (Animal 'info') -match 'tameable true'

# Row 117: knocked down, lies, wakes.
Animal 'down' | Out-Null
Ctl wait 20 | Out-Null
$checks['117 knocked-out animal is downed'] = (Tagged 't_down' 'Tags') -match 'foundry\.downed'
Evidence-Shot 'look-117-downed'
$checks['117 it wakes by itself'] = Wait-Until 30 { -not ((Tagged 't_down' 'Tags') -match 'foundry\.downed') }

# Rows 118 and 119: the body stays, the cook butchers it into the stockpile.
Summon 'cow' -2 12 't_corpse' ',NoAI:1b'
Try-Cmd 'damage @e[tag=t_corpse,limit=1] 100 minecraft:mob_attack'
Ctl wait 40 | Out-Null
$checks['118 a killed animal stays as a body'] = Exists '@e[tag=t_corpse]'
Beside -2 12
Evidence-Shot 'look-118-corpse'
$checks['119 the cook butchers it at the table'] = Wait-Until 60 { (Chest-Count 'beef') -gt 0 }

# Row 120 and the #364 window by right-click: tame by hand, open, give to the colony.
Summon 'cow' 20 -10 't_hand' ',NoAI:1b'
Beside 20 -10
Hold 'wheat'
Use-On 'cow' -Sneak
$checks['120 sneak with food tames a cow'] = (Tagged 't_hand' 'Tags') -match 'foundry\.tamed'
Hold ''
Use-On 'cow'
foreach ($scale in 2, 3) {
    Ctl options-set guiScale $scale | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot "look-364-animal-window-scale$scale"
}
Ctl options-set guiScale 2 | Out-Null
$checks['364 right-click opens the window and Give to colony works'] = Press 'GiveToColony'
Close-Screen
$checks['364 the given cow is in the herd'] = (Say 'foundry animals') -match '\(minecraft:cow\)|\(cow\)'

# The window by command stick, on a wolf that keeps its strength after the hand-over.
Summon 'wolf' 20 10 't_wolf' ',NoAI:1b'
Beside 20 10
Animal 'tame' | Out-Null
Hold 'stick'
Use-On 'wolf'
Evidence-Shot 'look-364-stick-window'
$checks['364 the stick opens the window'] = Press 'GiveToColony'
Close-Screen
Ctl wait 20 | Out-Null
$health = Tagged 't_wolf' 'Health'
Note $health
$checks['364 a given wolf keeps its health'] = $health -match '\b(3\d|40)(\.\d+)?f?\b'
Hold 'bone'
Use-On 'wolf'
$checks['364 a bone does not re-tame a colony wolf'] = (Say 'foundry animals') -match 'wolf\) \[tamed'
Hold ''

# Give and release on a cat.
Summon 'cat' 20 20 't_cat' ',NoAI:1b'
Beside 20 20
Animal 'tame' | Out-Null
Hold 'stick'
Use-On 'cat'
Press 'Release' | Out-Null
$checks['364 release after the second press'] = Press 'Release'
Ctl wait 20 | Out-Null
$checks['364 the released cat is wild again'] = -not ((Tagged 't_cat' 'Tags') -match 'foundry\.tamed')
Close-Screen
Hold ''

# A donkey pack: a stack goes on and comes off.
Summon 'donkey' 14 20 't_donkey' ',NoAI:1b,Tame:1b,ChestedHorse:1b'
Beside 14 20
Animal 'tame' | Out-Null
Hold ''
Cmd 'give @s minecraft:bread 16' | Out-Null
Hold 'stick'
Use-On 'donkey'
$loaded = Press 'PackLoad'
Ctl wait 20 | Out-Null
Evidence-Shot 'look-364-donkey-pack'
$checks['364 a stack is loaded onto the donkey'] = $loaded -and ((Tagged 't_donkey' 'Items') -match 'minecraft:')
$unloaded = Press 'PackUnload'
Ctl wait 20 | Out-Null
$checks['364 and unloaded again'] = $unloaded -and -not ((Tagged 't_donkey' 'Items') -match 'minecraft:')
Close-Screen
Hold ''

# Row 121: the handler tames a marked animal.
Summon 'cow' 8 10 't_mark' ',NoAI:1b'
Beside 8 10
Animal 'mark tame' | Out-Null
$checks['121 the handler tames a marked cow'] = Wait-Until 60 { (Tagged 't_mark' 'Tags') -match 'foundry\.tamed' }

# Row 122 and the replay of #830: the handler alone collects the egg; the shorn sheep gets no new shear job.
Summon 'sheep' -14 -2 't_sheep'
Summon 'chicken' -12 0 't_chick'
$checks['122 the handler shears the sheep'] = Wait-Until 60 { (Tagged 't_sheep' 'Sheared') -match '1b' }
Ctl wait 200 | Out-Null
$roster = Say 'foundry roster'
Note $roster
$checks['362 no new shear job for the bare sheep'] = -not ($roster -match 'Passed|Shear')
Try-Cmd 'data merge entity @e[tag=t_chick,limit=1] {EggLayTime:20}'
$checks['362 the handler collects the egg with hauling off'] = Wait-Until 60 { (Chest-Count 'egg') -gt 0 }

# Row 123: a colony animal outside the pen is brought in.
Summon 'cow' -5 -2 't_pen'
Beside -5 -2
Animal 'tame' | Out-Null
Hold ''
Use-On 'cow'
Press 'GiveToColony' | Out-Null
Close-Screen
$checks['123 the colony cow is roped into the pasture'] = Wait-Until 60 { Exists '@e[tag=t_pen,x=-16,y=99,z=-4,dx=6,dy=2,dz=6]' }
Say 'foundry menu pens' | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-123-pens-page'
Close-Screen

# Row 124 and the slaughter mark from the window: the Herd page opens the given cow's own window.
Say 'foundry menu herd' | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-42-herd-page'
$checks['364 the Herd row opens the animal window'] = Press 'Open 4'
$checks['124 slaughter from the window'] = Press 'Slaughter'
Close-Screen
$herd = Say 'foundry animals'
Note $herd
if ($herd -notmatch 'mark:slaughter') {
    Say 'foundry menu herd' | Out-Null
    Ctl wait 20 | Out-Null
    Press 'Open 4' | Out-Null
    Press 'Slaughter' | Out-Null
    Close-Screen
    $herd = Say 'foundry animals'
}
$count = ([regex]::Matches($herd, '\[tamed')).Count
$checks['124 the herd lists the mark'] = $herd -match 'mark:slaughter'
$checks['124 the marked animal is killed by a colonist'] = Wait-Until 60 {
    $now = Say 'foundry animals'
    (([regex]::Matches($now, '\[tamed')).Count -lt $count) -or -not ($now -match 'mark:slaughter')
}

# Row 125: a knocked-out colony animal is carried to an animal bed.
Cmd 'setblock 6 100 -8 foundry_settlements:animal_bed' | Out-Null
Summon 'pig' 10 -8 't_rescue' ',NoAI:1b'
Beside 10 -8
Animal 'tame' | Out-Null
Hold 'stick'
Use-On 'pig'
Press 'GiveToColony' | Out-Null
Close-Screen
Hold ''
Say 'foundry config animal_downed_seconds 120' | Out-Null
Beside 10 -8
Animal 'down' | Out-Null
$checks['125 the downed animal is carried to the bed'] = Wait-Until 45 { Exists '@e[tag=t_rescue,x=5,y=99,z=-9,dx=2,dy=2,dz=2]' }
Evidence-Shot 'look-125-on-bed'

# Rows 126 and 127: training and bonding, by the test commands, seen in the window.
Beside 8 10
$checks['126 an animal can be trained'] = (Animal 'train obedience') -match 'Done'
$checks['127 an animal can bond'] = (Animal 'bond') -match 'Done'
Hold ''
Use-On 'cow'
Evidence-Shot 'look-126-127-window'
Close-Screen

# Row 134: mob rules.
Say 'foundry config mob minecraft:zombie spawn natural off' | Out-Null
$rule = Say 'foundry config mob minecraft:zombie'
Note $rule
$checks['134 a spawn switch is saved'] = $rule -match 'natural=off'
Say 'foundry config mob minecraft:zombie behaviour harmless' | Out-Null
$checks['134 behaviour is set live'] = (Say 'foundry config mob minecraft:zombie') -match 'behaviour=harmless'
Say 'foundry config mob minecraft:zombie behaviour default' | Out-Null
Say 'foundry config mob minecraft:zombie spawn natural default' | Out-Null

# Row 135 and #42: a starving cow shows as such; the handler fills the trough from the stores and it grazes.
Say 'foundry config animal_hunger_percent 500' | Out-Null
Cmd 'setblock -15 100 1 foundry_settlements:feed_trough' | Out-Null
Cmd 'setblock -11 100 1 minecraft:short_grass' | Out-Null
$wheat = Chest-Count 'wheat'
Cmd 'tp @s @e[tag=t_pen,limit=1]' | Out-Null
Ctl wait 10 | Out-Null
Animal 'food 0' | Out-Null
Say 'foundry menu herd' | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-135-42-herd-page-starving'
Close-Screen
Say 'foundry menu pens' | Out-Null
Ctl wait 20 | Out-Null
Evidence-Shot 'look-42-pens-page-hungry'
Close-Screen
$checks['135 the handler fills the trough'] = Wait-Until 60 { (Chest-Count 'wheat') -lt $wheat }
$checks['135 an animal grazes the grass'] = Wait-Until 30 { -not (Is-Block '-11 100 1' 'minecraft:short_grass') }

# #395: a miner works a mine zone but leaves the nest in it.
Cmd 'fill 8 100 -20 11 100 -18 minecraft:stone' | Out-Null
Cmd 'setblock 10 100 -19 minecraft:infested_stone' | Out-Null
Say 'foundry zone mine 8 100 -20 11 100 -18' | Out-Null
$checks['395 the miner digs the mine'] = Wait-Until 60 { -not (Is-Block '8 100 -20' 'minecraft:stone') }
Ctl wait 200 | Out-Null
$checks['395 and leaves the nest'] = Is-Block '10 100 -19' 'minecraft:infested_stone'
Note (Say 'foundry roster')

Say 'foundry config animal_hunger_percent 100' | Out-Null
foreach ($k in $checks.Keys) { Note ("ANIMALS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
