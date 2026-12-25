# The terminal as part of a hut's build order (#488): ../recipes/network-490.md. Dot-sourced by network-490.ps1 with
# FOUNDRY_PART=order (a new hut's bill), older (huts built before the hub) or upgrade, flat world, AE2 installed.

$chests = @(foreach ($z in -10, -8) { foreach ($x in 6, 8, 10, 12, 14, 16) { , @($x, 100, $z) } })
$scratch = @(0, 100, -15)
$script:slot = 0

# The floor is a platform in the air: without ground under it the builder is owed fill the bill does not list.
Cmd 'fill -40 94 -16 40 98 40 minecraft:dirt' | Out-Null
function Make-Stockpile {
    foreach ($c in $chests) { Cmd "setblock $($c -join ' ') minecraft:chest" | Out-Null }
    Say 'foundry zone stockpile 6 100 -10 16 100 -8' | Out-Null
}
# The bill names items without a namespace.
function Full-Id([string] $short) {
    Cmd "setblock $($scratch -join ' ') minecraft:chest" | Out-Null
    foreach ($ns in 'minecraft', 'foundry_settlements', 'ae2') {
        $reply = Ctl command "item replace block $($scratch -join ' ') container.0 with ${ns}:$short 1" | ConvertFrom-Json
        if ($reply.success -ne $false) { Cmd "setblock $($scratch -join ' ') minecraft:air" | Out-Null; return "${ns}:$short" }
    }
    throw "No item named $short"
}
function Stock([string] $id, [int] $count) {
    $size = 64
    while ($count -gt 0) {
        $c = $chests[[math]::Floor($script:slot / 27)]
        if (-not $c) { throw "The stockpile is full at $id" }
        $n = [math]::Min($count, $size)
        $reply = Ctl command "item replace block $($c -join ' ') container.$($script:slot % 27) with $id $n" | ConvertFrom-Json
        if ($reply.success -eq $false) {
            if ($size -eq 1) { throw "Cannot stock ${id}: $($reply.chat -join ' ')" }
            $size = if ($size -eq 64) { 16 } else { 1 }
            continue
        }
        $count -= $n
        $script:slot++
    }
}
# Puts every item of an order's bill in the stockpile except the terminal; returns how many terminals the bill lists.
function Stock-Bill([string] $reply) {
    if ($reply -notmatch 'Bill: ([^|]+)') { throw "No bill: $reply" }
    $terminals = 0
    foreach ($entry in ($Matches[1].Trim().TrimEnd('.') -split ', ')) {
        if ($entry -notmatch '^(\d+) (\S+)$') { throw "Unreadable bill entry '$entry'" }
        $count = [int] $Matches[1]
        $short = $Matches[2]
        if ($short -eq 'building_terminal') { $terminals = $count; continue }
        Stock (Full-Id $short) $count
    }
    Note "stocked $($script:slot) stacks"
    $terminals
}
function Recruit-Builder {
    # One iron pickaxe breaks before a farm's clearing is done.
    foreach ($tool in 'iron_pickaxe', 'iron_axe', 'iron_shovel', 'iron_hoe') { foreach ($i in 1..4) { Stock "minecraft:$tool" 1 } }
    Stock 'minecraft:dirt' 256
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $script:builder = $Matches[1]
    Say "foundry hire $script:builder build" | Out-Null
    Say "foundry needs $script:builder 100 100" | Out-Null
}
$script:polls = 0
function Keep-Fed {
    if (($script:polls++ % 20) -eq 19) { Try-Cmd "foundry needs $script:builder 100 100" }
    if (($script:polls % 40) -eq 39) { Note "orders: $((Cmd 'foundry orders').chat -join ' | ')" }
}
function Build-Pasted([string] $hut, [int] $x, [int] $z) {
    $reply = Say "foundry build medievaloak.$hut $x 100 $z 0"
    Say 'foundry debug complete' | Out-Null
    # The client reads the placed blocks a moment later.
    Ctl wait 40 | Out-Null
    $reply
}
function Terminals-Near([int] $x, [int] $z) {
    $read = Ctl blocks ($x - 12) 99 ($z - 12) ($x + 12) 108 ($z + 12) | ConvertFrom-Json
    foreach ($b in $read.blocks) { if ($b[3] -match "^$terminal(\[|$)") { , @([int] $b[0], [int] $b[1], [int] $b[2]) } }
}
function Count-Of([string] $data, [string] $id) {
    $sum = 0
    foreach ($entry in [regex]::Matches($data, "\{[^{}]*id: `"$id`"[^{}]*\}")) {
        if ($entry.Value -notmatch 'count: (\d+)') { throw "No count in $($entry.Value)" }
        $sum += [int] $Matches[1]
    }
    $sum
}
function Held-In-Chests([string] $id) {
    $sum = 0
    foreach ($c in $chests) { $sum += Count-Of ((Cmd "data get block $($c -join ' ') Items").chat -join ' ') $id }
    $sum
}
function Terminals-In-Chests { Held-In-Chests $terminal }
function Held-Anywhere([string] $id) { (Held-In-Chests $id) + (Count-Of ((Cmd 'data get entity @s Inventory').chat -join ' ') $id) }
function No-Loose-Terminal {
    $data = (Cmd 'data get entity @s Inventory').chat -join ' '
    (Passes "execute unless entity @e[type=minecraft:item,nbt={Item:{id:`"$terminal`"}}]") -and -not $data.Contains($terminal)
}
# The row of one open build order in `foundry orders`, or null once it is gone.
function Order-Row([int] $id) {
    foreach ($line in (Cmd 'foundry orders').chat) {
        if ($line -match "^#$id .*? (\d+)/(\d+), priority -?\d+\] (.*)$") {
            return [pscustomobject] @{ placed = [int] $Matches[1]; total = [int] $Matches[2]; line = $line }
        }
    }
    $null
}
# The blueprint's blocks that do not stand, for a run whose order stops short (rotation 0).
function Missing-Parts([string] $file, [int] $ox, [int] $oy, [int] $oz) {
    $imp = Get-Content -LiteralPath (Join-Path $PSScriptRoot "../../data/foundry_settlements/foundry_blueprints/$file.json") -Raw | ConvertFrom-Json
    $bytes = [Convert]::FromBase64String($imp.parts.PadRight([int] [math]::Ceiling($imp.parts.Length / 4) * 4, '='))
    $x0 = $ox - $imp.anchor[0]; $y0 = $oy - $imp.anchor[1]; $z0 = $oz - $imp.anchor[2]
    $read = Ctl blocks $x0 $y0 $z0 ($x0 + $imp.size[0] - 1) ($y0 + $imp.size[1] - 1) ($z0 + $imp.size[2] - 1) | ConvertFrom-Json
    $have = @{}
    foreach ($b in $read.blocks) { $have["$($b[0]),$($b[1]),$($b[2])"] = "$($b[3])" }
    for ($i = 0; $i -lt $bytes.Length; $i += 5) {
        $entry = $imp.palette[$bytes[$i + 3] + 256 * $bytes[$i + 4]]
        $key = "$($x0 + $bytes[$i]),$($y0 + $bytes[$i + 1]),$($z0 + $bytes[$i + 2])"
        # Dirt that grew grass or was tilled is still the building's dirt, as the mod counts it.
        $there = "$($have[$key])".Split('[')[0]
        if ($there -ne $entry[0] -and -not ($entry[0] -eq 'minecraft:dirt' -and $there -in 'minecraft:grass_block', 'minecraft:dirt_path', 'minecraft:farmland')) { "$($entry[0]) at $key, there: $(if ($have[$key]) { $have[$key] } else { 'air' })" }
    }
}
function Order-Id([string] $reply) { if ($reply -notmatch 'Order #(\d+)') { throw "No order: $reply" }; [int] $Matches[1] }
function Game-Time { $text = (Cmd 'time query gametime').chat -join ' '; if ($text -notmatch '(\d+)\D*$') { throw "No time: $text" }; [long] $Matches[1] }
# A picture from a spectator's spot, so nothing falls and no roof is in the way of the camera.
function Look-From([double] $x, [double] $y, [double] $z, [double] $yaw, [double] $pitch, [string] $label) {
    Cmd 'gamemode spectator' | Out-Null
    Go $x $y $z $yaw $pitch
    Ctl wait 40 | Out-Null
    Evidence-Shot $label
    Cmd 'gamemode creative' | Out-Null
}

