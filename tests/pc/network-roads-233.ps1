# Cables under roads and colonists on the network (#233): ../recipes/network-490.md, second list. Dot-sourced by
# network-490.ps1 with FOUNDRY_PART=roads (steps 1-5) or work (steps 6-9), flat world, AE2 installed.

$missingLine = 'The builders need infrastructure cable to wire the roads.'
function Cable-At($cell) { Passes "execute if block $($cell[0]) $($cell[1]) $($cell[2]) $cable" }
function Block-Name([int] $x, [int] $y, [int] $z) { "$((Ctl block $x $y $z | ConvertFrom-Json).block)" }
# How many of `item` the drive's cell holds, from the key and amount lists in the cell's data.
function In-Net([string] $item) {
    $data = (Cmd "data get block $($drive -join ' ')").chat -join ' '
    if (-not $data.Contains('ae2:item_storage_cell_1k')) { throw "No cell in the drive: $data" }
    if (-not $data.Contains("$item|")) { return 0 }
    if ($data -notmatch 'a: \[L; ([^\]]*)\]') { throw "No amounts: $data" }
    $amounts = @($Matches[1] -split ',' | ForEach-Object { [long] ($_ -replace '[^0-9]') })
    if ($data -notmatch 'k: \[([^\]]*)\]') { throw "No keys: $data" }
    $keys = @([regex]::Matches($Matches[1], '"([^"|]+)\|') | ForEach-Object { $_.Groups[1].Value })
    $i = [array]::IndexOf($keys, $item)
    if ($i -lt 0) { 0 } else { [int] $amounts[$i] }
}
function Held-By-Player([string] $item) {
    $data = (Cmd 'data get entity @s Inventory').chat -join ' '
    $sum = 0
    foreach ($entry in [regex]::Matches($data, "\{[^{}]*id: `"$item`"[^{}]*\}")) {
        if ($entry.Value -notmatch 'count: (\d+)') { throw "No count in $($entry.Value)" }
        $sum += [int] $Matches[1]
    }
    $sum
}
function In-Chest([string] $item) {
    $data = (Cmd 'data get block 8 100 -8 Items').chat -join ' '
    $sum = 0
    foreach ($entry in [regex]::Matches($data, "\{[^{}]*id: `"$item`"[^{}]*\}")) {
        if ($entry.Value -notmatch 'count: (\d+)') { throw "No count in $($entry.Value)" }
        $sum += [int] $Matches[1]
    }
    $sum
}
# Sprints about `limit` server ticks, asking `done` once a second (the client does not sprint); false past that or the deadline.
function Sprint-Until([scriptblock] $done, [int] $limit) {
    Cmd "tick sprint $($limit + 400)" | Out-Null
    $ok = $false
    for ($spent = 0; $spent -lt $limit -and (Get-Date) -lt $deadline; $spent += 200) {
        if (& $done) { $ok = $true; break }
        Ctl wait 20 | Out-Null
    }
    Try-Cmd 'tick sprint stop'
    Catch-Up
    $ok
}
function Missing-Told([string] $mark) {
    $lines = @((Ctl messages 100 | ConvertFrom-Json).chat)
    for ($i = 0; $i -lt $lines.Count; $i++) { if ($lines[$i] -match $mark) { break } }
    if ($i -ge $lines.Count) { throw "The chat mark $mark is gone" }
    @(for ($k = 0; $k -lt $i; $k++) { if ($lines[$k].Contains($missingLine)) { $k } }).Count
}
function Find-Drive {
    $found = @((Ctl blocks -12 99 -12 12 108 12 | ConvertFrom-Json).blocks | Where-Object { $_[3] -match '^ae2:drive(\[|$)' })[0]
    if (-not $found) { throw 'No drive in the hub' }
    , @([int] $found[0], [int] $found[1], [int] $found[2])
}
# The player puts a hotbar stack into the network through a terminal.
function Put-In($terminalAt, [string] $item, [int] $count, [string] $label) {
    Cmd "item replace entity @s hotbar.0 with $item $count" | Out-Null
    if (-not (Open-Terminal $terminalAt $label)) { throw "The terminal for $label opens no screen" }
    Ctl click-slot 0 shift | Out-Null
    Ctl wait 20 | Out-Null
    Ctl close | Out-Null
}

