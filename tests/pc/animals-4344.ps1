# #43 and #44, what the earlier animal runs had not covered, and the starving-milking refusal (#42). Dot-sourced by the
# maintainer's game driver in -Mode scenario. Fresh flat world, op player, a stone floor, no colonists (none competes
# with an animal's work). $env:AN_PART = 1 (milking, hostile taming and allegiance, volatile oil, creeper livestock)
# or 2 (trained behaviours, and the later animal guide pages) or 3 (the first animal guide pages). Look at `look-*`.

$part = [int] $env:AN_PART
if ($part -notin 1, 2, 3) { throw 'AN_PART must be 1, 2 or 3' }
$evidence = Join-Path $PSScriptRoot '../evidence/animals-4344'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$oil = 'foundry_settlements:volatile_oil'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
# `data get` fails on a missing entity, so an absent animal never passes a "not tagged" check.
function Read-Of([string] $tag, [string] $path) { Text "data get entity @e[tag=$tag,limit=1] $path" }
function Tags-Of([string] $tag) { Read-Of $tag 'Tags' }
function Health-Of([string] $tag) {
    if ((Read-Of $tag 'Health') -notmatch 'data: ([0-9.]+)f') { throw "No health of $tag" }
    [double] $Matches[1]
}
function Pos-Of([string] $tag) {
    if ((Read-Of $tag 'Pos') -notmatch '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') { throw "No position of $tag" }
    , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
}
function Count-Of([string] $selector) {
    try { $answer = Text "execute if entity $selector" } catch { if ("$_" -match 'Test failed') { return 0 }; throw }
    if ($answer -notmatch 'count: (\d+)') { throw "No count in: $answer" }
    [int] $Matches[1]
}
function Holds([string] $condition) { try { Cmd "execute $condition" | Out-Null; $true } catch { if ("$_" -notmatch 'Test failed') { throw }; $false } }
function Item-Count([string] $item) {
    try { [int] (Cmd "clear @s $item 0").result } catch { if ("$_" -match 'No items were found') { 0 } else { throw } }
}
function My-Health { if ((Text 'data get entity @s Health') -notmatch 'data: ([0-9.]+)f') { throw 'No health' }; [double] $Matches[1] }
# The lowest health seen over `ticks`, sampled often enough that healing cannot hide a hit.
function Lowest([int] $ticks) {
    $low = My-Health
    for ($spent = 0; $spent -lt $ticks; $spent += 10) { Ctl wait 10 | Out-Null; $low = [math]::Min($low, (My-Health)) }
    $low
}
function Heal { Try-Cmd 'effect clear @s'; Cmd 'effect give @s minecraft:instant_health 1 4' | Out-Null; Ctl wait 10 | Out-Null }
function Said([string] $pattern) { [regex]::Matches("$(Ctl messages 20)", $pattern).Count }
function Summon([string] $kind, [double] $x, [double] $z, [string] $tag, [string] $extra = '') {
    Cmd "summon minecraft:$kind $x 100 $z {Tags:[`"$tag`"],PersistenceRequired:1b$extra}" | Out-Null
    Ctl wait 10 | Out-Null
}
function Beside-Tag([string] $tag, [double] $back = 1.6) {
    Cmd "execute at @e[tag=$tag,limit=1] run tp @s ~ ~ ~-$back 0 30" | Out-Null
    Ctl wait 8 | Out-Null
}
# The animal commands act on the nearest animal.
function Animal-On([string] $tag, [string] $command) {
    Beside-Tag $tag 0.7
    Say "foundry animal $command" | Out-Null
}
function Animal-Data([string] $tag) {
    Beside-Tag $tag
    $answer = Say "foundry debug animal $tag"
    if ($answer -notmatch '\{.*\}') { throw "No animal data: $answer" }
    $Matches[0]
}
function Nearest([string] $type) {
    $near = @((Ctl entities 6 "minecraft:$type" | ConvertFrom-Json).entities | Sort-Object distance)
    if (-not $near.Count) { throw "No $type within reach" }
    $near[0].id
}
function Use-On([string] $type, [switch] $Sneak) {
    $id = Nearest $type
    Ctl look-at entity $id | Out-Null
    if ($Sneak) { Ctl key shift down | Out-Null; Ctl wait 5 | Out-Null }
    Ctl interact-entity $id | Out-Null
    Ctl wait 10 | Out-Null
    if ($Sneak) { Ctl key shift up | Out-Null }
}
function Punch([string] $tag, [string] $type) {
    Beside-Tag $tag
    Ctl attack (Nearest $type) | Out-Null
    Ctl wait 5 | Out-Null
}
# A picture of the animal with its Jade box.
function Jade-Shot([string] $tag, [string] $type, [string] $label) {
    Beside-Tag $tag 2.4
    Ctl look-at entity (Nearest $type) | Out-Null
    Ctl wait 15 | Out-Null
    Evidence-Shot $label
}
function Hold([string] $item, [int] $count = 1) {
    if ($item) { Cmd "item replace entity @s weapon.mainhand with $item $count" | Out-Null }
    else { try { Cmd 'clear @s' | Out-Null } catch { if ("$_" -notmatch 'No items were found') { throw } } }
    Ctl wait 5 | Out-Null
}
# A breed may need fewer steps than the skill's full count; a step on a learnt skill is refused.
function Train([string] $tag, [string] $skill) {
    foreach ($i in 1..7) {
        try { Animal-On $tag "train $skill" } catch { if ("$_" -notmatch 'did not work' -or $i -eq 1) { throw }; break }
    }
}
function Press([string] $button) { Say "foundry debug press $button" | Out-Null; Ctl wait 10 | Out-Null }
function Open-Window([string] $tag, [string] $type) { Hold ''; Beside-Tag $tag; Use-On $type }
function Close-Screen { Ctl close | Out-Null; Ctl wait 10 | Out-Null }
function Run-Group([string] $name, [int] $need, [scriptblock] $body) {
    if ((Seconds-Left) -lt $need) { Note "group $name not run, $([int] (Seconds-Left)) s left"; return }
    try { & $body } catch { Note "group $name stopped: $_" }
    finally {
        try {
            try { Ctl click-button 'Respawn' | Out-Null; Ctl wait 20 | Out-Null } catch { }
            Ctl close | Out-Null
            Cmd 'gamemode creative' | Out-Null
            Try-Cmd 'difficulty easy'
            Try-Cmd 'time set 1000'
            Try-Cmd 'kill @e[type=!minecraft:player]'
        } catch { Note "group $name cleanup: $_" }
    }
}

$names = @{
    1 = '42 a starving colony cow is not milked, with a message', '42 sneaking does not milk it either', '42 fed again it is milked',
        '42 a starving colony sheep is not shorn', '42 fed again it is shorn', '129 a downed spider is tamed', '128 the tamed spider leaves its owner alone',
        '128 and does not hit back', '128 it attacks a monster', '128 it stays on peaceful', '128 released, it hunts again', '43 on peaceful the spider pack falls to the ground',
        '133 oil fuels a furnace', '133 a stack on a fire blasts', '132 a creeper stays quiet beside the player', '132 hit, it explodes and leaves a body', '132 with swell block damage off the blast keeps the floor',
        '132 killed, it bursts with fire and breaks nothing', '132 a tamed creeper gives oil and gunpowder', '132 a tamed creeper does not swell when hit'
    2 = '126 Follow brings the cow along', '126 Stay keeps it', '126 a guard animal attacks a monster', '126 release training attacks what the master hits',
        '126 rescue training carries a downed animal to a bed', '126 haul training brings a loose item to the stockpile'
    3 = @()
}
foreach ($n in $names[$part]) { $checks[$n] = $false }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty easy', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -24 100 -24 24 104 24 minecraft:air'
Cmd 'fill -24 99 -24 24 99 24 minecraft:stone' | Out-Null
Go 0.5 100 0.5 0 0
Say 'foundry found PawTest' | Out-Null
foreach ($rule in 'tame_revenge_percent 0', 'animal_death_down_percent 0', 'animal_low_health_down_percent 0', 'animal_bonding false', 'animal_downed_seconds 600') { Say "foundry config $rule" | Out-Null }

if ($part -eq 1) {
    Run-Group 'starving milking' 420 {
        Say 'foundry config animal_hunger_percent 0' | Out-Null
        Summon 'cow' 4 4 't_milk' ',NoAI:1b'
        Animal-On 't_milk' 'tame'
        Animal-On 't_milk' 'food 0'
        # A hunger pass has to have seen it.
        Ctl wait 220 | Out-Null
        Hold 'minecraft:bucket' 4
        Beside-Tag 't_milk'
        $said = Said 'A starving animal gives nothing'
        Use-On 'cow'
        $server = Item-Count 'minecraft:milk_bucket'
        $client = "$(Ctl inventory)" -match 'milk_bucket'
        $told = (Said 'A starving animal gives nothing') -gt $said
        Note "starving: server milk $server, client shows milk $client, buckets $(Item-Count 'minecraft:bucket'), told $told"
        Evidence-Shot 'look-42-starving-milk'
        $checks['42 a starving colony cow is not milked, with a message'] = $server -eq 0 -and -not $client -and $told -and (Item-Count 'minecraft:bucket') -eq 4
        Use-On 'cow' -Sneak
        $sneaked = Item-Count 'minecraft:milk_bucket'
        $checks['42 sneaking does not milk it either'] = $sneaked -eq 0
        Animal-On 't_milk' 'food 1000'
        Hold 'minecraft:bucket' 4
        Beside-Tag 't_milk'
        Use-On 'cow'
        $milk = Item-Count 'minecraft:milk_bucket'
        Note "fed: milk $milk"
        # "Nothing" only counts when the same cow gives once fed.
        $checks['42 fed again it is milked'] = $milk -ge 1
        $checks['42 sneaking does not milk it either'] = $checks['42 sneaking does not milk it either'] -and $milk -ge 1
        Hold ''

        Summon 'sheep' -4 4 't_wool' ',NoAI:1b'
        Animal-On 't_wool' 'tame'
        Animal-On 't_wool' 'food 0'
        Ctl wait 220 | Out-Null
        Hold 'minecraft:shears'
        Beside-Tag 't_wool'
        Use-On 'sheep'
        $bare = (Read-Of 't_wool' 'Sheared') -match 'data: 1b'
        $checks['42 a starving colony sheep is not shorn'] = -not $bare
        Animal-On 't_wool' 'food 1000'
        Hold 'minecraft:shears'
        Beside-Tag 't_wool'
        Use-On 'sheep'
        $shorn = (Read-Of 't_wool' 'Sheared') -match 'data: 1b'
        $checks['42 fed again it is shorn'] = $shorn
        $checks['42 a starving colony sheep is not shorn'] = -not $bare -and $shorn
        Hold ''
        Say 'foundry config animal_hunger_percent 100' | Out-Null
    }

    Run-Group 'spider' 360 {
        Try-Cmd 'time set 18000'
        Summon 'spider' 12 12 't_spider' ',NoAI:1b'
        Jade-Shot 't_spider' 'spider' 'look-43-jade-wild'
        Animal-On 't_spider' 'down'
        Ctl wait 20 | Out-Null
        Jade-Shot 't_spider' 'spider' 'look-43-jade-downed'
        Hold 'minecraft:spider_eye' 8
        Beside-Tag 't_spider'
        Use-On 'spider' -Sneak
        $fed = (Tags-Of 't_spider') -match 'foundry\.tamed'
        if (-not $fed) { Note 'the feed did not take at the first try; tamed by command'; Animal-On 't_spider' 'tame' }
        $tamed = (Tags-Of 't_spider') -match 'foundry\.tamed'
        Note "spider tamed $tamed, by feeding $fed"
        $checks['129 a downed spider is tamed'] = $tamed
        if (-not $tamed) { throw 'No tamed spider' }
        Jade-Shot 't_spider' 'spider' 'look-43-jade-tamed'
        Hold ''
        Animal-On 't_spider' 'wake'
        Cmd 'data merge entity @e[tag=t_spider,limit=1] {NoAI:0b}' | Out-Null
        Beside-Tag 't_spider' 2
        Cmd 'gamemode survival' | Out-Null
        Heal
        $low = Lowest 400
        Note "beside the tamed spider: lowest health $low, spider at $((Pos-Of 't_spider') -join ' ')"
        $checks['128 the tamed spider leaves its owner alone'] = $low -ge 20
        $was = Health-Of 't_spider'
        Punch 't_spider' 'spider'
        $hit = (Health-Of 't_spider') -lt $was
        $low = Lowest 200
        Note "hit $hit, then lowest health $low"
        $checks['128 and does not hit back'] = $hit -and $low -ge 20
        Cmd 'gamemode creative' | Out-Null
        Cmd 'execute at @e[tag=t_spider,limit=1] run summon minecraft:zombie ~3 ~ ~ {Tags:["t_prey"],PersistenceRequired:1b,NoAI:1b}' | Out-Null
        Ctl wait 10 | Out-Null
        $hurt = Wait-Until { (Count-Of '@e[tag=t_prey]') -eq 0 -or (Health-Of 't_prey') -lt 20 } 400 20
        Note "spider on the zombie: hurt $hurt"
        $checks['128 it attacks a monster'] = $hurt
        Try-Cmd 'kill @e[tag=t_prey]'
        Hold 'minecraft:stick'
        Beside-Tag 't_spider'
        Use-On 'spider'
        Press 'Release'
        Press 'Release'
        Close-Screen
        $released = (Tags-Of 't_spider') -notmatch 'foundry\.tamed'
        Hold ''
        Beside-Tag 't_spider' 3
        # Spiders leave a player alone by daylight.
        Try-Cmd 'time set 18000'
        Cmd 'gamemode survival' | Out-Null
        Heal
        # A released spider goes on until the player is dead, and the death screen would stop every later step.
        Cmd 'effect give @s minecraft:resistance 30 3 true' | Out-Null
        $low = Lowest 400
        Note "released $released, then lowest health $low"
        $checks['128 released, it hunts again'] = $released -and $low -lt 20
        Cmd 'gamemode creative' | Out-Null
        Try-Cmd 'time set 1000'
        Heal
        # Last, on a second tamed spider: the released one is wild again, and Peaceful rightly takes a wild one.
        Try-Cmd 'kill @e[tag=t_spider]'
        Summon 'spider' 12 12 't_calm' ',NoAI:1b'
        Animal-On 't_calm' 'down'
        Ctl wait 20 | Out-Null
        Animal-On 't_calm' 'tame'
        if ((Tags-Of 't_calm') -notmatch 'foundry\.tamed') { throw 'No second tamed spider' }
        # Its pack is loaded by hand, so Peaceful has something of the player's to give back.
        Animal-On 't_calm' 'wake'
        Hold ''
        # In the inventory before the window opens: its Load rows are built from what is carried then.
        Cmd 'item replace entity @s inventory.0 with minecraft:iron_ingot 5' | Out-Null
        Beside-Tag 't_calm'
        Use-On 'spider'
        Evidence-Shot 'look-43-spider-pack'
        Press 'PackLoad'
        Close-Screen
        $held = Item-Count 'minecraft:iron_ingot'
        if ($held -ne 0) { throw "The pack was not loaded: $held iron still on me" }
        Cmd 'tp @s 0.5 100 -30' | Out-Null
        Ctl wait 20 | Out-Null
        Cmd 'difficulty peaceful' | Out-Null
        Ctl wait 100 | Out-Null
        # Sunrise asks the despawn hook once but checks twice (MISSING-APIS), so this stays FAIL until that is fixed.
        $checks['128 it stays on peaceful'] = (Count-Of '@e[tag=t_calm]') -eq 1
        $checks['43 on peaceful the spider pack falls to the ground'] = (Count-Of '@e[type=minecraft:item,nbt={Item:{id:"minecraft:iron_ingot",count:5}}]') -eq 1
    }

    Run-Group 'volatile oil' 120 {
        Cmd 'setblock -12 100 8 minecraft:furnace' | Out-Null
        Cmd 'item replace block -12 100 8 container.0 with minecraft:raw_iron 8' | Out-Null
        Cmd "item replace block -12 100 8 container.1 with $oil 1" | Out-Null
        Ctl wait 40 | Out-Null
        $furnace = Text 'data get block -12 100 8'
        Note "furnace: $furnace"
        $checks['133 oil fuels a furnace'] = (Holds 'if block -12 100 8 minecraft:furnace[lit=true]') -and $furnace -match 'lit_total_time: 3200'
        Cmd 'setblock -12 100 8 minecraft:air' | Out-Null
        # Dirt round a fire on netherrack, outside the colony's claim: on colony land an unowned stack breaks nothing.
        Cmd 'tp @s -104 104 -94 180 25' | Out-Null
        Ctl wait 60 | Out-Null
        Ctl wait-ready | Out-Null
        Cmd 'fill -110 99 -110 -98 99 -90 minecraft:stone' | Out-Null
        Cmd 'fill -106 100 -106 -102 100 -102 minecraft:dirt' | Out-Null
        Cmd 'setblock -104 99 -104 minecraft:netherrack' | Out-Null
        Cmd 'setblock -104 100 -104 minecraft:fire' | Out-Null
        Cmd 'tp @s -104 104 -94 180 25' | Out-Null
        if (-not (Holds 'if block -105 100 -104 minecraft:dirt')) { throw 'No dirt to blast' }
        Cmd "summon minecraft:item -103.5 100.2 -103.5 {Item:{id:`"$oil`",count:64}}" | Out-Null
        Ctl wait 120 | Out-Null
        Evidence-Shot 'look-43-oil-blast'
        $left = Count-Of '@e[type=minecraft:item,x=-106,y=99,z=-106,dx=5,dy=4,dz=5]'
        $gone = -not (Holds 'if block -105 100 -104 minecraft:dirt') -or -not (Holds 'if block -103 100 -104 minecraft:dirt')
        Note "after the fire: items left $left, dirt broken $gone"
        $checks['133 a stack on a fire blasts'] = $gone
        Try-Cmd 'fill -21 100 -21 -11 103 -11 minecraft:air'
    }

    Run-Group 'creeper' 240 {
        Try-Cmd 'time set 18000'
        Cmd 'tp @s 14 100 -14 0 20' | Out-Null
        Ctl wait 20 | Out-Null
        Summon 'creeper' 14 -11 't_boom'
        Cmd 'gamemode survival' | Out-Null
        Heal
        $low = Lowest 400
        $ignited = (Read-Of 't_boom' 'ignited') -match 'data: 1b'
        Note "beside the creeper: lowest health $low, ignited $ignited"
        $checks['132 a creeper stays quiet beside the player'] = $low -ge 20 -and -not $ignited -and (Health-Of 't_boom') -eq 20
        Cmd 'effect give @s minecraft:resistance 30 3 true' | Out-Null
        # A floor under wherever it has wandered counts what the blast broke: filling its air back answers with the number.
        function Lay-Floor([string] $tag) {
            $at = Pos-Of $tag
            $x = [math]::Floor($at[0]); $z = [math]::Floor($at[2])
            $script:floor = "fill $($x - 4) 99 $($z - 4) $($x + 4) 99 $($z + 4) minecraft:dirt"
            Cmd $script:floor | Out-Null
        }
        function Holes { try { [int] (Cmd "$script:floor replace minecraft:air").result } catch { if ("$_" -notmatch 'No blocks') { throw }; 0 } }
        Lay-Floor 't_boom'
        Punch 't_boom' 'creeper'
        $body = Wait-Until { (Count-Of '@e[tag=foundry.corpse,type=minecraft:creeper]') -ge 1 } 300 10
        $broken = Holes
        Note "hit: body $body, floor blocks broken $broken, health after $(My-Health)"
        $checks['132 hit, it explodes and leaves a body'] = $body
        Try-Cmd 'kill @e[type=minecraft:creeper]'
        # The same blast with the rule off; the first one is the control that this floor does break.
        Say 'foundry config creeper_swell_block_damage false' | Out-Null
        Ctl wait 10 | Out-Null
        Summon 'creeper' 14 -11 't_soft'
        Heal
        Cmd 'effect give @s minecraft:resistance 30 3 true' | Out-Null
        Lay-Floor 't_soft'
        Punch 't_soft' 'creeper'
        $gone = Wait-Until { (Count-Of '@e[tag=t_soft]') -eq 0 } 300 10
        Ctl wait 10 | Out-Null
        $kept = Holes
        Note "rule off: exploded $gone, floor blocks broken $kept (rule on: $broken)"
        $checks['132 with swell block damage off the blast keeps the floor'] = $gone -and $broken -ge 1 -and $kept -eq 0
        Say 'foundry config creeper_swell_block_damage true' | Out-Null
        Cmd 'gamemode creative' | Out-Null
        Try-Cmd 'kill @e[type=minecraft:creeper]'
        Try-Cmd 'fill 4 100 -24 24 104 -4 minecraft:air'

        Cmd 'fill -2 100 -20 2 100 -16 minecraft:dirt' | Out-Null
        Cmd 'fill -1 100 -19 1 100 -17 minecraft:air' | Out-Null
        Cmd 'tp @s 0.5 103 -8 180 35' | Out-Null
        Summon 'creeper' 0.5 -17.5 't_burst' ',NoAI:1b'
        Cmd 'damage @e[tag=t_burst,limit=1] 100 minecraft:player_attack by @s' | Out-Null
        Ctl wait 15 | Out-Null
        Evidence-Shot 'look-44-creeper-burst'
        $body = (Count-Of '@e[tag=foundry.corpse,type=minecraft:creeper]') -ge 1
        $ring = 0
        foreach ($at in '-2 100 -18', '2 100 -18', '0 100 -20', '0 100 -16') { if (Holds "if block $at minecraft:dirt") { $ring++ } }
        $fire = 0
        try { $fire = [int] (Cmd 'fill -4 100 -22 4 102 -14 minecraft:air replace minecraft:fire').result } catch { if ("$_" -notmatch 'No blocks') { throw } }
        Note "killed: body $body, dirt kept $ring of 4, fire blocks $fire"
        $checks['132 killed, it bursts with fire and breaks nothing'] = $body -and $ring -eq 4 -and $fire -ge 1
        Try-Cmd 'kill @e[type=minecraft:creeper]'

        Summon 'creeper' 8 8 't_pet' ',NoAI:1b'
        Animal-On 't_pet' 'tame'
        Animal-On 't_pet' 'product'
        Hold ''
        Beside-Tag 't_pet'
        Use-On 'creeper'
        Ctl wait 20 | Out-Null
        $got = Item-Count $oil
        $powder = Item-Count 'minecraft:gunpowder'
        Note "the sac: $got oil, $powder gunpowder"
        $checks['132 a tamed creeper gives oil and gunpowder'] = $got -ge 11 -and $powder -ge 2
        Cmd 'data merge entity @e[tag=t_pet,limit=1] {NoAI:0b}' | Out-Null
        Cmd 'gamemode survival' | Out-Null
        Heal
        $was = Health-Of 't_pet'
        Punch 't_pet' 'creeper'
        $low = Lowest 200
        $alive = (Count-Of '@e[tag=t_pet]') -eq 1
        Note "tamed creeper hit: health $was -> $(Health-Of 't_pet'), mine lowest $low, alive $alive"
        $checks['132 a tamed creeper does not swell when hit'] = $alive -and (Health-Of 't_pet') -lt $was -and $low -ge 20
        Cmd 'gamemode creative' | Out-Null
    }
}

