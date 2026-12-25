# Mine building and quarry (#686, #687, #688), dot-sourced by the maintainer's game driver in -Mode scenario: a
# cobblestone shortage raises the request, the offered mine is placed from its window, works two levels, and a
# small quarry is dug out by two miners around water, then closed. No sound is checked.
# Both do not fit one run: set MINE687688_PART to 1 (the mine, #686 and #687) or 2 (the quarry, #688, fresh world).

$evidence = Join-Path $PSScriptRoot '../evidence/mine-687-688'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$part = if ($env:MINE687688_PART) { $env:MINE687688_PART } else { '1' }
foreach ($name in '686 the shortage readied the request', '686 the choice window opened', '686 the offered mine was placed from the window',
    '686 the finished mine has a miner', '687 level one tunnels are lit', '687 the upgrade finished', '687 level two is lit six blocks below level one',
    '687 level two started before level one was finished', '687 the same ladder column reaches level two', '687 level two coal reached a chest',
    '688 two miners at the quarry', '688 both miners dug in the pit', '688 gates stand shut', '688 the miners dug around the water and reported it',
    '688 the quarry finished once the water was gone', '688 close fenced the pit and freed both miners', '688 both miners are out of the pit') {
    if ($name.StartsWith('688') -eq ($part -eq '2')) { $checks[$name] = $false }
}
$wall = [Diagnostics.Stopwatch]::StartNew()

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Blocks-Of($from, $to, [string] $id) {
    $read = Ctl blocks $from[0] $from[1] $from[2] $to[0] $to[1] $to[2] | ConvertFrom-Json
    # Always wrap a call in @(): one match streams out as a single block.
    @($read.blocks | Where-Object { $_[3] -match "^minecraft:$id(\[|$)" })
}
function Block-State([int] $x, [int] $y, [int] $z) {
    $state = "$((Block $x $y $z).state)"
    if (-not $state) { throw "No block read at $x $y $z" }
    $state
}
# After a long tick sprint this engine's client stops showing block changes until it rejoins.
function Rejoin {
    # A window redraw still on its way can reopen the screen just closed.
    foreach ($try in 1..3) { try { Close-Screen; Ctl pause | Out-Null; break } catch { if ($try -eq 3) { throw }; Ctl wait 20 | Out-Null } }
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 120 | Out-Null
    Ctl open $world | Out-Null
    Ctl wait-for screen playing --timeout 120 | Out-Null
    Ctl wait-ready | Out-Null
    Ctl wait 40 | Out-Null
}
function Game-Tick { [long] (Cmd 'time query gametime').result }
# Runs the game fast in rounds until `done` holds or `minutes` of wall clock have passed since the script started.
# `done` may read the world (checked after a rejoin); `watch` runs during the sprint and reads only chat and entities.
# `-Server`: `done` asks only the server and chat, so no rejoin breaks a colonist's walk through a gate.
function Sprint-Until([scriptblock] $done, [double] $minutes, [scriptblock] $watch = {}, [int] $round = 4000, [switch] $Server) {
    $held = [bool] (& $done)
    while (-not $held -and $wall.Elapsed.TotalMinutes -lt $minutes) {
        $end = (Game-Tick) + $round
        Try-Cmd "tick sprint $round"
        while ((Game-Tick) -lt $end -and $wall.Elapsed.TotalMinutes -lt $minutes) { Ctl wait 100 | Out-Null; & $watch }
        Try-Cmd 'tick sprint stop'
        & $watch
        if (-not $Server) { Rejoin }
        $held = [bool] (& $done)
    }
    $held
}
function Is-Block([string] $pos, [string] $state) {
    try { ((Cmd "execute if block $pos $state").chat -join ' ') -match 'Test passed' } catch { $false }
}
function Said([string] $pattern) { ((Ctl messages 100) -join ' ') -match $pattern }
function Order-Ids { @([regex]::Matches(((Cmd 'foundry orders').chat -join ' | '), '#(\d+) ') | ForEach-Object { [int] $_.Groups[1].Value }) }
function Workplaces {
    foreach ($line in (Cmd 'foundry workplaces').chat) {
        if ($line -match '#(\d+) .*?tier (\d+) \((\d+)/(\d+) workers: ([^)]*)\)') {
            [pscustomobject] @{ id = [int] $Matches[1]; tier = [int] $Matches[2]; staff = [int] $Matches[3]; names = @($Matches[5] -split ', ' | Where-Object { $_ }) }
        }
    }
}
function Hire-Free {
    $busy = @(Workplaces | ForEach-Object { $_.names })
    $free = @($names | Where-Object { $busy -notcontains $_ })
    if (-not $free.Count) { throw 'No free colonist to hire' }
    Say "foundry hire $($free[0]) mine" | Out-Null
}
# Opens the hut home page of the workplace at `index` of `foundry workplaces` from the zones window.
function Open-HutHome([int] $index) {
    Say 'foundry menu zones' | Out-Null
    Ctl wait 10 | Out-Null
    Say "foundry debug press Hut $index" | Out-Null
    Ctl wait 10 | Out-Null
}
# The open window's text that speaks of the quarry's depth and progress.
function Window-Lines { ((Ctl ui) -join ' ') -split '"' | Where-Object { $_ -match '(?i)layer|deep|dug|left|y -?\d' } | Select-Object -Unique }
# The quarry's own rows are below the first page of the hut window.
function Window-Shot([string] $label) { Ctl scroll-at 320 200 -6 | Out-Null; Ctl wait 10 | Out-Null; Evidence-Shot $label }
# Inside the tunnel by `torch`, looking back to the ladder; then up to the overview again.
function Tunnel-Shot($torch, [string] $label) {
    $yaw = [math]::Round([math]::Atan2(-($lx - $torch[0]), ($lz - $torch[2])) * 180 / [math]::PI)
    Go ($torch[0] + 0.5) ($torch[1] - 1) ($torch[2] + 0.5) $yaw 10
    Ctl wait 40 | Out-Null
    Evidence-Shot $label
    Go 12.5 116 6 180 70
}
function Close-Screen { if (((Ctl screen) -join ' ') -notmatch '\bplaying\b') { Ctl close | Out-Null; Ctl wait 10 | Out-Null } }
function Mine-Chests { Blocks-Of @(6, 99, -12) @(18, 103, 0) 'chest' | ForEach-Object { , @($_[0], $_[1], $_[2]) } }
function Chest-Coal($chests) {
    foreach ($c in $chests) { if (((Cmd "data get block $($c[0]) $($c[1]) $($c[2]) Items").chat -join ' ') -match 'minecraft:coal"') { return $true } }
    $false
}
function Position([string] $n) {
    try { $text = (Cmd "data get entity @e[type=foundry_settlements:colonist,name=$n,limit=1] Pos").chat -join ' ' } catch { Note "pos ${n}: $_"; return $null }
    if ($text -notmatch '\[(-?[\d.]+)d, (-?[\d.]+)d, (-?[\d.]+)d\]') { return $null }
    , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
}
# The wear of the pickaxe or shovel in hand, `$null` without one.
function Tool-Wear([string] $n) {
    try { $text = (Cmd "data get entity @e[type=foundry_settlements:colonist,name=$n,limit=1] equipment.mainhand").chat -join ' ' } catch { return $null }  # `data get` fails on empty hands
    if ($text -notmatch 'minecraft:(\w+_(?:pickaxe|shovel))"') { return $null }
    $tool = $Matches[1]
    @{ tool = $tool; wear = $(if ($text -match 'minecraft:damage"?\s*:\s*(\d+)') { [int] $Matches[1] } else { 0 }) }
}
# The medievaloak quarry at -16 100 -10 digs x -24..-9, z -28..-13 from y 99 (the builder's layer); its gates stand at z -12.
function In-Pit($p) { $p -and $p[0] -ge -24 -and $p[0] -lt -8 -and $p[2] -ge -28 -and $p[2] -lt -12 -and $p[1] -lt 100.5 }
$gaps = -20, -18, -17, -16, -15, -13
function Gap-Blocks([string] $id) { @($gaps | Where-Object { (Block-State $_ 100 -12) -match "^minecraft:$id(\[|$)" }) }

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
# One fill takes at most 32768 blocks.
foreach ($band in @(70, 78), @(79, 87), @(88, 96), @(97, 98)) { Cmd "fill -30 $($band[0]) -30 30 $($band[1]) 24 minecraft:stone" | Out-Null }
Cmd 'fill -30 99 -30 30 99 24 minecraft:grass_block' | Out-Null
foreach ($y in 100, 104) { Try-Cmd "fill -30 $y -30 30 $($y + 3) 24 minecraft:air" }
Try-Cmd 'kill @e[type=minecraft:item]'
# After the floor: a player sent into empty air falls and founds the colony far below.
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null