if ($part -eq 'order') {
    Expect '488-1 a new hut bill lists one terminal', '488-1 a real builder places all but the terminal and the order stays open', '488-1 one terminal added: it is placed and the order completes', '488-1 every block of the farm stands, with no cable ever in stock', '488-3 the new terminal is on the hub grid and shows the hub stock'
    try {
        Build-Pasted 'networkhub1' 0 0 | Out-Null
        Build-Pasted 'build1' -24 0 | Out-Null
        Make-Stockpile
        Recruit-Builder
        $reply = Say 'foundry build medievaloak.farm1 -24 100 24 0'
        $id = Order-Id $reply
        $listed = Stock-Bill $reply
        $checks['488-1 a new hut bill lists one terminal'] = $listed -eq 1

        $script:same = 0; $script:last = -1
        $done = Sprint-Until {
            Keep-Fed
            $row = Order-Row $id
            if (-not $row) { return $true }
            # Stop once nothing but clearing or filling has moved for a long while.
            $script:same = if ($row.placed -eq $script:last) { $script:same + 1 } else { 0 }
            $script:last = $row.placed
            ($row.line -notmatch 'Clearing|Filling') -and ($row.placed -ge $row.total - 1 -or $script:same -ge 60)
        } 60000
        # Long enough for a builder to place or finish anything it still could.
        Sprint-Until { $false } 1200 | Out-Null
        $row = Order-Row $id
        Note "without a terminal: $($row.line)"
        Say "foundry info $script:builder" | Out-Null
        # The road-cable jobs that have no cable to lay are on the list.
        Say 'foundry jobs' | Out-Null
        if ($row -and $row.total - $row.placed -ne 1) {
            foreach ($line in Missing-Parts 'medievaloak/farm1' -24 100 24) { Note "not standing: $line" }
        }
        $done = $done -and $row
        $checks['488-1 a real builder places all but the terminal and the order stays open'] = $done -and $row -and $row.total - $row.placed -eq 1 -and @(Terminals-Near -24 24).Count -eq 0 -and (Terminals-In-Chests) -eq 0
        Look-From -24.5 112 24.5 0 90 '122-488-farm-before-above'
        Look-From -24.5 101 28.5 180 30 '122-488-farm-before-cell'

        Stock $terminal 1
        $done = Sprint-Until { Keep-Fed; $null -eq (Order-Row $id) } 6000
        if (-not $done) {
            Say "foundry info $script:builder" | Out-Null
            Say 'foundry jobs' | Out-Null
            Note "terminals in the chests: $(Terminals-In-Chests); game time $(Game-Time)"
        }
        $found = @(Terminals-Near -24 24)
        foreach ($t in $found) { Note "farm terminal at $($t -join ' ')" }
        $checks['488-1 one terminal added: it is placed and the order completes'] = $done -and $found.Count -eq 1 -and (Terminals-In-Chests) -eq 0 -and (No-Loose-Terminal)
        $short = @(Missing-Parts 'medievaloak/farm1' -24 100 24)
        foreach ($line in $short) { Note "not standing: $line" }
        $held = Held-Anywhere $cable
        Note "infrastructure cable in the chests and on the player: $held; blocks not standing: $($short.Count)"
        $checks['488-1 every block of the farm stands, with no cable ever in stock'] = $done -and $short.Count -eq 0 -and $found.Count -eq 1 -and $held -eq 0
        Look-From -24.5 112 24.5 0 90 '123-488-farm-after-above'
        Look-From -24.5 101 28.5 180 30 '123-488-farm-after-cell'
    } catch { Note "group 488-1 stopped: $_" }

    # Power and a cell by hand; the builder lays the cable. Then the seven go in at the hub and show at the farm.
    try {
        $spoke = @(Terminals-Near -24 24)[0]
        $hub = Terminal-In 0 0
        if (-not $spoke -or -not $hub) { throw 'No farm or hub terminal to cable' }
        $spoke = @($spoke)
        Stock $cable 256
        Cmd "setblock $($hub[0] - 1) $($hub[1] - 1) $($hub[2]) ae2:creative_energy_cell" | Out-Null
        $drive = Find-Drive
        Cmd "item replace block $($drive -join ' ') container.0 with ae2:item_storage_cell_1k" | Out-Null
        Try-Cmd 'ae2 channelmode infinite'
        $from = Game-Time
        $joined = Sprint-Until { Keep-Fed; $node = Node-Of $hub; $node -match '/true$' -and (Node-Of $spoke) -eq $node } 20000
        Note "joined the hub grid: $joined, at most $((Game-Time) - $from) game ticks after power"
        Put-In $hub 'minecraft:cobblestone' 7 '124-488-hub-insert'
        # The network also holds what the builder dug, so read the cell's own count of cobblestone.
        $stored = (In-Net 'minecraft:cobblestone') -eq 7
        $checks['488-3 the new terminal is on the hub grid and shows the hub stock'] = $stored -and (On-Hub-Grid $spoke) -and ((Shows-Seven $spoke '125-488-farm-seven') -or (Shows-Seven $spoke '125-488-farm-seven'))
    } catch { Note "group 488-3 stopped: $_" }
}

