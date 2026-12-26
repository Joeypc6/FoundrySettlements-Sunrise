# Network hub and terminals (#488, #490): ../recipes/network-490.md. Flat world, 1280x720, GUI scale 2.

$evidence = Join-Path $PSScriptRoot '../evidence/network-490'
New-Item -ItemType Directory -Force $evidence | Out-Null
$want = if ($env:FOUNDRY_AE2) { $env:FOUNDRY_AE2 } else { 'on' }
if ($want -notin 'on', 'off') { throw "FOUNDRY_AE2 is 'on' or 'off', not '$want'" }
$mods = @((Get-Content -LiteralPath (Join-Path $build 'native-mods.json') -Raw | ConvertFrom-Json).libraries | ForEach-Object { $_.mod })
if ($mods -notcontains 'foundry_settlements' -or ($mods -contains 'ae2') -ne ($want -eq 'on')) {
    throw "FOUNDRY_AE2 is '$want' but the build holds: $($mods -join ', ')"
}
$terminal = 'foundry_settlements:building_terminal'
$cable = 'foundry_settlements:infrastructure_cable'
$deadline = (Get-Date).AddSeconds(470)
$checks = [ordered]@{}

function Expect([string[]] $names) { foreach ($n in $names) { $checks[$n] = $false } }
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Passes([string] $c) { ((Ctl command $c | ConvertFrom-Json).chat -join ' ') -match 'Test passed' }
function Mark-Chat {
    $mark = "mark-$([guid]::NewGuid().ToString('N').Substring(0, 8))"
    Cmd "say $mark" | Out-Null
    Ctl wait 5 | Out-Null
    $mark
}
# The chat lines newer than the mark, newest first.
function Chat-Since([string] $mark) {
    $lines = @((Ctl messages 60 | ConvertFrom-Json).chat)
    for ($i = 0; $i -lt $lines.Count; $i++) { if ($lines[$i] -match $mark) { if ($i) { return $lines[0..($i - 1)] } else { return } } }
    throw "The chat mark $mark is gone"
}
# The client can be many seconds behind after a sprint: wait until it has read a line sent now.
function Catch-Up {
    $now = Mark-Chat
    if (-not (Wait-Until { @((Ctl messages 100 | ConvertFrom-Json).chat) -match $now } 1200 20)) { throw 'The client did not catch up in a minute' }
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
function Find-Drive {
    $found = @((Ctl blocks -12 99 -12 12 108 12 | ConvertFrom-Json).blocks | Where-Object { $_[3] -match '^ae2:drive(\[|$)' })[0]
    if (-not $found) { throw 'No drive in the hub' }
    , @([int] $found[0], [int] $found[1], [int] $found[2])
}
# The player puts a hotbar stack into the network through a terminal.
function Put-In($terminalAt, [string] $item, [int] $count, [string] $label) {
    Cmd "item replace entity @s hotbar.0 with $item $count" | Out-Null
    # The server refuses a use while it still awaits a teleport's answer (client trailing after a sprint).
    if (-not (Open-Terminal $terminalAt $label)) { Ctl wait 40 | Out-Null; if (-not (Open-Terminal $terminalAt $label)) { throw "The terminal for $label opens no screen" } }
    Ctl click-slot 0 shift | Out-Null
    Ctl wait 20 | Out-Null
    Ctl close | Out-Null
}

function Terminal-In([int] $x, [int] $z) {
    $read = Ctl blocks ($x - 12) 99 ($z - 12) ($x + 12) 108 ($z + 12) | ConvertFrom-Json
    $found = @($read.blocks | Where-Object { $_[3] -match "^$terminal(\[|$)" })
    if ($found.Count) { , @([int] $found[0][0], [int] $found[0][1], [int] $found[0][2]) } else { $null }
}
# AE2's own view of a block's grid node: "grid/active", or "none".
function Node-Of($at) {
    $text = (Cmd "ae2debug node $($at -join ' ')").chat -join ' '
    if ($text -match 'node grid=(\d+) .*active=(\w+)') { return "$($Matches[1])/$($Matches[2])" }
    if ($text -match 'node: no grid') { return 'none' }
    throw "No node reading: $text"
}
function On-Hub-Grid($at) { $node = Node-Of $at; Note "node at $($at -join ' '): $node, hub $(Node-Of $hub)"; $node -match '/true$' -and $node -eq (Node-Of $hub) }
# The cobblestone the drive's cell holds, from the cell item in the drive's data.
function In-Cell {
    $data = (Cmd "data get block $($drive -join ' ')").chat -join ' '
    if (-not $data.Contains('ae2:item_storage_cell_1k')) { throw "No cell in the drive: $data" }
    if ($data.Contains('minecraft:cobblestone|0|0|') -and $data -match '\[L; (\d+)L\]') { [int] $Matches[1] } else { 0 }
}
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
function Cobble-On-Player {
    $data = (Cmd 'data get entity @s Inventory').chat -join ' '
    if ($data -notmatch 'Inventory|has the following entity data') { throw "No inventory reading: $data" }
    # An entry reads {count: 7, Slot: 0b, id: "..."}: add up the counts of the entries that hold cobblestone.
    $sum = 0
    foreach ($entry in [regex]::Matches($data, '\{[^{}]*id: "minecraft:cobblestone"[^{}]*\}')) {
        if ($entry.Value -notmatch 'count: (\d+)') { throw "No count in $($entry.Value)" }
        $sum += [int] $Matches[1]
    }
    $sum
}
# Right-clicks a terminal with an empty hand and returns whether a screen opened.
function Open-Terminal($at, [string] $label) {
    Ctl close | Out-Null
    Ctl select 9 | Out-Null
    # The builder chooses the terminal's spot, so use whichever side can be seen: face, x, z, yaw.
    $sides = @(@('north', 0.5, -0.5, 0), @('south', 0.5, 1.5, 180), @('west', -0.5, 0.5, -90), @('east', 1.5, 0.5, 90))
    $used = $false
    $why = ''
    foreach ($side in $sides) {
        # Moves the server and the client: after a sprint the client can trail a command teleport.
        Go ($at[0] + $side[1]) $at[1] ($at[2] + $side[2]) $side[3] 30
        try { Ctl interact $at[0] $at[1] $at[2] $side[0] | Out-Null; $used = $true; break } catch { $why = "$_" }
    }
    if (-not $used) { throw "No side of the terminal at $($at -join ' ') can be used: $why" }
    Ctl wait 20 | Out-Null
    Evidence-Shot $label
    $screen = (Ctl screen | ConvertFrom-Json).screen
    Note "$label screen: $screen"
    $screen -ne 'playing'
}
# The first cell of AE2's terminal grid at GUI 640x360: three rows, the panel's corner at 222,96.
function Grid-Click { Ctl click-at 238 122 | Out-Null; Ctl wait 10 | Out-Null }
function Carried { (Ctl screen | ConvertFrom-Json).carried }
# Only AE2's terminal hands out the stored stack: take the seven, see them, put them back.
function Shows-Seven($at, [string] $label) {
    if (-not (Open-Terminal $at $label)) { return $false }
    Grid-Click
    $taken = Carried
    Note "$label took $($taken.count) $($taken.item)"
    Grid-Click
    $back = $null -eq (Carried)
    Ctl close | Out-Null
    $taken.item -eq 'minecraft:cobblestone' -and $taken.count -eq 7 -and $back
}
function Run-Cable($from, $to) {
    Cmd "setblock $($from[0]) $($from[1] - 1) $($from[2]) $cable" | Out-Null
    Try-Cmd "fill $($from[0]) $($from[1] - 2) $($from[2]) $($to[0]) $($from[1] - 2) $($from[2]) $cable"
    Try-Cmd "fill $($to[0]) $($from[1] - 2) $($from[2]) $($to[0]) $($from[1] - 2) $($to[2]) $cable"
}
# Four huts, a stockpile chest with three terminals and a builder, until every hut has its terminal. `stock` adds more.
function Build-Huts([scriptblock] $stock = {}) {
    $huts = [ordered]@{ networkhub1 = @(0, 0); build1 = @(-24, 0); cook1 = @(24, 0); lumber1 = @(0, 24) }
    foreach ($hut in $huts.GetEnumerator()) {
        Say "foundry build medievaloak.$($hut.Key) $($hut.Value[0]) 100 $($hut.Value[1]) 0" | Out-Null
        Say 'foundry debug complete' | Out-Null
    }
    Cmd 'setblock 8 100 -8 minecraft:chest' | Out-Null
    Say 'foundry zone stockpile 7 100 -9 9 100 -7' | Out-Null
    Cmd "item replace block 8 100 -8 container.0 with $terminal 3" | Out-Null
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $name = $Matches[1]
    & $stock
    Say "foundry hire $name build" | Out-Null
    Say "foundry needs $name 100 100" | Out-Null

    # Step 4: the builder sets one terminal in each of the other huts. The road parts sprint: cabling takes long.
    if ($part) { Try-Cmd 'tick sprint 4000' }
    while (@($huts.Values | Where-Object { Terminal-In $_[0] $_[1] }).Count -lt 4 -and (Get-Date) -lt $deadline.AddSeconds(-150)) { Ctl wait 40 | Out-Null }
    if ($part) { Try-Cmd 'tick sprint stop'; Catch-Up }
    $at = @{}
    foreach ($hut in $huts.GetEnumerator()) { $at[$hut.Key] = Terminal-In $hut.Value[0] $hut.Value[1] }
    foreach ($other in $at.Keys) { Note "$other terminal at $($at[$other] -join ' ')" }
    if (@($huts.Keys | Where-Object { -not $at[$_] }).Count) { throw 'Not every hut has a terminal' }
    if (@($huts.Keys | ForEach-Object { $at[$_] -join ',' } | Sort-Object -Unique).Count -ne 4) { throw 'Two huts share a terminal' }
    [pscustomobject] @{ at = $at; name = $name }
}
function Channel-Mode([string] $mode) {
    Say "ae2 channelmode $mode" | Out-Null
    (Say 'ae2 channelmode') -match "Current channel mode: $mode"
}
# The network guide page, sent by the player in the given language: every line of the lang file must be in chat.
function Guide-In([string] $lang) {
    $keys = Get-Content -LiteralPath (Join-Path $PSScriptRoot "../../assets/foundry_settlements/lang/$lang.json") -Raw -Encoding UTF8 | ConvertFrom-Json
    $expected = @(0..9 | ForEach-Object { $keys."guide.foundry_settlements.network.$_" })
    Ctl options-set lang $lang | Out-Null
    Ctl wait 100 | Out-Null
    $mark = Mark-Chat
    Ctl chat '/foundry guide network' | Out-Null
    Ctl wait 40 | Out-Null
    Evidence-Shot "100-guide-$lang"
    $lines = @(Chat-Since $mark)
    $missing = @($expected | Where-Object { $line = $_; -not $line -or -not @($lines | Where-Object { $_.Contains($line) }).Count })
    Note "guide ${lang}: $($missing.Count) of $($expected.Count) lines missing"
    $missing.Count -eq 0
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
# The floor comes first: a player sent into empty air falls and founds the colony far below.
Cmd 'fill -40 99 -16 40 99 40 minecraft:stone' | Out-Null
Cmd 'tp @s 0 100 -12' | Out-Null
Ctl wait 40 | Out-Null
Say 'foundry found NetTest' | Out-Null
Say 'foundry grant networked_colony' | Out-Null

$part = "$env:FOUNDRY_PART"
if ($part -notin '', 'roads', 'work', 'order', 'older', 'upgrade', 'cells', 'supply') { throw "FOUNDRY_PART is 'roads', 'work', 'order', 'older', 'upgrade', 'cells' or 'supply', not '$part'" }

if ($part) {
    if ($want -ne 'on') { throw 'These parts need AE2' }
    . (Join-Path $PSScriptRoot $(if ($part -eq 'cells') { 'net-cells-233.ps1' } elseif ($part -eq 'supply') { 'net-supply-233.ps1' } elseif ($part -in 'order', 'older', 'upgrade') { 'net-order-488.ps1' } else { 'network-roads-233.ps1' }))
} elseif ($want -eq 'off') {
    # Step 9: without AE2 the hub is refused and a placed terminal only says why.
    Expect '9 the hub needs AE2', '9 a terminal only says it needs AE2'
    try {
        $reply = Ctl command 'foundry build medievaloak.networkhub1 0 100 0 0' | ConvertFrom-Json
        Note "hub: $($reply.chat -join ' ')"
        $checks['9 the hub needs AE2'] = $reply.success -eq $false -and ($reply.chat -join ' ') -match 'AE2'
        Cmd "setblock 0 100 -8 $terminal" | Out-Null
        $mark = Mark-Chat
        $opened = Open-Terminal @(0, 100, -8) '90-no-ae2'
        $checks['9 a terminal only says it needs AE2'] = -not $opened -and @(Chat-Since $mark | Where-Object { $_ -match 'needs AE2' }).Count -gt 0
    } catch { Note "group 9 stopped: $_" }
} else {
    Expect '4 a terminal in each of three huts besides the hub', '5 a storage cell in the drive', '6 seven cobblestone go into the network', '6 the three terminals are on the hub grid'
    $others = 'build1', 'cook1', 'lumber1'
    foreach ($other in $others) { Expect "6 $other shows the stored seven", "8 $other works with channels on" }
    Expect '7 the cut terminal is off the grid and says offline', '7 the other terminals still show the seven', '7 it works again', '8 channels are on', '8 channels are off again', '6 the seven are taken out at lumber1', '6 they are taken out only once', '10 the guide in en_us', '10 the guide in de_de'
    try {
        $checks['10 the guide in en_us'] = Guide-In 'en_us'
        $checks['10 the guide in de_de'] = Guide-In 'de_de'
    } catch { Note "group 10 stopped: $_" }
    Try-Cmd 'ae2 channelmode infinite'
    Ctl options-set lang en_us | Out-Null
    Ctl wait 100 | Out-Null
    try {
        $site = Build-Huts
        $checks['4 a terminal in each of three huts besides the hub'] = $true
        $at = $site.at
        $hub = $at['networkhub1']

        # Steps 5 and 6: cable, power, a storage cell, and one stack seen from every hut.
        foreach ($other in $others) { Run-Cable $at[$other] $hub }
        Cmd "setblock $($hub[0]) $($hub[1] - 1) $($hub[2]) $cable" | Out-Null
        Cmd "setblock $($hub[0] - 1) $($hub[1] - 1) $($hub[2]) ae2:creative_energy_cell" | Out-Null
        $drive = @((Ctl blocks -12 99 -12 12 108 12 | ConvertFrom-Json).blocks | Where-Object { $_[3] -match '^ae2:drive(\[|$)' })[0]
        if (-not $drive) { throw 'No drive in the hub' }
        $drive = @([int] $drive[0], [int] $drive[1], [int] $drive[2])
        Cmd "item replace block $($drive -join ' ') container.0 with ae2:item_storage_cell_1k" | Out-Null
        Ctl wait 100 | Out-Null
        $checks['5 a storage cell in the drive'] = (In-Cell) -eq 0
        Cmd 'item replace entity @s hotbar.0 with minecraft:cobblestone 7' | Out-Null
        if (-not (Open-Terminal $at['build1'] '60-build1')) { throw 'The build1 terminal opens no screen' }
        Ctl click-slot 0 shift | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '61-build1-after-insert'
        Ctl close | Out-Null
        $checks['6 seven cobblestone go into the network'] = (In-Cell) -eq 7 -and (Cobble-On-Player) -eq 0 -and (Passes 'execute unless entity @e[type=minecraft:item]')
        $checks['6 the three terminals are on the hub grid'] = @($others | Where-Object { -not (On-Hub-Grid $at[$_]) }).Count -eq 0
        foreach ($other in $others) { $checks["6 $other shows the stored seven"] = Shows-Seven $at[$other] "62-$other" }
    } catch { Note "group 4-6 stopped: $_" }

    # Step 7: a broken run takes one hut off, and only that one.
    try {
        $cut = @($at['cook1'][0], ($at['cook1'][1] - 1), $at['cook1'][2])
        Cmd "setblock $($cut -join ' ') minecraft:dirt" | Out-Null
        Ctl wait 60 | Out-Null
        $off = -not (On-Hub-Grid $at['cook1'])
        $mark = Mark-Chat
        $opened = Open-Terminal $at['cook1'] '70-cook1-cut'
        $checks['7 the cut terminal is off the grid and says offline'] = $off -and -not $opened -and @(Chat-Since $mark | Where-Object { $_ -match 'colony network is offline' }).Count -gt 0
        $checks['7 the other terminals still show the seven'] = (Shows-Seven $at['build1'] '71-build1') -and (Shows-Seven $at['lumber1'] '71-lumber1')
        Cmd "setblock $($cut -join ' ') $cable" | Out-Null
        Ctl wait 60 | Out-Null
        $checks['7 it works again'] = (On-Hub-Grid $at['cook1']) -and (Shows-Seven $at['cook1'] '72-cook1-again')
    } catch { Note "group 7 stopped: $_" }

    # Step 8: channels on changes nothing for the terminals.
    try {
        $checks['8 channels are on'] = Channel-Mode 'default'
        Ctl wait 100 | Out-Null
        foreach ($other in $others) { $checks["8 $other works with channels on"] = $checks['8 channels are on'] -and (On-Hub-Grid $at[$other]) -and (Shows-Seven $at[$other] "80-$other") }
        $checks['8 channels are off again'] = Channel-Mode 'infinite'
        Ctl wait 60 | Out-Null
    } catch { Note "group 8 stopped: $_" }

    # The stack comes out once: taken at lumber1, then build1 has nothing to hand out.
    try {
        if (-not (Open-Terminal $at['lumber1'] '90-lumber1-take')) { throw 'The lumber1 terminal opens no screen' }
        Grid-Click
        Ctl close | Out-Null
        Ctl wait 20 | Out-Null
        $checks['6 the seven are taken out at lumber1'] = (Cobble-On-Player) -eq 7 -and (In-Cell) -eq 0
        $opened = Open-Terminal $at['build1'] '91-build1-empty'
        Grid-Click
        $checks['6 they are taken out only once'] = $checks['6 the seven are taken out at lumber1'] -and $opened -and $null -eq (Carried) -and (Cobble-On-Player) -eq 7
        Ctl close | Out-Null
    } catch { Note "group take stopped: $_" }
    Note 'Judge by eye: the AE2 terminal with seven cobblestone in 62-*; the guide in 100-guide-en_us and 100-guide-de_de.'
}

foreach ($k in $checks.Keys) { Note ("NETWORK490 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