# No cobblestone in stock: the shortage is what raises the mine request.
$stockChests = @(@(-2, 100, 16), @(0, 100, 16))
$stores = @(
    @(-2, @('ladder 64', 'ladder 64', 'ladder 64', 'torch 64', 'torch 64', 'oak_planks 64', 'oak_planks 64', 'oak_planks 64', 'oak_planks 64', 'oak_planks 64', 'oak_planks 64', 'oak_planks 64', 'oak_log 64')),
    @(0, @('iron_pickaxe', 'iron_pickaxe', 'iron_pickaxe', 'iron_pickaxe', 'iron_pickaxe', 'iron_pickaxe', 'iron_shovel', 'iron_shovel', 'iron_shovel', 'iron_shovel', 'bread 64', 'bread 64', 'oak_fence_gate 8', 'oak_fence 16', 'ladder 64', 'torch 64'))
)
foreach ($store in $stores) {
    Cmd "setblock $($store[0]) 100 16 minecraft:chest" | Out-Null
    for ($slot = 0; $slot -lt $store[1].Count; $slot++) { Cmd "item replace block $($store[0]) 100 16 container.$slot with minecraft:$($store[1][$slot])" | Out-Null }
}

Say 'foundry found MineTest' | Out-Null
Say 'foundry learn outpost' | Out-Null
$names = @()
foreach ($i in 1..4) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "Recruit $i failed: $joined" }
    $names += $Matches[1]
}
Say 'foundry zone stockpile -2 100 16 0 100 16' | Out-Null
foreach ($n in $names) { Say "foundry needs $n 100 100" | Out-Null }

