# The Enderman thief and the witch trader, the risen dead, and a zombie villager cured by a doctor (#47), run by
# pc-driver.ps1 on a flat world. Three runs, one per part, each within 10 minutes. $env:MOBS47_PART = 1 (Enderman
# theft, block pickup and repair, witch trade; the default), 2 (unburied bodies rise, and Peaceful gives them back),
# 3 (the cure). Screenshots must be looked at.
# The phantom is left out: its dive fails in Sunrise itself (#372).

$part = if ($env:MOBS47_PART) { $env:MOBS47_PART } else { '1' }
$evidence = Join-Path $PSScriptRoot '../evidence/mobs-47'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$chest = '4 100 4'
$colonists = '@e[type=foundry_settlements:colonist]'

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
    Run-Group '47 Enderman theft' {
        Cmd "item replace block $chest container.0 with minecraft:bread 32" | Out-Null
        Say 'foundry config enderman_theft_percent 100' | Out-Null
        Try-Cmd 'time set midnight'
        Ctl wait 40 | Out-Null
        # Colonists stock their own packs from this chest first, so count from after that.
        Ctl wait 600 | Out-Null
        $before = Chest-Count 'minecraft:bread'
        Cmd 'summon minecraft:enderman 10 100 10 {NoAI:1b,PersistenceRequired:1b}' | Out-Null
        $took = Wait-Until { (Chest-Count 'minecraft:bread') -lt $before } 600 20
        Ctl wait 40 | Out-Null
        $left = Chest-Count 'minecraft:bread'
        $at = Pos-Of '@e[type=minecraft:enderman,limit=1]'
        $messages = "$(Ctl messages 12)"
        Note "bread $before -> $left, enderman at $($at -join ' '), messages: $messages"
        $checks['47 a wild Enderman takes a stack from the stockpile at night and leaves'] = $took -and $left -eq ($before - 8) -and $messages -match 'An Enderman took' -and [math]::Abs($at[0] - 4) + [math]::Abs($at[2] - 4) -gt 15
        Face '@e[type=minecraft:enderman,limit=1]' 5
        Evidence-Shot '10-enderman-with-loot'
        Cmd 'damage @e[type=minecraft:enderman,limit=1] 200 minecraft:player_attack by @s' | Out-Null
        Ctl wait 40 | Out-Null
        $dropped = Count-Of '@e[type=minecraft:item,nbt={Item:{id:"minecraft:bread",count:8}}]'
        $checks['47 killing the Enderman drops what it took'] = $dropped -eq 1 -and (Count-Of '@e[type=minecraft:enderman,tag=!foundry.corpse]') -eq 0
        # Look down on the spot: the body lies over the dropped stack.
        Cmd "tp @s $($at[0]) $($at[1] + 4) $($at[2] + 2.5) 180 60" | Out-Null
        Ctl wait 30 | Out-Null
        Evidence-Shot '11-enderman-loot-dropped'
        Try-Cmd 'kill @e[type=minecraft:item]'
    }

    # The dirt patch from straight enough above to see its top.
    function Above-Shot([string] $label) {
        Cmd 'gamemode spectator' | Out-Null
        Cmd 'tp @s 16.5 108 12.5 0 62' | Out-Null
        Ctl wait 30 | Out-Null
        Evidence-Shot $label
        Cmd 'gamemode creative' | Out-Null
    }

    Run-Group '47 Enderman block pickup and repair' {
        Say 'foundry config enderman_theft_percent 0' | Out-Null
        # Two blocks high: an Enderman that climbs onto the dirt never picks any, as it only reaches from its feet up.
        Cmd 'fill 15 100 15 17 101 17 minecraft:dirt' | Out-Null
        Cmd 'fill 16 100 16 16 101 16 minecraft:air' | Out-Null
        Go 16.5 105 10.5 0 35
        Cmd 'summon minecraft:enderman 16 100 16 {PersistenceRequired:1b}' | Out-Null
        $carrying = 'minecraft:enderman,nbt={carriedBlockState:"minecraft:dirt"}'
        $took = Wait-Until { (Count-Of "@e[type=$carrying]") -eq 1 } 1200 10
        if (-not $took) { throw 'the Enderman picked up no dirt' }
        Evidence-Shot '12-enderman-carries-dirt'
        Try-Cmd 'kill @e[type=minecraft:enderman]'
        Ctl wait 40 | Out-Null
        # A dead Enderman drops its block; take it away so the repair has to use stock.
        Try-Cmd 'kill @e[type=minecraft:item]'
        $hole = $null
        foreach ($y in 100, 101) { foreach ($x in 15..17) { foreach ($z in 15..17) { if (-not ($x -eq 16 -and $z -eq 16) -and (Ask "execute if block $x $y $z minecraft:air") -match 'Test passed') { $hole = "$x $y $z" } } } }
        if (-not $hole) { throw 'no hole in the dirt' }
        $report = Say 'foundry repair'
        Note "hole at $hole"
        $checks['47 a block an Enderman takes in the claim is recorded as damage'] = $report -match '[1-9]\d*'
        Above-Shot '13-hole-before-repair'
        Cmd "item replace block $chest container.1 with minecraft:dirt 8" | Out-Null
        Say "foundry priority $($names[0]) build 1" | Out-Null
        Say "foundry priority $($names[0]) haul 1" | Out-Null
        Try-Cmd 'time set noon'
        Say 'foundry repair now' | Out-Null
        $mended = Wait-Until { (Ask "execute if block $hole minecraft:dirt") -match 'Test passed' } 2400 40
        $checks['47 a builder puts the block back from stock'] = $mended -and (Chest-Count 'minecraft:dirt') -eq 7
        Above-Shot '14-hole-repaired'
        foreach ($n in $names) { Say "foundry priority $n build 0" | Out-Null; Say "foundry priority $n haul 0" | Out-Null }
    }

    Run-Group '47 witch' {
        Try-Cmd 'time set noon'
        $guard = $names[1]
        Cmd "item replace entity $(Selector $guard) weapon.mainhand with minecraft:iron_sword" | Out-Null
        Try-Cmd "foundry priority $guard guard 1"
        Cmd 'summon minecraft:witch -10 100 8 {PersistenceRequired:1b}' | Out-Null
        Cmd "tp $colonists -9 100 9" | Out-Null
        $full = Health-Of '@e[type=minecraft:witch,limit=1]'
        Ctl wait 1200 | Out-Null
        $witchNow = Health-Of '@e[type=minecraft:witch,limit=1]'
        $guardNow = Health-Of (Selector $guard)
        Note "witch health $full -> $witchNow; guard $guardNow"
        $checks['47 a neutral witch and an armed guard leave each other alone'] = $witchNow -ge $full -and $guardNow -ge 20
        Try-Cmd 'data merge entity @e[type=minecraft:witch,limit=1] {NoAI:1b}'
        Try-Cmd "tp $colonists 0 100 -10"
        Face '@e[type=minecraft:witch,limit=1]' 3
        Evidence-Shot '20-witch'
        Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
        function Use-Witch {
            $near = @((Ctl entities 6 minecraft:witch | ConvertFrom-Json).entities | Sort-Object distance) | Select-Object -First 1
            if (-not $near) { throw 'No witch in reach' }
            Ctl look-at entity $near.id | Out-Null
            Ctl interact-entity $near.id | Out-Null
            Ctl wait 20 | Out-Null
        }
        Use-Witch
        $open = (Screen-Name) -eq 'container'
        Evidence-Shot '21-witch-trade-window'
        $checks['47 a neutral witch opens her trade window'] = $open
        if ($open) {
            Cmd 'item replace entity @s inventory.0 with foundry_settlements:silver 64' | Out-Null
            Cmd 'item replace entity @s inventory.1 with foundry_settlements:silver 64' | Out-Null
            $before = Say 'clear @s foundry_settlements:silver 0'
            $held = Ask 'data get entity @s Inventory'
            # One more of the first two goods: the "+" buttons are at GUI x 424, rows 20 apart.
            foreach ($row in 218, 238) { Ctl click-at 424 $row | Out-Null; Ctl wait 10 | Out-Null }
            Evidence-Shot '22-witch-trade-picked'
            Say 'foundry debug press Accept' | Out-Null
            Ctl wait 20 | Out-Null
            $after = Say 'clear @s foundry_settlements:silver 0'
            $now = Ask 'data get entity @s Inventory'
            $new = @(Item-Ids $now | Where-Object { @(Item-Ids $held) -notcontains $_ })
            Note "bought: $($new -join ', ')"
            $checks['47 a trade with the witch takes silver and gives goods'] = $before -ne $after -and $new.Count -ge 1
        }
        Close-Screen
        # A real blow: the damage command shows mod hooks no causer in Sunrise.
        Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
        $near = @((Ctl entities 6 minecraft:witch | ConvertFrom-Json).entities | Sort-Object distance) | Select-Object -First 1
        if (-not $near) { throw 'No witch in reach' }
        Ctl look-at entity $near.id | Out-Null
        Ctl attack $near.id | Out-Null
        Ctl wait 40 | Out-Null
        Note "witch health after the blow: $(Health-Of '@e[type=minecraft:witch,limit=1]')"
        Use-Witch
        $refused = (Screen-Name) -eq 'playing' -and "$(Ctl messages 8)" -match 'will not trade'
        Ctl key t tap | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot '23-witch-refuses'
        Close-Screen
        $checks['47 a witch that was hurt refuses to trade'] = $refused
    }
}

