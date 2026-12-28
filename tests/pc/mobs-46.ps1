# Selling to a mob seller, pets, the fox thief, beasts and the apiary (#46), run by pc-driver.ps1 on a flat world.
# Two runs, one per part, each within 10 minutes. $env:MOBS46_PART = 1 (cat, wolf, fox, witch sale; the default;
# with -ExtraSmods jade.smod built for the same pin the wolf's Jade line is read), 2 (sniffer, tamed ravager, apiary).
# Pack animals and the caravan llama are mobs-372.ps1. Screenshots must be looked at.

$part = if ($env:MOBS46_PART) { $env:MOBS46_PART } else { '1' }
$evidence = Join-Path $PSScriptRoot '../evidence/mobs-46'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$chest = '4 100 4'
$colonists = '@e[type=foundry_settlements:colonist]'
$narrateKey = 'key.keyboard.keypad.5'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
# A failing `execute if` is a failed command, so this asks with Ctl and returns the reply.
function Ask([string] $c) { (Ctl command $c | ConvertFrom-Json).chat -join ' ' }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Screen-Name { "$((Ctl screen | ConvertFrom-Json).screen)" }
function Close-Screen { Ctl close | Out-Null; Ctl wait 10 | Out-Null }
function Count-Of([string] $selector) {
    $answer = Ask "execute if entity $selector"
    if ($answer -match 'count: (\d+)') { return [int] $Matches[1] }
    if ($answer -match 'Test failed') { return 0 }
    throw "No count for ${selector}: $answer"
}
function Health-Of([string] $selector) {
    $answer = Ask "data get entity $selector Health"
    if ($answer -notmatch '(-?[\d.]+)f') { throw "No health for ${selector}: $answer" }
    [double] $Matches[1]
}
function Pos-Of([string] $selector) {
    $answer = Ask "data get entity $selector Pos"
    if ($answer -notmatch '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') { throw "No position for ${selector}: $answer" }
    , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
}
function Chest-Count([string] $item) {
    $total = 0
    foreach ($entry in [regex]::Matches((Ask "data get block $chest Items"), "\{[^{}]*`"$([regex]::Escape($item))`"[^{}]*\}")) {
        if ($entry.Value -match 'count: (\d+)') { $total += [int] $Matches[1] }
    }
    $total
}
function Held-Count([string] $item) { $a = Ask "clear @s $item 0"; if ($a -match 'Found (\d+) ') { [int] $Matches[1] } else { 0 } }
# Looks at a mob from a few blocks south of it.
function Face([string] $selector, [double] $back = 4) {
    $p = Pos-Of $selector
    Cmd "tp @s $($p[0]) $($p[1] + 1) $($p[2] + $back) 180 10" | Out-Null
    Ctl wait 30 | Out-Null
}
# What Jade shows for the mob in front, read with the narrator key.
function Jade-Box([string] $type, [string] $want) {
    $box = ''
    foreach ($try in 1..5) {
        $near = @((Ctl entities 12 $type | ConvertFrom-Json).entities | Sort-Object distance) | Select-Object -First 1
        if (-not $near) { Note "no $type near for the Jade box"; break }
        $p = $near.pos
        Go $p[0] $p[1] ($p[2] + 2.5) 180 20
        Ctl look-at entity $near.id | Out-Null
        Ctl wait 30 | Out-Null
        $was = @((Ctl narration | ConvertFrom-Json).recent) -join "`n"
        Ctl key $narrateKey down | Out-Null
        try { Ctl wait 4 | Out-Null } finally { Ctl key $narrateKey up | Out-Null }
        Ctl wait 6 | Out-Null
        $now = @((Ctl narration | ConvertFrom-Json).recent)
        if (($now -join "`n") -ne $was) { $box = $now[-1] }
        if ($box -match $want) { break }
    }
    Note "$type box: $box"
    $box
}
function Run-Group([string] $name, [scriptblock] $body) {
    try { & $body } catch { Note "group $name stopped: $_"; $checks["$name group ran to its end"] = $false }
    finally { try { Ctl close | Out-Null; Cmd 'gamemode creative' | Out-Null } catch { Note "group $name cleanup: $_" } }
}
function Recruit([int] $count) {
    $names = @()
    foreach ($i in 1..$count) {
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
        $names += $Matches[1]
    }
    foreach ($n in $names) { Say "foundry schedule $n day" | Out-Null }
    $names
}
function Selector([string] $name) { "@e[type=foundry_settlements:colonist,name=$name,limit=1]" }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'gamemode creative', 'difficulty peaceful') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Flat-Site
Go 0.5 100 0.5 0 0
Say 'foundry found MobTest' | Out-Null
Say 'foundry learn outpost' | Out-Null
$names = @(Recruit 2)
Cmd "setblock $chest minecraft:chest" | Out-Null
Say "foundry zone stockpile $chest $chest" | Out-Null
foreach ($n in $names) { Say "foundry priority $n haul 0" | Out-Null; Say "foundry priority $n build 0" | Out-Null }
Try-Cmd 'difficulty easy'
Try-Cmd 'effect give @s minecraft:resistance 600 4 true'
Try-Cmd 'effect give @s minecraft:night_vision 600 0 true'
Try-Cmd "effect give $colonists minecraft:resistance 600 4 true"