if ($part -eq '1') {
# Only a mine built from the offered order counts for #686, never the fallback below.
$offered = $false
# #686: the shortage raises the request; the offered mine is picked and placed from the window.
try {
    $before = Say 'foundry request list'
    $built = Say 'foundry build farm_hut_2 -20 100 8 0'
    if ($built -notmatch 'Order #(\d+)') { throw "No shortage order: $built" }
    $shortage = [int] $Matches[1]
    $ready = Wait-Until { (Say 'foundry request list') -match 'foundry_settlements:mine\W+(ready|open)' } 1200 100
    $checks['686 the shortage readied the request'] = $ready -and $before -match 'foundry_settlements:mine\W+waiting'
    if ((Say 'foundry request list') -notmatch 'foundry_settlements:mine\W+open') { Say 'foundry request fire foundry_settlements:mine' | Out-Null }
    Say "foundry order $shortage cancel" | Out-Null
    Say 'foundry debug answer foundry_settlements:mine spot' | Out-Null
    Ctl wait 20 | Out-Null
    $checks['686 the choice window opened'] = ((Ctl screen) -join ' ') -match '\bcontainer\b'
    Evidence-Shot '10-site-choice'
    $ordersBefore = @(Order-Ids)
    Say 'foundry debug pick hut__mine' | Out-Null
    Ctl wait 10 | Out-Null
    Close-Screen
    Go 12.5 100 -2.5 180 40
    Ctl look-at block 12 99 -6 up | Out-Null
    Ctl wait 20 | Out-Null
    Ctl mouse left click | Out-Null
    Ctl wait 20 | Out-Null
    $new = @(Order-Ids | Where-Object { $ordersBefore -notcontains $_ })
    $checks['686 the offered mine was placed from the window'] = $new.Count -eq 1
    Ctl mouse right click | Out-Null
    if ($new.Count -ne 1) { throw "Placement added orders: $($new -join ' ')" }
    $before = @(Workplaces | ForEach-Object { $_.id })
    Say "foundry debug complete $($new[0])" | Out-Null
    Ctl wait 40 | Out-Null
    $offered = @(Workplaces | Where-Object { $before -notcontains $_.id }).Count -eq 1
} catch {
    Note "MINE687688 686 group FAIL: $_"
    try { Say 'foundry build mine_hut_1 12 100 -6 0' | Out-Null; Say 'foundry debug complete' | Out-Null } catch { Note "fallback mine: $_" }
}

# #687: level one, then the upgrade and level two chosen in the hut window.
$mine = $null
try {
    Ctl wait 40 | Out-Null
    $mine = @(Workplaces)[0]
    if (-not $mine) { throw 'No mine workplace' }
    if ($mine.staff -eq 0) { Hire-Free; $mine = @(Workplaces)[0]; Note 'the finished mine hired nobody' }
    else { $checks['686 the finished mine has a miner'] = $offered }
    Cmd 'gamemode spectator' | Out-Null
    Go 12.5 116 6 180 70
    $box = @(-2, 80, -24), @(26, 98, 0)
    $lamps = { @(Blocks-Of $box[0] $box[1] 'wall_torch') + @(Blocks-Of $box[0] $box[1] 'torch') }
    # The building's own torches reach down into the box: only torches that were not there count.
    $own = @(& $lamps | ForEach-Object { "$($_[0]) $($_[1]) $($_[2])" })
    $torches = { @(& $lamps | Where-Object { $own -notcontains "$($_[0]) $($_[1]) $($_[2])" }) }
    $checks['687 level one tunnels are lit'] = Sprint-Until { @(& $torches).Count -ge 1 } 3
    if (-not $checks['687 level one tunnels are lit']) { throw 'No torch on level one' }
    $y1 = [int] ((& $torches | ForEach-Object { $_[1] }) | Measure-Object -Minimum).Minimum
    $ladder = @(Blocks-Of @(-2, $y1, -24) @(26, $y1, 0) 'ladder')
    if (-not $ladder.Count) { throw "No ladder at level one height $y1" }
    $lx = [int] $ladder[0][0]; $lz = [int] $ladder[0][2]
    if ((Block-State $lx $y1 $lz) -notmatch 'facing=(north|south|west|east)') { throw "No facing on the ladder at $lx $y1 $lz" }
    $fx, $fz = @{ north = 0, -1; south = 0, 1; west = -1, 0; east = 1, 0 }[$Matches[1]]
    Note "level one: y $y1, ladder at $lx $lz facing $fx $fz"
    Evidence-Shot '20-level-1'
    Tunnel-Shot (@(& $torches | Where-Object { $_[1] -le $y1 + 2 })[-1]) '22-inside-level-1'
    if (Chest-Coal ($stockChests + @(Mine-Chests))) { throw 'Coal in a chest before level two exists' }
    Cmd "fill -2 $($y1 - 5) -23 26 $($y1 - 5) 0 minecraft:coal_ore" | Out-Null

    $upgrade = Say "foundry upgrade $($mine.id)"
    if ($upgrade -notmatch 'Order #(\d+)') { throw "No upgrade order: $upgrade" }
    Say "foundry debug complete $($Matches[1])" | Out-Null
    Ctl wait 40 | Out-Null
    $checks['687 the upgrade finished'] = @(Workplaces | Where-Object { $_.id -eq $mine.id -and $_.tier -eq 2 }).Count -eq 1
    Hire-Free
    Open-HutHome 0
    Window-Shot '25-levels-window'
    Say 'foundry debug press Custom 2' | Out-Null
    Ctl wait 10 | Out-Null
    Close-Screen
    $y2 = $y1 - 6
    $checks['687 level two is lit six blocks below level one'] = Sprint-Until { @(& $torches | Where-Object { $_[1] -eq $y2 }).Count -ge 1 } 4.5
    if ($checks['687 level two is lit six blocks below level one']) {
        $rungs = @(Blocks-Of @(-2, $y2, -24) @(26, $y2, 0) 'ladder')
        $missing = @($y2..$y1 | Where-Object { (Block-State $lx $_ $lz) -notmatch '^minecraft:ladder' })
        $checks['687 the same ladder column reaches level two'] = $rungs.Count -eq 1 -and $rungs[0][0] -eq $lx -and $rungs[0][2] -eq $lz -and -not $missing.Count
        # The far ends of level one's three tunnels: ahead of the ladder and to both sides.
        $ends = @((Block-State ($lx + 12 * $fx) $y1 ($lz + 12 * $fz)), (Block-State ($lx + 12 * $fz) $y1 ($lz - 12 * $fx)), (Block-State ($lx - 12 * $fz) $y1 ($lz + 12 * $fx)))
        $checks['687 level two started before level one was finished'] = @($ends | Where-Object { $_ -notmatch ':(cave_)?air\b' }).Count -ge 1
    }
    Evidence-Shot '30-level-2'
    $low = @(& $torches | Where-Object { $_[1] -eq $y2 })
    if ($low.Count) { Tunnel-Shot $low[-1] '32-inside-level-2' }
    $checks['687 level two coal reached a chest'] = Sprint-Until { Chest-Coal ($stockChests + @(Mine-Chests)) } 5.5
} catch { Note "MINE687688 687 group FAIL: $_" }

}

