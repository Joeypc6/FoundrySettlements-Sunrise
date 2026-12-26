# Expeditions and caravans proof (#86), dot-sourced by the maintainer's game driver. Fresh creative superflat
# world, English locale. Set CARAVANS86_PART to 1, 2, 3 or 4:
#   1: a trip by itself with its report, then a rescue
#   2: a led trip on foot
#   3: a trading caravan to a settlement of this world
#   4: a colony without a stockpile: the party still comes home, its goods lie at the hall, and the
#      report page is closed when the window is opened again
# Every step is read from the world, the chest or the saved data, never from the command's reply.

$part = if ($env:CARAVANS86_PART) { $env:CARAVANS86_PART } else { '1' }
if ($part -notin '1', '2', '3', '4') { throw "CARAVANS86_PART is 1, 2, 3 or 4, not '$part'" }
$evidence = Join-Path $PSScriptRoot '../evidence/caravans-86'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
. (Join-Path $PSScriptRoot 'events-common.ps1')

# Piped, not indexed: PowerShell 5.1 gives nothing for [-1] of a list that unrolled to one trip.
function Last-Trip($camp) { $camp.caravans | Select-Object -Last 1 }
# Buttons are pressed by name, so a new window layout needs no new points. "Report" is the newest report's.
# The window keeps the opened report, so it is put back to the list both before and after.
function Read-Report([string] $label) {
    Open-Window 'foundry menu caravans'
    foreach ($button in 'CloseReport', 'Report') { Try-Cmd "foundry debug press $button"; Ctl wait 40 | Out-Null }
    Evidence-Shot $label
    Try-Cmd 'foundry debug press CloseReport'
    Ctl wait 40 | Out-Null
    Close-Windows
}
function Ours { Count-Entity '@e[type=foundry_settlements:colonist]' }
function Trip-Text($c) { if ($c) { "#$($c.id) $($c.state) mode $(Json $c.mode) eta $($c.eta_tick) travel $($c.travel_ticks) log $(Json $c.log)" } else { 'no caravan in the save' } }
function Put-Stock([string] $chest, [string[]] $items) {
    Try-Cmd "setblock $chest minecraft:chest"
    for ($i = 0; $i -lt $items.Count; $i++) { Try-Cmd "item replace block $chest container.$i with $($items[$i])" }
    Say "foundry zone stockpile $chest $chest" | Out-Null
}
# Fast game time until the newest trip is told as returned, or time runs short.
function Run-Trip([string] $label, [int] $step = 1000) {
    $mark = Mark-Chat
    $seen = $false
    while ((Seconds-Left) -gt 90) {
        if (Told-Since $mark 'has returned. Its report') { return $true }
        Sprint $step
        if (-not $seen) {
            Note "$label on the road: $(Trip-Text (Last-Trip (Read-Camp)))"
            Window-Shot 'foundry menu caravans' "$label-window-out"
            $seen = $true
        }
    }
    $false
}

# Share of the middle of the screen, where the window is, that differs between two labelled shots.
function Window-Difference([string] $a, [string] $b) {
    Add-Type -AssemblyName System.Drawing
    $one = New-Object Drawing.Bitmap("$log.$a.png"); $two = New-Object Drawing.Bitmap("$log.$b.png")
    try {
        $all = 0; $off = 0
        for ($x = [int] ($one.Width * 0.25); $x -lt $one.Width * 0.75; $x += 3) {
            for ($y = [int] ($one.Height * 0.2); $y -lt $one.Height * 0.8; $y += 3) {
                $p = $one.GetPixel($x, $y); $q = $two.GetPixel($x, $y); $all++
                if ([math]::Abs($p.R - $q.R) + [math]::Abs($p.G - $q.G) + [math]::Abs($p.B - $q.B) -gt 30) { $off++ }
            }
        }
        [math]::Round($off / $all, 4)
    } finally { $one.Dispose(); $two.Dispose() }
}

$names = @(New-EventColony 5 64)
Say 'foundry expedition alone' | Out-Null