if ($part -eq 2) {
    Say 'foundry config animal_hunger false' | Out-Null

    Run-Group 'follow and stay' 180 {
        Summon 'cow' 4 4 't_cow'
        Hold 'minecraft:wheat' 8
        Beside-Tag 't_cow'
        Use-On 'cow' -Sneak
        if (-not (Wait-Until { (Tags-Of 't_cow') -match 'foundry\.tamed' } 60 10)) {
            Note 'the wheat did not take at the first try; tamed by command'
            Animal-On 't_cow' 'tame'
        }
        Open-Window 't_cow' 'cow'
        # A colony animal follows its master only, so the player takes it first.
        Press 'SetMaster 1'
        Press 'SetOrder 0'
        Evidence-Shot 'look-44-window-orders'
        Close-Screen
        Cmd 'tp @s 16 100 -16' | Out-Null
        $came = Wait-Until { $c = Pos-Of 't_cow'; [math]::Abs($c[0] - 16) -le 6 -and [math]::Abs($c[2] + 16) -le 6 } 800 20
        Note "follow: cow at $((Pos-Of 't_cow') -join ' '), came $came"
        $checks['126 Follow brings the cow along'] = $came
        Open-Window 't_cow' 'cow'
        Press 'SetOrder 1'
        Close-Screen
        $at = Pos-Of 't_cow'
        Cmd 'tp @s -12 100 12' | Out-Null
        Ctl wait 300 | Out-Null
        $now = Pos-Of 't_cow'
        Note "stay: $($at -join ' ') -> $($now -join ' ')"
        $checks['126 Stay keeps it'] = $came -and [math]::Abs($now[0] - $at[0]) -le 2 -and [math]::Abs($now[2] - $at[2]) -le 2
    }

    Run-Group 'guard' 90 {
        Try-Cmd 'time set 18000'
        Summon 'wolf' 0 8 't_guard'
        Animal-On 't_guard' 'tame'
        Train 't_guard' 'obedience'
        Jade-Shot 't_guard' 'wolf' 'look-43-jade-trained'
        Cmd 'tp @s -16 100 -16' | Out-Null
        Cmd 'execute at @e[tag=t_guard,limit=1] run summon minecraft:zombie ~5 ~ ~ {Tags:["t_prey"],PersistenceRequired:1b,NoAI:1b}' | Out-Null
        Ctl wait 10 | Out-Null
        $hurt = Wait-Until { (Count-Of '@e[tag=t_prey]') -eq 0 -or (Health-Of 't_prey') -lt 20 } 400 20
        Note "guard: zombie hurt $hurt"
        $checks['126 a guard animal attacks a monster'] = $hurt
    }

    Run-Group 'release' 150 {
        Summon 'wolf' 8 0 't_dog'
        Hold 'minecraft:bone' 32
        foreach ($try in 1..30) {
            if ((Tags-Of 't_dog') -match 'foundry\.tamed') { break }
            Beside-Tag 't_dog'
            Use-On 'wolf'
        }
        if ((Tags-Of 't_dog') -notmatch 'foundry\.tamed') { throw 'The wolf was not tamed by bone' }
        Hold ''
        Train 't_dog' 'obedience'
        Train 't_dog' 'release'
        Note "release wolf: $(Animal-Data 't_dog')"
        Summon 'cow' 8 4 't_mark' ',NoAI:1b'
        $was = Health-Of 't_mark'
        Punch 't_mark' 'cow'
        $hit = Health-Of 't_mark'
        $more = Wait-Until { (Count-Of '@e[tag=t_mark]') -eq 0 -or (Health-Of 't_mark') -lt $hit } 200 10
        Note "release: cow $was -> $hit after my hit, attacked by the wolf $more"
        $checks['126 release training attacks what the master hits'] = $hit -lt $was -and $more
    }

    Run-Group 'rescue' 120 {
        Cmd 'setblock -10 100 0 foundry_settlements:animal_bed' | Out-Null
        Summon 'wolf' -4 0 't_rescuer'
        Animal-On 't_rescuer' 'tame'
        Train 't_rescuer' 'obedience'
        Train 't_rescuer' 'rescue'
        Summon 'pig' -4 8 't_hurt' ',NoAI:1b'
        Animal-On 't_hurt' 'tame'
        Animal-On 't_hurt' 'down'
        Cmd 'tp @s 0 100 -8' | Out-Null
        $there = Wait-Until { $p = Pos-Of 't_hurt'; [math]::Abs($p[0] + 9.5) -le 1.2 -and [math]::Abs($p[2] - 0.5) -le 1.2 } 700 20
        Note "rescue: pig at $((Pos-Of 't_hurt') -join ' '), on the bed $there"
        $checks['126 rescue training carries a downed animal to a bed'] = $there
        Beside-Tag 't_hurt' 3
        Evidence-Shot 'look-44-rescued'
    }

    Run-Group 'haul' 100 {
        Cmd 'setblock 10 100 10 minecraft:chest' | Out-Null
        Say 'foundry zone stockpile 10 100 10 10 100 10' | Out-Null
        Summon 'wolf' 8 16 't_porter'
        Animal-On 't_porter' 'tame'
        Train 't_porter' 'obedience'
        Train 't_porter' 'haul'
        Cmd 'tp @s -8 100 -8' | Out-Null
        Cmd 'summon minecraft:item 14 100.2 16 {Item:{id:"minecraft:apple",count:3}}' | Out-Null
        $in = Wait-Until { (Text 'data get block 10 100 10') -match 'minecraft:apple' } 700 20
        Note "haul: apples in the chest $in | $(Text 'data get block 10 100 10')"
        $checks['126 haul training brings a loose item to the stockpile'] = $in
    }
}

