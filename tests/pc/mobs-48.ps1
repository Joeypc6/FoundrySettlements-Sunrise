# Golems, Piglins, mob events, Illagers, old dangers (#48) and boss death, mob Jade lines and mob guide pages (#49),
# run by pc-driver.ps1. Six runs, one per part, each within 10 minutes. $env:MOBS48_PART = 1 (golems and piglins;
# flat world, the default), 2 (migration, rampage, Illager raid; flat), 3 (wither and warden, guide pages, Jade lines;
# flat, -ExtraSmods jade.smod built for the same pin), 4 (an ocean monument found and cleared; -World normal),
# 5 (an animal gone mad and the night's undead; flat), 6 (an ordered snow golem and a colony Allay; flat).
# Screenshots must be looked at.

$part = if ($env:MOBS48_PART) { $env:MOBS48_PART } else { '1' }
$evidence = Join-Path $PSScriptRoot '../evidence/mobs-48'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$chest = '4 100 4'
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
function Item-Ids([string] $inventory) { @([regex]::Matches($inventory, 'id: "([^"]+)"') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique) }
# Looks at a mob from a few blocks south of it.
function Face([string] $selector, [double] $back = 4) {
    $p = Pos-Of $selector
    Cmd "tp @s $($p[0]) $($p[1] + 1) $($p[2] + $back) 180 10" | Out-Null
    Ctl wait 30 | Out-Null
}
# What Jade shows for the mob in front, read with the narrator key.
function Jade-Box([string] $type, [string] $want) {
    $box = ''
    Face "@e[type=$type,limit=1,sort=nearest]" 3
    foreach ($try in 1..5) {
        $near = @((Ctl entities 12 $type | ConvertFrom-Json).entities | Sort-Object distance) | Select-Object -First 1
        if (-not $near) { Note "no $type near for the Jade box"; break }
        $p = $near.pos
        Go $p[0] $p[1] ($p[2] + 2.5) 180 10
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
    finally { try { Ctl key shift up | Out-Null; Ctl close | Out-Null; Cmd 'gamemode creative' | Out-Null } catch { Note "group $name cleanup: $_" } }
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

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'gamemode creative') { Try-Cmd $c }

if ($part -eq '1') {
    Try-Cmd 'difficulty peaceful'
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

    Run-Group '48 a player-built golem joins the colony' {
        foreach ($at in '10 100 8', '10 101 8', '9 101 8', '11 101 8') { Cmd "setblock $at minecraft:iron_block" | Out-Null }
        Cmd 'item replace entity @s weapon.mainhand with minecraft:carved_pumpkin' | Out-Null
        # Stand on a block: the top face of the middle iron block is only seen from above it.
        Cmd 'setblock 10 101 5 minecraft:stone' | Out-Null
        Go 10.5 102 5.5 0 28
        Ctl interact 10 101 8 up | Out-Null
        Cmd 'setblock 10 101 5 minecraft:air' | Out-Null
        $built = Wait-Until { (Count-Of '@e[type=minecraft:iron_golem]') -eq 1 } 200 10
        Ctl wait 40 | Out-Null
        $tags = if ($built) { Ask 'data get entity @e[type=minecraft:iron_golem,limit=1] Tags' } else { '' }
        Note "built golem tags: $tags"
        $checks['48 a golem a player builds in the claim joins the colony'] = $tags -match 'foundry\.tamed'
        if ($built) { Face '@e[type=minecraft:iron_golem,limit=1]' 5; Evidence-Shot '10-built-golem' }
    }

    Run-Group '48 an ordered golem' {
        Say 'foundry learn golemcraft' | Out-Null
        Cmd "item replace block $chest container.0 with minecraft:iron_block 4" | Out-Null
        Cmd "item replace block $chest container.1 with minecraft:carved_pumpkin 1" | Out-Null
        $had = Count-Of '@e[type=minecraft:iron_golem]'
        Go 14.5 100 2.5 0 20
        Say 'foundry menu golems' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '11-golems-page'
        Say 'foundry debug press OrderGolem 0' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '12-golems-page-ordered'
        Close-Screen
        Say "foundry priority $($names[0]) build 1" | Out-Null
        Say "foundry priority $($names[0]) haul 1" | Out-Null
        Go 4.5 101 12.5 180 25
        Ctl wait 200 | Out-Null
        Say 'foundry jobs' | Out-Null
        Say "foundry debug pack $($names[0])" | Out-Null
        $second = Wait-Until { (Count-Of '@e[type=minecraft:iron_golem]') -eq $had + 1 } 2400 40
        if (-not $second) { Say 'foundry jobs' | Out-Null; Say "foundry debug pack $($names[0])" | Out-Null; Note "stock left: iron blocks $(Chest-Count 'minecraft:iron_block'), pumpkins $(Chest-Count 'minecraft:carved_pumpkin')" }
        $checks['48 an ordered golem is built from stock'] = $second -and (Chest-Count 'minecraft:iron_block') -eq 0 -and (Chest-Count 'minecraft:carved_pumpkin') -eq 0
        if ($second) { Ctl wait 40 | Out-Null; Evidence-Shot '13-two-golems' }
    }

    Run-Group '48 a hurt golem is repaired' {
        Cmd "item replace block $chest container.0 with minecraft:iron_ingot 16" | Out-Null
        $golem = '@e[type=minecraft:iron_golem,limit=1,sort=nearest,x=10,y=100,z=8]'
        Cmd "damage $golem 60 minecraft:generic" | Out-Null
        Ctl wait 10 | Out-Null
        $hurt = Health-Of $golem
        $mended = Wait-Until { (Health-Of $golem) -gt $hurt + 20 } 2400 40
        Note "golem health $hurt -> $(Health-Of $golem), ingots left $(Chest-Count 'minecraft:iron_ingot')"
        $checks['48 a hurt golem is repaired with iron from stock'] = $mended -and (Chest-Count 'minecraft:iron_ingot') -lt 16
    }

    Run-Group '48 piglins' {
        foreach ($n in $names) { Say "foundry priority $n build 0" | Out-Null; Say "foundry priority $n haul 0" | Out-Null }
        Try-Cmd 'difficulty easy'
        Try-Cmd 'effect give @s minecraft:resistance 600 4 true'
        Try-Cmd 'effect give @e[type=foundry_settlements:colonist] minecraft:resistance 600 4 true'
        $factions = { Say 'foundry factions list' }
        Say 'foundry goodwill Piglins -80' | Out-Null
        Cmd 'summon minecraft:piglin -10 100 8 {IsImmuneToZombification:1b,NoAI:1b,CannotHunt:1b}' | Out-Null
        Go -9.5 100 5.5 0 15
        Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
        function Use-Piglin {
            $near = @((Ctl entities 6 minecraft:piglin | ConvertFrom-Json).entities | Sort-Object distance) | Select-Object -First 1
            if (-not $near) { throw 'No piglin in reach' }
            Ctl look-at entity $near.id | Out-Null
            Ctl interact-entity $near.id | Out-Null
            Ctl wait 20 | Out-Null
        }
        Use-Piglin
        $refused = (Screen-Name) -eq 'playing'
        Evidence-Shot '20-piglin-hostile-no-window'
        Close-Screen
        Say 'foundry goodwill Piglins 60' | Out-Null
        Ctl wait 40 | Out-Null
        Use-Piglin
        $open = (Screen-Name) -eq 'container'
        Evidence-Shot '21-piglin-trade-window'
        $checks['48 a piglin opens its trade window only for a friend'] = $refused -and $open
        if ($open) {
            # Piglins trade in gold, not in the colony's silver.
            Cmd 'item replace entity @s inventory.0 with minecraft:gold_ingot 64' | Out-Null
            Cmd 'item replace entity @s inventory.1 with minecraft:gold_ingot 64' | Out-Null
            $before = Say 'clear @s minecraft:gold_ingot 0'
            $held = Ask 'data get entity @s Inventory'
            # One more of the first two goods: the "+" buttons are at GUI x 424, rows 20 apart.
            foreach ($row in 218, 238) { Ctl click-at 424 $row | Out-Null; Ctl wait 10 | Out-Null }
            Evidence-Shot '22-piglin-trade-picked'
            Say 'foundry debug press Accept' | Out-Null
            Ctl wait 20 | Out-Null
            $after = Say 'clear @s minecraft:gold_ingot 0'
            $now = Ask 'data get entity @s Inventory'
            Note "inventory before: $held"
            Note "inventory after: $now"
            $new = @(Item-Ids $now | Where-Object { @(Item-Ids $held) -notcontains $_ })
            Note "bought: $($new -join ', ')"
            $checks['48 a trade with the piglin takes gold and gives goods'] = $before -ne $after -and $new.Count -ge 1
        }
        Close-Screen

        Try-Cmd 'clear @s'
        $goodwill = { if ((& $factions) -notmatch 'Piglins[^|]*goodwill ([+-]?\d+)') { throw 'No piglin goodwill' }; [int] $Matches[1] }
        Say 'foundry goodwill Piglins 20' | Out-Null
        $start = & $goodwill
        Cmd 'gamemode survival' | Out-Null
        Cmd 'item replace entity @s weapon.mainhand with minecraft:gold_ingot 18' | Out-Null
        Ctl wait 10 | Out-Null
        Ctl key shift down | Out-Null
        Ctl wait 10 | Out-Null
        Use-Piglin
        Ctl key shift up | Out-Null
        $gift = & $goodwill
        $gold = Ask 'clear @s minecraft:gold_ingot 0'
        Note "gift: goodwill $start -> $gift; $gold"
        $checks['48 a gift of gold raises piglin goodwill and takes the gold'] = $gift -gt $start -and $gold -match 'Found 2 '
        Cmd 'gamemode creative' | Out-Null
        Cmd 'damage @e[type=minecraft:piglin,limit=1] 100 minecraft:player_attack by @s' | Out-Null
        Ctl wait 40 | Out-Null
        $killed = & $goodwill
        Note "kill: goodwill $gift -> $killed"
        $checks['48 killing a piglin costs goodwill'] = $killed -lt $gift
    }
}

if ($part -eq '2') {
    # On the flat world's own ground: the events and the raid come from up to 150 blocks out.
    foreach ($c in 'gamerule spawn_mobs false', 'time set noon', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful') { Try-Cmd $c }
    Go 0.5 -60 0.5 0 0
    Say 'foundry found MobTest' | Out-Null
    Recruit 2 | Out-Null
    # The arrivals are placed past the buildings.
    Finish-Hut 'guard_hut' -12 -61 10 0 -1 -60 0 | Out-Null
    function Out-From-Heart($at) { [math]::Sqrt($at[0] * $at[0] + $at[2] * $at[2]) }
    $event = '@e[tag=foundry.event]'
    $one = '@e[tag=foundry.event,limit=1]'

    Run-Group '48 migration' {
        $said = Say 'foundry event migration'
        Ctl wait 40 | Out-Null
        $count = Count-Of $event
        Note "migration: $said; $count marked"
        $checks['48 a herd migration brings animals'] = $said -match 'Started mob event migration' -and $count -ge 3
        $from = Pos-Of $one
        Note "the herd arrived $([int] (Out-From-Heart $from)) blocks from the hall"
        $checks['48 the herd arrives from outside the camp'] = (Out-From-Heart $from) -gt 40
        Face $one 7
        Evidence-Shot '30-migration'
        Ctl wait 200 | Out-Null
        $to = Pos-Of $one
        Note "one of the herd moved from $($from -join ' ') to $($to -join ' ')"
        $checks['48 the herd walks on'] = [math]::Abs($to[0] - $from[0]) + [math]::Abs($to[2] - $from[2]) -gt 3
        Try-Cmd 'kill @e[tag=foundry.event]'
    }

    Run-Group '48 rampage' {
        Try-Cmd 'difficulty easy'
        Try-Cmd 'effect give @e[type=foundry_settlements:colonist] minecraft:resistance 600 4 true'
        $said = Say 'foundry event rampage'
        Ctl wait 20 | Out-Null
        $count = Count-Of $event
        $frenzied = Count-Of '@e[tag=foundry.frenzy]'
        Note "rampage: $said; $count marked, $frenzied frenzied"
        $checks['48 a rampaging pack arrives frenzied'] = $said -match 'Started mob event rampage' -and $count -ge 3 -and $frenzied -eq $count
        $at = Pos-Of $one
        Note "the pack arrived $([int] (Out-From-Heart $at)) blocks from the hall"
        $checks['48 a rampaging pack arrives from outside the camp'] = (Out-From-Heart $at) -gt 40
        Face $one 7
        Evidence-Shot '31-rampage'
        Say 'foundry mobs' | Out-Null
        Try-Cmd 'kill @e[tag=foundry.event]'
    }

    Run-Group '48 Illager raid' {
        # Back to the hall: a raid needs the colony loaded, and the pack may have led us 150 blocks away.
        Go 0.5 -60 0.5 0 0
        Ctl wait 40 | Out-Null
        $said = Say 'foundry raid illager 8'
        [void] (Wait-Until { (Count-Of '@e[type=minecraft:pillager]') + (Count-Of '@e[type=minecraft:vindicator]') -ge 3 } 600 20)
        $pillagers = Count-Of '@e[type=minecraft:pillager]'
        $vindicators = Count-Of '@e[type=minecraft:vindicator]'
        Note "raid: $said; $pillagers pillagers, $vindicators vindicators"
        $checks['48 an Illager raid fields pillagers and vindicators'] = $said -match 'The raid started' -and $pillagers + $vindicators -ge 3
        $lead = if ($vindicators) { '@e[type=minecraft:vindicator,limit=1]' } else { '@e[type=minecraft:pillager,limit=1]' }
        Face $lead 7
        Evidence-Shot '32-illager-raid'
        Say 'foundry raid end' | Out-Null
        Try-Cmd 'kill @e[type=minecraft:pillager]'
        Try-Cmd 'kill @e[type=minecraft:vindicator]'
        Try-Cmd 'kill @e[type=minecraft:evoker]'
        Try-Cmd 'kill @e[type=minecraft:ravager]'
    }
}

if ($part -eq '3') {
    Cmd 'tp @s 0 101 0' | Out-Null
    Ctl wait 40 | Out-Null
    Flat-Site
    # After Flat-Site, which sets Peaceful: the bosses and the witch are monsters.
    Try-Cmd 'difficulty easy'
    Go 0.5 100 0.5 0 0
    Say 'foundry found MobTest' | Out-Null
    # Not $name: Run-Group has a parameter of that name.
    $colonist = @(Recruit 1)[0]
    Try-Cmd 'effect give @e[type=foundry_settlements:colonist] minecraft:resistance 600 4 true'
    Try-Cmd 'effect give @s minecraft:resistance 600 4 true'

    foreach ($boss in @('wither', '{Invul:0,NoAI:1b,PersistenceRequired:1b}'), @('warden', '{NoAI:1b,PersistenceRequired:1b}')) {
        $kind, $data = $boss
        Run-Group "49 $kind" {
            $x = if ($kind -eq 'wither') { 14 } else { -14 }
            Cmd "summon minecraft:$kind $x 100 12 $data" | Out-Null
            Ctl wait 40 | Out-Null
            Go $x 102 4 0 15
            Evidence-Shot "40-$kind-alive"
            Cmd "damage @e[type=minecraft:$kind,limit=1] 3000 minecraft:player_attack by @s" | Out-Null
            Ctl wait 80 | Out-Null
            $messages = "$(Ctl messages 12)"
            $remains = @((Ctl find-block foundry_settlements:boss_remains 48 | ConvertFrom-Json).nearest | Where-Object { $_ })
            $here = @($remains | Where-Object { [math]::Abs($_.pos[0] - $x) -le 9 })
            $right = $false
            if ($here) { $right = (Ask "execute if block $($here[0].pos -join ' ') foundry_settlements:boss_remains[boss=$kind]") -match 'Test passed' }
            Note "$kind remains: $(if ($here) { $here[0].pos -join ' ' } else { 'none' }), of that kind: $right"
            $checks["49 a slain $kind is announced and leaves its remains"] = $messages -match 'slew the' -and $right
            $drop = if ($kind -eq 'wither') { 'minecraft:nether_star' } else { 'minecraft:sculk_catalyst' }
            $left = Count-Of "@e[type=minecraft:$kind]"
            $bodies = Count-Of '@e[tag=foundry.corpse]'
            $dropped = Count-Of "@e[type=minecraft:item,nbt={Item:{id:`"$drop`"}}]"
            Note "$kind after the death: $left alive or lying, $bodies bodies, $dropped $drop on the ground"
            $checks["49 a slain $kind drops its loot and leaves no body"] = $left -eq 0 -and $bodies -eq 0 -and $dropped -ge 1
            $thoughts = Say "foundry thoughts $colonist"
            $checks["49 the colonists think of the slain $kind"] = $thoughts -match '(?i)beast'
            if ($here) {
                $p = $here[0].pos
                Go ($p[0] + 0.5) ($p[1] + 1) ($p[2] - 2.5) 0 35
                Evidence-Shot "41-$kind-remains"
            }
        }
    }

    Run-Group '49 guide pages' {
        foreach ($page in 'pack_animals', 'pets', 'wild_animals', 'farm_extras', 'the_dead', 'night_visitors', 'golems', 'mob_events', 'nether_trade', 'illagers', 'great_beasts') {
            $lines = @((Cmd "foundry guide $page").chat)
            Note "guide $page ($($lines.Count) lines): $($lines -join ' / ')"
            $checks["49 guide page $page has its text"] = $lines.Count -ge 5 -and ($lines -join ' ') -notmatch 'foundry_settlements\.|guide\.'
            Ctl wait 10 | Out-Null
            Ctl key t tap | Out-Null
            Ctl wait 10 | Out-Null
            Evidence-Shot "50-guide-$page"
            Close-Screen
        }
    }

    Run-Group '49 Jade lines' {
        Ctl options-set narrator 3 | Out-Null
        Try-Cmd 'kill @e[type=minecraft:item]'
        Cmd 'summon minecraft:iron_golem 8 100 20 {PlayerCreated:1b,NoAI:1b}' | Out-Null
        Say 'foundry event sniffer' | Out-Null
        Ctl wait 40 | Out-Null
        Try-Cmd 'data merge entity @e[type=minecraft:sniffer,limit=1] {NoAI:1b}'
        Try-Cmd 'tp @e[type=minecraft:sniffer] -8 100 20'
        Cmd 'summon minecraft:witch 20 100 20 {NoAI:1b,PersistenceRequired:1b}' | Out-Null
        Ctl wait 60 | Out-Null
        $box = Jade-Box 'minecraft:sniffer' 'Passing through'
        Evidence-Shot '60-jade-passing-sniffer'
        $checks['49 Jade says a passing sniffer is passing through'] = $box -match 'Passing through'
        $box = Jade-Box 'minecraft:witch' 'Trades'
        Evidence-Shot '61-jade-witch-trades'
        $checks['49 Jade says a neutral witch trades'] = $box -match 'Trades'

        # A colony golem: the one a player builds is adopted.
        foreach ($at in '8 100 -8', '8 101 -8', '7 101 -8', '9 101 -8') { Cmd "setblock $at minecraft:iron_block" | Out-Null }
        Cmd 'item replace entity @s weapon.mainhand with minecraft:carved_pumpkin' | Out-Null
        Cmd 'setblock 8 101 -11 minecraft:stone' | Out-Null
        Go 8.5 102 -10.5 0 28
        Ctl interact 8 101 -8 up | Out-Null
        Cmd 'setblock 8 101 -11 minecraft:air' | Out-Null
        Ctl wait 40 | Out-Null
        Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
        Try-Cmd 'data merge entity @e[type=minecraft:iron_golem,limit=1,sort=nearest,x=8,y=100,z=-8] {NoAI:1b}'
        $box = Jade-Box 'minecraft:iron_golem' 'Colony golem'
        Evidence-Shot '62-jade-colony-golem'
        $checks['49 Jade names a colony golem'] = $box -match 'Colony golem'
    }
}

if ($part -eq '4') {
    Try-Cmd 'difficulty peaceful'
    $found = Say 'locate structure minecraft:monument'
    if ($found -notmatch '\[(-?\d+), ~, (-?\d+)\]') { throw "No monument: $found" }
    $mx = [int] $Matches[1]
    $mz = [int] $Matches[2]
    Cmd "tp @s $mx 90 $($mz + 90)" | Out-Null
    Ctl wait 200 | Out-Null
    Cmd "fill $($mx - 4) 70 $($mz + 86) $($mx + 4) 70 $($mz + 94) minecraft:stone" | Out-Null
    Go ($mx + 0.5) 71 ($mz + 90.5) 180 15

    function Active-Dangers([string] $status) {
        if ($status -notmatch 'Known old dangers: (\d+) active') { throw "No old dangers line: $status" }
        [int] $Matches[1]
    }

    Run-Group '48 old danger' {
        Say 'foundry found SeaTest' | Out-Null
        Ctl wait 40 | Out-Null
        Say 'foundry debug mobs danger' | Out-Null
        Ctl wait 40 | Out-Null
        $status = Say 'foundry mobs'
        $before = Active-Dangers $status
        $checks['48 an ocean monument by the colony is recorded as an old danger'] = $before -ge 1
        Evidence-Shot '70-old-danger-found'
        Ctl key t tap | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot '71-old-danger-chat'
        Close-Screen
        Go ($mx + 0.5) 80 ($mz + 0.5) 0 45
        Ctl wait 200 | Out-Null
        # Before the summon: elder guardians are monsters.
        Try-Cmd 'difficulty easy'
        foreach ($i in 0..2) { Cmd "summon minecraft:elder_guardian $($mx + $i * 2) 62 $mz {PersistenceRequired:1b,Tags:[`"t_elder`"]}" | Out-Null }
        Ctl wait 40 | Out-Null
        Note "elder guardians loaded: $(Count-Of '@e[type=minecraft:elder_guardian]')"
        Try-Cmd 'kill @e[type=minecraft:elder_guardian]'
        Ctl wait 200 | Out-Null
        $status = Say 'foundry mobs'
        # Another danger may be near the colony as well, so count what is left.
        $after = Active-Dangers $status
        Note "old dangers active: $before before, $after after; $status"
        $checks['48 three fallen elder guardians clear the monument'] = $after -eq $before - 1
        Note "$(Ctl messages 8)"
        Ctl key t tap | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot '72-old-danger-cleared'
        Close-Screen
    }
}

if ($part -eq '5') {
    foreach ($c in 'gamerule spawn_mobs false', 'time set noon', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful') { Try-Cmd $c }
    Go 0.5 -60 0.5 0 0
    Say 'foundry found MobTest' | Out-Null
    Recruit 2 | Out-Null
    Try-Cmd 'difficulty easy'
    Try-Cmd 'effect give @e[type=foundry_settlements:colonist] minecraft:resistance 600 4 true'
    function Flat-Distance($a, $b) { [math]::Sqrt([math]::Pow($a[0] - $b[0], 2) + [math]::Pow($a[2] - $b[2], 2)) }
    $event = '@e[tag=foundry.event]'
    $one = '@e[tag=foundry.event,limit=1]'

    Run-Group '48 a mad animal' {
        # A mad animal looks for a target within 24 blocks (engine/mobs/target.rs SEARCH_RADIUS).
        foreach ($x in 14, 16, 18) { Cmd "summon minecraft:wolf $x -60 10" | Out-Null }
        Ctl wait 40 | Out-Null
        $said = Say 'foundry event insanity'
        Ctl wait 5 | Out-Null
        $mad = Count-Of '@e[type=minecraft:wolf,tag=foundry.mad]'
        Note "insanity: $said; $mad wolves mad"
        $checks['48 the event drives a wild animal mad'] = $said -match 'Started mob event insanity' -and $mad -ge 1
        $wolf = '@e[type=minecraft:wolf,tag=foundry.mad,limit=1]'
        function Nearest-Colonist {
            $answer = Ask "execute at $wolf run data get entity @e[type=foundry_settlements:colonist,limit=1,sort=nearest] Pos"
            if ($answer -notmatch '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') { throw "No colonist near the wolf: $answer" }
            Flat-Distance (Pos-Of $wolf) @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
        }
        $before = Nearest-Colonist
        $closed = Wait-Until { (Nearest-Colonist) -lt 4 } 300 10
        Note "the mad wolf was $([int] $before) blocks from a colonist, then $([int] (Nearest-Colonist))"
        $checks['48 the mad animal goes for a colonist'] = $closed
        Face $wolf 5
        Evidence-Shot '80-mad-wolf'
        Ctl key t tap | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot '81-mad-wolf-chat'
        Close-Screen
        Try-Cmd 'kill @e[type=minecraft:wolf]'
        Ctl wait 40 | Out-Null
    }

    Run-Group '48 the dead walk at night' {
        Go 0.5 -60 0.5 0 0
        Try-Cmd 'time set midnight'
        Try-Cmd 'effect give @s minecraft:night_vision 600 0 true'
        Ctl wait 20 | Out-Null
        $said = Say 'foundry event undead'
        Ctl wait 10 | Out-Null
        $count = Count-Of $event
        $skeletons = Count-Of '@e[type=minecraft:skeleton,tag=foundry.event]'
        Note "undead: $said; $count marked, $skeletons skeletons"
        $checks['48 the event raises the dead at night'] = $said -match 'Started mob event undead' -and $skeletons -ge 3
        $from = Flat-Distance (Pos-Of $one) @(0.5, 0, 0.5)
        Note "they arrived $([int] $from) blocks from the hall"
        $checks['48 the dead arrive from outside the camp'] = $from -gt 40
        Ctl wait 200 | Out-Null
        $to = Flat-Distance (Pos-Of $one) @(0.5, 0, 0.5)
        Note "one walked from $([int] $from) to $([int] $to) blocks from the hall"
        $checks['48 the dead walk towards the hall'] = $to -lt $from - 5
        Face $one 7
        Evidence-Shot '82-undead-night'
        Ctl key t tap | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot '83-undead-chat'
        Close-Screen
        Try-Cmd 'time set 1000'
        Ctl wait 60 | Out-Null
        $left = Count-Of $event
        Note "after sunrise: $left of the dead left"
        $checks['48 the dead are gone at sunrise'] = $count -ge 3 -and $left -eq 0
    }
}

if ($part -eq '6') {
    foreach ($c in 'gamerule spawn_mobs false', 'time set noon', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful') { Try-Cmd $c }
    $chest = '4 -60 4'
    Go 0.5 -60 0.5 0 0
    Say 'foundry found MobTest' | Out-Null
    Say 'foundry learn golemcraft' | Out-Null
    $builder = @(Recruit 1)[0]
    Cmd "setblock $chest minecraft:chest" | Out-Null
    Say "foundry zone stockpile $chest $chest" | Out-Null
    Try-Cmd 'difficulty easy'
    Try-Cmd 'effect give @e[type=foundry_settlements:colonist] minecraft:resistance 600 4 true'
    $snow = '@e[type=minecraft:snow_golem,limit=1]'

    Run-Group '48 a snow golem turret' {
        Say "foundry priority $builder build 1" | Out-Null
        Say "foundry priority $builder haul 1" | Out-Null
        Cmd "item replace block $chest container.0 with minecraft:snow_block 2" | Out-Null
        Cmd "item replace block $chest container.1 with minecraft:carved_pumpkin 1" | Out-Null
        Go 14.5 -60 2.5 0 20
        Say 'foundry menu golems' | Out-Null
        Ctl wait 20 | Out-Null
        Say 'foundry debug press OrderGolem 1' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '90-snow-golem-ordered'
        Close-Screen
        Go 4.5 -59 12.5 180 25
        $built = Wait-Until { (Count-Of '@e[type=minecraft:snow_golem]') -eq 1 } 2400 40
        if (-not $built) { Say 'foundry jobs' | Out-Null; Say "foundry debug pack $builder" | Out-Null }
        $checks['48 an ordered snow golem is built from stock'] = $built -and (Chest-Count 'minecraft:snow_block') -eq 0
        if (-not $built) { return }
        Ctl wait 40 | Out-Null
        $tags = Ask "data get entity $snow Tags"
        Note "snow golem tags: $tags"
        $post = Pos-Of $snow
        # A husk does not burn by day. It stands still 7 blocks from the golem.
        Cmd "summon minecraft:husk $($post[0] + 7) $($post[1]) $($post[2]) {NoAI:1b,PersistenceRequired:1b}" | Out-Null
        $hit = Wait-Until { (Health-Of '@e[type=minecraft:husk,limit=1]') -lt 20 } 300 10
        $effects = Ask 'data get entity @e[type=minecraft:husk,limit=1] active_effects'
        Note "husk health $(Health-Of '@e[type=minecraft:husk,limit=1]'); effects: $effects"
        $checks['48 a colony snow golem hurts and slows a hostile'] = $hit -and $effects -match 'slowness'
        Go ($post[0] + 3.5) ($post[1] + 1) ($post[2] + 6) 180 10
        Evidence-Shot '91-snow-golem-turret'
        $at = Pos-Of $snow
        Note "snow golem: post $($post -join ' '), now $($at -join ' ')"
        $checks['48 a colony snow golem holds its post'] = [math]::Abs($at[0] - $post[0]) + [math]::Abs($at[2] - $post[2]) -le 3
        Try-Cmd 'kill @e[type=minecraft:husk]'
    }

    Run-Group '48 a colony Allay' {
        Say "foundry priority $builder build 0" | Out-Null
        Say "foundry priority $builder haul 0" | Out-Null
        Cmd 'summon minecraft:allay -8 -59 8' | Out-Null
        Cmd 'item replace entity @s weapon.mainhand with minecraft:amethyst_shard 8' | Out-Null
        Ctl wait 10 | Out-Null
        foreach ($try in 1..6) {
            $near = @((Ctl entities 40 minecraft:allay | ConvertFrom-Json).entities | Sort-Object distance) | Select-Object -First 1
            if (-not $near) { break }
            Go $near.pos[0] -60 ($near.pos[2] - 2) 0 0
            Ctl look-at entity $near.id | Out-Null
            Ctl key shift down | Out-Null
            Ctl wait 5 | Out-Null
            Ctl interact-entity $near.id | Out-Null
            Ctl wait 5 | Out-Null
            Ctl key shift up | Out-Null
            Ctl wait 20 | Out-Null
            $tags = Ask 'data get entity @e[type=minecraft:allay,limit=1] Tags'
            if ($tags -match 'foundry\.tamed') { break }
        }
        Note "allay tags: $tags"
        $checks['48 an amethyst shard makes an Allay join the colony'] = $tags -match 'foundry\.tamed'
        Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
        Go 0.5 -60 24.5 180 15
        Cmd 'summon minecraft:item -12 -60 12 {Item:{id:"minecraft:flint",count:1}}' | Out-Null
        $hauled = Wait-Until { (Chest-Count 'minecraft:flint') -ge 1 } 1200 20
        $at = Pos-Of '@e[type=minecraft:allay,limit=1]'
        Note "flint in the stockpile chest: $(Chest-Count 'minecraft:flint'); allay at $($at -join ' ')"
        $checks['48 the colony Allay hauls a loose item to the stockpile'] = $hauled
        Face '@e[type=minecraft:allay,limit=1]' 4
        Evidence-Shot '92-allay-hauler'
    }
}

foreach ($k in $checks.Keys) { Note ("MOBS48 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