if ($part -eq '1') {
    Run-Group '46 pets' {
        $owner = $names[0]
        Cmd "tp $(Selector $owner) -10 100 6" | Out-Null
        $without = Say "foundry thoughts $owner"
        Cmd 'summon minecraft:cat -9 100 7 {PersistenceRequired:1b}' | Out-Null
        Go -8.5 100 8.5 135 25
        Say 'foundry animal tame' | Out-Null
        Try-Cmd 'data merge entity @e[type=minecraft:cat,limit=1] {NoAI:1b}'
        Try-Cmd "tp @e[type=minecraft:cat] $(Selector $owner)"
        Ctl wait 300 | Out-Null
        $with = Say "foundry thoughts $owner"
        $checks['46 a colonist beside a tamed cat thinks of it'] = $without -notmatch 'Cat about' -and $with -match 'Cat about'
        Face '@e[type=minecraft:cat,limit=1]' 3
        Evidence-Shot '10-cat-and-owner'
        Say "foundry menu $owner mood" | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '11-mood-cat-about'
        Close-Screen

        Ctl options-set narrator 3 | Out-Null
        Cmd 'summon minecraft:wolf -16 100 16 {PersistenceRequired:1b}' | Out-Null
        Go -15.5 100 18.5 180 25
        Say 'foundry animal tame' | Out-Null
        Ctl wait 100 | Out-Null
        Try-Cmd 'data merge entity @e[type=minecraft:wolf,limit=1] {NoAI:1b}'
        $box = Jade-Box 'minecraft:wolf' 'Carries more|Quick learner'
        Evidence-Shot '12-jade-wolf-trait'
        $checks['46 Jade shows a tamed wolf its trait'] = $box -match 'Carries more|Quick learner'
        Ctl options-set narrator 0 | Out-Null
    }

    Run-Group '46 fox thief' {
        Try-Cmd 'kill @e[type=minecraft:wolf]'
        Cmd "item replace block $chest container.0 with minecraft:bread 32" | Out-Null
        # Colonists stock their own packs from this chest first, so count from after that.
        Ctl wait 600 | Out-Null
        $bread = Chest-Count 'minecraft:bread'
        Cmd 'time set midnight' | Out-Null
        Cmd 'summon minecraft:fox 12 100 4 {PersistenceRequired:1b}' | Out-Null
        Go 8.5 101 9.5 180 25
        $took = Wait-Until { (Chest-Count 'minecraft:bread') -eq ($bread - 1) } 1200 20
        $mouth = Ask 'data get entity @e[type=minecraft:fox,limit=1] equipment'
        Note "bread $bread -> $(Chest-Count 'minecraft:bread'); fox holds: $mouth; messages: $(Ctl messages 8)"
        $checks['46 a fox takes one piece of food from the stockpile at night'] = $took -and $mouth -match 'minecraft:bread'
        Try-Cmd 'data merge entity @e[type=minecraft:fox,limit=1] {NoAI:1b}'
        Face '@e[type=minecraft:fox,limit=1]' 2.5
        Evidence-Shot '20-fox-with-bread'
        Ctl wait 200 | Out-Null
        $checks['46 a fox robs only once a night'] = (Chest-Count 'minecraft:bread') -eq ($bread - 1)
        Try-Cmd 'kill @e[type=minecraft:fox]'
    }

    Run-Group '46 witch sale' {
        Try-Cmd 'time set noon'
        Try-Cmd 'clear @s'
        Cmd 'summon minecraft:witch 16 100 16 {PersistenceRequired:1b,NoAI:1b}' | Out-Null
        foreach ($c in 'inventory.0 with minecraft:spider_eye 32', 'inventory.1 with minecraft:red_mushroom 32', 'inventory.2 with minecraft:brown_mushroom 32') { Cmd "item replace entity @s $c" | Out-Null }
        Go 16.5 100 18.5 180 10
        Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
        $near = @((Ctl entities 6 minecraft:witch | ConvertFrom-Json).entities | Sort-Object distance) | Select-Object -First 1
        if (-not $near) { throw 'No witch in reach' }
        Ctl look-at entity $near.id | Out-Null
        Ctl interact-entity $near.id | Out-Null
        Ctl wait 20 | Out-Null
        if ((Screen-Name) -ne 'container') { throw 'the witch opened no window' }
        $goods = { (Held-Count 'minecraft:spider_eye') + (Held-Count 'minecraft:red_mushroom') + (Held-Count 'minecraft:brown_mushroom') }
        $before = & $goods
        # Each visible row's "-" button (GUI x 383), then one row further down the list.
        foreach ($i in 0..11) {
            foreach ($row in 218, 238) { Ctl click-at 383 $row | Out-Null; Ctl wait 4 | Out-Null }
            if ($i -eq 0 -or $i -eq 4 -or $i -eq 8) { Evidence-Shot "30-witch-sale-rows-$i" }
            Ctl scroll-at 320 200 -1 | Out-Null
            Ctl wait 6 | Out-Null
        }
        Evidence-Shot '31-witch-sale-picked'
        Say 'foundry debug press Accept' | Out-Null
        Ctl wait 20 | Out-Null
        $after = & $goods
        $silver = Held-Count 'foundry_settlements:silver'
        Note "goods held $before -> $after, silver got $silver"
        $checks['46 selling to the witch takes the goods and pays silver'] = $after -lt $before -and $silver -gt 0
        Evidence-Shot '32-witch-sale-done'
        Close-Screen
    }
}

