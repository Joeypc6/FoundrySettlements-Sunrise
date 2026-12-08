# Pathing proof (#187), dot-sourced by the maintainer's game driver in -Mode scenario.
# Four two-storey huts (stairs + upstairs door, slab steps, ladder, ladder under a trapdoor), one colonist and bed each.

$evidence = Join-Path $PSScriptRoot '../evidence/pathing'
New-Item -ItemType Directory -Force $evidence | Out-Null
$huts = [ordered]@{ stairs = @(-8, -8); slabs = @(2, -8); ladder = @(-8, 2); hatch = @(2, 2) }
$checks = [ordered]@{}
$trace = New-Object System.Collections.Generic.List[string]
$trace.Add('phase,tick,name,x,y,z')

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Set-At([int] $x, [int] $y, [int] $z, [string] $b) { Cmd "setblock $x $y $z minecraft:$b" | Out-Null }
function Fill-Box($a, $b, [string] $block) { Try-Cmd "fill $($a -join ' ') $($b -join ' ') minecraft:$block" }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }

function Build-Hut([string] $kind, [int] $ox, [int] $oz) {
    Fill-Box @($ox, 100, $oz) @(($ox + 6), 107, ($oz + 6)) 'glass'
    Fill-Box @(($ox + 1), 100, ($oz + 1)) @(($ox + 5), 106, ($oz + 5)) 'air'
    Fill-Box @(($ox + 1), 103, ($oz + 1)) @(($ox + 5), 103, ($oz + 5)) 'oak_planks'
    Fill-Box @(($ox + 1), 99, ($oz + 1)) @(($ox + 5), 99, ($oz + 5)) 'oak_planks'
    Set-At ($ox + 3) 99 ($oz + 3) 'glowstone'
    Set-At ($ox + 3) 103 ($oz + 3) 'glowstone'
    Set-At ($ox + 3) 100 ($oz + 6) 'oak_door[facing=north,half=lower]'
    Set-At ($ox + 3) 101 ($oz + 6) 'oak_door[facing=north,half=upper]'
    $x1 = $ox + 1
    if ($kind -eq 'stairs') {
        Fill-Box @($x1, 103, ($oz + 2)) @($x1, 103, ($oz + 4)) 'air'
        foreach ($step in @(@(100, 4), @(101, 3), @(102, 2), @(103, 1))) {
            if ($step[0] -gt 100) { Fill-Box @($x1, 100, ($oz + $step[1])) @($x1, ($step[0] - 1), ($oz + $step[1])) 'oak_planks' }
            Set-At $x1 $step[0] ($oz + $step[1]) 'oak_stairs[facing=north,half=bottom]'
        }
        Fill-Box @(($ox + 2), 104, ($oz + 2)) @(($ox + 2), 104, ($oz + 4)) 'oak_fence'
        Set-At $x1 104 ($oz + 5) 'oak_fence'
        Fill-Box @(($ox + 3), 104, ($oz + 1)) @(($ox + 3), 106, ($oz + 5)) 'oak_planks'
        Set-At ($ox + 3) 104 ($oz + 1) 'oak_door[facing=east,half=lower]'
        Set-At ($ox + 3) 105 ($oz + 1) 'oak_door[facing=east,half=upper]'
    } elseif ($kind -eq 'slabs') {
        Fill-Box @($x1, 103, ($oz + 1)) @($x1, 103, ($oz + 5)) 'air'
        Set-At ($ox + 2) 103 ($oz + 1) 'air'
        $cells = @(@(1, 5), @(1, 4), @(1, 3), @(1, 2), @(1, 1), @(2, 1), @(3, 1))
        for ($n = 1; $n -le 7; $n++) {
            $x = $ox + $cells[$n - 1][0]; $z = $oz + $cells[$n - 1][1]
            $full = [math]::Floor($n / 2)
            if ($full -gt 0) { Fill-Box @($x, 100, $z) @($x, (99 + $full), $z) 'oak_planks' }
            if ($n % 2) { Set-At $x (100 + $full) $z 'oak_slab[type=bottom]' }
        }
        Fill-Box @(($ox + 2), 104, ($oz + 2)) @(($ox + 2), 104, ($oz + 5)) 'oak_fence'
    } else {
        Fill-Box @(($ox + 6), 100, ($oz + 1)) @(($ox + 6), 104, ($oz + 1)) 'oak_planks'
        $top = 103
        if ($kind -eq 'hatch') {
            Set-At ($ox + 5) 103 ($oz + 1) 'oak_trapdoor[facing=west,half=top,open=false]'
            $top = 102
        } else {
            Set-At ($ox + 5) 103 ($oz + 1) 'air'
        }
        foreach ($y in 100..$top) { Set-At ($ox + 5) $y ($oz + 1) 'ladder[facing=west]' }
    }
    Set-At ($ox + 5) 104 ($oz + 4) 'red_bed[facing=north,part=foot]'
    Set-At ($ox + 5) 104 ($oz + 3) 'red_bed[facing=north,part=head]'
    Set-At ($ox + 5) 100 ($oz + 5) 'chest'
    Cmd "item replace block $($ox + 5) 100 $($oz + 5) container.0 with minecraft:bread 32" | Out-Null
}

