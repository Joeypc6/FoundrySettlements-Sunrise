# Animals (#362 rows 116-127, 134, 135; hunger #42; the replay of the #830 egg and shorn-sheep fixes; the animal window
# items left from #364; miners and nests from #395; the reload, cooldown and mob-rule cases of the A1, T1 and M1
# recipes), dot-sourced by the maintainer's game driver in -Mode scenario. Fresh flat world, op player.
# Eight runs, one per part, each within 10 minutes: $env:ANIMALS_PART = 1 (by hand and the window, the default),
# 2 (colonist work), 3 (reload, taming rules, mob rules), 4 (refused taming, revenge, mooshroom shears),
# 5 (leading through a fence gate: 3x3 pen, llama, blocked gate, pack llama), 6 (a pen zoned on its ground blocks, two
# handlers at once), 7 (shear, trough, grazing and hunting in a pen zoned on its ground blocks), 8 (the A1 recipe's blows,
# species and hostile cases, and the neutral creeper). Screenshots named `look-*` must be looked at.
# The game is muted: taming, window, shearing and zombie sounds are not checked here.

$part = if ($env:ANIMALS_PART) { $env:ANIMALS_PART } else { '1' }
$evidence = Join-Path $PSScriptRoot '../evidence/animals-362'
New-Item -ItemType Directory -Force $evidence | Out-Null
$chest = '-6 100 -6'

$names = @{
    '1' = '116 a cow is tameable by data', '117 a knocked-out animal is downed', '117 it wakes by itself',
        '120 sneak with food tames a cow for the player', '364 the window gives the cow to the colony',
        '364 the Herd row opens that animal', '124 the window marks and unmarks slaughter', '364 the stick opens the window on a wolf',
        '364 a given wolf keeps its health', '364 bones do not re-tame a colony wolf', '364 one press does not release',
        '364 the second press releases the cat', '364 a stack is loaded onto the donkey', '364 and unloaded again',
        '126 an animal can be trained', '127 an animal can bond', '134 a spawn switch is saved', '134 behaviour is set live'
    '2' = '118 a killed animal stays as a body', '119 the cook butchers it into the stockpile', '123 the colony cow is brought into the pasture',
        '123 30 s later: inside, gate shut, lead off, no lead item', '123 the lead job is over',
        '121 the handler tames a marked cow', '122 the handler milks the colony cow', '122 the handler shears the sheep', '362 no new shear job while the sheep is bare',
        '362 the handler collects a fresh egg with hauling off', '125 the downed animal is carried to the bed', '124 a colonist kills the marked animal',
        '135 an animal grazes', '135 the handler fills the trough', '42 the starved animal eats again', '395 the miner digs the mine', '395 and leaves the nest'
    '3' = 'M1 the creeper default is neutral', 'M1 a player rule is refused', 'M1 natural zombies stop', 'M1 summon and egg still spawn',
        'T1 a hand-tamed cow', 'T1 a wolf tamed by bone is adopted', 'T1 a calf of tamed cows is born tame', 'T1 the cooldown refuses and keeps the food',
        'T1 lightning does not convert a tamed pig', 'T1 a tamed zombie does not burn', 'T1 a tamed zombie is not hurt by the sun', 'T1 tamed_undead_burn lets it burn',
        'T1 release drops the tame', 'A1 kill bypasses the knock-out', 'A1 an animal bed wakes twice as fast', 'M1 a neutral zombie does not attack',
        'M1 a hit provokes it', 'M1 the provocation expires', 'M1 a harmless zombie does not attack', 'A1 downed survives a reload',
        'A1 downed still lies after a reload', 'A2 a body still lies after a reload', 'T1 tamed survives a reload', 'M1 the rule survives a reload', 'M1 default restores vanilla'
    '4' = 'T1 a standing hostile mob is not tamed', 'T1 a failed taming turns the animal on the player', 'T1 a tamed mooshroom is not sheared into a cow'
    '5' = '123 3x3: three cows led in, gate shut, lead off', '123 3x3: a llama led in, gate shut, lead off',
        '123 a blocked gate: the gate shut, the lead off, "No Path" and no retry', '150 the pack llama is back in the pen, gate shut, lead off'
    '6' = '123 ground-zoned pen: the cow led in, gate shut, lead off', '123 ground-zoned pen: no second lead job and no "No Path" for 60 s',
        '123 two handlers: both cows in, gate shut, lead off'
    '7' = '123 ground pen: the handler shears the sheep', '123 ground pen: the sheep grazes inside and never outside',
        '123 ground pen: the handler fills the trough', '123 ground pen: the wild cow outside is hunted, the one inside is not'
    '8' = 'A1 a sword blow that would kill knocks a cow out', 'A1 a downed cow is not milked or bred', 'A1 it wakes with health and stands',
        'A1 a blow on a downed animal kills it', 'A1 at 0 percent a sword kills and a shovel knocks out', 'A1 young, sheep, mooshroom, horse and chicken lie low',
        'A1 a downed chicken lays no egg until it wakes', 'A1 a downed camel sits and stands again', 'A1 a downed spider does not attack',
        'A1 a downed zombie does not burn', 'A1 a wolf leaves a downed sheep alone', 'A1 a lethal fall knocks out in its own tick',
        'A1 a lethal fire knocks out in its own tick', 'M1 a neutral creeper stays quiet beside the player'
}
if (-not $names.ContainsKey($part)) { throw "ANIMALS_PART must be 1 to 8, not $part" }
$checks = [ordered]@{}
foreach ($n in $names[$part]) { $checks[$n] = $false }

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Close-Screen { Ctl close | Out-Null; Ctl wait 10 | Out-Null }
function Count-Of([string] $selector) {
    try { $answer = Text "execute if entity $selector" } catch { if ("$_" -match 'Test failed') { return 0 }; throw }
    if ($answer -notmatch 'count: (\d+)') { throw "No count in: $answer" }
    [int] $Matches[1]
}
# These three fail on a missing entity, so an absent animal never passes a "not tagged" check.
function Tagged([string] $tag, [string] $path) { Text "data get entity @e[tag=$tag,limit=1] $path" }
function Animal-Data([string] $tag) {
    # `data get` cuts the saved bytes off after 128.
    $answer = Say "foundry debug animal $tag"
    if ($answer -notmatch '\{.*\}') { throw "No animal data: $answer" }
    $Matches[0]
}
function Owner-Of([string] $tag) { if ((Animal-Data $tag) -match '"owner":\{"(Colony|Player)"') { $Matches[1] } else { '' } }
function Food-Of([string] $tag) {
    if ((Animal-Data $tag) -notmatch '"food":([0-9.eE+-]+)') { throw "No food value for $tag" }
    [double] $Matches[1]
}
function Chest-Count([string] $item) {
    $total = 0
    foreach ($entry in [regex]::Matches((Text "data get block $chest"), "\{[^{}]*`"minecraft:$item`"[^{}]*\}")) {
        if ($entry.Value -match 'count: (\d+)') { $total += [int] $Matches[1] }
    }
    $total
}
function Item-Count([string] $item) {
    try { [int] (Cmd "clear @s minecraft:$item 0").result } catch { if ("$_" -match 'No items were found') { 0 } else { throw } }
}
function Said([string] $pattern) { [regex]::Matches("$(Ctl messages 20)", $pattern).Count }
function Beside([double] $x, [double] $z) { Cmd "tp @s $x 100 $($z - 2) 0 30" | Out-Null; Ctl wait 10 | Out-Null }
function Animal([string] $command) { Say "foundry animal $command" }
function Press([string] $button) { Say "foundry debug press $button" | Out-Null; Ctl wait 10 | Out-Null }
function Summon([string] $kind, [double] $x, [double] $z, [string] $tag, [string] $extra = '') {
    Cmd "summon minecraft:$kind $x 100 $z {Tags:[`"$tag`"]$extra}" | Out-Null
    Ctl wait 5 | Out-Null
}
function Use-On([string] $type, [switch] $Sneak) {
    $near = @((Ctl entities 6 "minecraft:$type" | ConvertFrom-Json).entities | Sort-Object distance)
    if (-not $near.Count) { throw "No $type within reach" }
    Ctl look-at entity $near[0].id | Out-Null
    if ($Sneak) { Ctl key shift down | Out-Null; Ctl wait 5 | Out-Null }
    Ctl interact-entity $near[0].id | Out-Null
    Ctl wait 10 | Out-Null
    if ($Sneak) { Ctl key shift up | Out-Null }
}
function Hold([string] $item, [int] $count = 16) {
    if ($item) { Cmd "item replace entity @s weapon.mainhand with minecraft:$item $count" | Out-Null }
    else { try { Cmd 'clear @s' | Out-Null } catch { if ("$_" -notmatch 'No items were found') { throw } } }
    Ctl wait 5 | Out-Null
}
# The pens have their gate at -9 100 -1, facing east, the pen west of it.
$gate = '-9 100 -1 minecraft:oak_fence_gate'
function Entity-Pos([string] $tag) {
    if ((Tagged $tag 'Pos') -notmatch '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') { throw "No position of $tag" }
    , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
}
# Body clear of the gate and inside a pen whose cells start at `west` x and `north` z and end at `south` z.
function In-Pen([string] $tag, [int] $west, [int] $north, [int] $south) {
    $p = Entity-Pos $tag
    # The pen's east edge column is -10: behind the shut gate an animal may stand anywhere up to -9.
    $p[0] -ge $west -and $p[0] -lt -9 -and $p[2] -ge $north -and $p[2] -le $south + 1
}
function Holds([string] $condition) { try { Cmd "execute $condition" | Out-Null; $true } catch { if ("$_" -notmatch 'Test failed') { throw }; $false } }
function Gate-Shut { Holds "if block $gate[open=false]" }
function Leashed([string] $tag) { try { Tagged $tag 'leash' | Out-Null; $true } catch { if ("$_" -notmatch 'no elements') { throw }; $false } }
function Lead-Items { Count-Of '@e[type=minecraft:item,nbt={Item:{id:"minecraft:lead"}}]' }
function Roster { (Cmd 'foundry roster').chat -join ' | ' }
# Watches one animal until it stands in the pen unleashed: notes where the lead came off and takes one picture of it
# in the gateway.
function Watch-Lead([string] $tag, [int] $west, [int] $north, [int] $south, [string] $label, [int] $ticks = 1200) {
    $on = $false
    $pictured = $false
    for ($spent = 0; $spent -lt $ticks; $spent += 5) {
        Ctl wait 5 | Out-Null
        $p = Entity-Pos $tag
        $now = Leashed $tag
        if ($now -ne $on) { Note ("{0} +{1}: lead {2} at {3:0.00} {4:0.00}, gate shut {5}" -f $label, $spent, $(if ($now) { 'on' } else { 'off' }), $p[0], $p[2], (Gate-Shut)) }
        $on = $now
        if (-not $pictured -and $p[0] -ge -9.4 -and $p[0] -le -7.6 -and $p[2] -ge -1.3 -and $p[2] -le 0.3) {
            $pictured = $true
            Cmd 'tick freeze' | Out-Null
            try { Evidence-Shot "look-123-$label-gateway" } finally { Cmd 'tick unfreeze' | Out-Null }
        }
        if (-not $now -and (In-Pen $tag $west $north $south)) {
            Note ("{0} +{1}: inside at {2:0.00} {3:0.00}" -f $label, $spent, $p[0], $p[2])
            return $true
        }
    }
    $p = Entity-Pos $tag
    Note ("{0}: not inside after {1} ticks, at {2:0.00} {3:0.00}, leashed {4}, gate shut {5} | {6}" -f $label, $ticks, $p[0], $p[2], (Leashed $tag), (Gate-Shut), (Roster))
    $false
}
# The pen as it stays: the animal inside, the gate shut, no lead on it or on the ground.
function Settled([string] $tag, [int] $west, [int] $north, [int] $south, [string] $label) {
    $inside = In-Pen $tag $west $north $south
    $shut = Gate-Shut
    $off = -not (Leashed $tag)
    $items = Lead-Items
    Note "${label}: inside $inside, gate shut $shut, lead off $off, lead items $items"
    $inside -and $shut -and $off -and $items -eq 0
}
# Looks at the gate from the south-east, outside the pen.
function Watch-Gate { Cmd 'tp @s -6.5 100 2.5 146 20' | Out-Null; Ctl wait 5 | Out-Null }

