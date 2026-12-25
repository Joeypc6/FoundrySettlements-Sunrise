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
Add-Type -AssemblyName System.Web.Extensions
Add-Type -AssemblyName System.Numerics
Add-Type -AssemblyName System.Drawing

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Clean-Shot([string] $label) { Ctl key f1 tap | Out-Null; try { Evidence-Shot $label } finally { Ctl key f1 tap | Out-Null } }
function Is-Block([string] $pos, [string] $state) {
    try { ((Cmd "execute if block $pos $state").chat -join ' ') -match 'Test passed' } catch { $false }
}
function Count-Entity([string] $selector) {
    try {
        $said = (Cmd "execute if entity $selector").chat -join ' '
        if ($said -match 'count: (\d+)') { [int] $Matches[1] } elseif ($said -match 'Test passed') { 1 } else { 0 }
    } catch { 0 }
}
function Chat-Text { @((Ctl messages 80 | ConvertFrom-Json).chat) -join ' ' }
function Told([string] $text) { (Chat-Text) -match [regex]::Escape($text) }
function Fire([string] $event, [string] $letter) {
    Say "foundry event fire $event" | Out-Null
    $got = Wait-Until { Told $letter } 200 10
    Note "$event letter '$letter' in chat: $got"
    $checks["$event letter"] = $got
}
# Creative players fall after a teleport unless they stand on something; a barrier is invisible.
function Camera([double] $x, [double] $y, [double] $z, [double] $yaw, [double] $pitch) {
    Try-Cmd "setblock $([math]::Floor($x)) $($y - 1) $([math]::Floor($z)) minecraft:barrier"
    Go $x $y $z $yaw $pitch
}
function Aim([double] $x, [double] $y, [double] $z, [double[]] $at) {
    $dx = $at[0] - $x; $dz = $at[2] - $z; $flat = [math]::Sqrt($dx * $dx + $dz * $dz)
    $yaw = [math]::Round([math]::Atan2(-$dx, $dz) * 180 / [math]::PI, 1)
    $pitch = [math]::Round([math]::Atan2($y + 1.62 - $at[1], $flat) * 180 / [math]::PI, 1)
    Camera $x $y $z $yaw $pitch
}
function Entity-Pos([string] $selector) {
    try {
        $said = (Cmd "data get entity $selector Pos").chat -join ' '
        if ($said -match '\[(-?[\d.]+)d, (-?[\d.]+)d, (-?[\d.]+)d\]') { return , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3]) }
    } catch { }
}
# Look at an entity from a few blocks north of it and a little above.
function Look-At-Entity([string] $selector, [double] $back = 6, [double] $up = 2) {
    $p = Entity-Pos $selector
    if ($p) { Aim $p[0] ([math]::Floor($p[1]) + $up) ($p[2] - $back) @($p[0], ($p[1] + 1), $p[2]) }
    $p
}
# The mod writes its data into the world's attachments every 200 ticks; save-all puts them on disk.
function Read-Camp {
    Ctl wait 210 | Out-Null
    Ctl save-all | Out-Null
    $file = "$instance\saves\$world\data\sunrise\attachments.dat"
    foreach ($try in 1..10) {
        try {
            if (-not (Test-Path -LiteralPath $file)) { $file = (Get-ChildItem "$instance\saves" -Recurse -Filter attachments.dat | Select-Object -First 1).FullName }
            $raw = [IO.File]::ReadAllBytes($file)
            if ($raw[0] -eq 0x1f -and $raw[1] -eq 0x8b) {
                $gz = New-Object IO.Compression.GZipStream((New-Object IO.MemoryStream(, $raw)), [IO.Compression.CompressionMode]::Decompress)
                $ms = New-Object IO.MemoryStream
                $gz.CopyTo($ms); $gz.Dispose()
                $raw = $ms.ToArray()
            }
            # A byte array tag named "json": type 7, name length, name, length, bytes.
            $at = [Text.Encoding]::GetEncoding(28591).GetString($raw).IndexOf("$([char]7)$([char]0)$([char]4)json")
            if ($at -lt 0) { throw 'no json tag in the attachments' }
            $from = $at + 7
            $len = [int] $raw[$from] * 16777216 + [int] $raw[$from + 1] * 65536 + [int] $raw[$from + 2] * 256 + [int] $raw[$from + 3]
            $text = [Text.Encoding]::UTF8.GetString($raw, $from + 4, $len) -replace '(?<=[:\[,])(\d{18,})(?=[,\]\}])', '"$1"'
            $reader = New-Object System.Web.Script.Serialization.JavaScriptSerializer
            $reader.MaxJsonLength = [int]::MaxValue
            return $reader.DeserializeObject($text)[0]
        } catch {
            if ($try -eq 10) { throw "The camp data can't be read: $_" }
            Ctl sleep 1 | Out-Null
        }
    }
}
function Json($value) { $w = New-Object System.Web.Script.Serialization.JavaScriptSerializer; $w.MaxJsonLength = [int]::MaxValue; $w.Serialize($value) }
function Person($camp, [string] $name) { @($camp.colonists) | Where-Object { $_.name -eq $name } | Select-Object -First 1 }
function Uuid-Text([string] $number) {
    $h = [System.Numerics.BigInteger]::Parse($number).ToString('x').PadLeft(32, '0')
    $h = $h.Substring($h.Length - 32)
    "$($h.Substring(0, 8))-$($h.Substring(8, 4))-$($h.Substring(12, 4))-$($h.Substring(16, 4))-$($h.Substring(20))"
}
function Game-Time { [long] (Cmd 'time query gametime').result }
function Sprint([int] $ticks) {
    $start = Game-Time
    Cmd "tick sprint $ticks" | Out-Null
    while ((Game-Time) - $start -lt $ticks -and (Seconds-Left) -gt 60) { Ctl sleep 2 | Out-Null }
    Try-Cmd 'tick sprint stop'
    Note "sprint $ticks ticks: $((Game-Time) - $start) passed"
    Ctl wait-ready | Out-Null
}
function Window-Shot([string] $command, [string] $label) {
    Say $command | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot $label
    try { Ctl close | Out-Null } catch { Note "close: $_" }
    Ctl wait 5 | Out-Null
}
# The town hall's Events tab: the twelfth icon of the tab strip (GUI pixels), which `Ctl ui` does not list.
function Events-Tab([string] $label) {
    Say 'foundry hall' | Out-Null
    Ctl wait 20 | Out-Null
    Ctl click-at 125 263 | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot $label
    try { Ctl close | Out-Null } catch { Note "close: $_" }
    Ctl wait 5 | Out-Null
}
function Event-Block([string] $name, [string[]] $wants, [scriptblock] $body) {
    foreach ($want in @('letter') + $wants) { $checks["$name $want"] = $false }
    Note "--- $name ($([int] (Seconds-Left)) s left)"
    try { Go 0.5 100 -6.5 0 25; & $body } catch { Note "$name stopped: $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" }
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 6000', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative', 'foundry config events_enabled false') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -16 100 -16 16 108 16 minecraft:air'
Try-Cmd 'fill -64 99 -64 64 99 64 minecraft:grass_block'
Go 0.5 100 -6.5 0 25
Say 'foundry found Events' | Out-Null
# The town hall by hand, so the colony knows it.
Cmd 'item replace entity @s weapon.mainhand with foundry_settlements:town_hall' | Out-Null
Go 0.5 100 3.5 0 50
Ctl wait 10 | Out-Null
Ctl interact 0 99 6 up | Out-Null
Ctl wait 20 | Out-Null
try { Ctl close | Out-Null } catch { Note "close: $_" }
Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
if (-not (Is-Block '0 100 6' 'foundry_settlements:town_hall')) { Note 'setup: the town hall was not placed by hand' }
Go 0.5 100 -6.5 0 25
$names = @()
foreach ($i in 1..5) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $names += $Matches[1]
}
Ctl wait 100 | Out-Null