if ($part -eq 'older') {
    Expect '488-2 huts built before the hub have no terminal in the bill', '488-2 a real builder gives both older huts their terminal', '488-4 the restricted hut gets no terminal', '488-4 after the zone is removed the builder places it'
    try {
        $plain = $true
        foreach ($h in @(@('build1', -24, 0), @('cook1', 24, 0), @('lumber1', 0, 24))) {
            $reply = Build-Pasted $h[0] $h[1] $h[2]
            $plain = $plain -and $reply -match 'Bill: ' -and $reply -notmatch 'building_terminal'
        }
        $checks['488-2 huts built before the hub have no terminal in the bill'] = $plain -and @(Terminals-Near -24 0).Count + @(Terminals-Near 24 0).Count + @(Terminals-Near 0 24).Count -eq 0

        Make-Stockpile
        Stock $terminal 3
        Recruit-Builder
        $block = @((Ctl blocks -32 99 -8 -16 106 8 | ConvertFrom-Json).blocks | Where-Object { $_[3] -match '^foundry_settlements:hut_build(\[|$)' })[0]
        if (-not $block) { throw 'No build hut block' }
        $bx = [int] $block[0]; $by = [int] $block[1]; $bz = [int] $block[2]
        $zone = Say "foundry zone restricted $($bx - 5) $($by - 2) $($bz - 5) $($bx + 5) $($by + 2) $($bz + 5)"
        if ($zone -notmatch 'Zone #(\d+)') { throw "No zone: $zone" }
        $zoneId = $Matches[1]
        Build-Pasted 'networkhub1' 0 0 | Out-Null
        $places = @((Cmd 'foundry workplaces').chat | Where-Object { $_ -match '^#\d+ ' })
        foreach ($line in $places) { Note "workplace: $line" }
        $index = -1
        for ($i = 0; $i -lt $places.Count; $i++) { if ($places[$i] -match '^#\d+ Build') { $index = $i; break } }
        if ($index -lt 0) { throw 'No build hut in the workplace list' }

        $done = Sprint-Until { Keep-Fed; @(Terminals-Near 24 0).Count -and @(Terminals-Near 0 24).Count } 12000
        $checks['488-2 a real builder gives both older huts their terminal'] = $done -and @(Terminals-Near 24 0).Count -eq 1 -and @(Terminals-Near 0 24).Count -eq 1 -and (Terminals-In-Chests) -eq 1 -and (No-Loose-Terminal)
        # Past a retry, so the restricted hut was looked at again.
        Sprint-Until { Keep-Fed; $false } 1600 | Out-Null
        $checks['488-4 the restricted hut gets no terminal'] = @(Terminals-Near -24 0).Count -eq 0 -and (Terminals-In-Chests) -eq 1
        Say 'foundry menu zones' | Out-Null
        Ctl wait 20 | Out-Null
        Say "foundry debug press Hut $index" | Out-Null
        Ctl wait 40 | Out-Null
        Evidence-Shot '126-488-why-line'
        Ctl close | Out-Null

        $from = Game-Time
        Say "foundry unzone $zoneId" | Out-Null
        $done = Sprint-Until { Keep-Fed; @(Terminals-Near -24 0).Count } 6000
        Note "terminal seen at most $((Game-Time) - $from) game ticks after the zone was removed"
        $checks['488-4 after the zone is removed the builder places it'] = $checks['488-4 the restricted hut gets no terminal'] -and $done -and @(Terminals-Near -24 0).Count -eq 1 -and (Terminals-In-Chests) -eq 0 -and (No-Loose-Terminal)
        Say 'foundry menu zones' | Out-Null
        Ctl wait 20 | Out-Null
        Say "foundry debug press Hut $index" | Out-Null
        Ctl wait 40 | Out-Null
        Evidence-Shot '127-488-why-line-gone'
        Ctl close | Out-Null
    } catch { Note "group 488-2/4 stopped: $_" }
    Note 'Judge by eye: the why line is on the build hut page in 126 and gone in 127.'
}

