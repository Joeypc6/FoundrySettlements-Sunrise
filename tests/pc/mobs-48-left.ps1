# What the review of #48 and #49 still asked to see in a game, run by pc-driver.ps1. Three runs, one per part, each
# within 10 minutes (the parts together do not fit one). $env:MOBS48L_PART = 1 (the P0 recipe steps, a switched-off
# event, a snow golem in a desert, Illager scouts; flat world, the default), 2 (a trial chamber and an outpost;
# -World normal), 3 (a Piglin in the Nether and the ender dragon; flat world). Screenshots must be looked at.

$part = if ($env:MOBS48L_PART) { $env:MOBS48L_PART } else { '1' }
$evidence = Join-Path $PSScriptRoot '../evidence/mobs-48-left'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
# A failing `execute if` is a failed command, so this asks with Ctl and returns the reply.
function Ask([string] $c) { (Ctl command $c | ConvertFrom-Json).chat -join ' ' }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Screen-Name { "$((Ctl screen | ConvertFrom-Json).screen)" }
function Close-Screen { Ctl close | Out-Null; Ctl wait 10 | Out-Null }
function Chat-Shot([string] $label) { Ctl key t tap | Out-Null; Ctl wait 10 | Out-Null; Evidence-Shot $label; Close-Screen }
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
function Run-Group([string] $name, [scriptblock] $body) {
    try { & $body } catch { Note "group $name stopped: $_"; $checks["$name group ran to its end"] = $false }
    finally { try { Ctl key shift up | Out-Null; Ctl close | Out-Null; Cmd 'gamemode creative' | Out-Null } catch { Note "group $name cleanup: $_" } }
}
# The first recruit who can haul: some colonists are born unable to do plain labor.
function Recruit-Worker {
    foreach ($i in 1..6) {
        if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
        $who = $Matches[1]
        Say "foundry schedule $who day" | Out-Null
        if ((Say "foundry info $who") -notmatch 'Incapable of:[^|]*plain labor') { return $who }
    }
    throw 'No recruit can haul'
}
# Whether a saved data file of the world holds text matching the pattern (the camps are JSON inside gzip NBT).
function Saved-Match([string] $pattern) {
    Ctl save-all | Out-Null
    Ctl wait 40 | Out-Null
    foreach ($file in Get-ChildItem "$instance\saves\$world" -Recurse -Filter *.dat) {
        try {
            $in = [IO.File]::Open($file.FullName, 'Open', 'Read', 'ReadWrite')
            try {
                $out = New-Object IO.MemoryStream
                (New-Object IO.Compression.GZipStream($in, [IO.Compression.CompressionMode]::Decompress)).CopyTo($out)
            } finally { $in.Dispose() }
            $bytes = $out.ToArray()
        } catch {
            try { $bytes = [IO.File]::ReadAllBytes($file.FullName) } catch { continue }
        }
        $text = [Text.Encoding]::UTF8.GetString($bytes)
        if ($text -match $pattern) { Note "saved in $($file.Name): $($Matches[0])"; return $true }
    }
    $false
}
function Easy { Try-Cmd 'difficulty easy'; Try-Cmd 'effect give @e[type=foundry_settlements:colonist] minecraft:resistance 600 4 true'; Try-Cmd 'effect give @s minecraft:resistance 600 4 true' }
# A small stone floor with air above, for a place in the sky or the Nether.
function Pad([int] $x, [int] $y, [int] $z, [int] $r = 6) {
    Cmd "tp @s $x $($y + 1) $z" | Out-Null
    Ctl wait 60 | Out-Null
    Try-Cmd "fill $($x - $r) $($y + 1) $($z - $r) $($x + $r) $($y + 5) $($z + $r) minecraft:air"
    Cmd "fill $($x - $r) $y $($z - $r) $($x + $r) $y $($z + $r) minecraft:stone" | Out-Null
    Cmd "tp @s $x.5 $($y + 1) $z.5 0 20" | Out-Null
    Ctl wait 20 | Out-Null
}
function Locate([string] $structure) {
    $answer = Say "locate structure $structure"
    if ($answer -notmatch '\[(-?\d+), ~, (-?\d+)\]') { throw "No ${structure}: $answer" }
    , @([int] $Matches[1], [int] $Matches[2])
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty peaceful', 'gamemode creative') { Try-Cmd $c }

if ($part -eq '1') {
    Go 0.5 -60 0.5 0 0
    Say 'foundry found MobTest' | Out-Null
    $worker = Recruit-Worker

    Run-Group '48 recipe: data rows, commands, items' {
        Cmd 'summon minecraft:llama 2 -60 2 {NoAI:1b}' | Out-Null
        Go 2.5 -60 -0.5 0 20
        $llama = Say 'foundry animal info'
        Evidence-Shot '10-llama-info'
        $checks['48 a llama has five pack slots'] = $llama -match 'pack_slots 5'
        Try-Cmd 'kill @e[type=minecraft:llama]'
        Easy
        Cmd 'summon minecraft:wither 14 -60 2 {NoAI:1b,Invul:0}' | Out-Null
        Go 14.5 -58 -3.5 0 15
        # The command looks only for tameable animals within 8 blocks, so a refused wither is "No animal nearby".
        $near = Count-Of '@e[type=minecraft:wither,distance=..8]'
        $wither = Ask 'foundry animal info'
        Note "withers within 8: $near; wither info: $wither"
        Evidence-Shot '10b-wither-refused'
        $checks['48 a wither gets no taming, knock-out or corpse option'] = $near -eq 1 -and $wither -match 'No animal nearby'
        Try-Cmd 'kill @e[type=minecraft:wither]'
        Try-Cmd 'kill @e[type=minecraft:item]'
        $mobs = Say 'foundry mobs'
        # A world under 3 days old refuses the days before it looks for the name, so ask for none.
        $nobody = Ask 'foundry colonist awake Nobody 0'
        Note "mobs: $mobs | nobody: $nobody"
        $checks['48 foundry mobs answers and an unknown colonist is refused'] = $mobs -match 'mob event' -and $nobody -match 'No colonist named Nobody'
        # Guano to bone meal through a crafter, read as the item it throws out.
        Cmd 'setblock 8 -60 -4 minecraft:crafter[orientation=up_north]' | Out-Null
        Cmd 'item replace block 8 -60 -4 container.0 with foundry_settlements:guano 1' | Out-Null
        Cmd 'setblock 9 -60 -4 minecraft:redstone_block' | Out-Null
        Ctl wait 40 | Out-Null
        $meal = Count-Of '@e[type=minecraft:item,nbt={Item:{id:"minecraft:bone_meal"}}]'
        $checks['48 guano crafts into bone meal'] = $meal -ge 1
        Try-Cmd 'setblock 9 -60 -4 minecraft:air'
        Try-Cmd 'kill @e[type=minecraft:item]'
        Cmd 'setblock 4 -60 -4 foundry_settlements:boss_remains' | Out-Null
        Go 4.5 -59 -1.5 180 35
        Evidence-Shot '11-boss-remains-block'
        Cmd 'gamemode survival' | Out-Null
        Ctl break 4 -60 -4 | Out-Null
        Ctl wait 40 | Out-Null
        $gone = (Ask 'execute if block 4 -60 -4 minecraft:air') -match 'Test passed'
        $drops = Count-Of '@e[type=minecraft:item]'
        Note "boss remains broken: $gone, item entities $drops"
        $checks['48 boss remains broken in survival drop nothing'] = $gone -and $drops -eq 0
        Cmd 'gamemode creative' | Out-Null
    }

    Run-Group '48 a switched-off event does not come' {
        Easy
        Go 0.5 -60 0.5 0 0
        Say 'foundry config event_rampage false' | Out-Null
        $refused = "$((Ctl command 'foundry event rampage' | ConvertFrom-Json).chat -join ' ')"
        Ctl wait 40 | Out-Null
        $checks['48 a switched-off rampage is refused and nothing comes'] = $refused -match 'disabled' -and (Count-Of '@e[tag=foundry.event]') -eq 0
        Chat-Shot '12-rampage-switched-off'
        foreach ($k in 'event_insanity', 'event_sniffer', 'event_undead') { Say "foundry config $k false" | Out-Null }
        # The scheduler's own pick, with only the herd left on.
        Say 'foundry debug mobs due' | Out-Null
        $came = Wait-Until { (Count-Of '@e[tag=foundry.event]') -ge 3 } 200 10
        $frenzied = Count-Of '@e[tag=foundry.frenzy]'
        Note "scheduled pick with only migration on: $(Count-Of '@e[tag=foundry.event]') marked, $frenzied frenzied"
        $checks['48 the scheduler picks only an event that is on'] = $came -and $frenzied -eq 0
        Chat-Shot '13-only-the-herd'
        Try-Cmd 'kill @e[tag=foundry.event]'
        Ctl wait 40 | Out-Null
        Say 'foundry config event_migration false' | Out-Null
        Say 'foundry debug mobs due' | Out-Null
        Ctl wait 200 | Out-Null
        $checks['48 with every event off the scheduler brings nothing'] = (Count-Of '@e[tag=foundry.event]') -eq 0
        foreach ($k in 'event_rampage', 'event_insanity', 'event_migration', 'event_sniffer', 'event_undead') { Say "foundry config $k true" | Out-Null }
    }

    Run-Group '48 a snow golem in a desert' {
        Try-Cmd 'kill @e[type=!minecraft:player,type=!foundry_settlements:colonist]'
        Cmd 'fillbiome -15 -62 -15 15 -47 15 minecraft:desert' | Out-Null
        Say 'foundry learn golemcraft' | Out-Null
        $chest = '4 -60 4'
        Cmd "setblock $chest minecraft:chest" | Out-Null
        Say "foundry zone stockpile $chest $chest" | Out-Null
        Cmd "item replace block $chest container.0 with minecraft:snow_block 2" | Out-Null
        Cmd "item replace block $chest container.1 with minecraft:carved_pumpkin 1" | Out-Null
        Say "foundry priority $worker build 1" | Out-Null
        Say "foundry priority $worker haul 1" | Out-Null
        Go 8.5 -60 2.5 0 20
        Say 'foundry menu golems' | Out-Null
        Ctl wait 20 | Out-Null
        Say 'foundry debug press OrderGolem 1' | Out-Null
        Ctl wait 20 | Out-Null
        Close-Screen
        Go 4.5 -59 12.5 180 25
        $built = Wait-Until { (Count-Of '@e[type=minecraft:snow_golem]') -eq 1 } 2400 40
        if (-not $built) { throw 'No snow golem was built' }
        # With its AI: Sunrise runs no species step for a NoAI mob, so a NoAI golem never melts.
        Cmd 'summon minecraft:snow_golem 0 -60 8 {Tags:["t_wild"]}' | Out-Null
        Ctl wait 300 | Out-Null
        # A mob that would die can instead be left lying at 1 health (the mod's knock-down), so dead or hurt.
        $wild = Count-Of '@e[tag=t_wild]'
        $wildHealth = if ($wild) { Health-Of '@e[tag=t_wild,limit=1]' } else { 0 }
        if ($wild) { Note "the wild golem still there: $(Ask 'data get entity @e[tag=t_wild,limit=1] Tags')" }
        $ours = '@e[type=minecraft:snow_golem,tag=foundry.tamed,limit=1]'
        $health = Health-Of $ours
        Note "after 300 ticks in the desert: wild golems left $wild at health $wildHealth, colony golem health $health"
        $checks['48 a wild snow golem takes the melt damage there'] = $wildHealth -lt 4
        $checks['48 a colony snow golem does not melt in the desert'] = $health -eq 4
        Cmd "execute at $ours run tp @s ~ ~1 ~4 180 15" | Out-Null
        Ctl wait 30 | Out-Null
        Evidence-Shot '14-snow-golem-in-desert'
    }

    Run-Group '48 Illager scouts' {
        Easy
        Say "foundry priority $worker build 0" | Out-Null
        Go 0.5 -60 0.5 270 5
        # A real patrol outside the claim (64) and inside patrol reach (192); no debug aid.
        foreach ($z in 0, 3) { Cmd "summon minecraft:pillager 80 -60 $z {Patrolling:1b,PersistenceRequired:1b,NoAI:1b,Tags:[`"t_patrol`"]}" | Out-Null }
        Ctl wait 20 | Out-Null
        Note "patrol: $(Count-Of '@e[tag=t_patrol]')"
        Cmd 'tick sprint 6600' | Out-Null
        $seen = Wait-Until { "$(Ctl messages 8)" -match 'scouts have seen' } 9000 200
        $checks['48 an Illager patrol that stays is reported as scouts'] = $seen
        Chat-Shot '15-scouts-have-seen'
        Try-Cmd 'tick sprint stop'
        Cmd 'tp @s 74 -59 1 270 5' | Out-Null
        Ctl wait 40 | Out-Null
        Evidence-Shot '16-patrol'
    }

    Run-Group '48 a colonist set awake for days' {
        Try-Cmd 'kill @e[tag=t_patrol]'
        Try-Cmd 'difficulty peaceful'
        Cmd 'tick sprint 72000' | Out-Null
        $old = Wait-Until { [long] (Cmd 'time query gametime').result -gt 73000 } 90000 400
        Try-Cmd 'tick sprint stop'
        if (-not $old) { throw 'The world did not reach 3 days' }
        # A fresh recruit: the earlier ones have lived three days unfed.
        if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
        $late = $Matches[1]
        $awake = Say "foundry colonist awake $late 3"
        Note "awake: $awake"
        $checks['48 a colonist can be set 3 days awake'] = $awake -match "$late has now been awake for 3 days"
        Chat-Shot '17-awake-3-days'
    }
}

if ($part -eq '2') {
    Run-Group '48 a trial chamber as an old danger' {
        $at = Locate 'minecraft:trial_chambers'
        $hx = $at[0] + 170
        Pad $hx 150 $at[1]
        Say 'foundry found DeepTest' | Out-Null
        Say 'foundry debug mobs danger' | Out-Null
        Ctl wait 40 | Out-Null
        $status = Say 'foundry mobs'
        $found = $status -match 'Known old dangers: ([1-9]\d*) active'
        $before = if ($found) { [int] $Matches[1] } else { 0 }
        $checks['48 a trial chamber by the colony is recorded as an old danger'] = $found
        Chat-Shot '20-trial-chamber-warned'
        # A vault of the chamber's kind inside the site, opened with a trial key by the owner.
        $vx = $at[0] + 4
        $vz = $at[1] + 4
        Cmd "tp @s $vx -20 $vz" | Out-Null
        Ctl wait 80 | Out-Null
        Try-Cmd "fill $($vx - 3) -30 $($vz - 3) $($vx + 3) -27 $($vz + 3) minecraft:air"
        Cmd "fill $($vx - 3) -31 $($vz - 3) $($vx + 3) -31 $($vz + 3) minecraft:stone" | Out-Null
        Cmd "setblock $vx -30 $vz minecraft:vault[facing=north]" | Out-Null
        Cmd 'item replace entity @s weapon.mainhand with minecraft:trial_key 1' | Out-Null
        Go ($vx + 0.5) -30 ($vz - 1.5) 0 30
        Ctl wait 60 | Out-Null
        Evidence-Shot '21-vault'
        Ctl interact $vx -30 $vz north | Out-Null
        Ctl wait 100 | Out-Null
        Pad $hx 150 $at[1]
        $status = Say 'foundry mobs'
        $after = if ($status -match 'Known old dangers: (\d+) active') { [int] $Matches[1] } else { -1 }
        Note "old dangers active: $before before the key, $after after; $(Ctl messages 8)"
        $checks['48 a trial key in a vault clears the trial chamber'] = $found -and $after -eq $before - 1
        Chat-Shot '22-trial-chamber-cleared'
    }

    Run-Group '48 an outpost base' {
        $at = Locate 'minecraft:pillager_outpost'
        $hx = $at[0] + 200
        Pad $hx 150 $at[1]
        Say 'foundry found PostTest' | Out-Null
        Say 'foundry debug mobs danger' | Out-Null
        Ctl wait 40 | Out-Null
        # To the outpost: its pillagers are cleared and a patrol captain of it falls.
        Easy
        Cmd "tp @s $($at[0]) 120 $($at[1])" | Out-Null
        Ctl wait 100 | Out-Null
        $where = "x=$($at[0]),y=80,z=$($at[1]),distance=..80"
        Note "pillagers at the outpost: $(Count-Of "@e[type=minecraft:pillager,$where]")"
        Evidence-Shot '23-outpost'
        Try-Cmd "kill @e[type=minecraft:pillager,$where]"
        Cmd "summon minecraft:pillager $($at[0]) 100 $($at[1]) {PatrolLeader:1b,NoAI:1b,NoGravity:1b,Tags:[`"t_captain`"]}" | Out-Null
        Ctl wait 20 | Out-Null
        Cmd 'damage @e[tag=t_captain,limit=1] 100 minecraft:player_attack by @s' | Out-Null
        Ctl wait 40 | Out-Null
        $said = $false
        foreach ($i in 1..10) {
            Try-Cmd "kill @e[type=minecraft:pillager,x=$($at[0]),y=80,z=$($at[1]),distance=..96]"
            Ctl wait 40 | Out-Null
            if ("$(Ctl messages 20)" -match 'outpost .* has been destroyed') { $said = $true; break }
        }
        Note "$(Ctl messages 8)"
        $checks['48 an outpost base is known and falls with its captain and pillagers'] = $said
        Chat-Shot '24-outpost-destroyed'
    }
}