# Thick ground under the floor, so a cable one block down is buried; dirt, as under a superflat road.
Cmd 'fill -40 95 -16 40 98 40 minecraft:dirt' | Out-Null

if ($part -eq 'roads') {
    Expect '1 the road is laid', '2 cable lies under each terminal', '2 cable follows the road', '2 the road surface is unchanged and its gravel stands',
        '3 the terminals are on the hub grid', '4 the cook1 terminal shows the stored seven', '4 the lumber1 terminal shows the stored seven',
        '5 one message when the cable ran out', '5 work resumed after refilling'
    try {
        # The road comes before the huts; only floor stone becomes road, so no hut block is replaced.
        Cmd 'fill -24 99 8 24 99 8 minecraft:dirt_path replace minecraft:stone' | Out-Null
        Cmd 'fill 0 99 8 4 99 8 minecraft:gravel' | Out-Null
        $site = Build-Huts {
            # The line may already have been said while there was no cable at all: count only from here.
            $script:mark = Mark-Chat
            Cmd 'item replace block 8 100 -8 container.3 with minecraft:iron_pickaxe' | Out-Null
            Cmd "item replace block 8 100 -8 container.4 with $cable 12" | Out-Null
        }
        $at = $site.at
        $hub = $at['networkhub1']
        $road = @((Ctl blocks -24 99 8 24 99 8 | ConvertFrom-Json).blocks | Where-Object { $_[3] -match '^minecraft:(dirt_path|gravel)' })
        Note "road cells: $($road.Count)"
        $checks['1 the road is laid'] = $road.Count -ge 30
        $told = Sprint-Until { (Missing-Told $mark) -ge 1 } 4000
        Ctl wait 600 | Out-Null
        $count = Missing-Told $mark
        $early = @($road | Where-Object { Cable-At @($_[0], 98, 8) }).Count
        Note "cable message seen $count time(s), road cells cabled with 12 cables: $early"
        $checks['5 one message when the cable ran out'] = $told -and $count -eq 1
        foreach ($slot in 5..8) { Cmd "item replace block 8 100 -8 container.$slot with $cable 64" | Out-Null }
        $ends = @($at.Values | ForEach-Object { , @($_[0], ($_[1] - 1), $_[2]) })
        $laid = Sprint-Until { @($ends | Where-Object { -not (Cable-At $_) }).Count -eq 0 } 40000
        Note (Say 'foundry roster')
        Note "cables left in the chest: $(In-Chest $cable)"
        # The rest of the run may still be going in.
        Sprint-Until { $false } 1200 | Out-Null
        foreach ($hut in $at.Keys) { Note "$hut end cabled: $(Cable-At @($at[$hut][0], ($at[$hut][1] - 1), $at[$hut][2]))" }
        $checks['2 cable lies under each terminal'] = $laid
        $along = @($road | Where-Object { Cable-At @($_[0], 98, 8) }).Count
        $gravel = @(0..4 | Where-Object { Cable-At @($_, 98, 8) }).Count
        Note "road cells with cable below: $along of $($road.Count), under gravel: $gravel"
        $checks['5 work resumed after refilling'] = $laid -and $along -gt $early
        $checks['2 cable follows the road'] = $along -ge 30
        $now = @($road | Where-Object { (Block-Name $_[0] 99 8) -eq $_[3] }).Count
        $checks['2 the road surface is unchanged and its gravel stands'] = $now -eq $road.Count -and $gravel -gt 0
        Cmd 'tp @s 0.5 106 18 180 40' | Out-Null
        Ctl wait 2 | Out-Null
        Evidence-Shot '110-road'

        # Power beside the hub's cable end, then a cell.
        $end = @($hub[0], ($hub[1] - 1), $hub[2])
        $side = @(@(-1, 0), @(1, 0), @(0, -1), @(0, 1) | Where-Object { -not (Cable-At @(($end[0] + $_[0]), $end[1], ($end[2] + $_[1]))) })[0]
        if (-not $side) { throw 'No free cell beside the hub cable' }
        Cmd "setblock $($end[0] + $side[0]) $($end[1]) $($end[2] + $side[1]) ae2:creative_energy_cell" | Out-Null
        $drive = Find-Drive
        Cmd "item replace block $($drive -join ' ') container.0 with ae2:item_storage_cell_1k" | Out-Null
        Ctl wait 100 | Out-Null
        $checks['3 the terminals are on the hub grid'] = @('build1', 'cook1', 'lumber1' | Where-Object { -not (On-Hub-Grid $at[$_]) }).Count -eq 0
        Put-In $at['build1'] 'minecraft:cobblestone' 7 '111-build1-insert'
        $checks['4 the cook1 terminal shows the stored seven'] = Shows-Seven $at['cook1'] '112-cook1'
        $checks['4 the lumber1 terminal shows the stored seven'] = Shows-Seven $at['lumber1'] '112-lumber1'
    } catch { Note "roads stopped: $_" }
    Try-Cmd 'tick sprint stop'
} else {
    Expect '8 nothing is built from planks taken out under the builder', '6 a networked builder builds from the terminal', '7 a lumberjack stores into the network',
        '9 a cut hub says offline', '9 colonists use chests while it is off', '9 the network keeps its items'
    try {
        $site = Build-Huts
        $at = $site.at
        $hub = $at['networkhub1']
        $name = $site.name
        foreach ($other in 'build1', 'cook1', 'lumber1') { Run-Cable $at[$other] $hub }
        Cmd "setblock $($hub[0]) $($hub[1] - 1) $($hub[2]) $cable" | Out-Null
        $power = @(($hub[0] - 1), ($hub[1] - 1), $hub[2])
        Cmd "setblock $($power -join ' ') ae2:creative_energy_cell" | Out-Null
        $drive = Find-Drive
        Cmd "item replace block $($drive -join ' ') container.0 with ae2:item_storage_cell_1k" | Out-Null
        Ctl wait 100 | Out-Null

        # 8 and 6: order a small building, take its planks out before the builder gets to them, then give them back.
        $n = 64
        Put-In $at['cook1'] 'minecraft:oak_planks' $n '120-planks-in'
        if ((In-Net 'minecraft:oak_planks') -ne $n) { throw 'The planks did not reach the network' }
        if (-not (Open-Terminal $at['cook1'] '121-before-take')) { throw 'The cook1 terminal opens no screen' }
        # Ordered with the screen already open, so the take is quicker than the builder's walk.
        $reply = Say 'foundry build workshop -12 100 -13 0'
        Grid-Click
        $taken = Carried
        Ctl close | Out-Null
        if ($reply -notmatch 'Bill: (.+)$') { throw "No bill: $reply" }
        $bill = @([regex]::Matches($Matches[1], '(\d+) ([a-z_]+)') | ForEach-Object { [pscustomobject] @{ count = [int] $_.Groups[1].Value; name = $_.Groups[2].Value } })
        $planks = @($bill | Where-Object { $_.name -eq 'oak_planks' })[0]
        if (-not $planks -or $planks.count -gt $n) { throw "Unexpected plank count in: $reply" }
        $slot = 10
        foreach ($item in $bill | Where-Object { $_.name -ne 'oak_planks' }) {
            $id = if ($item.name -match '^(timber_frame|hut_)') { "foundry_settlements:$($item.name)" } else { "minecraft:$($item.name)" }
            for ($left = $item.count; $left -gt 0; $left -= 64) { Cmd "item replace block 8 100 -8 container.$slot with $id $([math]::Min($left, 64))" | Out-Null; $slot++ }
        }
        Note "took $($taken.count) $($taken.item) as the builder set out"
        Sprint-Until { $false } 600 | Out-Null
        $floor = @((Ctl blocks -14 100 -15 -10 100 -11 | ConvertFrom-Json).blocks | Where-Object { $_[3] -match '^minecraft:oak_planks' }).Count
        $held = Held-By-Player 'minecraft:oak_planks'
        Note "floor planks placed: $floor, player holds $held, network $(In-Net 'minecraft:oak_planks')"
        Note (Say 'foundry roster')
        $checks['8 nothing is built from planks taken out under the builder'] = $taken.count -eq $n -and $floor -eq 0 -and $held -eq $n -and (In-Net 'minecraft:oak_planks') -eq 0
        Evidence-Shot '122-waiting'
        Cmd 'clear @s minecraft:oak_planks' | Out-Null
        Put-In $at['cook1'] 'minecraft:oak_planks' $n '123-planks-back'
        $built = Sprint-Until { @((Ctl blocks -14 100 -15 -10 100 -11 | ConvertFrom-Json).blocks | Where-Object { $_[3] -match '^minecraft:oak_planks' }).Count -eq 25 } 4000
        $left = In-Net 'minecraft:oak_planks'
        $chestPlanks = In-Chest 'minecraft:oak_planks'
        Note "workshop floor done: $built, planks left in network $left, in chest $chestPlanks"
        $checks['6 a networked builder builds from the terminal'] = $built -and $left -lt $n -and $chestPlanks -eq 0
        Cmd 'tp @s -12.5 104 -6.5 180 35' | Out-Null
        Ctl wait 2 | Out-Null
        Evidence-Shot '124-workshop'

        # 7: a tree for a lumberjack whose hut has a terminal.
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
        $lumber = $Matches[1]
        Say "foundry hire $lumber lumber" | Out-Null
        Say "foundry needs $lumber 100 100" | Out-Null
        Cmd "item replace block 8 100 -8 container.0 with minecraft:iron_axe" | Out-Null
        Cmd 'setblock 12 99 22 minecraft:dirt' | Out-Null
        Cmd 'fill 12 100 22 12 103 22 minecraft:oak_log' | Out-Null
        Try-Cmd 'fill 11 102 21 13 104 23 minecraft:oak_leaves replace minecraft:air'
        Say 'foundry zone forest 9 100 19 15 100 25' | Out-Null
        $stored = Sprint-Until { (In-Net 'minecraft:oak_log') -gt 0 } 4000
        Note "logs in the network: $(In-Net 'minecraft:oak_log')"
        $checks['7 a lumberjack stores into the network'] = $stored
        Ctl close | Out-Null
        Say 'foundry menu stock' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '130-stock-page'
        Ctl close | Out-Null

        # 9: no power, then power again.
        Put-In $at['build1'] 'minecraft:cobblestone' 7 '140-build1-insert'
        $logs = In-Net 'minecraft:oak_log'
        Cmd "setblock $($power -join ' ') minecraft:stone" | Out-Null
        Ctl wait 100 | Out-Null
        $mark = Mark-Chat
        $opened = Open-Terminal $at['build1'] '141-build1-offline'
        $checks['9 a cut hub says offline'] = -not $opened -and @(Chat-Since $mark | Where-Object { $_ -match 'colony network is offline' }).Count -gt 0
        Cmd 'item replace block 8 100 -8 container.1 with minecraft:cobblestone 3' | Out-Null
        $before = In-Chest 'minecraft:cobblestone'
        Say 'foundry order place minecraft:cobblestone 4 100 -13' | Out-Null
        $placed = Sprint-Until { (Block-Name 4 100 -13) -match '^minecraft:cobblestone' } 1500
        $checks['9 colonists use chests while it is off'] = $placed -and (In-Chest 'minecraft:cobblestone') -eq $before - 1
        Cmd "setblock $($power -join ' ') ae2:creative_energy_cell" | Out-Null
        Ctl wait 100 | Out-Null
        $cobble = In-Net 'minecraft:cobblestone'
        Note "after power: cobblestone $cobble, logs $(In-Net 'minecraft:oak_log') (before $logs)"
        $checks['9 the network keeps its items'] = $cobble -eq 7 -and (In-Net 'minecraft:oak_log') -ge $logs -and (Shows-Seven $at['lumber1'] '142-lumber1-again')
    } catch { Note "work stopped: $_" }
    Try-Cmd 'tick sprint stop'
}
