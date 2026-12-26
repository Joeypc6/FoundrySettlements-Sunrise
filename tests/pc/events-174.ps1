# Medium random events proof (#174), dot-sourced by the maintainer's game driver. Fresh creative superflat
# world, English locale. One run per part, set EVENTS174_PART to 1, 2 or 3:
#   1: calm wind, eerie hum, drought, long winter, ash fall, disease outbreak, heart attack
#   2: wild person, ransom offer, peace talks, tax collector, bandit camp, prison break
#   3: rampage, migration, roof collapse, faction demand, airship trader
# Every effect is read from the world or from the colony's saved data, never from the event command's reply.

$part = if ($env:EVENTS174_PART) { $env:EVENTS174_PART } else { '1' }
if ($part -notin '1', '2', '3') { throw "EVENTS174_PART is 1, 2 or 3, not '$part'" }
$evidence = Join-Path $PSScriptRoot '../evidence/events-174'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
. (Join-Path $PSScriptRoot 'events-common.ps1')

# Every event of this script also checks its letter.
function Event-Block([string] $name, [string[]] $wants, [scriptblock] $body) {
    foreach ($want in @('letter') + $wants) { $checks["$name $want"] = $false }
    Note "--- $name ($([int] (Seconds-Left)) s left)"
    try { Go 0.5 100 -6.5 0 25; & $body } catch { Note "$name stopped: $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" }
}

$names = @(New-EventColony 5)