function Pos-Of([string] $n) {
    $text = (Cmd "data get entity @e[type=foundry_settlements:colonist,name=$n,limit=1] Pos").chat -join ' '
    if ($text -notmatch '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') { throw "No position for ${n}: $text" }
    , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
}
function Game-Tick { if (((Cmd 'time query gametime').chat -join ' ') -match '(\d+)') { [long] $Matches[1] } else { 0 } }

# Samples the crew until `done` accepts every one or the ticks run out; reports arrival, stalls and jumps.
function Watch-Crew([string] $phase, [string[]] $names, [scriptblock] $done, [int] $limit) {
    $start = Game-Tick
    $state = @{}
    foreach ($n in $names) { $state[$n] = @{ at = $null; moved = $start; arrived = $null; stall = 0; jumps = 0; low = 999.0; high = -999.0 } }
    $tick = $start
    while ($tick - $start -lt $limit -and @($names | Where-Object { $null -eq $state[$_].arrived }).Count) {
        Ctl wait 5 | Out-Null
        $tick = Game-Tick
        foreach ($n in $names) {
            $p = Pos-Of $n
            $s = $state[$n]
            $trace.Add(('{0},{1},{2},{3:F2},{4:F2},{5:F2}' -f $phase, ($tick - $start), $n, $p[0], $p[1], $p[2]))
            $s.low = [math]::Min($s.low, $p[1]); $s.high = [math]::Max($s.high, $p[1])
            if ($s.at) {
                $flat = [math]::Sqrt([math]::Pow($p[0] - $s.at[0], 2) + [math]::Pow($p[2] - $s.at[2], 2))
                if ($flat -gt 3.0 -or [math]::Abs($p[1] - $s.at[1]) -gt 2.5) { $s.jumps++; Note "$phase $n jumped $($s.at -join ' ') -> $($p -join ' ')" }
            }
            if (-not $s.at -or [math]::Abs($p[0] - $s.at[0]) + [math]::Abs($p[1] - $s.at[1]) + [math]::Abs($p[2] - $s.at[2]) -gt 0.15) { $s.moved = $tick }
            if ($null -eq $s.arrived) {
                $s.stall = [math]::Max($s.stall, $tick - $s.moved)
                if (& $done $n $p) { $s.arrived = $tick - $start }
            }
            $s.at = $p
        }
    }
    foreach ($n in $names) {
        $s = $state[$n]
        $where = ($s.at | ForEach-Object { '{0:F2}' -f $_ }) -join ' '
        Note ("$phase $n arrived=$($s.arrived) end=($where) y=$([math]::Round($s.low, 2))..$([math]::Round($s.high, 2)) longest_stall=$($s.stall) jumps=$($s.jumps)")
    }
    $state
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Fill-Box @(-14, 100, -14) @(14, 111, 14) 'air'
Fill-Box @(-14, 99, -14) @(14, 99, 14) 'grass_block'
Try-Cmd 'kill @e[type=minecraft:item]'
foreach ($kind in $huts.Keys) { Build-Hut $kind $huts[$kind][0] $huts[$kind][1] }
Go 0.5 100 0.5 0 0
Say 'foundry found PathTest' | Out-Null
$names = @()
foreach ($i in 1..4) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $names += $Matches[1]
}
foreach ($kind in $huts.Keys) { Say "foundry zone stockpile $($huts[$kind][0] + 5) 100 $($huts[$kind][1] + 5) $($huts[$kind][0] + 5) 100 $($huts[$kind][1] + 5)" | Out-Null }
$hutOf = @{}
$i = 0
foreach ($kind in $huts.Keys) { $hutOf[$names[$i]] = $kind; Note "$($names[$i]) -> $kind hut"; $i++ }
Cmd 'gamemode spectator' | Out-Null
Go 0.5 114 16.5 180 45
Ctl wait 100 | Out-Null
Evidence-Shot '00-huts'