if ($part -eq '2') {
    Say 'foundry corpse stripping off' | Out-Null
    Say 'foundry config undead_rise_percent 100' | Out-Null
    Say 'foundry config undead_rise_after_hours 0' | Out-Null
    $risen = '@e[tag=foundry.risen]'
    # The corpse list does not say who has already risen, so this reads the saved body.
    function Marked-Risen([string] $name) {
        Ctl save-all | Out-Null
        Ctl wait 40 | Out-Null
        $pattern = '"name":"{0}"(?:(?!"name":").)*?"risen":true' -f $name
        foreach ($file in Get-ChildItem "$instance\saves\$world" -Recurse -Filter *.dat) {
            try {
                $in = [IO.File]::Open($file.FullName, 'Open', 'Read', 'ReadWrite')
                try {
                    $out = New-Object IO.MemoryStream
                    (New-Object IO.Compression.GZipStream($in, [IO.Compression.CompressionMode]::Decompress)).CopyTo($out)
                } finally { $in.Dispose() }
                $bytes = $out.ToArray()
            } catch { continue }
            if ([Text.Encoding]::UTF8.GetString($bytes) -match $pattern) { return $true }
        }
        $false
    }
    function Fall([string] $name) {
        Try-Cmd "effect clear $(Selector $name)"
        Cmd "item replace entity $(Selector $name) weapon.mainhand with minecraft:iron_sword" | Out-Null
        Cmd "item replace entity $(Selector $name) armor.chest with minecraft:iron_chestplate" | Out-Null
        Ctl wait 10 | Out-Null
        Cmd "kill $(Selector $name)" | Out-Null
        Ctl wait 40 | Out-Null
    }

    Run-Group '47 rising dead' {
        $dead = $names[0]
        Cmd "tp $(Selector $dead) 10 100 10" | Out-Null
        Fall $dead
        Say 'foundry corpses' | Out-Null
        Try-Cmd 'time set midnight'
        $rose = Wait-Until { (Count-Of $risen) -eq 1 } 600 20
        if (-not $rose) { throw 'nothing rose' }
        Try-Cmd "data merge entity @e[tag=foundry.risen,limit=1] {NoAI:1b}"
        $label = Ask "data get entity @e[tag=foundry.risen,limit=1] CustomName"
        $gear = Ask "data get entity @e[tag=foundry.risen,limit=1] equipment"
        Note "risen name: $label; gear: $gear"
        $checks['47 an unburied body rises at night with its name and gear'] = $label -match "Risen|$dead" -and $gear -match 'iron_sword' -and $gear -match 'iron_chestplate'
        $checks['47 a risen one picks nothing up'] = (Count-Of '@e[tag=foundry.risen,nbt={CanPickUpLoot:0b}]') -eq 1
        # Sent to another dimension, it stays where its body is looked for.
        # The pig shows that the command does send an unmarked mob away.
        Cmd 'summon minecraft:pig 10 100 8 {NoAI:1b,Tags:["probe"]}' | Out-Null
        Try-Cmd 'execute in minecraft:the_nether run tp @e[tag=probe] 0 100 0'
        Try-Cmd 'execute in minecraft:the_nether run tp @e[tag=foundry.risen,limit=1] 0 100 0'
        Ctl wait 40 | Out-Null
        $pig = Count-Of '@e[tag=probe,x=10,y=100,z=10,distance=..24]'
        $stayed = Count-Of '@e[tag=foundry.risen,x=10,y=100,z=10,distance=..24]'
        Note "after the nether tp: pig $pig, risen $stayed here"
        $checks['47 a risen one cannot leave its dimension'] = $pig -eq 0 -and $stayed -eq 1
        Face '@e[tag=foundry.risen,limit=1]' 4
        Evidence-Shot '30-risen'
        Try-Cmd 'kill @e[type=minecraft:item]'
        Cmd 'damage @e[tag=foundry.risen,limit=1] 500 minecraft:player_attack by @s' | Out-Null
        Ctl wait 60 | Out-Null
        $list = Say 'foundry corpses'
        $swords = Count-Of '@e[type=minecraft:item,nbt={Item:{id:"minecraft:iron_sword"}}]'
        $plates = Count-Of '@e[type=minecraft:item,nbt={Item:{id:"minecraft:iron_chestplate"}}]'
        $zombies = Count-Of '@e[type=minecraft:zombie]'
        $marked = Marked-Risen $dead
        Note "after the kill: $swords sword, $plates chestplate on the ground, $zombies zombie bodies, marked $marked; $list"
        $checks['47 killing the risen gives the body back, marked as risen'] = (Count-Of $risen) -eq 0 -and $zombies -eq 0 -and $list -match $dead -and $marked
        $checks['47 the risen dead drop their gear once'] = $swords -eq 1 -and $plates -eq 1
        Evidence-Shot '31-risen-killed'
        Cmd 'time add 24000' | Out-Null
        Ctl wait 200 | Out-Null
        $checks['47 a body that rose once does not rise again'] = (Count-Of $risen) -eq 0
        Try-Cmd 'kill @e[type=minecraft:item]'
    }

    Run-Group '47 Peaceful returns the risen' {
        $dead = $names[1]
        Cmd 'time set 1000' | Out-Null
        Cmd "tp $(Selector $dead) -10 100 10" | Out-Null
        Fall $dead
        Cmd 'time add 24000' | Out-Null
        Ctl wait 20 | Out-Null
        Try-Cmd 'time set midnight'
        $rose = Wait-Until { (Count-Of $risen) -eq 1 } 600 20
        if (-not $rose) {
            Cmd 'time add 24000' | Out-Null
            $rose = Wait-Until { (Count-Of $risen) -eq 1 } 600 20
        }
        if (-not $rose) { throw 'the second body did not rise' }
        # An Enderman with stolen goods stands by: Peaceful has to give those back too.
        Cmd "item replace block $chest container.0 with minecraft:bread 16" | Out-Null
        Say 'foundry config enderman_theft_percent 100' | Out-Null
        Cmd 'summon minecraft:enderman 10 100 10 {NoAI:1b,PersistenceRequired:1b}' | Out-Null
        $stole = Wait-Until { (Chest-Count 'minecraft:bread') -lt 16 } 600 20
        Try-Cmd 'difficulty peaceful'
        $gone = Wait-Until { (Count-Of $risen) -eq 0 } 200 10
        Ctl wait 40 | Out-Null
        $loot = Count-Of '@e[type=minecraft:item,nbt={Item:{id:"minecraft:bread",count:8}}]'
        $checks['47 on Peaceful a thieving Enderman gives its loot back'] = $stole -and $loot -eq 1
        Say 'foundry config enderman_theft_percent 0' | Out-Null
        Try-Cmd 'kill @e[type=minecraft:item]'
        Ctl wait 40 | Out-Null
        $list = Say 'foundry corpses'
        Go -9.5 100 7.5 0 40
        Evidence-Shot '32-peaceful-body-back'
        $checks['47 on Peaceful a risen one is its body again'] = $gone -and $list -match $dead -and (Marked-Risen $dead)
        # Stripping the returned body shows its gear came back with it: it comes off onto the ground. Six blocks
        # off, so the player picks none of it up.
        Try-Cmd 'kill @e[type=minecraft:item]'
        Cmd 'tp @s -9.5 100 16.5 180 20' | Out-Null
        Ctl wait 30 | Out-Null
        Note "strip: $(Say 'foundry corpse strip')"
        Ctl wait 40 | Out-Null
        $swords = Count-Of '@e[type=minecraft:item,nbt={Item:{id:"minecraft:iron_sword"}}]'
        $plates = Count-Of '@e[type=minecraft:item,nbt={Item:{id:"minecraft:iron_chestplate"}}]'
        Note "off the body: $swords sword, $plates chestplate"
        $checks['47 the returned body still has its gear'] = $swords -eq 1 -and $plates -eq 1
        Evidence-Shot '33-returned-body-stripped'
    }
}