if ($part -eq '3') {
    Go 0.5 -60 0.5 0 0
    Say 'foundry found MobTest' | Out-Null
    $worker = Recruit-Worker
    # The dragon leaves remains only for a colony with a town hall: placed by hand.
    Cmd 'item replace entity @s weapon.mainhand with foundry_settlements:town_hall' | Out-Null
    Go 6.5 -60 3.5 0 50
    Ctl interact 6 -61 5 up | Out-Null
    Ctl wait 40 | Out-Null
    $checks['49 setup: a town hall stands'] = (Ask 'execute if block 6 -60 5 foundry_settlements:town_hall') -match 'Test passed'
    Close-Screen
    Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
    $mobs = Say 'foundry mobs'
    $nobody = Ask 'foundry colonist awake Nobody 0'
    Note "mobs: $mobs | nobody: $nobody"
    $checks['48 foundry mobs answers and an unknown colonist is refused'] = $mobs -match 'mob event' -and $nobody -match 'No colonist named Nobody'

    # The same click on an overworld Piglin, so a failure in the Nether can be told from a broken click. It also has
    # to come first: Sunrise gives mods no tick for a level with nobody in it, and the mod hands goodwill to the
    # Piglins from the overworld's tick, so goodwill raised only after leaving would not reach them.
    Run-Group '48 a Piglin in the overworld (control)' {
        Easy
        Say 'foundry goodwill Piglins 60' | Out-Null
        Cmd 'summon minecraft:piglin 0 -60 -6 {NoAI:1b,CannotHunt:1b,PersistenceRequired:1b,IsImmuneToZombification:1b}' | Out-Null
        Cmd 'tp @s 0.5 -60 -8.5 0 10' | Out-Null
        Ctl wait 60 | Out-Null
        $near = @((Ctl entities 6 minecraft:piglin | ConvertFrom-Json).entities | Sort-Object distance) | Select-Object -First 1
        if (-not $near) { throw 'No piglin in reach' }
        Ctl look-at entity $near.id | Out-Null
        Ctl interact-entity $near.id | Out-Null
        Ctl wait 30 | Out-Null
        Note "control: overworld piglin, screen $(Screen-Name)"
        Close-Screen
        Try-Cmd 'kill @e[type=minecraft:piglin]'
    }

    Run-Group '48 a Piglin in the Nether' {
        Cmd 'execute in minecraft:the_nether run tp @s 0 101 0' | Out-Null
        Ctl wait 120 | Out-Null
        Try-Cmd 'fill -6 100 -6 6 105 6 minecraft:air'
        Cmd 'fill -6 99 -6 6 99 6 minecraft:netherrack' | Out-Null
        Easy
        Cmd 'summon minecraft:piglin 0 100 3 {NoAI:1b,CannotHunt:1b,PersistenceRequired:1b}' | Out-Null
        Say 'foundry goodwill Piglins 60' | Out-Null
        Cmd 'tp @s 0.5 100 0.5 0 10' | Out-Null
        Ctl wait 60 | Out-Null
        Say 'foundry factions' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '29-factions'
        Close-Screen
        $open = $false
        foreach ($try in 1..3) {
            $near = @((Ctl entities 6 minecraft:piglin | ConvertFrom-Json).entities | Sort-Object distance) | Select-Object -First 1
            if (-not $near) { throw 'No piglin in reach' }
            Ctl look-at entity $near.id | Out-Null
            $did = "$(Ctl interact-entity $near.id)"
            Ctl wait 30 | Out-Null
            $open = (Screen-Name) -eq 'container'
            Note "try ${try}: piglin at $($near.distance); interact: $did; screen $(Screen-Name); $(Ctl messages 3)"
            if ($open) { break }
            Ctl wait 100 | Out-Null
        }
        Evidence-Shot '30-piglin-in-the-nether'
        $checks['48 a friendly Piglin in the Nether opens its trade window'] = $open
        if ($open) {
            Cmd 'item replace entity @s inventory.0 with minecraft:gold_ingot 64' | Out-Null
            Cmd 'item replace entity @s inventory.1 with minecraft:gold_ingot 64' | Out-Null
            $before = Say 'clear @s minecraft:gold_ingot 0'
            foreach ($row in 218, 238) { Ctl click-at 424 $row | Out-Null; Ctl wait 10 | Out-Null }
            Say 'foundry debug press Accept' | Out-Null
            Ctl wait 20 | Out-Null
            $after = Say 'clear @s minecraft:gold_ingot 0'
            $checks['48 a trade in the Nether takes gold'] = $before -ne $after
        }
        Close-Screen
        Try-Cmd 'clear @s'
        Try-Cmd 'kill @e[type=minecraft:piglin]'
    }

    Run-Group '49 the ender dragon' {
        Cmd 'execute in minecraft:the_end run tp @s 30 90 0' | Out-Null
        Ctl wait 200 | Out-Null
        Easy
        $alive = Count-Of '@e[type=minecraft:ender_dragon]'
        Note "dragons: $alive"
        if (-not $alive) { throw 'No dragon came' }
        Cmd 'execute at @e[type=minecraft:ender_dragon,limit=1] run tp @s ~25 ~5 ~ 90 10' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '40-dragon-alive'
        Cmd 'damage @e[type=minecraft:ender_dragon,limit=1] 3000 minecraft:player_attack by @s' | Out-Null
        Ctl wait 100 | Out-Null
        Evidence-Shot '41-dragon-dying'
        Cmd 'tp @s 6 75 6 135 35' | Out-Null
        # The dragon flies to the fountain before it dies, and dies over 200 ticks: wait for the portal.
        $opened = Wait-Until { @((Ctl find-block minecraft:end_portal 48 | ConvertFrom-Json).nearest | Where-Object { $_ }).Count -ge 1 } 2400 40
        Note "portal opened: $opened"
        Ctl wait 60 | Out-Null
        $left = Count-Of '@e[type=minecraft:ender_dragon]'
        $bodies = Count-Of '@e[tag=foundry.corpse]'
        $egg = @((Ctl find-block minecraft:dragon_egg 48 | ConvertFrom-Json).nearest | Where-Object { $_ }).Count
        $portal = @((Ctl find-block minecraft:end_portal 48 | ConvertFrom-Json).nearest | Where-Object { $_ }).Count
        $orbs = Count-Of '@e[type=minecraft:experience_orb]'
        Note "after the kill: $left dragons, $bodies bodies, egg $egg, portal blocks $portal, xp orbs $orbs; $(Ctl messages 8)"
        $checks['49 a slain dragon leaves no body'] = $left -eq 0 -and $bodies -eq 0
        $checks['49 the dragon drops its loot and the portal opens'] = $egg -ge 1 -and $portal -ge 1
        # From above, as a spectator so as not to fall: the egg sits on the fountain's pillar.
        Cmd 'gamemode spectator' | Out-Null
        Cmd 'tp @s 6 72 6 135 45' | Out-Null
        Ctl wait 40 | Out-Null
        Evidence-Shot '42-portal-and-egg'
        Cmd 'gamemode creative' | Out-Null
        Cmd 'execute in minecraft:overworld run tp @s 0 -59 0' | Out-Null
        Ctl wait 120 | Out-Null
        $remains = @((Ctl find-block foundry_settlements:boss_remains 48 | ConvertFrom-Json).nearest | Where-Object { $_ })
        $right = $false
        if ($remains) {
            $p = $remains[0].pos
            $right = (Ask "execute if block $($p -join ' ') foundry_settlements:boss_remains[boss=dragon]") -match 'Test passed'
            Cmd "tp @s $($p[0] + 0.5) $($p[1] + 1) $($p[2] - 2.5) 0 35" | Out-Null
            Ctl wait 30 | Out-Null
            Evidence-Shot '43-dragon-remains-at-the-hall'
        }
        Note "remains: $(if ($remains) { $remains[0].pos -join ' ' } else { 'none' }), of the dragon: $right"
        $checks['49 a slain dragon leaves its remains at the town hall'] = $right
        Cmd 'tp @s 0 -59 0' | Out-Null
        Say 'foundry menu' | Out-Null
        Ctl wait 30 | Out-Null
        Evidence-Shot '44-chronicle-line'
        Close-Screen
        $checks['49 the chronicle has the line for the boss kill'] = Saved-Match '"what":"?[Bb]oss"?,"name":"[^"]*Dragon[^"]*"'
    }
}

foreach ($k in $checks.Keys) { Note ("MOBS48L $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
