# Build menu end to end (#296, ../recipes/build-menu.md), run by pc-driver.ps1. Fresh world, op player, English
# client. At most 10 minutes. Screenshots named `look-*` must be looked at.

$evidence = Join-Path $PSScriptRoot '../evidence/build-menu'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
foreach ($name in '296 the B key opens the Build window', '296 the stockpile tool starts from the window', '296 two clicks draw a stockpile',
    '296 a bed starts placement', '296 the click places a bed order', '296 a station starts placement',
    '296 a block on the turned work spot refuses the station', '296 a block on the unturned spot does not', '296 a third order is placed',
    '296 a click on a ghost builds it and takes exactly one item', '296 one order is cancelled and only that one',
    '296 colonists build the bed', '296 the finished bed is turned', '296 the station stands finished', '296 the cancelled block was never built',
    '296 deconstruct orders the bed down') { $checks[$name] = $false }
$chest = '3 100 0'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Screen-Name { "$((Ctl screen | ConvertFrom-Json).screen)" }
function Close-Screen { if ((Screen-Name) -ne 'playing') { Ctl close | Out-Null; Ctl wait 10 | Out-Null } }
function Open-Page([int] $page) { Say "foundry menu build_$page" | Out-Null; Ctl wait 20 | Out-Null }
# The first entry of the open page that the server takes; `debug pick` fails for a missing or locked one.
function Pick([int] $page, [string[]] $entries) {
    foreach ($entry in $entries) {
        Open-Page $page
        try {
            Say "foundry debug pick $entry" | Out-Null
            Ctl wait 10 | Out-Null
            Close-Screen
            return $entry
        } catch {
            Note "pick ${entry}: $_"
            Close-Screen
        }
    }
    $null
}
function Aim-Top([int] $x, [int] $y, [int] $z) { Ctl look-at block $x $y $z up | Out-Null; Ctl wait 20 | Out-Null }
function Click([string] $button) { Ctl mouse $button click | Out-Null; Ctl wait 20 | Out-Null }
function Orders-Text { (Cmd 'foundry orders').chat -join ' | ' }
function Order-Ids { @([regex]::Matches((Orders-Text), '#(\d+) ') | ForEach-Object { [int] $_.Groups[1].Value }) }
function Order-Line([int] $id) { "$(@((Orders-Text) -split ' \| ' | Where-Object { $_ -match "^#$id " })[0])" }
# Clicks and returns the ids of the orders the click added.
function Placed-By-Click {
    $before = @(Order-Ids)
    Click left
    @(Order-Ids | Where-Object { $before -notcontains $_ })
}
function Block-Id([int] $x, [int] $y, [int] $z) {
    $state = "$((Block $x $y $z).state)"
    if (-not $state) { throw "No block read at $x $y $z" }
    $state
}
function Held([string] $item) {
    $sum = 0
    foreach ($m in [regex]::Matches((Cmd 'data get entity @s Inventory').chat -join ' ', '\{[^{}]*\}')) {
        if ($m.Value.Contains("`"$item`"") -and $m.Value -match '\bcount: (\d+)') { $sum += [int] $Matches[1] }
    }
    $sum
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
foreach ($y in 100, 104) { Try-Cmd "fill -16 $y -16 16 $($y + 3) 16 minecraft:air" }
Try-Cmd 'fill -16 99 -16 16 99 16 minecraft:stone'
Try-Cmd 'kill @e[type=minecraft:item]'
Cmd "setblock $chest minecraft:chest" | Out-Null
$stock = 'foundry_settlements:single_bed 1', 'foundry_settlements:single_bed 1', 'minecraft:bread 32'
for ($slot = 0; $slot -lt $stock.Count; $slot++) { Cmd "item replace block $chest container.$slot with $($stock[$slot])" | Out-Null }

Go 0.5 100 0.5 0 30
Say 'foundry found BuildMenu' | Out-Null
$names = @()
foreach ($i in 1..2) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $names += $Matches[1]
}
foreach ($n in $names) { Say "foundry priority $n build 0" | Out-Null }
Say 'foundry config ghost_contribute true' | Out-Null
Ctl wait 100 | Out-Null

# 1. The B key opens the window; every page at three scales (judged by eye).
try {
    Close-Screen
    Ctl key b tap | Out-Null
    Ctl wait 20 | Out-Null
    $checks['296 the B key opens the Build window'] = (Screen-Name) -eq 'container'
    Evidence-Shot 'look-01-window-key'
    Close-Screen
    foreach ($page in 0..6) {
        Open-Page $page
        Evidence-Shot "look-01-page$page"
        Close-Screen
    }
    Open-Page 3
    foreach ($scale in 2, 3, 4) {
        Ctl options-set guiScale $scale | Out-Null
        Ctl wait 20 | Out-Null
        Note "scale ${scale}: $((Ctl ui | ConvertFrom-Json).gui_size -join 'x')"
        Evidence-Shot "look-01-scale$scale"
    }
    Ctl options-set guiScale 2 | Out-Null
    Close-Screen
} catch { Note "BUILDMENU window group FAIL: $_" }

# 2. The stockpile tool: two clicks on the floor around the chest.
try {
    $zonesBefore = Say 'foundry zones'
    Go 3.5 100 -3 0 35
    $checks['296 the stockpile tool starts from the window'] = $null -ne (Pick 3 'zone__stockpile')
    Aim-Top 2 99 -2
    Click left
    Evidence-Shot 'look-02-stockpile-outline'
    Aim-Top 4 99 0
    Click left
    $zones = Say 'foundry zones'
    $checks['296 two clicks draw a stockpile'] = $zonesBefore -cnotmatch '#\d+ Stockpile' -and $zones -cmatch '#\d+ Stockpile'
    Click right
    if (-not $checks['296 two clicks draw a stockpile']) { Say "foundry zone stockpile $chest $chest" | Out-Null }
} catch { Note "BUILDMENU stockpile group FAIL: $_" }

# 3. A bed, turned once with R: its finished state must face east instead of north.
$bedId = $null
try {
    Go -4.5 100 -1 0 35
    $checks['296 a bed starts placement'] = $null -ne (Pick 2 'block__foundry_settlements__single_bed')
    Aim-Top -5 99 2
    Evidence-Shot 'look-03-bed-ghost'
    Ctl key r tap | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'look-03-bed-ghost-rotated'
    $new = @(Placed-By-Click)
    $checks['296 the click places a bed order'] = $new.Count -eq 1
    if ($new.Count -eq 1) { $bedId = $new[0] }
    Click right
} catch { Note "BUILDMENU bed group FAIL: $_" }

# 4. A station at 0 100 6, turned once. Its work spot then lies east (1 100 6) and no longer north (0 100 5).
$stationId = $null
$station = 'foundry_settlements:fabrication_bench'
# Only the mod's own stations can be picked; these two have a work spot.
Try-Cmd 'foundry learn smith'
Try-Cmd 'foundry learn art'
try {
    # Clicked from the west, so neither test stone is in the way of the ray.
    Go -2.5 100 6.5 -90 30
    $entry = Pick 1 @('block__foundry_settlements__fabrication_bench', 'block__foundry_settlements__sculptors_table')
    $checks['296 a station starts placement'] = $null -ne $entry
    if ($entry) { $station = $entry -replace '^block__', '' -replace '__', ':' }
    Aim-Top 0 99 6
    Ctl key r tap | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'look-04-work-spot'
    Cmd 'setblock 1 100 6 minecraft:stone' | Out-Null
    Ctl wait 20 | Out-Null
    $saidBefore = (Ctl messages 20) -join ' '
    $new = @(Placed-By-Click)
    $said = (Ctl messages 20) -join ' '
    Evidence-Shot 'look-04-work-spot-blocked'
    $checks['296 a block on the turned work spot refuses the station'] = $new.Count -eq 0 -and
        $saidBefore -notmatch 'work spot in front of the station is blocked' -and $said -match 'work spot in front of the station is blocked'
    Cmd 'setblock 1 100 6 minecraft:air' | Out-Null
    if ($new.Count -eq 0) {
        Cmd 'setblock 0 100 5 minecraft:stone' | Out-Null
        Ctl wait 20 | Out-Null
        $new = @(Placed-By-Click)
        $checks['296 a block on the unturned spot does not'] = $new.Count -eq 1
        Cmd 'setblock 0 100 5 minecraft:air' | Out-Null
    }
    if ($new.Count -eq 1) { $stationId = $new[0] }
    Click right
} catch { Note "BUILDMENU station group FAIL: $_" }

# A third order, only to be cancelled.
$thirdId = $null
try {
    Go -4.5 100 3 0 35
    if ($null -eq (Pick 2 'block__foundry_settlements__single_bed')) { throw 'No bed entry' }
    Aim-Top -5 99 6
    $new = @(Placed-By-Click)
    $checks['296 a third order is placed'] = $new.Count -eq 1
    if ($new.Count -eq 1) { $thirdId = $new[0] }
    Click right
    Note "orders: $(Orders-Text)"
} catch { Note "BUILDMENU third-order group FAIL: $_" }

# 5. By hand in survival: the station ghost takes exactly one item and is finished.
try {
    if ($null -eq $stationId) { throw 'No station order' }
    Try-Cmd 'clear @s'  # fails on empty hands
    Cmd "give @s $station 2" | Out-Null
    Cmd 'gamemode survival' | Out-Null
    Go 0.5 100 3 0 35
    $held = Held $station
    $line = Order-Line $stationId
    Ctl look-at 0.5 100.5 6.5 | Out-Null
    Ctl wait 10 | Out-Null
    Click right
    $heldAfter = Held $station
    $lineAfter = Order-Line $stationId
    $block = Block-Id 0 100 6
    Note "by hand: items $held -> $heldAfter; order '$line' -> '$lineAfter'; block $block"
    $checks['296 a click on a ghost builds it and takes exactly one item'] = $held -eq 2 -and $heldAfter -eq 1 -and $line -match ' 0/1,' -and
        $lineAfter -eq '' -and $block -match "^$station(\[|$)" -and (Order-Line $bedId) -match ' 0/1,'
    Evidence-Shot 'look-05-contribution'
} catch { Note "BUILDMENU contribution group FAIL: $_" }
Try-Cmd 'gamemode creative'

# 7. Cancel the third order from the list before the builders start.
try {
    if ($null -eq $thirdId -or $null -eq $bedId) { throw 'No orders to tell apart' }
    Open-Page 7
    Evidence-Shot 'look-07-placed'
    Close-Screen
    $answer = Say "foundry order $thirdId cancel"
    $checks['296 one order is cancelled and only that one'] = $answer -match "#$thirdId cancelled" -and (Order-Line $thirdId) -eq '' -and (Order-Line $bedId) -ne ''
    Ctl wait 20 | Out-Null
    Evidence-Shot 'look-07-ghost-gone'
} catch { Note "BUILDMENU cancel group FAIL: $_" }

# 6. Colonists build the bed.
try {
    if ($null -eq $bedId) { throw 'No bed order' }
    foreach ($n in $names) { Say "foundry priority $n build 1" | Out-Null }
    Say "foundry priority $($names[0]) haul 1" | Out-Null
    foreach ($poll in 1..90) {
        if ((Order-Line $bedId) -eq '') { break }
        Ctl wait 40 | Out-Null
    }
    Note "orders: $(Orders-Text)"
    $bed = Block-Id -5 100 2
    $table = Block-Id 0 100 6
    $third = Block-Id -5 100 6
    Note "built: bed $bed; station $table; cancelled cell $third"
    $checks['296 colonists build the bed'] = (Order-Line $bedId) -eq '' -and $bed -match '^foundry_settlements:single_bed\['
    $checks['296 the finished bed is turned'] = $bed -match 'facing=east'
    $checks['296 the station stands finished'] = $table -match "^$station(\[|$)"
    $checks['296 the cancelled block was never built'] = $checks['296 colonists build the bed'] -and $checks['296 one order is cancelled and only that one'] -and $third -match '^minecraft:air$'
    Go 0.5 104 -6 0 35
    Evidence-Shot 'look-06-built'
} catch { Note "BUILDMENU build group FAIL: $_" }

# 8. Deconstruct the bed.
try {
    Open-Page 3
    Say 'foundry debug press BuildDeconstruct' | Out-Null
    Ctl wait 10 | Out-Null
    Close-Screen
    Go -4.5 100 0 0 45
    Ctl look-at -4.5 100.3 2.5 | Out-Null
    Ctl wait 10 | Out-Null
    $new = @(Placed-By-Click)
    $checks['296 deconstruct orders the bed down'] = $checks['296 colonists build the bed'] -and $new.Count -eq 1
    Evidence-Shot 'look-08-deconstruct'
    Ctl key esc tap | Out-Null
    Close-Screen
} catch { Note "BUILDMENU deconstruct group FAIL: $_" }

# 9. The guide pages.
try {
    Say 'foundry guide building' | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'look-09-guide-building'
    Close-Screen
    Say 'foundry guide build_orders' | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'look-09-guide-managing'
    Close-Screen
} catch { Note "BUILDMENU guide group FAIL: $_" }

foreach ($k in $checks.Keys) { Note ("BUILDMENU $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