function Run-Group([string] $name, [int] $need, [scriptblock] $body) {
    if ((Seconds-Left) -lt $need) { Note "group $name not run, $([int] (Seconds-Left)) s left"; return }
    try { & $body } catch { Note "group $name stopped: $_" }
    finally { try { Ctl key shift up | Out-Null; Ctl close | Out-Null } catch { Note "group $name cleanup: $_" } }
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty easy', 'effect give @s minecraft:resistance 600 4 true', 'effect give @s minecraft:regeneration 600 4 true', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
foreach ($y in 100, 104) { Try-Cmd "fill -30 $y -30 30 $($y + 3) 30 minecraft:air" }
Try-Cmd 'fill -30 99 -30 30 99 30 minecraft:stone'
Try-Cmd 'kill @e[type=minecraft:item]'
Go 0.5 100 0.5 0 0
Say 'foundry found AnimalTest' | Out-Null
foreach ($rule in 'player_tame_skill 20', 'tame_revenge_percent 0', 'animal_downed_seconds 15', 'animal_death_down_percent 0', 'animal_low_health_down_percent 0', 'animal_bonding false') { Say "foundry config $rule" | Out-Null }

if ($part -eq '1') {
    Run-Group '116-117 knock out and wake' 60 {
        Summon 'cow' 20 0 't_down' ',NoAI:1b'
        Beside 20 0
        $checks['116 a cow is tameable by data'] = (Animal 'info') -match 'tameable true'
        Animal 'down' | Out-Null
        Ctl wait 20 | Out-Null
        $checks['117 a knocked-out animal is downed'] = (Tagged 't_down' 'Tags') -match 'foundry\.downed'
        Evidence-Shot 'look-117-downed'
        $checks['117 it wakes by itself'] = $checks['117 a knocked-out animal is downed'] -and (Wait-Until { (Tagged 't_down' 'Tags') -notmatch 'foundry\.downed' } 800 20)
    }

    # Animals are tamed outside the claim, so they are the player's and the window can give them.
    Cmd 'tp @s 90 101 -10' | Out-Null
    Ctl wait 60 | Out-Null
    Cmd 'fill 84 99 -20 96 99 -4 minecraft:stone' | Out-Null
    Run-Group '120 and 364 cow' 90 {
        Cmd 'tp @s 90 101 -10' | Out-Null
        Ctl wait 40 | Out-Null
        Summon 'cow' 90 -8 't_hand' ',NoAI:1b'
        Beside 90 -8
        Hold 'wheat'
        Use-On 'cow' -Sneak
        $checks['120 sneak with food tames a cow for the player'] = ((Tagged 't_hand' 'Tags') -match 'foundry\.tamed') -and (Owner-Of 't_hand') -eq 'Player'
        Hold ''
        Use-On 'cow'
        foreach ($scale in 2, 3) {
            Ctl options-set guiScale $scale | Out-Null
            Ctl wait 20 | Out-Null
            Evidence-Shot "look-364-animal-window-scale$scale"
        }
        Ctl options-set guiScale 2 | Out-Null
        Press 'GiveToColony'
        Close-Screen
        $checks['364 the window gives the cow to the colony'] = (Owner-Of 't_hand') -eq 'Colony' -and (Say 'foundry animals') -match '\(cow\) \[tamed'
        Cmd 'tp @e[tag=t_hand] 20 100 -10' | Out-Null
    }

    # The given cow is the only colony animal, so the first Herd row is that cow.
    Run-Group '364 Herd row' 60 {
        if ((Owner-Of 't_hand') -ne 'Colony') { throw 'The cow was not given to the colony' }
        Beside 20 -10
        Say 'foundry menu herd' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot 'look-42-herd-page'
        Press 'Open 4'
        Press 'SetMaster 1'
        $mine = (Animal-Data 't_hand') -match '"master":\{"Player"'
        Press 'SetMaster 0'
        $checks['364 the Herd row opens that animal'] = $mine -and (Animal-Data 't_hand') -notmatch '"master":\{'
        Press 'Slaughter'
        $marked = (Say 'foundry animals') -match '\(cow\) \[[^\]]*mark:slaughter'
        Press 'Slaughter'
        $checks['124 the window marks and unmarks slaughter'] = $marked -and (Say 'foundry animals') -notmatch 'mark:slaughter'
    }

    Run-Group '364 wolf' 60 {
        Cmd 'tp @s 90 101 -14' | Out-Null
        Ctl wait 40 | Out-Null
        Summon 'wolf' 90 -16 't_wolf' ',NoAI:1b'
        Beside 90 -16
        # Tamed by bone: `foundry animal tame` leaves a wolf with no raised health to keep.
        Hold 'bone'
        foreach ($try in 1..30) {
            if ((Tagged 't_wolf' 'Tags') -match 'foundry\.tamed') { break }
            Use-On 'wolf'
        }
        if (-not (Wait-Until { (Tagged 't_wolf' 'Tags') -match 'foundry\.tamed' } 200 20)) { throw 'The wolf was not tamed by bone' }
        if ((Owner-Of 't_wolf') -ne 'Player') { throw 'The wolf is not the player''s' }
        $before = Tagged 't_wolf' 'Health'
        Hold 'stick'
        Use-On 'wolf'
        Evidence-Shot 'look-364-stick-window'
        Press 'GiveToColony'
        Close-Screen
        $checks['364 the stick opens the window on a wolf'] = (Owner-Of 't_wolf') -eq 'Colony'
        Ctl wait 20 | Out-Null
        $after = Tagged 't_wolf' 'Health'
        Note "wolf health before: $before after: $after"
        $strong = $before -match ': ([0-9.]+)f' -and [double] $Matches[1] -ge 20
        $checks['364 a given wolf keeps its health'] = $strong -and ($after -replace '^.*data: ') -eq ($before -replace '^.*data: ')
        Cmd 'tp @e[tag=t_wolf] 20 100 10' | Out-Null
        Beside 20 10
        Hold 'bone'
        foreach ($try in 1..8) { Use-On 'wolf' }
        $checks['364 bones do not re-tame a colony wolf'] = (Owner-Of 't_wolf') -eq 'Colony'
    }

    Run-Group '364 release' 45 {
        Summon 'cat' 20 20 't_cat' ',NoAI:1b'
        Beside 20 20
        Animal 'tame' | Out-Null
        if ((Owner-Of 't_cat') -ne 'Colony') { throw 'The cat is not the colony''s' }
        Hold 'stick'
        Use-On 'cat'
        Press 'Release'
        $checks['364 one press does not release'] = (Owner-Of 't_cat') -eq 'Colony'
        Press 'Release'
        Ctl wait 20 | Out-Null
        $checks['364 the second press releases the cat'] = (Owner-Of 't_cat') -eq '' -and (Tagged 't_cat' 'Tags') -notmatch 'foundry\.tamed'
    }

    Run-Group '364 donkey pack, 126, 127' 60 {
        Summon 'donkey' -20 20 't_donkey' ',NoAI:1b,Tame:1b,ChestedHorse:1b'
        Beside -20 20
        Animal 'tame' | Out-Null
        Hold ''
        Cmd 'item replace entity @s hotbar.0 with minecraft:stick' | Out-Null
        Cmd 'item replace entity @s hotbar.1 with minecraft:bread 16' | Out-Null
        Ctl wait 5 | Out-Null
        Ctl select 1 | Out-Null
        Use-On 'donkey'
        Press 'PackLoad 1'
        Evidence-Shot 'look-364-donkey-pack'
        $checks['364 a stack is loaded onto the donkey'] = (Item-Count 'bread') -eq 0 -and (Animal-Data 't_donkey') -match '"pack_key":[1-9]'
        Press 'PackUnload 0'
        $checks['364 and unloaded again'] = $checks['364 a stack is loaded onto the donkey'] -and (Item-Count 'bread') -eq 16
        Close-Screen

        $trained = [regex]::Match((Animal-Data 't_donkey'), '"training":\[[^\]]*\]').Value
        Animal 'train obedience' | Out-Null
        $now = [regex]::Match((Animal-Data 't_donkey'), '"training":\[[^\]]*\]').Value
        $checks['126 an animal can be trained'] = $trained -ne '' -and $now -ne $trained
        $unbonded = (Animal-Data 't_donkey') -notmatch '"bonded":\{'
        Animal 'bond' | Out-Null
        $checks['127 an animal can bond'] = $unbonded -and (Animal-Data 't_donkey') -match '"bonded":\{'
        Use-On 'donkey'
        Evidence-Shot 'look-126-127-window'
    }

    Run-Group '134 saved rules' 20 {
        Say 'foundry config mob minecraft:zombie spawn natural off' | Out-Null
        $checks['134 a spawn switch is saved'] = (Say 'foundry config mob minecraft:zombie') -match 'natural=off'
        Say 'foundry config mob minecraft:zombie behaviour harmless' | Out-Null
        $checks['134 behaviour is set live'] = (Say 'foundry config mob minecraft:zombie') -match 'behaviour=harmless'
        Say 'foundry config mob minecraft:zombie behaviour default' | Out-Null
        Say 'foundry config mob minecraft:zombie spawn natural default' | Out-Null
    }
}

if ($part -eq '2') {
    # The pasture, fenced, with a chest of tools and feed and a butcher table.
    foreach ($wall in '-17 100 -5 -9 100 -5', '-17 100 3 -9 100 3', '-17 100 -4 -17 100 2', '-9 100 -4 -9 100 2') { Cmd "fill $wall minecraft:oak_fence" | Out-Null }
    Cmd 'setblock -9 100 -1 minecraft:oak_fence_gate[facing=east]' | Out-Null
    Cmd 'fill -16 99 -4 -10 99 2 minecraft:grass_block' | Out-Null
    Cmd "setblock $chest minecraft:chest" | Out-Null
    $stock = 'shears', 'bucket 4', 'wheat 64', 'bread 32', 'stone_pickaxe', 'iron_axe', 'stone_pickaxe', 'stone_pickaxe'
    for ($slot = 0; $slot -lt $stock.Count; $slot++) { Cmd "item replace block $chest container.$slot with minecraft:$($stock[$slot])" | Out-Null }
    Cmd 'setblock -4 100 8 foundry_settlements:butcher_table' | Out-Null
    Say 'foundry learn outpost' | Out-Null
    $crew = @()
    foreach ($i in 1..3) {
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
        $crew += $Matches[1]
    }
    foreach ($n in $crew) { Say "foundry priority $n haul 0" | Out-Null }
    # A recruit with the Night Owl trait sleeps all day, and then its job is left undone.
    foreach ($n in $crew) { Say "foundry schedule $n day" | Out-Null }
    Say "foundry priority $($crew[0]) ranch 1" | Out-Null
    Say "foundry priority $($crew[1]) cook 1" | Out-Null
    Say "foundry priority $($crew[2]) mine 1" | Out-Null
    Say "foundry skill set $($crew[0]) ranch 20" | Out-Null
    Say "foundry zone stockpile $chest $chest" | Out-Null
    Say 'foundry zone pasture -16 100 -4 -10 100 2' | Out-Null

    Run-Group '118-119 body and butcher' 90 {
        Summon 'cow' -2 12 't_corpse' ',NoAI:1b'
        $beef = Chest-Count 'beef'
        Cmd 'damage @e[tag=t_corpse,limit=1] 100 minecraft:mob_attack' | Out-Null
        Ctl wait 10 | Out-Null
        $checks['118 a killed animal stays as a body'] = (Tagged 't_corpse' 'Tags') -match 'foundry\.corpse'
        Beside -2 12
        Evidence-Shot 'look-118-corpse'
        # The meat drops at the table: somebody has to haul it.
        Say "foundry priority $($crew[1]) haul 1" | Out-Null
        $checks['119 the cook butchers it into the stockpile'] = Wait-Until { (Chest-Count 'beef') -gt $beef } 1200 40
        Say "foundry priority $($crew[1]) haul 0" | Out-Null
    }

    Run-Group '123 into the pasture' 80 {
        Summon 'cow' -5 -2 't_pen'
        Beside -5 -2
        Animal 'tame' | Out-Null
        $inside = '@e[tag=t_pen,x=-16,y=99,z=-4,dx=6,dy=2,dz=6]'
        if ((Owner-Of 't_pen') -ne 'Colony' -or (Count-Of $inside)) { throw 'The cow is not a colony cow outside the pasture' }
        Watch-Gate
        $checks['123 the colony cow is brought into the pasture'] = Watch-Lead 't_pen' -16 -4 2 'big'
        if ($checks['123 the colony cow is brought into the pasture']) {
            Ctl wait 600 | Out-Null
            $checks['123 30 s later: inside, gate shut, lead off, no lead item'] = Settled 't_pen' -16 -4 2 'big +30s'
            Evidence-Shot 'look-123-big-shut'
            $quiet = $true
            foreach ($poll in 1..5) {
                $roster = Roster
                if ($roster -match 'Lead the ') { Note "still leading: $roster"; $quiet = $false; break }
                Ctl wait 20 | Out-Null
            }
            $checks['123 the lead job is over'] = $quiet
        }
        Say 'foundry menu pens' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot 'look-123-pens-page'
    }

    Run-Group '121 marked cow' 80 {
        Summon 'cow' 8 10 't_mark'
        Cmd 'tp @s @e[tag=t_mark,limit=1]' | Out-Null
        Animal 'mark tame' | Out-Null
        $checks['121 the handler tames a marked cow'] = Wait-Until { (Tagged 't_mark' 'Tags') -match 'foundry\.tamed' -and (Owner-Of 't_mark') -eq 'Colony' } 1200 40
    }

    Run-Group '122 milk' 60 {
        $checks['122 the handler milks the colony cow'] = Wait-Until { (Chest-Count 'milk_bucket') -gt 0 } 1200 40
    }

    Run-Group '122 and 362 shear and egg' 120 {
        Summon 'sheep' -14 -2 't_sheep' ',NoAI:1b'
        Summon 'chicken' -12 0 't_chick'
        $checks['122 the handler shears the sheep'] = Wait-Until { (Tagged 't_sheep' 'Sheared') -match '\b1b' } 1200 40
        if ($checks['122 the handler shears the sheep']) {
            $quiet = $true
            foreach ($poll in 1..30) {
                Ctl wait 20 | Out-Null
                $roster = (Cmd 'foundry roster').chat -join ' | '
                if ($roster -notmatch $crew[0]) { throw "The roster does not list the handler: $roster" }
                if ($roster -match 'Passed|Shear a sheep' -or (Tagged 't_sheep' 'Sheared') -notmatch '\b1b') { Note "poll ${poll}: $roster"; $quiet = $false; break }
            }
            $checks['362 no new shear job while the sheep is bare'] = $quiet
        }
        $eggs = Chest-Count 'egg'
        # A free chicken slips out when the handler holds the gate; an egg laid outside the pen is not the colony's.
        Cmd 'tp @e[tag=t_chick,limit=1] -13 100 0' | Out-Null
        Cmd 'data merge entity @e[tag=t_chick,limit=1] {EggLayTime:20}' | Out-Null
        $checks['362 the handler collects a fresh egg with hauling off'] = Wait-Until { (Chest-Count 'egg') -gt $eggs } 1200 40
        if (-not $checks['362 the handler collects a fresh egg with hauling off']) {
            try { Note (Text 'data get entity @e[type=minecraft:item,limit=1,sort=nearest,nbt={Item:{id:"minecraft:egg"}}] Pos') } catch { Note "no egg on the ground: $_" }
            Note (Text 'data get entity @e[tag=t_chick,limit=1] Pos')
            Say 'foundry roster' | Out-Null
        }
    }

    Run-Group '125 carried to bed' 60 {
        Cmd 'setblock 6 100 -8 foundry_settlements:animal_bed' | Out-Null
        Summon 'pig' 10 -8 't_rescue'
        Cmd 'tp @s @e[tag=t_rescue,limit=1]' | Out-Null
        Animal 'tame' | Out-Null
        Say 'foundry config animal_downed_seconds 120' | Out-Null
        Animal 'down' | Out-Null
        $onBed = '@e[tag=t_rescue,x=5,y=99,z=-9,dx=2,dy=2,dz=2]'
        if ((Owner-Of 't_rescue') -ne 'Colony' -or (Count-Of $onBed)) { throw 'The pig is not a colony pig away from the bed' }
        $checks['125 the downed animal is carried to the bed'] = Wait-Until { (Count-Of $onBed) -eq 1 -and (Tagged 't_rescue' 'Tags') -match 'foundry\.downed' } 900 20
        # The camera still points where the pig was before it was carried.
        Go 6.5 101 -11 0 30
        Evidence-Shot 'look-125-on-bed'
    }

    # With no cook at work the body stays, so the kill is seen on the marked animal itself.
    Run-Group '124 slaughter' 80 {
        Say "foundry priority $($crew[1]) cook 0" | Out-Null
        Summon 'cow' 4 4 't_kill' ',NoAI:1b'
        Beside 4 4
        Animal 'tame' | Out-Null
        if ((Tagged 't_kill' 'Tags') -match 'foundry\.corpse') { throw 'The cow is already dead' }
        Animal 'mark slaughter' | Out-Null
        $checks['124 a colonist kills the marked animal'] = Wait-Until { (Tagged 't_kill' 'Tags') -match 'foundry\.corpse' } 1200 40
    }

    Run-Group '135 and 42 hunger' 90 {
        Say 'foundry config animal_hunger_percent 500' | Out-Null
        $grow = 'fill -16 100 -4 -10 100 2 minecraft:short_grass replace minecraft:air'
        function Eaten { if ((Text $grow) -match 'filled (\d+)') { [int] $Matches[1] } else { 0 } }
        Cmd 'tp @s @e[tag=t_pen,limit=1]' | Out-Null
        # Setting the food starts a hunger pass at once, so the pen has nothing to eat until the starved state is read.
        $floor = '-16 99 -4 -10 99 2'
        try { Cmd 'fill -16 100 -4 -10 100 2 minecraft:air replace minecraft:short_grass' | Out-Null } catch { if ("$_" -notmatch 'No blocks were filled') { throw } }
        Cmd "fill $floor minecraft:stone" | Out-Null
        try {
            Animal 'food 0' | Out-Null
            Ctl wait 10 | Out-Null
            $starved = Food-Of 't_pen'
        } finally { Cmd "fill $floor minecraft:grass_block" | Out-Null }
        Eaten | Out-Null
        $full = (Eaten) -eq 0
        $checks['135 an animal grazes'] = $full -and (Wait-Until { (Eaten) -gt 0 } 600 40)
        Say 'foundry menu herd' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot 'look-135-42-herd-page'
        Close-Screen
        Say 'foundry menu pens' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot 'look-42-pens-page'
        Close-Screen
        $wheat = Chest-Count 'wheat'
        Cmd 'setblock -15 100 1 foundry_settlements:feed_trough' | Out-Null
        Cmd 'tp @s -15 100 -1' | Out-Null
        Hold ''
        $checks['135 the handler fills the trough'] = Wait-Until {
            Ctl interact -15 100 1 | Out-Null
            Ctl wait 10 | Out-Null
            (Said 'Feed trough: [1-9]\d*/') -gt 0 -and (Chest-Count 'wheat') -lt $wheat
        } 1200 40
        $checks['42 the starved animal eats again'] = $starved -lt 0.01 -and (Wait-Until { (Food-Of 't_pen') -gt $starved } 600 40)
    }

    # #395: a miner works a mine zone but leaves the nest in it.
    Run-Group '395 mine' 70 {
        Cmd 'fill 8 100 -20 11 100 -18 minecraft:stone' | Out-Null
        Cmd 'setblock 10 100 -19 minecraft:infested_stone' | Out-Null
        if ((Block 10 100 -19).block -notmatch 'infested_stone') { throw 'No nest' }
        $cells = @(foreach ($x in 8..11) { foreach ($z in -20..-18) { if ($x -ne 10 -or $z -ne -19) { "$x $z" } } })
        Say 'foundry zone mine 8 100 -20 11 100 -18' | Out-Null
        $checks['395 the miner digs the mine'] = Wait-Until {
            # A dug cell is air, or the rock rubble the dig leaves.
            foreach ($cell in $cells) { $x, $z = $cell -split ' '; if ((Block $x 100 $z).block -notmatch 'minecraft:air|foundry_settlements:filth') { return $false } }
            $true
        } 2400 40
        Ctl wait 200 | Out-Null
        $checks['395 and leaves the nest'] = $checks['395 the miner digs the mine'] -and (Block 10 100 -19).block -match 'infested_stone'
        Say 'foundry roster' | Out-Null
    }
}

if ($part -eq '5') {
    foreach ($wall in '-13 100 -3 -9 100 -3', '-13 100 1 -9 100 1', '-13 100 -2 -13 100 0', '-9 100 -2 -9 100 0') { Cmd "fill $wall minecraft:oak_fence" | Out-Null }
    Cmd 'setblock -9 100 -1 minecraft:oak_fence_gate[facing=east]' | Out-Null
    Cmd "setblock $chest minecraft:chest" | Out-Null
    Cmd "item replace block $chest container.0 with minecraft:wheat 64" | Out-Null
    Cmd "item replace block $chest container.1 with minecraft:bread 32" | Out-Null
    $crew = @()
    foreach ($i in 1..3) {
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
        $crew += $Matches[1]
    }
    foreach ($n in $crew) { Say "foundry priority $n haul 0" | Out-Null }
    foreach ($n in $crew) { Say "foundry schedule $n day" | Out-Null }
    Say "foundry priority $($crew[0]) ranch 1" | Out-Null
    Say "foundry zone stockpile $chest $chest" | Out-Null
    Say 'foundry zone pasture -12 100 -2 -10 100 0' | Out-Null

    # One animal 8 blocks outside, led into the 3x3 pen, then taken away again.
    function Lead-In([string] $kind, [string] $tag, [string] $label) {
        Summon $kind -1 -0.5 $tag
        Beside -1 -0.5
        Animal 'tame' | Out-Null
        if ((Owner-Of $tag) -ne 'Colony') { throw "The $kind is not the colony's" }
        Watch-Gate
        $led = Watch-Lead $tag -12 -2 0 $label
        if ($led) {
            # A small pen may hold its gate open up to 5 s after the job ends.
            Ctl wait 120 | Out-Null
            $led = Settled $tag -12 -2 0 "$label +5s"
            Evidence-Shot "look-123-$label-shut"
        }
        Cmd "tp @s @e[tag=$tag,limit=1]" | Out-Null
        Ctl wait 5 | Out-Null
        Animal 'release' | Out-Null
        Cmd "data merge entity @e[tag=$tag,limit=1] {NoAI:1b}" | Out-Null
        Cmd "tp @e[tag=$tag] 25 100 25" | Out-Null
        $led
    }

    Run-Group '123 three cows' 100 {
        $led = 0
        foreach ($i in 1..3) { if (Lead-In 'cow' "c$i" "cow$i") { $led++ } }
        $checks['123 3x3: three cows led in, gate shut, lead off'] = $led -eq 3
    }
    Run-Group '123 llama' 60 {
        $checks['123 3x3: a llama led in, gate shut, lead off'] = Lead-In 'llama' 'llama' 'llama'
    }

    # The cell behind the gate fenced off: the cow cannot get in.
    Run-Group '123 blocked gate' 80 {
        Cmd 'setblock -10 100 -1 minecraft:oak_fence' | Out-Null
        Summon 'cow' -1 -0.5 'stray'
        Beside -1 -0.5
        Animal 'tame' | Out-Null
        Watch-Gate
        $gaveUp = Wait-Until { (Roster) -match 'No Path' -and -not (Leashed 'stray') -and (Gate-Shut) } 800 20
        $p = Entity-Pos 'stray'
        Note ("blocked: gave up $gaveUp at {0:0.00} {1:0.00}, gate shut {2} | {3}" -f $p[0], $p[2], (Gate-Shut), (Roster))
        $rested = $gaveUp
        foreach ($poll in 1..15) {
            if (-not $rested) { break }
            Ctl wait 20 | Out-Null
            if ((Leashed 'stray') -or (Roster) -match 'Lead the ') { Note "retried after $($poll * 20) ticks: $(Roster)"; $rested = $false }
        }
        Evidence-Shot 'look-123-blocked'
        $checks['123 a blocked gate: the gate shut, the lead off, "No Path" and no retry'] = $gaveUp -and $rested
        Cmd 'setblock -10 100 -1 minecraft:air' | Out-Null
        Cmd 'tp @s @e[tag=stray,limit=1]' | Out-Null
        Animal 'release' | Out-Null
        Cmd 'data merge entity @e[tag=stray,limit=1] {NoAI:1b}' | Out-Null
        Cmd 'tp @e[tag=stray] 25 100 20' | Out-Null
    }

    # A pack llama living in the pen carries a finished order's leftovers home from 40 blocks away (as in mobs-372).
    Run-Group '150 pack llama' 150 {
        Try-Cmd 'fill 30 99 -12 52 99 16 minecraft:stone'
        foreach ($y in 100, 104) { Try-Cmd "fill 31 $y -12 52 $($y + 3) 16 minecraft:air" }
        Summon 'llama' -11 -0.5 'packer'
        Beside -11 -0.5
        Animal 'tame' | Out-Null
        if ((Owner-Of 'packer') -ne 'Colony' -or -not (In-Pen 'packer' -12 -2 0)) { throw 'The llama is not a colony llama in the pen' }
        $store = '0 100 -4'
        $site = '40 100 -4'
        Cmd "setblock $store minecraft:chest" | Out-Null
        Cmd "setblock $site minecraft:chest" | Out-Null
        Say "foundry zone stockpile $store $store" | Out-Null
        Say "foundry priority $($crew[1]) haul 1" | Out-Null
        $order = Say "foundry build farm_hut 44 100 6 0 $site"
        if ($order -notmatch '#(\d+)') { throw "No order: $order" }
        Say "foundry debug complete $($Matches[1])" | Out-Null
        foreach ($slot in 0..2) { Cmd "item replace block $site container.$slot with minecraft:cobblestone 64" | Out-Null }
        Watch-Gate
        $seen = [ordered]@{}
        $pictured = $false
        foreach ($poll in 1..160) {
            Ctl wait 10 | Out-Null
            $line = @((Cmd 'foundry debug mobs pack').chat | Where-Object { $_ -match '^Pack job' })
            if ($line) {
                $step = if ($line[0] -match ' by \w+: (\w+)') { $Matches[1] } else { 'open' }
                if (-not $seen.Contains($step)) { $seen[$step] = $true; Note "pack +$($poll * 10): $($line[0])" }
            }
            $p = Entity-Pos 'packer'
            if (-not $pictured -and $p[0] -ge -9.4 -and $p[0] -le -7.6 -and $p[2] -ge -1.3 -and $p[2] -le 0.3 -and $seen.Contains('returning')) {
                $pictured = $true
                Cmd 'tick freeze' | Out-Null
                try { Evidence-Shot 'look-150-pack-gateway' } finally { Cmd 'tick unfreeze' | Out-Null }
            }
            if ($seen.Count -and -not $line) { break }
        }
        Ctl wait 100 | Out-Null
        Note "pack steps: $($seen.Keys -join ', '); $((Cmd "data get block $store Items").chat -join ' ')"
        $back = Settled 'packer' -12 -2 0 'pack'
        Evidence-Shot 'look-150-pack-home'
        $checks['150 the pack llama is back in the pen, gate shut, lead off'] = $back -and $seen.Count -gt 0 -and ((Cmd "data get block $store Items").chat -join ' ') -match 'cobblestone'
    }
}

if ($part -eq '6') {
    # A 5x5 pen on grass, zoned by its ground blocks, the gate at -9 100 -1.
    Cmd 'fill -16 99 -5 -8 99 3 minecraft:grass_block' | Out-Null
    foreach ($wall in '-15 100 -4 -9 100 -4', '-15 100 2 -9 100 2', '-15 100 -3 -15 100 1', '-9 100 -3 -9 100 1') { Cmd "fill $wall minecraft:oak_fence" | Out-Null }
    Cmd 'setblock -9 100 -1 minecraft:oak_fence_gate[facing=east]' | Out-Null
    Cmd "setblock $chest minecraft:chest" | Out-Null
    Cmd "item replace block $chest container.0 with minecraft:bread 32" | Out-Null
    $crew = @()
    foreach ($i in 1..3) {
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
        $crew += $Matches[1]
    }
    foreach ($n in $crew) { Say "foundry priority $n haul 0" | Out-Null }
    foreach ($n in $crew) { Say "foundry schedule $n day" | Out-Null }
    Say "foundry priority $($crew[0]) ranch 1" | Out-Null
    Say "foundry zone stockpile $chest $chest" | Out-Null
    Say 'foundry zone pasture -14 99 -3 -10 99 1' | Out-Null
    function Stray([string] $tag, [double] $z) {
        Summon 'cow' -1 $z $tag
        Beside -1 $z
        Animal 'tame' | Out-Null
        if ((Owner-Of $tag) -ne 'Colony') { throw "$tag is not the colony's" }
    }

    Run-Group '123 ground-zoned pen' 150 {
        Stray 'g1' -0.5
        Watch-Gate
        $led = Watch-Lead 'g1' -14 -3 1 'ground'
        if ($led) {
            Ctl wait 120 | Out-Null
            $led = Settled 'g1' -14 -3 1 'ground +6s'
            Evidence-Shot 'look-123-ground-shut'
        }
        $checks['123 ground-zoned pen: the cow led in, gate shut, lead off'] = $led
        $quiet = $led
        foreach ($poll in 1..60) {
            if (-not $quiet) { break }
            Ctl wait 20 | Out-Null
            $roster = Roster
            if ($roster -match 'Lead the |No Path' -or (Leashed 'g1')) { Note "after $($poll * 20) ticks: $roster"; $quiet = $false }
        }
        $checks['123 ground-zoned pen: no second lead job and no "No Path" for 60 s'] = $quiet
    }

    Run-Group '123 two handlers' 160 {
        # Both strays are tamed before either handler may work, or the first one walks into the way of the second taming.
        Say "foundry priority $($crew[0]) ranch 0" | Out-Null
        Stray 'h1' -2.5
        Stray 'h2' 1.5
        foreach ($n in $crew[0], $crew[1]) { Say "foundry priority $n ranch 1" | Out-Null }
        Watch-Gate
        $both = 0
        foreach ($poll in 1..240) {
            Ctl wait 10 | Out-Null
            $leading = [regex]::Matches((Roster), 'Lead the cow').Count
            if ($leading -gt $both) { $both = $leading; Note "+$($poll * 10): $leading handlers leading" }
            if ((In-Pen 'h1' -14 -3 1) -and (In-Pen 'h2' -14 -3 1) -and -not (Leashed 'h1') -and -not (Leashed 'h2')) { break }
        }
        Ctl wait 120 | Out-Null
        $one = Settled 'h1' -14 -3 1 'two, first'
        $two = Settled 'h2' -14 -3 1 'two, second'
        Note "most handlers leading at once: $both"
        Evidence-Shot 'look-123-two-handlers'
        $checks['123 two handlers: both cows in, gate shut, lead off'] = $one -and $two
    }
}

if ($part -eq '7') {
    # Grass inside and around the pen; the pasture is zoned by the grass blocks themselves (y 99).
    Cmd 'fill -24 99 -12 -2 99 10 minecraft:grass_block' | Out-Null
    foreach ($wall in '-17 100 -5 -9 100 -5', '-17 100 3 -9 100 3', '-17 100 -4 -17 100 2', '-9 100 -4 -9 100 2') { Cmd "fill $wall minecraft:oak_fence" | Out-Null }
    Cmd 'setblock -9 100 -1 minecraft:oak_fence_gate[facing=east]' | Out-Null
    Cmd "setblock $chest minecraft:chest" | Out-Null
    # No food in stock: under 32 the colony hunts every wild animal it may, marked or not.
    $stock = 'shears', 'wheat 64', 'stone_sword', 'bow', 'arrow 64'
    for ($slot = 0; $slot -lt $stock.Count; $slot++) { Cmd "item replace block $chest container.$slot with minecraft:$($stock[$slot])" | Out-Null }
    $crew = @()
    foreach ($i in 1..2) {
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
        $crew += $Matches[1]
    }
    foreach ($n in $crew) { Say "foundry priority $n haul 0" | Out-Null }
    foreach ($n in $crew) { Say "foundry schedule $n day" | Out-Null }
    Say "foundry priority $($crew[0]) ranch 1" | Out-Null
    Say "foundry skill set $($crew[0]) ranch 20" | Out-Null
    Say "foundry zone stockpile $chest $chest" | Out-Null
    Say 'foundry zone pasture -16 99 -4 -10 99 2' | Out-Null
    Summon 'sheep' -14 -2 's'
    Beside -14 -2
    Animal 'tame' | Out-Null
    if ((Owner-Of 's') -ne 'Colony') { throw 'The sheep is not the colony''s' }

    Run-Group '123 ground pen: shear and graze' 200 {
        $checks['123 ground pen: the handler shears the sheep'] = Wait-Until { (Tagged 's' 'Sheared') -match '\b1b' } 1200 40
        Say 'foundry config animal_hunger_percent 500' | Out-Null
        $inside = 'fill -16 100 -4 -10 100 2 minecraft:short_grass replace minecraft:air'
        $outside = 'fill -20 100 -8 -6 100 -6 minecraft:short_grass replace minecraft:air', 'fill -20 100 4 -6 100 6 minecraft:short_grass replace minecraft:air',
            'fill -20 100 -5 -18 100 3 minecraft:short_grass replace minecraft:air', 'fill -8 100 -5 -6 100 3 minecraft:short_grass replace minecraft:air'
        function Refill([string] $fill) {
            try { $answer = Text $fill } catch { if ("$_" -match 'No blocks were filled') { return 0 }; throw }
            if ($answer -match 'filled (\d+)') { [int] $Matches[1] } else { 0 }
        }
        foreach ($f in @($inside) + $outside) { $null = Refill $f }
        Cmd 'tp @s @e[tag=s,limit=1]' | Out-Null
        Animal 'food 0' | Out-Null
        $eaten = 0
        $out = 0
        foreach ($poll in 1..15) {
            Ctl wait 80 | Out-Null
            $eaten += Refill $inside
            foreach ($f in $outside) { $out += Refill $f }
        }
        Note "grass eaten: $eaten inside, $out outside; sheep $(Tagged 's' 'Pos'), food $(Food-Of 's')"
        $checks['123 ground pen: the sheep grazes inside and never outside'] = $eaten -gt 0 -and $out -eq 0 -and (Food-Of 's') -gt 0.01
        Cmd 'tp @s -13 104 8 180 30' | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot 'look-123-ground-sheep'
    }

    Run-Group '123 ground pen: trough' 120 {
        $wheat = Chest-Count 'wheat'
        Cmd 'setblock -15 100 1 foundry_settlements:feed_trough' | Out-Null
        Cmd 'tp @s -15 100 -1' | Out-Null
        Hold ''
        $checks['123 ground pen: the handler fills the trough'] = Wait-Until {
            Ctl interact -15 100 1 | Out-Null
            Ctl wait 10 | Out-Null
            (Said 'Feed trough: [1-9]\d*/') -gt 0 -and (Chest-Count 'wheat') -lt $wheat
        } 1200 40
        Say 'foundry menu pens' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot 'look-123-ground-pens-page'
        Close-Screen
    }

    Run-Group '123 ground pen: hunt' 150 {
        Say "foundry priority $($crew[1]) hunt 1" | Out-Null
        Say "foundry skill set $($crew[1]) hunt 20" | Out-Null
        # Neither is marked: a mark on a penned wild animal is an order for the handler to slaughter it.
        Summon 'cow' -11 1 'w_in' ',NoAI:1b'
        Summon 'cow' -3 6 'w_out' ',NoAI:1b'
        Cmd 'tp @s -6 100 12 160 20' | Out-Null
        $hunted = Wait-Until { (Count-Of '@e[tag=w_out]') -eq 0 -or (Tagged 'w_out' 'Tags') -match 'foundry\.corpse' } 1800 40
        Ctl wait 200 | Out-Null
        $spared = (Count-Of '@e[tag=w_in]') -eq 1 -and (Tagged 'w_in' 'Health') -match '10\.0f' -and (Tagged 'w_in' 'Tags') -notmatch 'foundry\.corpse'
        if (-not $hunted -or -not $spared) { Say 'foundry roster' | Out-Null; Note "inside: $(Tagged 'w_in' 'Health')" }
        Evidence-Shot 'look-123-ground-hunt'
        $checks['123 ground pen: the wild cow outside is hunted, the one inside is not'] = $hunted -and $spared
    }
}

if ($part -eq '3') {
    function Health { if ((Text 'data get entity @s Health') -notmatch ': ([0-9.]+)f') { throw 'No health' }; [double] $Matches[1] }
    # The lowest health seen over `ticks`, sampled often enough that healing cannot hide a hit.
    function Lowest([int] $ticks) {
        $low = Health
        for ($spent = 0; $spent -lt $ticks; $spent += 10) { Ctl wait 10 | Out-Null; $low = [math]::Min($low, (Health)) }
        $low
    }
    function Downed([string] $tag) { (Tagged $tag 'Tags') -match 'foundry\.downed' }
    function Game-Time { [long] (Cmd 'time query gametime').result }
    function Beside-Mob {
        if ((Tagged 't_mob' 'Pos') -notmatch '\[(-?[0-9.]+)d, (-?[0-9.]+)d, (-?[0-9.]+)d\]') { throw 'No zombie position' }
        $z = [double] $Matches[3] - 1.5
        # The platform ends at z -30.
        if ($z -lt -29) { $z += 3 }
        Cmd "tp @s $($Matches[1]) 100 $z" | Out-Null
        Ctl wait 5 | Out-Null
    }
    function Punch {
        Beside-Mob
        $zombie = @((Ctl entities 4 minecraft:zombie | ConvertFrom-Json).entities | Sort-Object distance)[0]
        if (-not $zombie) { throw 'No zombie in reach to punch' }
        Ctl attack $zombie.id | Out-Null
    }
    function Fire([string] $tag) { if ((Tagged $tag 'Fire') -notmatch ': (-?\d+)s') { throw "No Fire value for $tag" }; [int] $Matches[1] }

    Run-Group 'M1 guards' 20 {
        $checks['M1 the creeper default is neutral'] = (Say 'foundry config mob minecraft:creeper') -match 'behaviour=neutral, spawn: natural=on, spawner=on, event=on'
        try { Say 'foundry config mob minecraft:player behaviour harmless' | Out-Null } catch { $checks['M1 a player rule is refused'] = "$_" -match 'cannot be changed' }
    }

    # On the superflat ground at night, away from the pad; other night monsters prove that spawning runs.
    Run-Group 'M1 spawn switch' 90 {
        Say 'foundry config mob minecraft:zombie spawn natural off' | Out-Null
        Cmd 'tp @s 60 -60 60' | Out-Null
        Ctl wait 60 | Out-Null
        Try-Cmd 'kill @e[type=minecraft:zombie]'
        Cmd 'time set 18000' | Out-Null
        Cmd 'gamerule spawn_mobs true' | Out-Null
        Ctl wait 600 | Out-Null
        $others = (Count-Of '@e[type=minecraft:skeleton]') + (Count-Of '@e[type=minecraft:spider]') + (Count-Of '@e[type=minecraft:creeper]')
        $zombies = Count-Of '@e[type=minecraft:zombie]'
        Cmd 'gamerule spawn_mobs false' | Out-Null
        Note "night spawns: $others other monsters, $zombies zombies"
        $checks['M1 natural zombies stop'] = $others -ge 5 -and $zombies -eq 0
        Cmd 'summon minecraft:zombie 63 -60 60 {NoAI:1b}' | Out-Null
        $summoned = Count-Of '@e[type=minecraft:zombie]'
        Hold 'zombie_spawn_egg'
        Ctl interact 60 -61 62 up | Out-Null
        Ctl wait 20 | Out-Null
        $checks['M1 summon and egg still spawn'] = $summoned -eq $zombies + 1 -and (Count-Of '@e[type=minecraft:zombie]') -eq $summoned + 1
    }
    try { Cmd 'gamerule spawn_mobs false' | Out-Null } catch { Note "setup: $_" }
    foreach ($kind in 'zombie', 'skeleton', 'spider', 'creeper', 'slime', 'enderman', 'witch') { Try-Cmd "kill @e[type=minecraft:$kind]" }
    Try-Cmd 'time set 1000'
    Cmd 'tp @s 0 101 0' | Out-Null
    Ctl wait 60 | Out-Null
    Say 'foundry config mob minecraft:zombie spawn natural default' | Out-Null

    Run-Group 'T1 hand, bone and born tame' 90 {
        Summon 'cow' 2 0 't_tame' ',NoAI:1b'
        Beside 2 0
        Hold 'wheat'
        Use-On 'cow' -Sneak
        $checks['T1 a hand-tamed cow'] = (Tagged 't_tame' 'Tags') -match 'foundry\.tamed'
        Summon 'wolf' 14 -10 't_bone' ',NoAI:1b'
        Beside 14 -10
        Hold 'bone'
        foreach ($try in 1..30) {
            if ((Tagged 't_bone' 'Tags') -match 'foundry\.tamed') { break }
            Use-On 'wolf'
        }
        $checks['T1 a wolf tamed by bone is adopted'] = Wait-Until { (Tagged 't_bone' 'Tags') -match 'foundry\.tamed' } 200 20
        foreach ($parent in @(@('t_dad', 0), @('t_mum', 2))) {
            Summon 'cow' $parent[1] 18 $parent[0]
            Cmd "tp @s @e[tag=$($parent[0]),limit=1]" | Out-Null
            Animal 'tame' | Out-Null
        }
        Hold 'wheat'
        Cmd 'tp @s 1 100 16' | Out-Null
        Ctl wait 40 | Out-Null
        foreach ($cow in @((Ctl entities 6 minecraft:cow | ConvertFrom-Json).entities)) {
            Ctl look-at entity $cow.id | Out-Null
            Ctl interact-entity $cow.id | Out-Null
            Ctl wait 10 | Out-Null
        }
        $calf = '@e[type=minecraft:cow,tag=!t_dad,tag=!t_mum,tag=!t_tame,x=1,y=100,z=18,distance=..10,limit=1]'
        $born = Wait-Until { (Count-Of $calf) -eq 1 } 600 20
        $checks['T1 a calf of tamed cows is born tame'] = $born -and (Text "data get entity $calf Tags") -match 'foundry\.tamed'
    }

    # Survival, so that a refused attempt that ate the food would show.
    Run-Group 'T1 cooldown' 45 {
        try {
            Say 'foundry config player_tame_skill 0' | Out-Null
            Cmd 'gamemode survival' | Out-Null
            foreach ($i in 0..3) {
                $x = -12 - 9 * ($i % 2)
                $z = -12 - 9 * [math]::Floor($i / 2)
                Summon 'horse' $x $z "t_horse$i" ',NoAI:1b'
                Beside $x $z
                Hold 'apple'
                $lost = Said 'Horse was not won over'
                Use-On 'horse' -Sneak
                if ((Said 'Horse was not won over') -le $lost) { continue }
                $left = Item-Count 'apple'
                Use-On 'horse' -Sneak
                $checks['T1 the cooldown refuses and keeps the food'] = $left -lt 16 -and (Item-Count 'apple') -eq $left -and (Said 'Horse is not ready to be tamed again yet') -gt 0
                break
            }
        } finally {
            Cmd 'gamemode creative' | Out-Null
            Say 'foundry config player_tame_skill 20' | Out-Null
        }
    }

    # A wild pig beside the tamed one proves that lightning converts here.
    Run-Group 'T1 lightning' 30 {
        Summon 'pig' -10 8 't_zap' ',NoAI:1b'
        Beside -10 8
        Animal 'tame' | Out-Null
        foreach ($effect in 'resistance', 'fire_resistance') { Cmd "effect give @e[tag=t_zap] minecraft:$effect 30 4 true" | Out-Null }
        Summon 'pig' -22 8 't_wild' ',NoAI:1b'
        Cmd 'summon minecraft:lightning_bolt -10 100 8' | Out-Null
        Cmd 'summon minecraft:lightning_bolt -22 100 8' | Out-Null
        Ctl wait 40 | Out-Null
        $checks['T1 lightning does not convert a tamed pig'] = (Count-Of '@e[tag=t_zap,type=minecraft:pig]') -eq 1 -and (Count-Of '@e[type=minecraft:zombified_piglin]') -eq 1
        Try-Cmd 'kill @e[type=minecraft:zombified_piglin]'
    }

    # A wild zombie in the same sun is the control for burning and for despawning.
    Run-Group 'T1 undead' 45 {
        try {
            Cmd 'time set 6000' | Out-Null
            Summon 'zombie' 20 -8 't_dead' ',NoAI:1b'
            Beside 20 -8
            Animal 'tame' | Out-Null
            Summon 'zombie' 20 -22 't_sun' ',NoAI:1b'
            Ctl wait 80 | Out-Null
            $checks['T1 a tamed zombie does not burn'] = (Fire 't_sun') -gt 0 -and (Fire 't_dead') -le 0
            Ctl wait 120 | Out-Null
            Note "tamed zombie after 200 ticks in the sun: $(Tagged 't_dead' 'Health')"
            $checks['T1 a tamed zombie is not hurt by the sun'] = (Fire 't_sun') -gt 0 -and (Tagged 't_dead' 'Health') -match ': 20\.0f'
            Say 'foundry config tamed_undead_burn true' | Out-Null
            Ctl wait 80 | Out-Null
            $checks['T1 tamed_undead_burn lets it burn'] = (Fire 't_dead') -gt 0
            Say 'foundry config tamed_undead_burn false' | Out-Null
            # Sunrise's AI tick repeats the despawn check without the MobDespawn hook, so the mod's Deny is lost on Peaceful.
            Note 'ANIMALS T1 a tamed zombie does not despawn: NOT RUN, named as a Sunrise bug (MISSING-APIS)'
        } finally {
            # "Already set to Easy" is an error too.
            Try-Cmd 'difficulty easy'
            Try-Cmd 'kill @e[type=minecraft:zombie]'
            Try-Cmd 'time set 1000'
        }
    }

    Run-Group 'T1 release' 20 {
        Cmd 'tp @s @e[tag=t_mum,limit=1]' | Out-Null
        if ((Tagged 't_mum' 'Tags') -notmatch 'foundry\.tamed') { throw 'The cow is not tamed' }
        Animal 'release' | Out-Null
        $checks['T1 release drops the tame'] = (Tagged 't_mum' 'Tags') -notmatch 'foundry\.tamed' -and (Owner-Of 't_mum') -eq ''
    }

    Run-Group 'A1 kill and bed' 60 {
        try {
            Say 'foundry config animal_death_down_percent 100' | Out-Null
            Summon 'cow' 24 8 't_hit' ',NoAI:1b'
            Summon 'cow' 24 16 't_cmd' ',NoAI:1b'
            Cmd 'damage @e[tag=t_hit,limit=1] 100 minecraft:mob_attack' | Out-Null
            Cmd 'kill @e[tag=t_cmd]' | Out-Null
            Ctl wait 10 | Out-Null
            $checks['A1 kill bypasses the knock-out'] = (Downed 't_hit') -and ((Count-Of '@e[tag=t_cmd]') -eq 0 -or -not (Downed 't_cmd'))
        } finally { Say 'foundry config animal_death_down_percent 0' | Out-Null }
        Say 'foundry config animal_downed_seconds 20' | Out-Null
        Cmd 'setblock 26 100 -2 foundry_settlements:animal_bed' | Out-Null
        Summon 'cow' 26.5 -1.5 't_bed' ',NoAI:1b'
        Summon 'cow' 26.5 24 't_floor' ',NoAI:1b'
        $start = @{}
        $slept = @{}
        foreach ($cow in @(@('t_bed', -1.5), @('t_floor', 24))) {
            Beside 26.5 $cow[1]
            $start[$cow[0]] = Game-Time
            Animal 'down' | Out-Null
            if (-not (Downed $cow[0])) { throw "$($cow[0]) is not downed" }
        }
        $null = Wait-Until {
            foreach ($tag in 't_bed', 't_floor') { if (-not $slept[$tag] -and -not (Downed $tag)) { $slept[$tag] = (Game-Time) - $start[$tag] } }
            $slept.Count -eq 2
        } 600 10
        Note "ticks downed: bed $($slept['t_bed']), floor $($slept['t_floor'])"
        $checks['A1 an animal bed wakes twice as fast'] = $slept.Count -eq 2 -and $slept['t_bed'] -le 300 -and $slept['t_floor'] -ge 360
    }

    Run-Group 'M1 neutral and harmless' 100 {
        try {
            Cmd 'time set 18000' | Out-Null
            Say 'foundry config mob minecraft:zombie behaviour neutral' | Out-Null
            Cmd 'tp @s 0.5 100 -22 0 20' | Out-Null
            Cmd 'gamemode survival' | Out-Null
            Try-Cmd 'effect clear @s'
            Cmd 'effect give @s minecraft:instant_health 1 4' | Out-Null
            Hold ''
            Summon 'zombie' 0.5 -20 't_mob' ',PersistenceRequired:1b'
            $checks['M1 a neutral zombie does not attack'] = (Lowest 600) -ge 20
            $before = Tagged 't_mob' 'Health'
            Punch
            Ctl wait 5 | Out-Null
            Note "punch: $before -> $(Tagged 't_mob' 'Health')"
            $checks['M1 a hit provokes it'] = (Lowest 100) -lt 20
            Note "after the punch: player $(Health), zombie $(Tagged 't_mob' 'Pos'), difficulty $((Cmd 'difficulty').chat -join ' ')"
            # Out of reach for the wait: a zombie does not target a creative player, and on a pillar the
            # player was knocked off and died. The provocation itself runs on.
            Cmd 'gamemode creative' | Out-Null
            Ctl wait 700 | Out-Null
            Cmd 'gamemode survival' | Out-Null
            Cmd 'effect give @s minecraft:instant_health 1 4' | Out-Null
            Beside-Mob
            $checks['M1 the provocation expires'] = $checks['M1 a hit provokes it'] -and (Lowest 200) -ge 20
            Say 'foundry config mob minecraft:zombie behaviour harmless' | Out-Null
            Punch
            $checks['M1 a harmless zombie does not attack'] = $checks['M1 a hit provokes it'] -and (Lowest 200) -ge 20
        } finally {
            Cmd 'gamemode creative' | Out-Null
            Try-Cmd 'kill @e[type=minecraft:zombie]'
            Try-Cmd 'time set 1000'
        }
    }

    Run-Group 'reload' 75 {
        Say 'foundry config mob minecraft:zombie behaviour harmless' | Out-Null
        Say 'foundry config animal_downed_seconds 120' | Out-Null
        Summon 'cow' -26 12 't_keep' ',NoAI:1b'
        Beside -26 12
        Animal 'tame' | Out-Null
        Summon 'cow' -26 24 't_reload'
        Beside -26 24
        Animal 'down' | Out-Null
        Ctl wait 20 | Out-Null
        if (-not (Downed 't_reload') -or (Owner-Of 't_keep') -ne 'Colony') { throw 'Nothing to reload' }
        Summon 'cow' -26 18 't_body' ',NoAI:1b'
        Cmd 'damage @e[tag=t_body,limit=1] 100' | Out-Null
        Ctl wait 40 | Out-Null
        # A downed or dead cow's box is 0.5 high, a standing one's 1.4: only a standing one reaches y 100.7.
        function Over([string] $tag, [int] $z) { Count-Of "@e[tag=$tag,x=-26,y=100.7,z=$z,dx=0,dy=0,dz=0]" }
        function Lies([string] $tag, [int] $z) { (Count-Of "@e[tag=$tag]") -eq 1 -and (Over $tag $z) -eq 0 }
        $laid = (Over 't_keep' 12) -eq 1 -and (Lies 't_reload' 24) -and (Tagged 't_body' 'Tags') -match 'foundry\.corpse' -and (Lies 't_body' 18)
        Note "before the reload: standing cow over 100.7 $(Over 't_keep' 12), downed $(Over 't_reload' 24), body $(Over 't_body' 18)"
        $lay = (Tagged 't_reload' 'Pos') -replace '^.*data: '
        Note "lying at $lay before the reload"
        Ctl pause | Out-Null
        Ctl click-button 'Save and Quit' | Out-Null
        Ctl wait-for screen title --timeout 60 | Out-Null
        Ctl open $world | Out-Null
        Ctl wait-ready 90 | Out-Null
        Note "after the reload +0: $(Tagged 't_reload' 'Pos')"
        function Held { "tags $(Tagged 't_reload' 'Tags') | saved $(Tagged 't_reload' '"sunrise:attachments".sunrise')" }
        try { Note "after the reload +0: $(Held)" } catch { Note "after the reload +0: $_" }
        Cmd 'tp @s -26 100 21 0 30' | Out-Null
        foreach ($i in 1..5) { Ctl wait 40 | Out-Null; Note "after the reload +$($i * 40): $(Tagged 't_reload' 'Pos')" }
        try { Note "after the reload +200: $(Held)" } catch { Note "after the reload +200: $_" }
        Evidence-Shot 'look-117-downed-after-reload'
        Cmd 'tp @s -26 100 21 180 30' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot 'look-118-body-after-reload'
        $checks['A1 downed survives a reload'] = (Downed 't_reload') -and ((Tagged 't_reload' 'Pos') -replace '^.*data: ') -eq $lay
        Note "after the reload: standing cow over 100.7 $(Over 't_keep' 12), downed $(Over 't_reload' 24), body $(Over 't_body' 18)"
        $checks['A1 downed still lies after a reload'] = $laid -and (Over 't_keep' 12) -eq 1 -and (Lies 't_reload' 24)
        $checks['A2 a body still lies after a reload'] = $laid -and (Over 't_keep' 12) -eq 1 -and (Lies 't_body' 18)
        $checks['T1 tamed survives a reload'] = (Tagged 't_keep' 'Tags') -match 'foundry\.tamed' -and (Owner-Of 't_keep') -eq 'Colony'
        $checks['M1 the rule survives a reload'] = (Say 'foundry config mob minecraft:zombie') -match 'behaviour=harmless, spawn: natural=on, spawner=on, event=on'
        Say 'foundry config mob minecraft:zombie behaviour default' | Out-Null
        $checks['M1 default restores vanilla'] = (Say 'foundry config mob minecraft:zombie') -match 'behaviour=vanilla'
    }
}

if ($part -eq '4') {
    Run-Group 'T1 hostile refusal' 45 {
        Try-Cmd 'difficulty easy'
        Summon 'spider' 2 0 't_spider' ',NoAI:1b'
        Beside 2 0
        Hold 'spider_eye'
        Use-On 'spider' -Sneak
        $said = "$(Ctl messages 6)"
        Note $said
        $checks['T1 a standing hostile mob is not tamed'] = $said -match 'can only be tamed while downed|cannot be tamed yet' -and (Tagged 't_spider' 'Tags') -notmatch 'foundry\.tamed' -and (Item-Count 'spider_eye') -eq 16
        Cmd 'kill @e[type=minecraft:spider]' | Out-Null
    }

    # A pig that always strikes back: a data pack in the world raises its wildness and revenge chance.
    Run-Group 'T1 revenge' 90 {
        $pack = Join-Path (Join-Path (Join-Path $instance 'saves') $world) 'datapacks/revenge-test'
        New-Item -ItemType Directory -Force (Join-Path $pack 'data/foundry_settlements/data_maps/entity_type') | Out-Null
        Set-Content -Encoding ascii (Join-Path $pack 'pack.mcmeta') '{"pack":{"description":"revenge test","min_format":121,"max_format":121}}'
        Set-Content -Encoding ascii (Join-Path $pack 'data/foundry_settlements/data_maps/entity_type/animal.json') '{"values":{"minecraft:pig":{"wildness":0.99,"revenge_tame":1.0,"foods":["minecraft:carrot"]}}}'
        Try-Cmd 'reload'
        Ctl wait 100 | Out-Null
        foreach ($rule in 'tame_revenge_percent 100', 'player_tame_skill 0') { Say "foundry config $rule" | Out-Null }
        try {
            Try-Cmd 'effect clear @s'
            Cmd 'effect give @s minecraft:resistance 600 2 true' | Out-Null
            Cmd 'effect give @s minecraft:instant_health 1 4 true' | Out-Null
            Cmd 'gamemode survival' | Out-Null
            Ctl wait 20 | Out-Null
            Summon 'pig' -10 -10 't_wild'
            Cmd 'tp @e[tag=t_wild] -10 100 -10' | Out-Null
            Beside -10 -10
            Hold 'carrot'
            if ((Text 'data get entity @s Health') -notmatch ': ([0-9.]+)f') { throw 'No health' }
            $before = [double] $Matches[1]
            Use-On 'pig' -Sneak
            $said = "$(Ctl messages 8)"
            Note $said
            Note "game time $((Cmd 'time query gametime').result); the pig after the attempt: $(Say 'foundry debug animal t_wild')"
            $low = $before
            foreach ($i in 1..40) {
                Ctl wait 10 | Out-Null
                if ((Text 'data get entity @s Health') -notmatch ': ([0-9.]+)f') { throw 'No health' }
                $low = [math]::Min($low, [double] $Matches[1])
                if ($low -lt $before) { break }
            }
            Evidence-Shot 'look-120-revenge'
            Note "health before $before, lowest $low; pig at $(Tagged 't_wild' 'Pos')"
            $checks['T1 a failed taming turns the animal on the player'] = $said -match 'turns on you' -and $low -lt $before -and (Tagged 't_wild' 'Tags') -notmatch 'foundry\.tamed'
        } finally {
            Cmd 'gamemode creative' | Out-Null
            Try-Cmd 'kill @e[type=minecraft:pig]'
            Say 'foundry config player_tame_skill 8' | Out-Null
        }
    }

    Run-Group 'T1 mooshroom' 45 {
        Summon 'mooshroom' 10 10 't_moo' ',NoAI:1b'
        Beside 10 10
        Animal 'tame' | Out-Null
        if ((Tagged 't_moo' 'Tags') -notmatch 'foundry\.tamed') { throw 'The mooshroom was not tamed' }
        Hold 'shears' 1
        Use-On 'mooshroom'
        Ctl wait 20 | Out-Null
        Evidence-Shot 'look-120-mooshroom'
        $checks['T1 a tamed mooshroom is not sheared into a cow'] = (Count-Of '@e[type=minecraft:mooshroom,tag=t_moo]') -eq 1 -and (Count-Of '@e[type=minecraft:cow,distance=..12]') -eq 0
    }
}

if ($part -eq '8') {
    function Downed([string] $tag) { (Tagged $tag 'Tags') -match 'foundry\.downed' }
    function Alive([string] $tag) { (Count-Of "@e[tag=$tag]") -eq 1 -and (Tagged $tag 'Tags') -notmatch 'foundry\.corpse' }
    function Health-Of([string] $selector) {
        if ((Text "data get entity $selector Health") -notmatch 'data: ([0-9.]+)f') { throw "No health of $selector" }
        [double] $Matches[1]
    }
    # A box from `y` up over the animal's square: only a body that reaches that high is counted.
    function Reaches([string] $tag, [double] $x, [double] $z, [double] $y) { Count-Of "@e[tag=$tag,x=$($x - 1),y=$y,z=$($z - 1),dx=1,dy=0,dz=1]" }
    function Blow([string] $tag, [string] $type) {
        $near = @((Ctl entities 6 "minecraft:$type" | ConvertFrom-Json).entities | Sort-Object distance)
        if (-not $near.Count) { throw "No $type within reach" }
        Ctl look-at entity $near[0].id | Out-Null
        Ctl wait 3 | Out-Null
        Ctl attack $near[0].id | Out-Null
        Ctl wait 25 | Out-Null
    }
    function Strike([string] $tag, [string] $type) {
        foreach ($i in 1..6) {
            Blow $tag $type
            if (-not (Alive $tag) -or (Downed $tag)) { return }
        }
    }
    foreach ($rule in 'animal_death_down_percent 100', 'animal_downed_seconds 20') { Say "foundry config $rule" | Out-Null }

    Run-Group 'A1 a blow, the block and waking' 90 {
        Summon 'cow' 2 0 't_blow' ',NoAI:1b'
        Beside 2 0
        Hold 'bucket' 1
        Use-On 'cow'
        $milked = (Item-Count 'milk_bucket') -eq 1
        Hold ''
        Hold 'diamond_sword' 1
        Strike 't_blow' 'cow'
        $down = (Alive 't_blow') -and (Downed 't_blow') -and (Health-Of '@e[tag=t_blow,limit=1]') -eq 1
        $checks['A1 a sword blow that would kill knocks a cow out'] = $down
        Evidence-Shot 'look-a1-sword-down'
        Hold ''
        Hold 'bucket' 1
        Use-On 'cow'
        $milk = Item-Count 'milk_bucket'
        Hold 'wheat'
        Use-On 'cow'
        $love = Tagged 't_blow' 'InLove'
        Note "control milked $milked, downed milk buckets $milk, $love"
        $checks['A1 a downed cow is not milked or bred'] = $down -and $milked -and $milk -eq 0 -and $love -match 'data: 0$'
        $woke = $down -and (Wait-Until { -not (Downed 't_blow') } 600 20)
        Ctl wait 20 | Out-Null
        $checks['A1 it wakes with health and stands'] = $woke -and (Health-Of '@e[tag=t_blow,limit=1]') -ge 3 -and (Reaches 't_blow' 2.5 0.5 100.7) -eq 1
        Cmd 'kill @e[tag=t_blow]' | Out-Null
    }
    Run-Group 'A1 already downed, and blunt at 0 percent' 90 {
        Summon 'cow' 8 0 't_fin' ',NoAI:1b'
        Beside 8 0
        Animal 'down' | Out-Null
        Ctl wait 20 | Out-Null
        $was = Downed 't_fin'
        # Downed by command it keeps all its health; at 1 the one blow is a lethal one.
        Cmd 'data merge entity @e[tag=t_fin,limit=1] {Health:1f}' | Out-Null
        Hold ''
        Hold 'diamond_sword' 1
        Blow 't_fin' 'cow'
        $checks['A1 a blow on a downed animal kills it'] = $was -and -not (Alive 't_fin')
        Try-Cmd 'kill @e[tag=t_fin]'
        foreach ($rule in 'animal_death_down_percent 0', 'animal_low_health_down_percent 0') { Say "foundry config $rule" | Out-Null }
        try {
            Summon 'cow' 14 0 't_sharp' ',NoAI:1b'
            Beside 14 0
            Strike 't_sharp' 'cow'
            $killed = -not (Alive 't_sharp') -and ((Count-Of '@e[tag=t_sharp]') -eq 0 -or -not (Downed 't_sharp'))
            Summon 'cow' 20 0 't_blunt' ',NoAI:1b'
            Beside 20 0
            Hold ''
            Hold 'iron_shovel' 1
            Strike 't_blunt' 'cow'
            Note "sword killed $killed, shovel: alive $(Alive 't_blunt') downed $(Downed 't_blunt')"
            $checks['A1 at 0 percent a sword kills and a shovel knocks out'] = $killed -and (Alive 't_blunt') -and (Downed 't_blunt')
        } finally {
            Say 'foundry config animal_death_down_percent 100' | Out-Null
        }
        Try-Cmd 'kill @e[tag=t_blunt]'
    }
    Hold ''
    Run-Group 'A1 species' 150 {
        Say 'foundry config animal_downed_seconds 300' | Out-Null
        $probe = @(
            @('cow', -20, 't_calf', ',NoAI:1b,Age:-24000', 100.6), @('sheep', -14, 't_wool', ',NoAI:1b,Color:14', 100.7),
            @('mooshroom', -8, 't_shroom', ',NoAI:1b', 100.7), @('horse', -2, 't_horse', ',NoAI:1b,Tame:1b', 100.9),
            @('chicken', 4, 't_hen', ',NoAI:1b', 100.6))
        $low = $true
        foreach ($one in $probe) {
            $kind, $x, $tag, $extra, $top = $one
            Summon $kind $x 8 $tag $extra
            if ($kind -eq 'horse') { Cmd "item replace entity @e[tag=$tag] saddle with minecraft:saddle" | Out-Null }
            Beside $x 8
            $before = Reaches $tag ($x + 0.5) 8.5 $top
            if ($kind -eq 'chicken') { $egg = Tagged $tag 'EggLayTime' }
            Animal 'down' | Out-Null
            Ctl wait 30 | Out-Null
            $after = Reaches $tag ($x + 0.5) 8.5 $top
            Note "$kind : stood over $top $before, downed $(Downed $tag), over it downed $after"
            $low = $low -and $before -eq 1 -and (Downed $tag) -and $after -eq 0
            Evidence-Shot "look-a1-$kind"
            Cmd "tp @s $($x - 2) 100 8.5 -90 30" | Out-Null
            Ctl wait 10 | Out-Null
            Evidence-Shot "look-a1-$kind-side"
        }
        $checks['A1 young, sheep, mooshroom, horse and chicken lie low'] = $low
        $held = Tagged 't_hen' 'EggLayTime'
        Beside 4 8
        Animal 'wake' | Out-Null
        Ctl wait 20 | Out-Null
        $freed = Tagged 't_hen' 'EggLayTime'
        Note "egg timer before $egg, downed $held, woken $freed"
        $checks['A1 a downed chicken lays no egg until it wakes'] = $held -match 'data: 21474\d{5}$' -and $freed -match 'data: (\d+)$' -and [long] $Matches[1] -le 12000 -and -not (Downed 't_hen')
        Summon 'camel' 12 8 't_camel' ',NoAI:1b'
        Beside 12 8
        Animal 'down' | Out-Null
        Ctl wait 60 | Out-Null
        $sat = Tagged 't_camel' 'LastPoseTick'
        $was = Downed 't_camel'
        Evidence-Shot 'look-a1-camel'
        Animal 'wake' | Out-Null
        Ctl wait 80 | Out-Null
        $stood = Tagged 't_camel' 'LastPoseTick'
        Note "camel downed $was, pose tick $sat, woken $stood"
        $checks['A1 a downed camel sits and stands again'] = $was -and $sat -match 'data: -\d+L$' -and $stood -match 'data: \d+L$'
        Try-Cmd 'kill @e[tag=t_calf]'
    }
    Run-Group 'A1 downed hostiles and the fall' 150 {
        Say 'foundry config animal_downed_seconds 120' | Out-Null
        Try-Cmd 'difficulty easy'
        Try-Cmd 'effect clear @s'
        Cmd 'effect give @s minecraft:resistance 600 2 true' | Out-Null
        try {
            Cmd 'time set 18000' | Out-Null
            Summon 'spider' -20 -10 't_web' ',PersistenceRequired:1b'
            Beside -20 -10
            Animal 'down' | Out-Null
            $lay = (Tagged 't_web' 'Pos') -replace '^.*data: '
            Cmd 'gamemode survival' | Out-Null
            $mine = Health-Of '@s'
            Ctl wait 200 | Out-Null
            $now = Health-Of '@s'
            Note "spider downed $(Downed 't_web') at $lay then $((Tagged 't_web' 'Pos') -replace '^.*data: '), my health $mine -> $now"
            $checks['A1 a downed spider does not attack'] = (Downed 't_web') -and $now -ge $mine -and ((Tagged 't_web' 'Pos') -replace '^.*data: ') -eq $lay
            Evidence-Shot 'look-a1-spider'
        } finally {
            Cmd 'gamemode creative' | Out-Null
            Try-Cmd 'kill @e[type=minecraft:spider]'
            Cmd 'time set 1000' | Out-Null
        }
        Summon 'zombie' -10 -10 't_dead' ',PersistenceRequired:1b,IsBaby:0b'
        Beside -10 -10
        Animal 'down' | Out-Null
        Summon 'zombie' -10 -20 't_burns' ',NoAI:1b,PersistenceRequired:1b,IsBaby:0b'
        $had = Health-Of '@e[tag=t_dead,limit=1]'
        Ctl wait 200 | Out-Null
        $burns = Tagged 't_burns' 'Fire'
        Note "downed zombie health $had -> $(Health-Of '@e[tag=t_dead,limit=1]'), $(Tagged 't_dead' 'Fire'); standing one $burns"
        $checks['A1 a downed zombie does not burn'] = (Downed 't_dead') -and (Health-Of '@e[tag=t_dead,limit=1]') -ge $had -and (Tagged 't_dead' 'Fire') -match 'data: (0|-\d+)s$' -and $burns -match 'data: [1-9]\d*s$'
        Evidence-Shot 'look-a1-zombie'
        Try-Cmd 'kill @e[type=minecraft:zombie]'
        Summon 'sheep' 6 -10 't_prey' ',NoAI:1b'
        Beside 6 -10
        Animal 'down' | Out-Null
        $prey = Health-Of '@e[tag=t_prey,limit=1]'
        Summon 'wolf' 8 -10 't_hunter' ',PersistenceRequired:1b'
        Ctl wait 400 | Out-Null
        $left = (Alive 't_prey') -and (Downed 't_prey') -and (Health-Of '@e[tag=t_prey,limit=1]') -eq $prey
        # The control: the same wolf goes for the same sheep once it stands.
        Cmd 'tp @s 6.5 100 -9.5 0 90' | Out-Null
        Animal 'wake' | Out-Null
        $stands = -not (Downed 't_prey')
        $bit = Wait-Until { (Count-Of '@e[tag=t_prey]') -eq 0 -or (Health-Of '@e[tag=t_prey,limit=1]') -lt $prey } 600 20
        Note "downed sheep left alone $left, woken $stands, the wolf bit it standing $bit"
        $checks['A1 a wolf leaves a downed sheep alone'] = $left -and $stands -and $bit
        Try-Cmd 'kill @e[tag=t_hunter]'
        Cmd 'summon minecraft:cow 20 125 -10 {Tags:["t_fall"]}' | Out-Null
        Ctl wait 100 | Out-Null
        Beside 20 -10
        $checks['A1 a lethal fall knocks out in its own tick'] = (Alive 't_fall') -and (Downed 't_fall') -and (Health-Of '@e[tag=t_fall,limit=1]') -eq 1
        Note "fallen cow: alive $(Alive 't_fall'), at $((Tagged 't_fall' 'Pos') -replace '^.*data: ')"
        Evidence-Shot 'look-a1-fall'
        Cmd 'setblock 26 100 -10 minecraft:fire' | Out-Null
        Cmd 'summon minecraft:cow 26.5 100 -9.5 {Tags:["t_fire"],NoAI:1b,Health:2f}' | Out-Null
        $burnt = Wait-Until { -not (Alive 't_fire') -or (Downed 't_fire') } 200 2
        Try-Cmd 'setblock 26 100 -10 minecraft:air'
        Try-Cmd 'data merge entity @e[tag=t_fire,limit=1] {Fire:0s}'
        Ctl wait 40 | Out-Null
        $checks['A1 a lethal fire knocks out in its own tick'] = $burnt -and (Alive 't_fire') -and (Downed 't_fire')
        Note "burnt cow: alive $(Alive 't_fire')"
    }
    Run-Group 'M1 neutral creeper' 45 {
        Try-Cmd 'effect clear @s'
        Summon 'creeper' -20 20 't_hiss' ',PersistenceRequired:1b'
        Beside -20 20
        try {
            Cmd 'gamemode survival' | Out-Null
            $mine = Health-Of '@s'
            Ctl wait 200 | Out-Null
            $now = Health-Of '@s'
            Note "creeper $(Count-Of '@e[tag=t_hiss]'), my health $mine -> $now, $(Say 'foundry config mob minecraft:creeper')"
            $checks['M1 a neutral creeper stays quiet beside the player'] = (Count-Of '@e[tag=t_hiss]') -eq 1 -and $now -ge $mine -and $mine -gt 0
        } finally {
            Cmd 'gamemode creative' | Out-Null
            Try-Cmd 'kill @e[type=minecraft:creeper]'
        }
    }
}

try {
    foreach ($rule in 'animal_hunger_percent 100', 'animal_bonding true') { Say "foundry config $rule" | Out-Null }
} catch { Note "cleanup: $_" }
foreach ($k in $checks.Keys) { Note ("ANIMALS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