if ($part -eq '1') {
    foreach ($thought in @{ event = 'calm_wind'; letter = 'A calm wind drifts'; lo = 16; hi = 16 }, @{ event = 'eerie_hum'; letter = 'An eerie hum settles'; lo = -40; hi = -12 }) {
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
            try { ((Cmd 'execute if predicate {condition:"minecraft:weather_check",raining:true}').chat -join ' ') -match 'Test passed' }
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
        Fire 'long_winter' 'A long winter has set in'
        Ctl wait 100 | Out-Null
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
        function Wheat([int] $z0, [int] $z1) { [int] (Ctl blocks 8 100 $z0 16 100 $z1 | ConvertFrom-Json).counts.'minecraft:wheat' }
        Ctl wait 40 | Out-Null
        $before = Wheat -12 -8; $roofed = Wheat -16 -13
        Camera 12.5 106 -23.5 0 35
        Clean-Shot '1-ash-wheat-before'
        Fire 'ash_fall' 'Ash is falling'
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
        if ($ill.Count) { Window-Shot "foundry menu $($ill[0].name) body" '1-disease-health' }
    }

    Event-Block 'heart_attack' @('a colonist is struck in the save', 'the colonist goes down') {
        Fire 'heart_attack' 'is having a heart attack'
        Ctl wait 60 | Out-Null
        $camp = Read-Camp
        $struck = @(@($camp.colonists) | Where-Object { $_.body.heart_attack })
        Note "struck: $(($struck | ForEach-Object { "$($_.name) $(Json $_.body.heart_attack)" }) -join '; ')"
        $checks['heart_attack a colonist is struck in the save'] = $struck.Count -eq 1
        if ($struck.Count) {
            $name = $struck[0].name
            $checks['heart_attack the colonist goes down'] = Wait-Until { Told "$name is down" } 100 10
            $id = Uuid-Text $struck[0].uuid
            Look-At-Entity $id 3 3 | Out-Null
            Ctl wait 20 | Out-Null
            try { Say "data get entity $id Pose" | Out-Null } catch { Note "pose: $_" }
            Clean-Shot '1-heart-attack-down'
            Window-Shot "foundry menu $name body" '1-heart-attack-health'
        }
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
        Note "break letter: $out; moved $moved blocks; leaving $(Json $one.leaving)"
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
        Evidence-Shot '3-roof-before'
        Fire 'roof_collapse' 'Timbers creak'
        $camp = Read-Camp
        $sag = $camp.trade.events.sagging_roof
        Note "sagging: $(Json $sag)"
        $checks['roof_collapse the sagging roof is saved'] = $null -ne $sag -and @($sag.roof).Count -ge 1
        Go 0.5 100 -6.5 0 25
        Sprint 6100
        Go 35.5 100 30.5 0 -30
        Ctl wait 40 | Out-Null
        $fell = Told 'has fallen in'
        $hole = @(foreach ($x in 33..37) { foreach ($z in 34..38) { if (Is-Block "$x 103 $z" 'minecraft:air') { "$x 103 $z" } } })
        Note "roof fell letter: $fell; open roof cells: $($hole -join ', ')"
        $checks['roof_collapse the roof falls in'] = $roofed -and $fell -and $hole.Count -ge 1
        Evidence-Shot '3-roof-after'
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

    Event-Block 'airship_trader' @('the airship is saved', 'the radio telegraph reaches its trader') {
        Fire 'airship_trader' 'An airship is passing overhead'
        $camp = Read-Camp
        $car = $camp.trade.caravan
        if ($car) { Note "caravan: $($car.kind) $($car.name), purse $($car.purse), leaves $($car.leaves)" }
        $checks['airship_trader the airship is saved'] = $null -ne $car -and $car.kind -eq 'Airship'
        Cmd 'setblock -8 100 0 foundry_settlements:combustion_generator_lv[facing=east]' | Out-Null
        Cmd 'fill -7 100 0 -6 100 0 foundry_settlements:tin_cable_1x' | Out-Null
        Cmd 'setblock -6 100 1 foundry_settlements:radio_telegraph' | Out-Null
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
        $checks['airship_trader the radio telegraph reaches its trader'] = $screen -eq 'container'
        Evidence-Shot '3-airship-trade'
        try { Ctl close | Out-Null } catch { Note "close: $_" }
    }
}

foreach ($k in $checks.Keys) { Note ("EVENTS174 part $part $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