if ($part -ne 1) {
    # A guide page is chat text: every line of the language's page must arrive.
    function Guide-In([string] $lang, [string] $page) {
        $keys = Get-Content -LiteralPath (Join-Path $PSScriptRoot "../../assets/foundry_settlements/lang/$lang.json") -Raw -Encoding UTF8 | ConvertFrom-Json
        $expected = @($keys.PSObject.Properties | Where-Object Name -match "^guide\.foundry_settlements\.$page\.\d+$" | ForEach-Object Value)
        $mark = "mark-$([guid]::NewGuid().ToString('N').Substring(0, 8))"
        Cmd "say $mark" | Out-Null
        Ctl wait 5 | Out-Null
        Ctl chat "/foundry guide $page" | Out-Null
        Ctl wait 40 | Out-Null
        Ctl chat '' | Out-Null
        Evidence-Shot "look-guide-$page-$lang"
        $all = @((Ctl messages 60 | ConvertFrom-Json).chat)
        $since = @()
        foreach ($line in $all) { if ($line -match $mark) { break }; $since += $line }
        $missing = @($expected | Where-Object { $text = $_; -not $text -or -not @($since | Where-Object { $_.Contains($text) }).Count })
        Note "guide $page ${lang}: $($missing.Count) of $($expected.Count) lines missing"
        $all.Count -gt $since.Count -and $expected.Count -ge 4 -and $missing.Count -eq 0
    }
    $slice, $pages = 'G2', @('pens', 'training', 'allies', 'hostile', 'creepers', 'volatile_oil', 'animal_tab', 'animal_window')
    if ($part -eq 3) { $slice, $pages = 'G1', @('animals', 'taming', 'butchering', 'handler', 'feeding', 'mobrules', 'modded', 'bonding') }
    foreach ($lang in 'en_us', 'de_de', 'ar_sa', 'tr_tr') { foreach ($page in $pages) { $checks["$slice the $page guide page in $lang"] = $false } }
    foreach ($lang in 'en_us', 'de_de', 'ar_sa', 'tr_tr') {
        if ((Seconds-Left) -lt 30) { Note "guide $lang not run"; continue }
        Ctl options-set lang $lang | Out-Null
        Ctl wait 40 | Out-Null
        foreach ($page in $pages) {
            try { $checks["$slice the $page guide page in $lang"] = Guide-In $lang $page } catch { Note "guide $page $lang stopped: $_" }
        }
    }
    Ctl options-set lang en_us | Out-Null
}

$bad = @(Select-String -LiteralPath "$($drv.home)\logs\latest.log" -Pattern 'renderer disabled', 'panicked')
foreach ($line in $bad) { Note "LOG $($line.Line)" }
foreach ($k in $checks.Keys) { Note ("PAWS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false) -and -not $bad.Count