if ($part -eq '1') {
    Event-Block 'lone_trip' @('the party leaves the world', 'it comes home with its report') {
        Put-Stock '3 100 3' @('minecraft:bread 32')
        foreach ($n in $names[0..1]) { Say "foundry skill set $n guard 12" | Out-Null }
        $before = Ours
        Say 'foundry expedition kind resource' | Out-Null
        Say "foundry expedition form 400 0 $($names[0]) $($names[1])" | Out-Null
        $gone = Wait-Until { (Ours) -le $before - 2 } 1200 40
        $car = (Last-Trip (Read-Camp))
        Note "colonists in the world $before -> $(Ours); $(Trip-Text $car)"
        $checks['lone_trip the party leaves the world'] = $gone -and $car -and "$($car.state)" -ne 'Packing'
        Evidence-Shot '1-lone-left'
        $back = Run-Trip '1-lone'
        Ctl wait 100 | Out-Null
        $car = (Last-Trip (Read-Camp))
        $atHome = Ours
        Note "returned letter $back; colonists in the world $atHome; $(Trip-Text $car)"
        $checks['lone_trip it comes home with its report'] = $back -and $atHome -ge $before -and $car -and @($car.log).Count -ge 1
        Window-Shot 'foundry menu caravans' '1-lone-reports'
        Read-Report '1-lone-report'
        Note (Say 'foundry stock')
    }

    Event-Block 'rescue' @('the captive is held at a known camp', 'the rescue frees them') {
        $taken = $names[4]
        Try-Cmd 'difficulty easy'
        Say "foundry captive take $taken 6" | Out-Null
        Ctl wait 40 | Out-Null
        Say "foundry captive reveal $taken" | Out-Null
        Say 'foundry expedition captives' | Out-Null
        $camp = Read-Camp
        $held = @(@($camp.kidnapped) | Where-Object { $_.info.name -eq $taken })
        Note "captive record: $(Json $held)"
        $checks['rescue the captive is held at a known camp'] = $held.Count -eq 1 -and $null -ne $held[0].reveal
        foreach ($n in $names[0..3]) {
            Say "foundry skill set $n guard 20" | Out-Null
            $id = Uuid-Text (Person $camp $n).uuid
            Try-Cmd "item replace entity $id weapon.mainhand with minecraft:diamond_sword"
        }
        Say 'foundry expedition rescue 1' | Out-Null
        foreach ($n in $names[0..3]) { Say "foundry expedition join $n" | Out-Null }
        Say 'foundry expedition send' | Out-Null
        $back = Run-Trip '1-rescue'
        Ctl wait 100 | Out-Null
        $camp = Read-Camp
        $still = @(@($camp.kidnapped) | Where-Object { $_.info.name -eq $taken })
        $free = Person $camp $taken
        Note "returned $back; record left: $(Json $still); $taken on the roster: $($null -ne $free); $(Trip-Text (Last-Trip $camp))"
        $here = $false
        if ($free) { $here = [bool] (Entity-Pos (Uuid-Text $free.uuid)) }
        $checks['rescue the rescue frees them'] = $back -and $still.Count -eq 0 -and $here
        if ($here) { Look-At-Entity (Uuid-Text $free.uuid) 6 2 | Out-Null; Evidence-Shot '1-rescued' }
        Window-Shot 'foundry menu caravans' '1-rescue-reports'
        Read-Report '1-rescue-report'
        Try-Cmd 'difficulty peaceful'
    }
} elseif ($part -eq '2') {
    Event-Block 'led_trip' @('the party walks with the leader', 'it reaches the destination', 'it reforms at home') {
        Try-Cmd 'forceload add -32 -32 192 32'
        Ctl wait 40 | Out-Null
        Try-Cmd 'fill -30 99 -30 180 99 30 minecraft:grass_block'
        # A party only comes home to a colony with a loaded stockpile.
        Put-Stock '3 100 3' @('minecraft:bread 32')
        Say 'foundry expedition follow' | Out-Null
        Say "foundry expedition form 130 0 $($names[0]) $($names[1])" | Out-Null
        $who = @()
        $camp = Read-Camp
        foreach ($n in $names[0..1]) { $who += Uuid-Text (Person $camp $n).uuid }
        Note "packing: $(Trip-Text (Last-Trip $camp))"
        function Lead([double] $from, [double] $to, [double] $step) {
            for ($x = $from; ($step -gt 0 -and $x -le $to) -or ($step -lt 0 -and $x -ge $to); $x += $step) {
                Go $x 100 0.5 ($(if ($step -gt 0) { -90 } else { 90 })) 20
                foreach ($wait in 1..8) {
                    $near = @($who | ForEach-Object { $p = Entity-Pos $_; if ($p -and [math]::Abs($p[0] - $x) -le 8 -and [math]::Abs($p[2]) -le 8) { 1 } }).Count
                    if ($near -eq $who.Count) { break }
                    Ctl wait 20 | Out-Null
                }
            }
        }
        # Step on ahead and look back, so the picture has the party walking up.
        function Walking-Shot([double] $x, [string] $label) { Go $x 100 0.5 90 12; Ctl wait 15 | Out-Null; Evidence-Shot $label }
        Lead 6.5 54.5 8
        $camp = Read-Camp
        $car = (Last-Trip $camp)
        $at = @($who | ForEach-Object { $p = Entity-Pos $_; if ($p) { [math]::Round($p[0]) } })
        Note "on the way: colonists at x $($at -join ', '); $(Trip-Text $car)"
        $checks['led_trip the party walks with the leader'] = $at.Count -eq 2 -and @($at | Where-Object { $_ -ge 40 }).Count -eq 2 -and "$(Json $car.mode)" -match 'PlayerLed'
        Walking-Shot 62.5 '2-led-walking'
        Lead 62.5 130.5 8
        Ctl wait 100 | Out-Null
        $camp = Read-Camp
        $car = (Last-Trip $camp)
        Note "at the destination: $(Trip-Text $car); cargo $(Json $car.cargo)"
        $checks['led_trip it reaches the destination'] = "$($car.state)" -in 'AtSite', 'Returning' -or "$(Json $car.log)" -match 'Arrived|Reached|Collected|Loot'
        Walking-Shot 138.5 '2-led-there'
        Lead 122.5 2.5 -8
        $back = Wait-Until { Told 'has returned. Its report' } 600 20
        $camp = Read-Camp
        $car = (Last-Trip $camp)
        Note "home: letter $back; $(Trip-Text $car)"
        $checks['led_trip it reforms at home'] = $back
        Go 0.5 100 -6.5 0 25
        Evidence-Shot '2-led-home'
        Window-Shot 'foundry menu caravans' '2-led-reports'
        Read-Report '2-led-report'
    }
} elseif ($part -eq '4') {
    Event-Block 'no_stockpile' @('the party comes home and counts as home', 'its goods lie at the hall and the colony is told', 'the report page is closed when the window is opened again') {
        foreach ($n in $names[0..1]) { Say "foundry skill set $n guard 12" | Out-Null }
        # Swords and a pickaxe do not stack. A few to spare, in case a colonist takes one.
        Put-Stock '3 100 3' (@('minecraft:iron_sword') * 6 + @('minecraft:iron_pickaxe') * 2)
        Ctl wait 100 | Out-Null
        $zone = @(@((Read-Camp).zones) | Where-Object { "$($_.kind)" -eq 'Stockpile' })[0].id
        $before = Ours
        Say 'foundry expedition kind resource' | Out-Null
        Say 'foundry expedition sell minecraft:iron_sword 3' | Out-Null
        Say 'foundry expedition sell minecraft:iron_pickaxe 1' | Out-Null
        Say "foundry expedition form 400 0 $($names[0]) $($names[1])" | Out-Null
        $gone = Wait-Until { (Ours) -le $before - 2 } 2400 40
        $car = Last-Trip (Read-Camp)
        Note "colonists in the world $before -> $(Ours); $(Trip-Text $car); cargo $(Json $car.cargo)"
        if (-not $gone) { throw 'the party did not leave' }
        # The store goes while the party is out: emptied first, so nothing falls out of the chest itself.
        foreach ($slot in 0..7) { Try-Cmd "item replace block 3 100 3 container.$slot with minecraft:air" }
        Try-Cmd 'setblock 3 100 3 minecraft:air'
        Say "foundry unzone $zone" | Out-Null
        $mark = Mark-Chat
        $back = Run-Trip '4-no-stockpile'
        $told = Wait-Until { Told-Since $mark 'could not be stored and lie at the town hall' } 600 40
        Ctl wait 100 | Out-Null
        $camp = Read-Camp
        $car = (Last-Trip $camp)
        $stock = @(@($camp.zones) | Where-Object { "$($_.kind)" -eq 'Stockpile' }).Count
        $away = @(@($names[0..1]) | Where-Object { $null -ne (Person $camp $_).on_caravan }).Count
        Note "returned letter $back; colonists in the world $(Ours); still away $away; stockpile zones $stock; $(Trip-Text $car); cargo $(Json $car.cargo)"
        $checks['no_stockpile the party comes home and counts as home'] = $back -and $stock -eq 0 -and $away -eq 0 -and (Ours) -ge $before -and "$($car.state)" -eq 'Returned'
        $hall = @($camp.hall)
        if ($hall.Count -ne 3) { $hall = @($camp.center) }
        $near = "x=$($hall[0]),y=$($hall[1]),z=$($hall[2]),distance=..6"
        $items = Count-Entity "@e[type=item,$near]"
        $swords = Count-Entity "@e[type=item,nbt={Item:{id:'minecraft:iron_sword'}},$near]"
        $picks = Count-Entity "@e[type=item,nbt={Item:{id:'minecraft:iron_pickaxe'}},$near]"
        $line = @([regex]::Matches((Chat-Text), 'Expedition #\d+: \d+ items could not be stored and lie at the town hall\.') | ForEach-Object { $_.Value })
        Note "hall $($hall -join ' '); item entities within 6 blocks: $items, iron swords $swords, iron pickaxes $picks; message: $($line -join ' | ')"
        $checks['no_stockpile its goods lie at the hall and the colony is told'] = $told -and $swords -eq 3 -and $picks -eq 1 -and $line.Count -ge 1
        Camera ($hall[0] + 0.5) ($hall[1] + 3) ($hall[2] - 4.5) 0 35
        Evidence-Shot '4-goods-at-hall'
        Go 0.5 100 -6.5 0 25
        # The newest report's Read button, then the window is left with the report open and opened again.
        Open-Window 'foundry menu caravans'
        Evidence-Shot '4-reports-list'
        Say 'foundry debug press Report' | Out-Null
        Ctl wait 40 | Out-Null
        Evidence-Shot '4-report-open'
        Close-Windows
        Open-Window 'foundry menu caravans'
        Evidence-Shot '4-reports-again'
        Close-Windows
        $opened = Window-Difference '4-reports-list' '4-report-open'
        $again = Window-Difference '4-reports-list' '4-reports-again'
        Note "window pixels changed by opening the report: $opened; between the first and the second opening: $again"
        $checks['no_stockpile the report page is closed when the window is opened again'] = $opened -gt 0.05 -and $again -lt $opened / 4
    }
} else {
    Event-Block 'trade' @('a settlement of this world is known', 'the caravan sets out with the silver', 'the goods come home') {
        $said = Say 'foundry debug sites'
        $sites = @([regex]::Matches($said, 'at (-?\d+) ~ (-?\d+) \((\d+) blocks\)') | ForEach-Object { , @([int] $_.Groups[1].Value, [int] $_.Groups[2].Value, [int] $_.Groups[3].Value) } | Sort-Object { $_[2] })
        if (-not $sites.Count) { throw 'no held site in reach' }
        $market = $null
        foreach ($s in $sites) {
            if ((Seconds-Left) -lt 360) { break }
            # Coming within 256 blocks is how a colony learns of a settlement.
            Camera ($s[0] + 0.5) 120 ($s[1] - 40.5) 0 25
            Ctl wait 200 | Out-Null
            $list = Say 'foundry expedition markets'
            if ($list -match '1: (.+?) at (-?\d+), (-?\d+)') { $market = $Matches[1]; break }
        }
        Go 0.5 100 -6.5 0 25
        $camp = Read-Camp
        Note "known settlements in the save: $(Json $camp.known)"
        $checks['trade a settlement of this world is known'] = $market -and @($camp.known).Count -ge 1
        if (-not $market) { throw 'no settlement would trade' }
        Put-Stock '3 100 3' (@('foundry_settlements:silver 64') * 4 + 'minecraft:bread 32')
        Say 'foundry expedition market 1' | Out-Null
        $offers = Say 'foundry expedition offers 1'
        if ($offers -notmatch '([a-z_0-9]+:[a-z_0-9/]+) x(\d+): (\d+) silver') { throw "no ware offered: $offers" }
        $item = $Matches[1]; $lot = [int] $Matches[2]; $price = [int] $Matches[3]
        Note "buying $lot of $item at $price silver"
        Say "foundry expedition buy $item $lot" | Out-Null
        Say 'foundry expedition silver 256' | Out-Null
        foreach ($n in $names[0..1]) { Say "foundry expedition join $n" | Out-Null }
        function Chest { (Cmd 'data get block 3 100 3 Items').chat -join ' ' }
        $had = Chest
        Window-Shot 'foundry menu caravans' '3-trade-window'
        Say 'foundry expedition send' | Out-Null
        $left = Wait-Until { (Ours) -le 3 } 1200 40
        $checks['trade the caravan sets out on the land as found'] = $left
        if (-not $left) {
            $car = Last-Trip (Read-Camp)
            $a = @($car.assembly)
            Note "not gone: $(Trip-Text $car); assembly point $($a -join ' '); cargo $(Json $car.cargo)"
            foreach ($dy in -1, 0, 1) { $at = "$($a[0]) $($a[1] + $dy) $($a[2])"; Note "block at $at is air: $(Is-Block $at 'minecraft:air')" }
            foreach ($n in $names[0..1]) { Note (Say "foundry info $n") }
            Camera ($a[0] + 0.5) ($a[1] + 8) ($a[2] - 12.5) 0 35
            Evidence-Shot '3-assembly-point'
            # Level the way from the hall to the point and see whether the same caravan then leaves.
            $x0 = [math]::Min(0, $a[0]) - 6; $x1 = [math]::Max(0, $a[0]) + 6
            $z0 = [math]::Min(-7, $a[2]) - 6; $z1 = [math]::Max(-7, $a[2]) + 6
            Try-Cmd "fill $x0 100 $z0 $x1 106 $z1 minecraft:air"
            Try-Cmd "fill $x0 99 $z0 $x1 99 $z1 minecraft:grass_block"
            # The box takes the stockpile chest with it.
            Put-Stock '3 100 3' (@('foundry_settlements:silver 64') * 4 + 'minecraft:bread 32')
            Go 0.5 100 -6.5 0 25
            $left = Wait-Until { (Ours) -le 3 } 2400 40
            Note "after levelling: gone $left; $(Trip-Text (Last-Trip (Read-Camp)))"
        }
        $car = (Last-Trip (Read-Camp))
        Note "$(Trip-Text $car); cargo $(Json $car.cargo); chest before $had; after packing $(Chest)"
        $checks['trade the caravan sets out with the silver'] = $left -and (Chest) -notmatch 'silver'
        $back = Run-Trip '3-trade' 2000
        Ctl wait 600 | Out-Null
        $camp = Read-Camp
        $now = Chest
        Note "returned $back; chest $now; stock $(Say 'foundry stock'); $(Trip-Text (Last-Trip $camp))"
        $checks['trade the goods come home'] = $back -and ($now -match [regex]::Escape($item) -or (Say 'foundry stock') -match [regex]::Escape(($item -split ':')[1]))
        Go 2.5 100 0.5 0 50
        Evidence-Shot '3-trade-home'
        Window-Shot 'foundry menu caravans' '3-trade-reports'
        Read-Report '3-trade-report'
    }
}

foreach ($k in $checks.Keys) { Note ("CARAVANS86 part $part $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