if ($part -eq '1') {
    foreach ($thought in @{ event = 'calm_wind'; letter = 'A soothing hum drifts'; lo = 8; hi = 20 }, @{ event = 'eerie_hum'; letter = 'A dread hum settles'; lo = -40; hi = -12 }) {
        Event-Block $thought.event @('every colonist has the thought') {
            Fire $thought.event $thought.letter
            Evidence-Shot "1-$($thought.event)-letter"
            $camp = Read-Camp
            $held = @(foreach ($one in @($camp.colonists)) { @($one.thoughts.list) | Where-Object { $_.key -eq $thought.event } | ForEach-Object { "$($one.name) $($_.raw) until $($_.until)" } })
            Note "$($thought.event) thoughts in the save: $($held -join '; ')"
            $good = @($held | Where-Object { $_ -match ' (-?\d+) until' -and [int] $Matches[1] -ge $thought.lo -and [int] $Matches[1] -le $thought.hi })
            $checks["$($thought.event) every colonist has the thought"] = $held.Count -eq $names.Count -and $good.Count -eq $names.Count
            Window-Shot "foundry menu $($names[0]) mood" "1-$($thought.event)-mood"
        }
    }

    Event-Block 'drought' @('rain before the drought', 'the drought stops the rain', 'rain called during the drought stops', 'saved') {
        function Raining {
            try { ((Cmd 'execute if predicate {type:"minecraft:weather_check",raining:true}').chat -join ' ') -match 'Test passed' }
            catch { if ("$_" -notmatch 'Test failed') { Note "raining: $_" }; $false }
        }
        Cmd 'weather rain' | Out-Null
        Ctl wait 140 | Out-Null
        $checks['drought rain before the drought'] = Raining
        Camera 0.5 103 -10.5 0 -10
        Clean-Shot '1-drought-rain-before'
        Fire 'drought' 'A drought has set in'
        Ctl wait 140 | Out-Null
        $checks['drought the drought stops the rain'] = $checks['drought rain before the drought'] -and -not (Raining)
        Clean-Shot '1-drought-clear'
        Cmd 'weather rain' | Out-Null
        Ctl wait 140 | Out-Null
        $checks['drought rain called during the drought stops'] = $checks['drought rain before the drought'] -and -not (Raining)
        $camp = Read-Camp
        Note "droughts in the save: $(Json $camp.trade.events.droughts)"
        $checks['drought saved'] = @($camp.trade.events.droughts).Count -eq 1
    }

    Event-Block 'long_winter' @('7 degrees colder', 'colonists see 4 less light', 'saved with half the wildlife') {
        function Cold { if ((Say 'foundry temp') -match 'outdoor (-?[\d.]+) C') { [double] $Matches[1] } }
        function Lit { @([regex]::Matches((Say 'foundry debug light'), 'light here (\d+)') | ForEach-Object { [int] $_.Groups[1].Value }) }
        Camera 0.5 106 -14.5 0 20
        Ctl wait 60 | Out-Null
        $cold = Cold; $lit = Lit
        Clean-Shot '1-winter-before'
        Fire 'long_winter' 'Volcanic haze hides the sun'
        # The light the mod reads follows its climate snapshot, taken every 200 ticks.
        Wait-Until { ((Lit) | Measure-Object -Maximum).Maximum -lt ($lit | Measure-Object -Maximum).Maximum } 300 40 | Out-Null
        $colder = Cold; $dimmer = Lit
        Clean-Shot '1-winter-after'
        Note "outdoor $cold -> $colder C; light $($lit -join ',') -> $($dimmer -join ',')"
        $checks['long_winter 7 degrees colder'] = $null -ne $cold -and [math]::Abs(($cold - $colder) - 7) -lt 0.25
        $checks['long_winter colonists see 4 less light'] = $lit.Count -eq $names.Count -and $dimmer.Count -eq $names.Count -and ($lit | Measure-Object -Maximum).Maximum - ($dimmer | Measure-Object -Maximum).Maximum -eq 4
        $camp = Read-Camp
        $wild = @($camp.trade.events.wildlife)
        Note "wildlife in the save: $(Json $wild)"
        $checks['long_winter saved with half the wildlife'] = $wild.Count -eq 1 -and $wild[0].percent -eq 50
    }

    Event-Block 'ash_fall' @('unroofed wheat withers', 'roofed wheat is spared', 'colonists sicken and mind it', 'saved') {
        # Without random ticks nothing but the ash can change the wheat.
        Try-Cmd 'gamerule random_tick_speed 0'
        Try-Cmd 'fill 8 99 -16 16 99 -8 minecraft:farmland[moisture=7]'
        Try-Cmd 'fill 8 100 -16 16 100 -8 minecraft:wheat[age=3]'
        Say 'foundry zone farm 8 100 -16 16 100 -8' | Out-Null
        # Glass over the north rows: the same field, half of it under a roof.
        Try-Cmd 'fill 8 103 -16 16 103 -13 minecraft:glass'
        # Asked of the server block by block: the client's own copy lags behind a sprint.
        function Wheat([int] $z0, [int] $z1) { @(foreach ($x in 8..16) { foreach ($z in $z0..$z1) { if (Is-Block "$x 100 $z" 'minecraft:wheat') { 1 } } }).Count }
        Ctl wait 40 | Out-Null
        $before = Wheat -12 -8; $roofed = Wheat -16 -13
        Camera 12.5 106 -23.5 0 35
        Clean-Shot '1-ash-wheat-before'
        Fire 'ash_fall' 'Toxic ash is falling'
        Sprint 3700
        $after = Wheat -12 -8; $kept = Wheat -16 -13
        Note "wheat in the open: $before before, $after after three ash passes; under glass: $roofed -> $kept"
        $checks['ash_fall unroofed wheat withers'] = $before -eq 45 -and $after -lt $before
        $checks['ash_fall roofed wheat is spared'] = $roofed -eq 36 -and $kept -eq 36
        Camera 12.5 106 -23.5 0 35
        Clean-Shot '1-ash-wheat-after'
        $camp = Read-Camp
        $sick = @(@($camp.colonists) | ForEach-Object { "$($_.name) sickness $($_.ash_sickness) thought $(@($_.thoughts.list | Where-Object { $_.key -like 'ash_*' }).Count)" })
        Note "ash in the save: $($sick -join '; '); $(Json $camp.trade.events.ash)"
        $checks['ash_fall colonists sicken and mind it'] = @(@($camp.colonists) | Where-Object { [double] $_.ash_sickness -gt 0 -and @($_.thoughts.list | Where-Object { $_.key -eq 'ash_outdoors' }).Count }).Count -ge 1
        $checks['ash_fall saved'] = [long] $camp.trade.events.ash.until -gt (Game-Time)
        Window-Shot "foundry menu $($names[0]) mood" '1-ash-mood'
    }

    Event-Block 'disease_outbreak' @('a colonist is ill in the save') {
        Fire 'disease_outbreak' 'has come down with an illness'
        Evidence-Shot '1-disease-letter'
        $camp = Read-Camp
        $ill = @(@($camp.colonists) | Where-Object { $_.body.disease })
        Note "ill: $(($ill | ForEach-Object { "$($_.name) $(Json $_.body.disease)" }) -join '; ')"
        $checks['disease_outbreak a colonist is ill in the save'] = $ill.Count -ge 1 -and $ill.Count -le 3
        if ($ill.Count) {
            Say "foundry menu $($ill[0].name) body" | Out-Null
            Ctl wait 20 | Out-Null
            Ctl scroll-at 320 180 -8 | Out-Null
            Ctl wait 10 | Out-Null
            Evidence-Shot '1-disease-health'
            try { Ctl close | Out-Null } catch { Note "close: $_" }
        }
    }

    Event-Block 'heart_attack' @('the colonist goes down', 'it is in the save while nobody can reach them', 'a colonist treats it') {
        # A colonist treats an attack within seconds, so the one struck is lifted out of reach first.
        Try-Cmd 'fill 7 117 -8 9 117 -6 minecraft:barrier'
        $roster = Read-Camp
        Say 'foundry event fire heart_attack' | Out-Null
        $told = Wait-Until { (Chat-Text) -match '(\w+) is having a heart attack' } 100 5
        $checks['heart_attack letter'] = $told
        if (-not $told) { throw 'nobody was struck' }
        $name = if ((Chat-Text) -match '(\w+) is having a heart attack') { $Matches[1] }
        $id = Uuid-Text (Person $roster $name).uuid
        Cmd "tp $id 8.5 118 -6.5" | Out-Null
        $checks['heart_attack the colonist goes down'] = Wait-Until { Told "$name is down" } 100 10
        $camp = Read-Camp
        $one = Person $camp $name
        Note "struck $name : $(Json $one.body.heart_attack)"
        $checks['heart_attack it is in the save while nobody can reach them'] = $null -ne $one.body.heart_attack
        Camera 8.5 120 -10.5 0 40
        Ctl wait 20 | Out-Null
        Clean-Shot '1-heart-attack-down'
        Say "foundry menu $name body" | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '1-heart-attack-health'
        try { Ctl close | Out-Null } catch { Note "close: $_" }
        Cmd "tp $id 0.5 100 -2.5" | Out-Null
        Ctl wait 300 | Out-Null
        $camp = Read-Camp
        $one = Person $camp $name
        Note "after they were set down: attack $(Json $one.body.heart_attack)"
        $checks['heart_attack a colonist treats it'] = $null -ne $one -and $null -eq $one.body.heart_attack
        Window-Shot "foundry menu $name body" '1-heart-attack-treated'
    }
} elseif ($part -eq '2') {
    Event-Block 'wild_person' @('a wild person is in the world') {
        Fire 'wild_person' 'A wild person wanders near'
        Evidence-Shot '2-wild-letter'
        $camp = Read-Camp
        $wild = @(@($camp.trade.guests) | Where-Object { $_.role -is [Collections.IDictionary] -and $_.role.ContainsKey('Wild') })
        Note "wild guests in the save: $(($wild | ForEach-Object { "$($_.name) $(Json $_.role)" }) -join '; ')"
        if ($wild.Count -eq 1) {
            $id = Uuid-Text $wild[0].uuid
            $p = Look-At-Entity $id 5 1
            Note "wild person at $($p -join ' ')"
            $checks['wild_person a wild person is in the world'] = $null -ne $p
            Evidence-Shot '2-wild-person'
        }
    }

    Event-Block 'ransom_offer' @('a demand is open in the save') {
        $taken = $names[4]
        Say "foundry captive take $taken 6" | Out-Null
        Ctl wait 40 | Out-Null
        Fire 'ransom_offer' ' back for '
        Evidence-Shot '2-ransom-letter'
        $camp = Read-Camp
        $held = @(@($camp.kidnapped) | Where-Object { $_.demand })
        Note "captives with a demand: $(($held | ForEach-Object { "$($_.info.name) $(Json $_.demand)" }) -join '; ')"
        $checks['ransom_offer a demand is open in the save'] = $held.Count -eq 1 -and $held[0].info.name -eq $taken
        Say 'foundry captives' | Out-Null
    }

    Event-Block 'peace_talks' @('the invitation is saved') {
        Fire 'peace_talks' 'invite a negotiator'
        $camp = Read-Camp
        Note "invitation: $(Json $camp.trade.events.peace_talks)"
        $checks['peace_talks the invitation is saved'] = $null -ne $camp.trade.events.peace_talks -and [long] $camp.trade.events.peace_talks.until -gt (Game-Time)
        Events-Tab '2-peace-events-tab'
    }

    Event-Block 'tax_collector' @('a tax caravan is in the world') {
        Fire 'tax_collector' 'Tax collectors have come'
        Ctl wait 200 | Out-Null
        $camp = Read-Camp
        $car = $camp.trade.caravan
        if ($car) {
            Note "caravan: $($car.kind) $($car.name), purse $($car.purse), offers $(Json $car.offers)"
            $p = Look-At-Entity (Uuid-Text $car.uuid) 6 2
            Note "tax collector at $($p -join ' ')"
            $checks['tax_collector a tax caravan is in the world'] = $car.kind -eq 'TaxCollector' -and $null -ne $p
            Evidence-Shot '2-tax-collector'
            Window-Shot 'foundry trade' '2-tax-trade'
        }
    }

    Event-Block 'bandit_camp' @('the camp stands with its spawners', 'breaking them pays out') {
        Fire 'bandit_camp' 'A bandit camp has appeared'
        $camp = Read-Camp
        $quest = $camp.trade.events.bandit
        $marker = @($camp.trade.events.markers) | Where-Object { $_.id -eq 'event-bandit_camp' } | Select-Object -First 1
        Note "bandit camp: $(Json $quest); marker $(Json $marker)"
        if ($quest -and $marker) {
            $spawners = @($quest.spawners)
            $there = @($spawners | Where-Object { Is-Block "$($_[0]) $($_[1]) $($_[2])" 'minecraft:spawner' }).Count
            Aim ($marker.pos[0] + 0.5) 112 ($marker.pos[2] - 15.5) @(($marker.pos[0] + 0.5), ($marker.pos[1] + 1), ($marker.pos[2] + 0.5))
            Ctl wait 40 | Out-Null
            Clean-Shot '2-bandit-camp'
            $checks['bandit_camp the camp stands with its spawners'] = $spawners.Count -ge 1 -and $there -eq $spawners.Count
            $items = Count-Entity '@e[type=item]'
            foreach ($s in $spawners) { Cmd "setblock $($s[0]) $($s[1]) $($s[2]) minecraft:air" | Out-Null }
            $told = Wait-Until { Told 'The bandit camp is destroyed' } 200 10
            Go 0.5 100 3.5 0 35
            Ctl wait 20 | Out-Null
            Evidence-Shot '2-bandit-destroyed'
            $camp = Read-Camp
            $loot = Count-Entity '@e[type=item]'
            Note "destroyed letter: $told; items on the ground $items -> $loot; quest after: $(Json $camp.trade.events.bandit)"
            $checks['bandit_camp breaking them pays out'] = $told -and $null -eq $camp.trade.events.bandit -and $loot -gt $items
        }
    }

    Event-Block 'prison_break' @('a prisoner is in a cell first', 'the plot is saved', 'the prisoner breaks out') {
        Finish-Hut 'medievaloak.prison1' 24 100 16 0 -1 100 0 | Out-Null
        Ctl wait 100 | Out-Null
        Note (Say 'foundry prisoners')
        Say "foundry skill set $($names[0]) warden 20" | Out-Null
        $prisoner = $null
        foreach ($candidate in $names[1..3]) {
            Say "foundry arrest $candidate" | Out-Null
            Ctl wait 60 | Out-Null
            if ((Say 'foundry prisoners') -match [regex]::Escape($candidate)) { $prisoner = $candidate; break }
        }
        if (-not $prisoner) { throw 'nobody could be arrested' }
        Ctl wait 300 | Out-Null
        $camp = Read-Camp
        $one = Person $camp $prisoner
        $id = Uuid-Text $one.uuid
        $inside = Look-At-Entity $id 9 4
        Note "prisoner $prisoner at $($inside -join ' '): $(Json $one.prisoner)"
        # prison1 at 24 100 16 covers x 19..29, z 9..19.
        $checks['prison_break a prisoner is in a cell first'] = $null -ne $one.prisoner -and $null -eq $one.leaving -and $inside -and $inside[0] -ge 19 -and $inside[0] -lt 30 -and $inside[2] -ge 9 -and $inside[2] -lt 20
        Evidence-Shot '2-prison-before'
        Fire 'prison_break' 'The prisoners are plotting an escape'
        $camp = Read-Camp
        Note "plot: $(Json $camp.jail_save)"
        $checks['prison_break the plot is saved'] = [long] $camp.jail_save.plot -gt (Game-Time)
        Sprint 1750
        $out = Wait-Until { Told "Prison break! $prisoner" } 400 10
        Ctl wait 60 | Out-Null
        $now = Look-At-Entity $id 9 4
        Evidence-Shot '2-prison-break'
        $camp = Read-Camp
        $one = Person $camp $prisoner
        $moved = if ($inside -and $now) { [math]::Round([math]::Sqrt(($now[0] - $inside[0]) * ($now[0] - $inside[0]) + ($now[2] - $inside[2]) * ($now[2] - $inside[2])), 1) }
        Note "break letter: $out; moved $moved blocks; still a colonist in the save: $($null -ne $one); leaving $(Json $one.leaving)"
        $checks['prison_break the prisoner breaks out'] = $out -and ($null -eq $one -or $null -ne $one.leaving)
    }
} else {
    Try-Cmd 'difficulty easy'

    Event-Block 'rampage' @('a frenzied pack is in the world') {
        Fire 'rampage' 'A rampaging pack of'
        Ctl wait 40 | Out-Null
        $pack = Count-Entity '@e[tag=foundry.frenzy]'
        Note "frenzied animals: $pack"
        Look-At-Entity '@e[tag=foundry.frenzy,limit=1]' 7 3 | Out-Null
        Evidence-Shot '3-rampage'
        $checks['rampage a frenzied pack is in the world'] = $pack -ge 3 -and (Count-Entity '@e[tag=foundry.frenzy,tag=foundry.mad]') -ge 1
    }
    Try-Cmd 'kill @e[tag=foundry.frenzy]'
    Try-Cmd 'difficulty peaceful'
    Try-Cmd 'kill @e[type=item]'
    Ctl wait 40 | Out-Null

    Event-Block 'migration' @('a herd walks past') {
        Fire 'migration' 'is passing by'
        Ctl wait 20 | Out-Null
        $herd = Count-Entity '@e[tag=foundry.event]'
        Try-Cmd 'tag @e[tag=foundry.event,limit=1] add pc_walker'
        $first = Look-At-Entity '@e[tag=pc_walker,limit=1]' 7 3
        Evidence-Shot '3-migration'
        Ctl wait 200 | Out-Null
        $second = Look-At-Entity '@e[tag=pc_walker,limit=1]' 7 3
        Evidence-Shot '3-migration-later'
        $moved = if ($first -and $second) { [math]::Round([math]::Sqrt(($second[0] - $first[0]) * ($second[0] - $first[0]) + ($second[2] - $first[2]) * ($second[2] - $first[2])), 1) }
        Note "herd of $herd; one walked $moved blocks in 200 ticks"
        $checks['migration a herd walks past'] = $herd -ge 3 -and $moved -ge 3
    }

    Event-Block 'roof_collapse' @('the sagging roof is saved', 'the roof falls in') {
        # Rooms are only looked for inside buildings: a pasted one is emptied and a wide room put in it.
        Say 'foundry debug paste acacia.townhall1 40 100 40 0' | Out-Null
        Try-Cmd 'fill 25 100 28 51 114 45 minecraft:air'
        Try-Cmd 'fill 27 99 28 43 99 44 minecraft:stone'
        Try-Cmd 'fill 27 100 28 43 102 44 minecraft:oak_planks'
        Try-Cmd 'fill 28 100 29 42 102 43 minecraft:air'
        Try-Cmd 'fill 27 103 28 43 103 44 minecraft:oak_planks'
        Go 35.5 100 30.5 0 -30
        Note (Say 'foundry rooms')
        Ctl wait 100 | Out-Null
        $roofed = Is-Block '35 103 36' 'minecraft:oak_planks'
        Aim 35.5 113 27.5 @(35.5, 104, 36.5)
        Ctl wait 40 | Out-Null
        Clean-Shot '3-roof-before'
        Fire 'roof_collapse' 'Timbers creak'
        $camp = Read-Camp
        $sag = $camp.trade.events.sagging_roof
        Note "sagging: $(Json $sag)"
        $checks['roof_collapse the sagging roof is saved'] = $null -ne $sag -and @($sag.roof).Count -ge 1
        Go 0.5 100 -6.5 0 25
        Sprint 6100
        $fell = Wait-Until { Told 'has fallen in' } 400 20
        Aim 35.5 113 27.5 @(35.5, 104, 36.5)
        Ctl wait 40 | Out-Null
        Clean-Shot '3-roof-after'
        $hole = @(foreach ($x in 33..37) { foreach ($z in 34..38) { if (Is-Block "$x 103 $z" 'minecraft:air') { "$x 103 $z" } } })
        Note "roof fell letter: $fell; open roof cells: $($hole -join ', ')"
        $checks['roof_collapse the roof falls in'] = $roofed -and $fell -and $hole.Count -ge 1
    }

    Event-Block 'faction_demand' @('the demand is saved') {
        Try-Cmd 'difficulty easy'
        Say 'foundry factions list' | Out-Null
        Fire 'faction_demand' 'A hostile faction has sent a demand'
        Evidence-Shot '3-demand-letter'
        $camp = Read-Camp
        Note "demand: $(Json $camp.trade.events.demand)"
        $checks['faction_demand the demand is saved'] = $null -ne $camp.trade.events.demand -and [long] $camp.trade.events.demand.left -gt 0
        Events-Tab '3-demand-events-tab'
        Try-Cmd 'difficulty peaceful'
    }

    Event-Block 'airship_trader' @('the sky-merchant is saved', 'the signal console reaches it') {
        Fire 'airship_trader' 'A sky-merchant is passing overhead'
        $camp = Read-Camp
        $car = $camp.trade.caravan
        if ($car) { Note "caravan: $($car.kind) $($car.name), purse $($car.purse), leaves $($car.leaves)" }
        $checks['airship_trader the sky-merchant is saved'] = $null -ne $car -and $car.sky -eq $true
        Cmd 'setblock -8 100 0 foundry_settlements:combustion_generator_lv[facing=east]' | Out-Null
        Cmd 'fill -7 100 0 -6 100 0 foundry_settlements:tin_cable_1x' | Out-Null
        Cmd 'setblock -6 100 1 foundry_settlements:radio_telegraph' | Out-Null
        Cmd 'setblock -7 100 1 foundry_settlements:trade_beacon' | Out-Null
        Cmd 'item replace entity @s weapon.mainhand with minecraft:coal_block' | Out-Null
        Go -7.5 100 -1.5 0 45
        Ctl wait 20 | Out-Null
        Ctl interact -8 100 0 up | Out-Null
        Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
        Ctl wait 100 | Out-Null
        Go -5.5 100 2.5 180 45
        Ctl wait 20 | Out-Null
        Evidence-Shot '3-telegraph'
        Ctl interact -6 100 1 up | Out-Null
        Ctl wait 30 | Out-Null
        $screen = (Ctl screen | ConvertFrom-Json).screen
        Note "after the telegraph: screen $screen"
        $checks['airship_trader the signal console reaches it'] = $screen -eq 'container'
        Evidence-Shot '3-airship-trade'
        try { Ctl close | Out-Null } catch { Note "close: $_" }
    }
}

foreach ($k in $checks.Keys) { Note ("EVENTS174 part $part $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