if ($part -eq '3') {
    Run-Group '47 cure' {
        # A backstory can rule doctoring out (a Mercenary never works as one), so recruit until someone will.
        $doctor = $null
        $camp = @($names)
        foreach ($i in 0..5) {
            if ($i -ge $camp.Count) { $camp += @(Recruit 1)[0] }
            try { Say "foundry priority $($camp[$i]) doctor 1" | Out-Null; $doctor = $camp[$i]; break }
            catch { Note "$($camp[$i]) will not doctor: $_" }
        }
        if (-not $doctor) { throw 'nobody will work as a doctor' }
        foreach ($other in $camp | Where-Object { $_ -ne $doctor }) { Try-Cmd "foundry priority $other doctor 0" }
        Say "foundry skill set $doctor doctor 10" | Out-Null
        Cmd 'setblock 8 100 10 foundry_settlements:hospital_bed[facing=south,part=foot]' | Out-Null
        Cmd 'setblock 8 100 11 foundry_settlements:hospital_bed[facing=south,part=head]' | Out-Null
        Cmd "item replace block $chest container.0 with minecraft:golden_apple 1" | Out-Null
        Cmd "item replace block $chest container.1 with foundry_settlements:herbal_medicine 4" | Out-Null
        Cmd "item replace block $chest container.2 with minecraft:bread 32" | Out-Null
        Try-Cmd 'time set noon'
        $zombie = '@e[type=minecraft:zombie_villager,limit=1]'
        Cmd 'summon minecraft:zombie_villager 14 100 8 {PersistenceRequired:1b,equipment:{head:{id:"minecraft:iron_helmet"}}}' | Out-Null
        Go 14.5 100 6.5 0 15
        Say 'foundry animal down' | Out-Null
        $held = Wait-Until { (Ask "data get entity $zombie Tags") -match 'foundry\.held' } 400 20
        Evidence-Shot '40-zombie-villager-down'
        $checks['47 a downed zombie villager is held while a hospital bed is free'] = $held
        $guests = Say 'foundry guests'
        $laid = Wait-Until { $p = Pos-Of $zombie; [math]::Abs($p[0] - 8.5) + [math]::Abs($p[2] - 11) -lt 2.5 } 2400 40
        Ctl wait 100 | Out-Null
        Go 8.5 102 6.5 0 30
        Evidence-Shot '41-doctor-treats'
        # The bed faces south with its head at z 11: the patient lies along it, head to the pillow.
        $turn = Ask "data get entity $zombie Rotation"
        $p = Pos-Of $zombie
        Note "patient at $($p -join ' '), $turn"
        $checks['47 the patient lies along the hospital bed'] = $turn -match '\[90(\.0)?f' -and $p[2] -ge 11 -and $p[2] -lt 11.2
        Go 4.5 102 11 -90 30
        Evidence-Shot '41b-patient-from-side'
        $checks['47 the doctor carries the zombie villager to the hospital bed'] = $laid
        Note "apple left $(Chest-Count 'minecraft:golden_apple'), medicine left $(Chest-Count 'foundry_settlements:herbal_medicine')"
        # 6000 ticks of treatment, at the normal speed: after a `tick sprint` the client stopped taking packets and
        # every later picture showed the old scene.
        $cured = Wait-Until { (Count-Of '@e[type=minecraft:zombie_villager]') -eq 0 } 7600 200
        Ctl wait 200 | Out-Null
        $used = (Chest-Count 'minecraft:golden_apple') -eq 0 -and (Chest-Count 'foundry_settlements:herbal_medicine') -lt 4
        Go 8.5 102 6.5 0 30
        Evidence-Shot '42-bed-after-cure'
        # A Wanderer is a guest until they reach the meeting spot, and then a colonist of that name.
        $guests = Say 'foundry guests'
        $wanderer = '@e[type=foundry_settlements:colonist,name=Wanderer]'
        $left = Count-Of '@e[type=minecraft:zombie_villager]'
        $there = Count-Of $wanderer
        Note "zombie villagers left $left, Wanderers $there, guests: $guests"
        $checks['47 the cure takes a golden apple and medicine and makes a Wanderer'] = $cured -and $used -and $left -eq 0 -and $there -eq 1
        Face '@e[type=foundry_settlements:colonist,name=Wanderer,limit=1]' 4
        Evidence-Shot '43-cured-wanderer'
    }
}

foreach ($k in $checks.Keys) { Note ("MOBS47 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