if ($part -eq 'upgrade') {
    Expect '488-5 a real builder completes the upgrade', '488-5 the upgraded hut keeps exactly one terminal and none is lost or doubled'
    # A swineherder: its upgrade is small and low enough for one run.
    try {
        Build-Pasted 'networkhub1' 0 0 | Out-Null
        Build-Pasted 'build1' -24 0 | Out-Null
        Build-Pasted 'swineherder1' 0 24 | Out-Null
        $before = @(Terminals-Near 0 24)
        if ($before.Count -ne 1) { throw "swineherder1 has $($before.Count) terminals before the upgrade" }
        Note "hut terminal before at $($before[0] -join ' ')"
        # The upgrade prints no bill: the same level ordered elsewhere does, and is cancelled at once.
        $probe = Say 'foundry build medievaloak.swineherder2 24 100 24 0'
        Say "foundry order $(Order-Id $probe) cancel" | Out-Null
        Make-Stockpile
        Recruit-Builder
        Stock $cable 256
        Stock-Bill $probe | Out-Null
        # An upgrade's ground takes more grass than the bill lists.
        Stock 'minecraft:grass_block' 192
        Stock 'minecraft:short_grass' 32
        $hut = @((Cmd 'foundry workplaces').chat | Where-Object { $_ -notmatch '^#\d+ (Build|Electric)' })[0]
        if ($hut -notmatch '^#(\d+) ') { throw "No swineherder hut: $hut" }
        $wid = $Matches[1]
        $id = Order-Id (Say "foundry upgrade $wid")
        Look-From 0.5 112 24.5 0 90 '128-488-hut-before-upgrade'
        $done = Sprint-Until { Keep-Fed; $null -eq (Order-Row $id) } 60000
        $row = Order-Row $id
        if ($row) { Note "upgrade still open: $($row.line)"; Note "builder: $(Say "foundry info $script:builder")" }
        $checks['488-5 a real builder completes the upgrade'] = $done -and $null -eq $row -and (Say 'foundry workplaces') -match "#$wid [^|]*tier 2"
        $after = @(Terminals-Near 0 24)
        foreach ($t in $after) { Note "hut terminal after at $($t -join ' ')" }
        $checks['488-5 the upgraded hut keeps exactly one terminal and none is lost or doubled'] = $done -and $after.Count -eq 1 -and (Terminals-In-Chests) -eq 0 -and (No-Loose-Terminal)
        Look-From 0.5 112 24.5 0 90 '129-488-hut-after-upgrade'
    } catch { Note "group 488-5 stopped: $_" }
}