if ($part -eq '2') {
    Run-Group '46 passing sniffer' {
        $said = Say 'foundry event sniffer'
        Ctl wait 60 | Out-Null
        $count = Count-Of '@e[type=minecraft:sniffer]'
        $health = if ($count) { Health-Of '@e[type=minecraft:sniffer,limit=1]' } else { 0 }
        Note "sniffer: $said; $count, health $health"
        $checks['46 a passing sniffer arrives, hardy'] = $count -eq 1 -and $health -eq 100
        if ($count) { Face '@e[type=minecraft:sniffer,limit=1]' 6; Evidence-Shot '40-passing-sniffer' }
        Try-Cmd 'kill @e[type=minecraft:sniffer]'
        Ctl wait 5 | Out-Null
        # The extra loot as it lies, before anyone picks it up.
        $dropped = 0
        foreach ($i in 1..8) {
            if (-not (Count-Of '@e[type=minecraft:item,tag=!seen]')) { break }
            $item = Ask 'data get entity @e[type=minecraft:item,tag=!seen,limit=1] Item'
            Try-Cmd 'tag @e[type=minecraft:item,tag=!seen,limit=1] add seen'
            Note "on the ground: $item"
            if ($item -match 'minecraft:emerald' -and $item -match 'count: (\d+)') { $dropped += [int] $Matches[1] }
        }
        $checks['46 the passing sniffer leaves 12 to 24 emeralds'] = $dropped -ge 12 -and $dropped -le 24
        # The setup switched hauling off; one colonist takes it up for this.
        Say "foundry priority $($names[0]) haul 1" | Out-Null
        $stored = Wait-Until { (Chest-Count 'minecraft:emerald') -ge $dropped } 1200 40
        Say "foundry priority $($names[0]) haul 0" | Out-Null
        Note "emeralds: $dropped dropped, $(Chest-Count 'minecraft:emerald') in the stockpile; chest: $(Ask "data get block $chest Items")"
        $checks['46 the sniffer emeralds all reach the stockpile'] = $dropped -gt 0 -and $stored -and (Chest-Count 'minecraft:emerald') -eq $dropped
        # The same table keys carry every count of the mod: a silver ore gives 40.
        Cmd 'setblock -20 100 -20 foundry_settlements:silver_ore' | Out-Null
        Cmd 'setblock -20 100 -20 minecraft:air destroy' | Out-Null
        Ctl wait 5 | Out-Null
        $silver = Ask 'data get entity @e[type=minecraft:item,nbt={Item:{id:"foundry_settlements:silver"}},limit=1] Item.count'
        Note "silver ore: $silver"
        $checks['46 a broken silver ore drops its 40 silver'] = $silver -match ': 40\b'
    }

    Run-Group '46 tamed ravager' {
        # A loose ravager charges off at once, out of the command's reach: it waits without a mind until it is tame.
        Cmd 'summon minecraft:ravager -14 100 14 {PersistenceRequired:1b,NoAI:1b}' | Out-Null
        Go -13.5 100 17.5 180 20
        Ctl wait 40 | Out-Null
        # The command takes the nearest animal within 8 blocks, so say where both are.
        Note "ravagers $(Count-Of '@e[type=minecraft:ravager]'); ravager at $((Pos-Of '@e[type=minecraft:ravager,limit=1]') -join ' '), player at $((Pos-Of '@s') -join ' ')"
        Say 'foundry animal down' | Out-Null
        Ctl wait 40 | Out-Null
        Say 'foundry animal tame' | Out-Null
        Say 'foundry animal wake' | Out-Null
        Cmd 'data merge entity @e[type=minecraft:ravager,limit=1] {NoAI:0b}' | Out-Null
        Ctl wait 100 | Out-Null
        $mine = Health-Of '@s'
        Cmd 'summon minecraft:zombie -12 100 14 {PersistenceRequired:1b,equipment:{head:{id:"minecraft:iron_helmet"}}}' | Out-Null
        Cmd 'gamemode survival' | Out-Null
        # A killing blow may knock the zombie down instead: it then lies there, and the ravager leaves it alone.
        $fought = Wait-Until { (Count-Of '@e[type=minecraft:zombie,tag=!foundry.corpse,tag=!foundry.downed]') -eq 0 } 600 20
        $down = Count-Of '@e[type=minecraft:zombie,tag=foundry.downed]'
        Note "fight: won $fought, zombies down $down, bodies $(Count-Of '@e[type=minecraft:zombie,tag=foundry.corpse]')"
        $unhurt = (Health-Of '@s') -ge $mine
        Cmd 'gamemode creative' | Out-Null
        $checks['46 a tamed ravager fights a zombie and leaves its owner alone'] = $fought -and $unhurt -and (Count-Of '@e[type=minecraft:ravager]') -eq 1
        if ($down -gt 0) {
            # Both in the picture: the ravager and the zombie it knocked down.
            $r = Pos-Of '@e[type=minecraft:ravager,limit=1]'
            $z = Pos-Of '@e[type=minecraft:zombie,tag=foundry.downed,limit=1]'
            $mid = @((($r[0] + $z[0]) / 2), (($r[2] + $z[2]) / 2))
            $back = 5 + [Math]::Max([Math]::Abs($r[0] - $z[0]), [Math]::Abs($r[2] - $z[2])) / 2
            Cmd ([string]::Format([Globalization.CultureInfo]::InvariantCulture, 'tp @s {0} 102 {1} 180 20', $mid[0], $mid[1] + $back)) | Out-Null
            Ctl wait 30 | Out-Null
        } else {
            Face '@e[type=minecraft:ravager,limit=1]' 6
        }
        Evidence-Shot '41-tamed-ravager'
        Try-Cmd 'kill @e[type=minecraft:zombie]'
        Try-Cmd 'kill @e[type=minecraft:ravager]'
    }

    Run-Group '46 apiary' {
        Say 'foundry learn husbandry' | Out-Null
        Cmd 'tp @s 14 110 24' | Out-Null
        Finish-Hut 'acacia.beekeeper1' 16 100 24 0 4 100 6 | Out-Null
        Say 'foundry workplaces' | Out-Null
        # A backstory can rule a kind of work out, so recruit until someone takes both.
        $keeper = $null
        $camp = @($names)
        foreach ($i in 0..5) {
            if ($i -ge $camp.Count) { $camp += @(Recruit 1)[0] }
            try {
                Say "foundry hire $($camp[$i]) ranch" | Out-Null
                Say "foundry priority $($camp[$i]) haul 1" | Out-Null
                $keeper = $camp[$i]; break
            } catch { Note "$($camp[$i]) will not keep bees: $_" }
        }
        if (-not $keeper) { throw 'nobody will keep the bees' }
        Cmd "item replace block $chest container.0 with minecraft:glass_bottle 4" | Out-Null
        Cmd "item replace block $chest container.1 with minecraft:bread 32" | Out-Null
        # Just west of the hut, so within the 16 blocks the beekeeper looks from the work spot.
        Cmd 'setblock 7 100 24 minecraft:beehive[honey_level=5,facing=west]' | Out-Null
        Go 3.5 101 24.5 -90 25
        Evidence-Shot '50-full-hive'
        $harvested = Wait-Until { (Ask 'execute if block 7 100 24 minecraft:beehive[honey_level=0]') -match 'Test passed' } 3600 40
        $stored = Wait-Until { (Chest-Count 'minecraft:honey_bottle') -ge 1 } 1200 40
        Note "chest: $(Ask "data get block $chest Items")"
        $checks['46 the beekeeper takes honey from a full hive with a bottle from stock'] = $harvested -and $stored -and (Chest-Count 'minecraft:glass_bottle') -eq 3
        Evidence-Shot '51-harvested-hive'
        Go 16.5 108 36.5 180 35
        Evidence-Shot '52-beekeeper-hut'
    }
}

foreach ($k in $checks.Keys) { Note ("MOBS46 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