if ($part -eq '2') {
# #688: the small quarry. A hire takes the first mine-work hut with room, so the mine is full first.
try {
    foreach ($n in $names) { Say "foundry needs $n 100 100" | Out-Null }
    $built = Say 'foundry build medievaloak.quarry1 -16 100 -10 0'
    if ($built -notmatch 'Order #(\d+)') { throw "No quarry order: $built" }
    Say "foundry debug complete $($Matches[1])" | Out-Null
    Ctl wait 40 | Out-Null
    # The upgraded mine has room again: two more colonists, so two are left over for the quarry. Recruited
    # after the paste, which would otherwise build around a newcomer.
    foreach ($i in 1..2) {
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "Recruit for the quarry failed: $joined" }
        $names += $Matches[1]
        Say "foundry needs $($Matches[1]) 100 100" | Out-Null
    }
    foreach ($try in 1..6) { if (@(Workplaces)[-1].staff -lt 2) { Hire-Free } }
    $quarry = @(Workplaces)[-1]
    $checks['688 two miners at the quarry'] = $quarry.staff -eq 2
    $index = @(Workplaces).Count - 1
    Open-HutHome $index
    Window-Shot '35-quarry-window'
    # Custom 1 is "Less deep" while the quarry is worked: five steps of 4 leave 4 of its 24 layers. The builder dug the first.
    foreach ($press in 1..5) { Say 'foundry debug press Custom 1' | Out-Null; Ctl wait 5 | Out-Null }
    Note "window after the presses: $(Window-Lines)"
    Window-Shot '36-quarry-set'
    Close-Screen
    Cmd 'setblock -16 98 -20 minecraft:water' | Out-Null
    Go -16.5 116 -2 180 55
    $miners = @($quarry.names)
    # A miner has dug when the same tool wears further between two looks, the later one in the pit.
    $inPit = @{}; $worn = @{}; $last = @{}
    $seen = {
        foreach ($n in $miners) {
            $down = In-Pit (Position $n)
            if ($down) { $inPit[$n] = $true }
            $now = Tool-Wear $n
            if (-not $now) { continue }
            $was = $last[$n]
            if ($down -and $was -and $was.tool -eq $now.tool -and $now.wear -gt $was.wear) { $worn[$n] = $true }
            $last[$n] = $now
        }
    }
    $said = @{}
    $watch = {
        & $seen
        if (Said 'stopped at water') { $said.water = $true }
        if (Said 'quarry is dug out') { $said.out = $true }
    }
    # Cells across the second layer, away from the water: all air once the miners have been round it.
    $far = '-23 98 -27', '-10 98 -27', '-23 98 -14', '-10 98 -14', '-16 98 -27', '-23 98 -20', '-10 98 -20', '-16 98 -17', '-16 98 -23', '-13 98 -20', '-19 98 -20'
    $left = { @($far | Where-Object { -not (Is-Block $_ 'minecraft:air') }) }
    $held = Sprint-Until { $said.water -and -not (& $left).Count } 7.3 $watch -Server
    $beside = @('-15 98 -20', '-17 98 -20', '-16 98 -19', '-16 98 -21' | Where-Object { Is-Block $_ 'minecraft:stone' })
    Note "water phase: reported $([bool] $said.water), far cells left: $((& $left) -join ', '), stone beside the water: $($beside.Count) of 4"
    $checks['688 the miners dug around the water and reported it'] = $held -and (Is-Block '-16 98 -20' 'minecraft:water') -and $beside.Count -eq 4 -and -not $said.out
    $checks['688 both miners dug in the pit'] = $miners.Count -eq 2 -and @($miners | Where-Object { $inPit[$_] -and $worn[$_] }).Count -eq 2
    Note "in pit: $($inPit.Keys -join ' '); worn tool: $($worn.Keys -join ' ')"
    Ctl wait 200 | Out-Null
    $shut = @($gaps | Where-Object { Is-Block "$_ 100 -12" 'minecraft:oak_fence_gate[open=false]' })
    Note "shut gates: $($shut -join ' ') of $($gaps -join ' ')"
    $checks['688 gates stand shut'] = $shut.Count -eq $gaps.Count
    # Which stay open, and whether a miner is near: one passing shuts it again, a forgotten one stays.
    foreach ($s in 1..6) {
        $open = @($gaps | Where-Object { Is-Block "$_ 100 -12" 'minecraft:oak_fence_gate[open=true]' })
        $where = @($miners | ForEach-Object { $p = Position $_; if ($p) { '{0} {1:n1},{2:n1},{3:n1}' -f $_, $p[0], $p[1], $p[2] } })
        Note "gates open at +$($s * 100 - 100): $($open -join ' '); $($where -join '; ')"
        Ctl wait 100 | Out-Null
    }
    Rejoin
    # Spectator: a creative player sent into the air falls, and the shot shows only grass.
    Cmd 'gamemode spectator' | Out-Null
    Go -16.5 116 -2 180 55
    Ctl wait 40 | Out-Null
    Evidence-Shot '40-quarry-water'
    Cmd 'setblock -16 98 -20 minecraft:air' | Out-Null
    $checks['688 the quarry finished once the water was gone'] = Sprint-Until { $said.out } 8 $watch -Server
    Rejoin
    $stone = @(96, 97, 98 | ForEach-Object { "y$_ $(@(Blocks-Of @(-24, $_, -28) @(-9, $_, -13) 'stone').Count)" })
    Note "stone left in the pit: $($stone -join ', '); $(($miners | ForEach-Object { $p = Position $_; if ($p) { '{0} {1:n1},{2:n1},{3:n1}' -f $_, $p[0], $p[1], $p[2] } }) -join '; ')"
    if (-not $checks['688 the quarry finished once the water was gone']) {
        Cmd 'gamemode creative' | Out-Null
        Open-HutHome $index
        Window-Shot '44-quarry-not-done'
        Note "window: $(Window-Lines)"
        Close-Screen
        foreach ($y in 99..80) {
            $left = (Ctl blocks -24 $y -28 -9 $y -13 | ConvertFrom-Json).counts.PSObject.Properties | Where-Object { $_.Name -ne 'minecraft:air' }
            if ($left) { Note "pit y$y`: $(($left | ForEach-Object { "$($_.Name) $($_.Value)" }) -join ', ')" }
        }
        throw 'The quarry never finished'
    }
    Cmd 'gamemode creative' | Out-Null
    Open-HutHome $index
    Window-Shot '45-quarry-dug-out'
    # Without "Pause" the row order is: Less deep, Deeper, Close.
    Say 'foundry debug press Custom 2' | Out-Null
    Close-Screen
    Cmd 'gamemode spectator' | Out-Null
    $checks['688 close fenced the pit and freed both miners'] = Sprint-Until {
        @(Gap-Blocks 'oak_fence').Count -eq $gaps.Count -and @(Workplaces)[-1].staff -eq 0
    } 8.4
    $out = @($miners | Where-Object { $p = Position $_; $p -and $p[1] -gt 99.5 -and -not (In-Pit $p) })
    $checks['688 both miners are out of the pit'] = $out.Count -eq 2
    Go -16.5 108 -2 180 50
    Evidence-Shot '50-quarry-closed'
} catch { Note "MINE687688 688 group FAIL: $_" }
}

try {
    Close-Screen
    Say 'foundry guide mine_building' | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot '60-guide'
} catch { Note "guide: $_" }
Note 'Judge by eye: the choice lists Mine and three quarries; level rows in 25-levels-window; the red water line in 40-quarry-water; the guide lines.'

foreach ($check in $checks.GetEnumerator()) { Note "MINE687688 $($check.Key) $(if ($check.Value) { 'PASS' } else { 'FAIL' })" }
$ok = -not ($checks.Values -contains $false)