# Part 1: move orders, up then down, twice. An order is never teleported by the stuck handler.
foreach ($cycle in 1..2) {
    foreach ($way in @(@('up', 104), @('down', 100))) {
        $label = "$($way[0])$cycle"
        $targets = @{}
        foreach ($n in $names) {
            $o = $huts[$hutOf[$n]]
            $targets[$n] = @(($o[0] + 4), $way[1], ($o[1] + 4))
            Say "foundry needs $n 100 100" | Out-Null
            Say "foundry move $n $($targets[$n] -join ' ')" | Out-Null
        }
        $state = Watch-Crew $label $names { param($n, $p) $t = $targets[$n]; [math]::Abs($p[0] - $t[0] - 0.5) -lt 1.4 -and [math]::Abs($p[1] - $t[1]) -lt 0.7 -and [math]::Abs($p[2] - $t[2] - 0.5) -lt 1.4 } 600
        foreach ($n in $names) { $checks["$label $($hutOf[$n])"] = $null -ne $state[$n].arrived }
        Go 0.5 114 16.5 180 45
        Evidence-Shot "10-$label"
        foreach ($n in $names) { Say "foundry release $n" | Out-Null }
    }
}

# Part 2: the crew's own life: to bed upstairs at night, down to eat by day.
foreach ($cycle in 1..2) {
    foreach ($n in $names) { Say "foundry needs $n 100 40" | Out-Null }
    Cmd 'time set 18000' | Out-Null
    $state = Watch-Crew "sleep$cycle" $names { param($n, $p) $p[1] -gt 104.3 } 900
    foreach ($n in $names) { $checks["sleep$cycle $n"] = $null -ne $state[$n].arrived }
    Ctl wait 60 | Out-Null
    Say 'foundry roster' | Out-Null
    Evidence-Shot "20-sleep$cycle"
    Cmd 'time set 1000' | Out-Null
    Ctl wait 10 | Out-Null
    foreach ($n in $names) { Say "foundry needs $n 10 100" | Out-Null }
    $state = Watch-Crew "eat$cycle" $names { param($n, $p) $p[1] -lt 100.3 } 900
    foreach ($n in $names) { $checks["eat$cycle $n"] = $null -ne $state[$n].arrived }
    Say 'foundry roster' | Out-Null
    Evidence-Shot "30-eat$cycle"
}

Say 'foundry debug' | Out-Null
$trace | Set-Content "$log.trace.csv"
# Mod warnings go to the game's own log, not to the chat the control socket returns.
$stuck = @(Select-String -Path "$env:APPDATA/sunrise/logs/latest.log" -Pattern 'stuck at|found no way|refused a path' | ForEach-Object Line)
Note "stuck log lines: $($stuck.Count)"
$stuck | ForEach-Object { Note $_ }
$checks['no stuck recovery or lost path'] = -not $stuck.Count
foreach ($k in $checks.Keys) { Note ("PATH $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
