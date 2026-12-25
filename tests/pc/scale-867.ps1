# Many settlements on one server (#867, proof for #864, #865 and #866), dot-sourced by the maintainer's game driver
# in a fresh superflat creative world. SCALE867_PART picks the part, each at most ten minutes:
#   1  ranks of a real LAN guest in a shared settlement, and an event that stops at the neighbour's land
#   2  the guest leaves: its settlement stands still under a running raid, the host's goes on; the guest returns
#   3  pace of the day, and a night slept away in a bed
#   4  10, 20 and 40 settlements at once: ticks per second, /foundry perf, a cap
$part = [int] $env:SCALE867_PART
$evidence = Join-Path $PSScriptRoot '../evidence/scale-867'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
. (Join-Path $PSScriptRoot 'events-common.ps1')
$ok = $true
$gctl = "$lab/$key.guest.control.json"
$guest = $null
$marks = 0

function Expect([string] $label, $passed, [string] $seen = '') {
    Note "$(if ($passed) { 'PASS' } else { 'FAIL' }): $label$(if ($seen) { " ($seen)" })"
    if (-not $passed) { $script:ok = $false }
}
function Quiet([string] $difficulty) {
    foreach ($c in "difficulty $difficulty", 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'time set 1000', 'weather clear', 'gamemode creative') { Try-Cmd $c }
    foreach ($rule in 'initial_colony_size 1', 'min_colony_distance 4', 'max_sites_per_owner 100') { Say "foundry config $rule" | Out-Null }
}

# --- the guest: a second client that joins over LAN; an operator only in part 2, to stage its own settlement
# (`execute as Guest` does not do: a mod's command still runs for the player who typed it) ---
function G { $r = & "$build/sunrise-ctl.exe" --socket $gctl --timeout 60 @args; if ($LASTEXITCODE) { throw "Guest command failed: $args : $r" }; $r }
function Guest-Joins {
    if (-not $script:port) {
        $lan = if ($part -eq 2) { Ctl lan open 0 commands } else { Ctl lan open 0 }
        if ($lan -notmatch '"port"\s*:\s*(\d+)') { throw "No LAN port in: $lan" }
        $script:port = $Matches[1]
    }
    $gdir = "$lab/$key-guest"
    New-Item -ItemType Directory -Force $gdir | Out-Null
    Copy-Item "$instance/options.txt" "$gdir/options.txt" -Force
    if (Test-Path $gctl) { Remove-Item $gctl -Force }
    $script:guest = Start-Process -FilePath "$build/sunrise-client.exe" -WorkingDirectory $instance -ArgumentList @('--resources', $resources, '--game-dir', $instance, '--player-dir', $gdir, '--name', 'Guest', '--control', '--control-socket', $gctl, '--width', '1280', '--height', '720', '--offscreen') -WindowStyle Hidden -PassThru -RedirectStandardOutput "$log.guest.stdout" -RedirectStandardError "$log.guest.stderr"
    for ($n = 0; $n -lt 90 -and -not (Test-Path $gctl); $n++) { if ($guest.HasExited) { throw "The guest exited ($($guest.ExitCode))" }; Start-Sleep 1 }
    G hello | Out-Null
    G connect "localhost:$port" | Out-Null
    G wait-ready | Out-Null
    Note "the guest has joined; $([int] (Seconds-Left)) s left"
}
function Guest-Leaves {
    if ($guest -and -not $guest.HasExited) {
        try { G quit | Out-Null } catch { Note "guest quit: $_" }
        if (-not $guest.WaitForExit(30000)) { Stop-Process -Id $guest.Id -Force }
    }
}
# What the guest types and is told: every line in its chat after a mark. A refused command is an answer too.
function GSay([string] $command) {
    $script:marks++
    $mark = "guest-mark-$marks"
    Cmd "tellraw Guest `"$mark`"" | Out-Null
    foreach ($try in 1..20) { if ((@((G messages 5 | ConvertFrom-Json).chat) -join ' ') -match "$mark\b") { break }; G wait 2 | Out-Null }
    try { G command $command | Out-Null } catch { Note "guest command: $_" }
    foreach ($try in 1..20) {
        G wait 4 | Out-Null
        $new = @()
        foreach ($line in (G messages 30 | ConvertFrom-Json).chat) { if ("$line" -match "$mark\b") { break }; $new += "$line" }
        if ($new.Count) { break }
    }
    [array]::Reverse($new)
    $text = $new -join ' | '
    Note "/$command (guest) -> $text"
    $text
}
function Day-Time { [long] (Ctl status | ConvertFrom-Json).day_time }
function Town($camps, [string] $name) { $camps | Where-Object { $_.name -eq $name } | Select-Object -First 1 }

function Part-Ranks {
    Quiet 'peaceful'
    Go 0.5 -60 0.5 0 40
    Say 'foundry found Home' | Out-Null
    if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
    $who = $Matches[1]
    Say 'foundry recruit' | Out-Null
    Cmd 'setblock 4 -60 4 minecraft:chest' | Out-Null
    Guest-Joins
    Cmd 'gamemode survival Guest' | Out-Null
    Cmd 'effect give Guest minecraft:regeneration infinite 4 true' | Out-Null
    Cmd 'tp Guest 2.5 -60 4.5 -90 30' | Out-Null
    G wait 40 | Out-Null
    $told = GSay 'foundry perf'
    Expect 'the guest is no operator: /foundry perf is refused' ($told -and $told -notmatch 'ms per tick') $told

    # rank: may set schedules, may order from the smith, may break blocks, may open the chest
    $table = [ordered]@{ neutral = 'no no no no'; visitor = 'no no no no'; ally = 'no no no no'; member = 'yes yes yes yes'; officer = 'yes yes yes yes' }
    foreach ($rank in $table.Keys) {
        Say "foundry rank Guest $rank" | Out-Null
        if (-not (Is-Block '3 -60 6' 'minecraft:dirt')) { Cmd 'setblock 3 -60 6 minecraft:dirt' | Out-Null }
        Cmd 'tp Guest 2.5 -60 4.5 -90 30' | Out-Null
        G wait 10 | Out-Null
        $schedule = GSay "foundry schedule $who night"
        $smith = GSay 'foundry smith make iron_helmet'
        try { G break 3 -60 6 | Out-Null } catch { Note "guest break: $_" }
        G wait 10 | Out-Null
        $broke = -not (Is-Block '3 -60 6' 'minecraft:dirt')
        try { G interact 4 -60 4 | Out-Null } catch { Note "guest interact: $_" }
        G wait 20 | Out-Null
        $opened = "$((G screen | ConvertFrom-Json).screen)" -ne 'playing'
        if ($opened) { G close | Out-Null; G wait 5 | Out-Null }
        $got = @(($schedule -match 'Night shift'), ($smith -match 'Armour order'), $broke, $opened | ForEach-Object { if ($_) { 'yes' } else { 'no' } }) -join ' '
        Expect "a guest who is $rank (schedule, smith order, break, open chest)" ($got -eq $table[$rank]) "want $($table[$rank]), got $got"
    }
    $told = GSay 'foundry perm member manage_bills off'
    Expect 'an officer may not change permissions' ($told -match "Only the colony's owner") $told
    Say 'foundry rank Guest member' | Out-Null
    Say 'foundry perm member manage_schedules off' | Out-Null
    $told = GSay "foundry schedule $who day"
    Expect 'the owner takes schedules from the members' ($told -match 'may not change day plans') $told
    Say 'foundry perm member manage_schedules on' | Out-Null
    $told = GSay 'foundry smith make iron_boots'
    Expect 'smith orders stay allowed on their own switch' ($told -match 'Armour order') $told

    # Two neighbours, one field each; the cold snap is Home's.
    Say 'foundry rank Guest neutral' | Out-Null
    Cmd 'tp Guest 96.5 -60 0.5 0 40' | Out-Null
    G wait-ready | Out-Null
    $told = GSay 'foundry found Brook'
    Expect 'the guest founds a settlement of its own' ($told -match 'Founded Brook') $told
    foreach ($n in 1..2) { GSay 'foundry recruit' | Out-Null }
    foreach ($x in 6, 102) {
        Cmd "fill $x -61 8 $($x + 4) -61 12 minecraft:farmland[moisture=7]" | Out-Null
        Cmd "fill $x -60 8 $($x + 4) -60 12 minecraft:wheat[age=0]" | Out-Null
    }
    Say 'foundry event fire foundry_settlements:cold_snap' | Out-Null
    $here = Wait-Until { Told 'cold snap has settled' } 300 10
    $there = (@((G messages 40 | ConvertFrom-Json).chat) -join ' ') -match 'cold snap has settled'
    Expect 'the owner of Home reads of the cold snap, the guest does not' ($here -and -not $there) "host $here, guest $there"
    Cmd 'time set 6000' | Out-Null
    # The fields read the weather every 200 ticks.
    Ctl wait 260 | Out-Null
    # Replant, so that only growth under the running event counts.
    foreach ($x in 6, 102) { Try-Cmd "fill $x -60 8 $($x + 4) -60 12 minecraft:wheat[age=0]" }
    Cmd 'gamerule random_tick_speed 300' | Out-Null
    Ctl wait 300 | Out-Null
    Cmd 'gamerule random_tick_speed 3' | Out-Null
    # Colonists walk over the fields: a trampled plant has not grown.
    $grown = @(); $gone = @()
    foreach ($x in 6, 102) {
        $g = 0; $t = 0
        foreach ($dx in 0..4) { foreach ($z in 8..12) {
            $at = "$($x + $dx) -60 $z"
            if (-not (Is-Block $at 'minecraft:wheat')) { $t++ } elseif (-not (Is-Block $at 'minecraft:wheat[age=0]')) { $g++ }
        } }
        $grown += $g; $gone += $t
    }
    Expect 'wheat stands still at Home and grows at Brook, 96 blocks away' ($grown[0] -eq 0 -and $gone[0] -le 5 -and $grown[1] -ge 10) "grown of 25: Home $($grown[0]), Brook $($grown[1]); trampled: Home $($gone[0]), Brook $($gone[1])"
    $camps = Read-Camps
    $home1 = @((Town $camps 'Home').trade.events.temp_offsets).Count
    $brook = @((Town $camps 'Brook').trade.events.temp_offsets).Count
    Expect 'only Home has the cold snap in the save' ($home1 -eq 1 -and $brook -eq 0) "Home $home1, Brook $brook"
    Go 54 -44 -30 0 35
    Evidence-Shot 'scale867-neighbours'
}

# What one settlement's clocks say, each as an age or a time left at `$now`.
function Ages($camp, [long] $now) {
    $o = [ordered]@{}
    foreach ($c in @($camp.colonists | Where-Object { $_ })) { $o["$($c.name) food"] = [math]::Round([double] $c.hunger, 3); $o["$($c.name) rest"] = [math]::Round([double] $c.rest, 3) }
    foreach ($c in @($camp.corpses | Where-Object { $_ })) { $o["corpse $($c.name) age"] = $now - [long] $c.died; $o["corpse $($c.name) rot"] = [math]::Round([double] $c.rot, 4) }
    $r = $camp.raids.active
    if ($r) { $o['raid age'] = $now - [long] $r.started; $o['raid phase'] = "$($r.phase)"; $o['raid nights left'] = $r.nights_left; $o['raiders dead'] = $r.dead_raiders }
    $o['next event in'] = if ([long] $camp.trade.events.next_at) { [long] $camp.trade.events.next_at - $now } else { 'none' }
    $o
}
function Text-Of($ages) { ($ages.Keys | ForEach-Object { "$_ $($ages[$_])" }) -join ', ' }
function Health-Of([string] $who) {
    $said = (Cmd "data get entity $who Health").chat -join ' '
    if ($said -notmatch '(\d+(\.\d+)?)f') { throw "No health in: $said" }
    [double] $Matches[1]
}
# What a blow of six takes from someone.
function Blow([string] $who) {
    $was = Health-Of $who
    try { Cmd "damage $who 6 minecraft:mob_attack" | Out-Null } catch { Note "damage: $($_.Exception.Message)" }
    Ctl wait 15 | Out-Null
    [math]::Round($was - (Health-Of $who), 2)
}
function Raider-Spots {
    $all = foreach ($kind in 'barbarian', 'archerbarbarian', 'chiefbarbarian') { try { (Cmd "execute as @e[type=foundry_settlements:$kind] run data get entity @s Pos").chat } catch { } }
    ($all | ForEach-Object { if ("$_" -match '\[(-?\d+)[\d.]*d, (-?\d+)[\d.]*d, (-?\d+)') { "$($Matches[1]),$($Matches[3])" } }) -join ' '
}
function Raiders { $n = 0; foreach ($kind in 'barbarian', 'archerbarbarian', 'chiefbarbarian') { $n += Count-Entity "@e[type=foundry_settlements:$kind]" }; $n }

function Part-Offline {
    Quiet 'normal'
    Try-Cmd 'effect give @s minecraft:resistance infinite 4 true'
    # Both settlements stay loaded, so that nothing stands still merely for being out of sight.
    Cmd 'forceload add -112 -112 111 111' | Out-Null
    Cmd 'forceload add 112 -40 168 40' | Out-Null
    Go 128.5 -60 0.5 0 40
    Say 'foundry found Home' | Out-Null
    foreach ($n in 1..2) { Say 'foundry recruit' | Out-Null }
    Guest-Joins
    Cmd 'gamemode creative Guest' | Out-Null
    Cmd 'tp Guest 0.5 -60 0.5 0 40' | Out-Null
    Go 0.5 -56 -8.5 0 30
    G wait-ready | Out-Null
    GSay 'foundry found Brook' | Out-Null
    $names = foreach ($n in 1..3) { if ((GSay 'foundry recruit') -match '(\w+) joined') { $Matches[1] } }
    foreach ($n in $names) { GSay "foundry needs $n 70 70" | Out-Null }
    # A raid comes for a finished building.
    if ((GSay 'foundry build farm_hut -14 -60 -14 0') -match '#(\d+)') { GSay "foundry debug complete $($Matches[1])" | Out-Null }
    # A penned cow of the guest's, a body, a planned event and a raid under way.
    Cmd 'fill 5 -60 5 9 -60 9 minecraft:oak_fence' | Out-Null
    Cmd 'fill 6 -60 6 8 -60 8 minecraft:air' | Out-Null
    Cmd 'tp Guest 7.5 -59 4.5 0 40' | Out-Null
    Cmd 'summon minecraft:cow 7.5 -60 7.5 {Tags:["fscow"],PersistenceRequired:1b}' | Out-Null
    Ctl wait 20 | Out-Null
    GSay 'foundry animal tame' | Out-Null
    GSay 'foundry animal food 700' | Out-Null
    Cmd 'tp Guest 0.5 -60 0.5 0 40' | Out-Null
    Ctl wait 20 | Out-Null
    GSay 'foundry corpse spawn Fallen' | Out-Null
    GSay 'foundry event next' | Out-Null
    GSay 'foundry raid barbarian 4' | Out-Null
    Ctl wait 100 | Out-Null
    GSay 'foundry debug raid state' | Out-Null
    $a = Town (Read-Camps) 'Brook'
    Expect 'with its owner online Brook runs' ($null -eq $a.clock.paused_since) "clock $(Json $a.clock)"
    Expect 'its raid is under way' ($null -ne $a.raids.active) "raiders in the world $(Raiders)"

    Guest-Leaves
    Note "the guest has left at game time $(Game-Time)"
    Ctl wait 60 | Out-Null
    $perf = Say 'foundry perf'
    Ctl wait 220 | Out-Null
    $perf = Say 'foundry perf'
    Expect '/foundry perf counts the settlement that stands still' ($perf -match '1 settlements stand still')
    $before = Read-Camps
    $cow = (Cmd 'foundry debug animal fscow' ).chat -join ''
    Note "cow -> $cow"
    $cow = ($cow -replace '^[^{]*', '') | ConvertFrom-Json
    $raiders = Raiders
    Note "raiders at $(Raider-Spots)"
    $b = Town $before 'Brook'
    $h = Town $before 'Home'
    Expect 'with its owner gone Brook stands still and Home runs' ($null -ne $b.clock.paused_since -and $null -eq $h.clock.paused_since) "Brook $(Json $b.clock), Home $(Json $h.clock)"
    $from = Ages $b ([long] $b.clock.mark)
    # Both settlements have an Ada, so they are told apart by where they stand.
    foreach ($k in 1..3) { Cmd "tag @e[type=foundry_settlements:colonist,x=0,y=-60,z=0,distance=..64,tag=!b1,tag=!b2,tag=!b3,limit=1] add b$k" | Out-Null }
    $sel = foreach ($k in 1..3) { "@e[type=foundry_settlements:colonist,tag=b$k,limit=1]" }
    $spots = Json @(foreach ($x in $sel) { (Entity-Pos $x) -join ' ' })
    # Nobody may be hurt in a settlement that cannot answer. The same blow does hurt at Home.
    $lost = foreach ($x in $sel) { Blow $x }
    Expect 'six points of damage do nothing to the colonists of Brook' (@($lost).Count -eq 3 -and -not ($lost | Where-Object { $_ -ne 0 })) "health lost: $lost"
    Cmd 'tag @e[type=foundry_settlements:colonist,x=128,y=-60,z=0,distance=..48,limit=1] add h1' | Out-Null
    $hurt = Blow '@e[type=foundry_settlements:colonist,tag=h1,limit=1]'
    Expect 'the same blow hurts a colonist of Home' ($hurt -gt 0) "health lost: $hurt"

    # One minute as it runs, then five minutes of game time in a sprint.
    Ctl wait 1200 | Out-Null
    Sprint 6000
    # The host sleeps through a night meanwhile.
    Go 144.5 -60 0.5 0 40
    Cmd 'gamerule advance_time true' | Out-Null
    Cmd 'time set 13000' | Out-Null
    Cmd 'setblock 144 -60 3 minecraft:red_bed[part=foot,facing=south]' | Out-Null
    Cmd 'setblock 144 -60 4 minecraft:red_bed[part=head,facing=south]' | Out-Null
    Ctl wait 20 | Out-Null
    Ctl interact 144 -60 3 | Out-Null
    $woke = Wait-Until { (Day-Time) % 24000 -lt 1000 } 400 10
    Expect 'the host sleeps a night away meanwhile' $woke "time of day $(Day-Time)"
    Go 0.5 -56 -8.5 0 30
    $after = Read-Camps
    $b2 = Town $after 'Brook'
    $h2 = Town $after 'Home'
    $passed = [long] $b2.clock.mark - [long] $b.clock.mark
    $to = Ages $b2 ([long] $b2.clock.mark)
    Note "Brook before: $(Text-Of $from)"
    Note "Brook after $passed ticks: $(Text-Of $to)"
    Expect "in $passed ticks no clock of Brook moved" ($passed -ge 7000 -and (Text-Of $from) -eq (Text-Of $to))
    Expect 'its frozen time grew by just that' ([long] $b2.clock.frozen - [long] $b.clock.frozen -eq $passed) "$($b.clock.frozen) to $($b2.clock.frozen)"
    $c2 = (((Cmd 'foundry debug animal fscow').chat -join '') -replace '^[^{]*', '') | ConvertFrom-Json
    Expect 'its cow got no hungrier' ([math]::Abs([double] $c2.food - [double] $cow.food) -lt 0.0005) "food $($cow.food) to $($c2.food), fed_at $($cow.fed_at) to $($c2.fed_at)"
    Note "raiders at $(Raider-Spots)"
    Expect 'its raid is still there with as many raiders' ($null -ne $b2.raids.active -and (Raiders) -eq $raiders) "$raiders to $(Raiders) raiders"
    $now = Json @(foreach ($x in $sel) { (Entity-Pos $x) -join ' ' })
    Expect 'its colonists stand where they stood' ($now -eq $spots) "$spots to $now"
    $hungry = @($h.colonists)[0]; $hungry2 = Person $h2 $hungry.name
    Expect 'Home went on: its colonists got hungrier' ([double] $hungry2.hunger -lt [double] $hungry.hunger -and $null -eq $h2.clock.paused_since) "$($hungry.name) $($hungry.hunger) to $($hungry2.hunger)"
    Evidence-Shot 'scale867-standing-still'

    Guest-Joins
    Ctl wait 60 | Out-Null
    $c = Town (Read-Camps) 'Brook'
    $food = (Person $b2 $names[0]).hunger
    Expect 'the owner is back: Brook runs again' ($null -eq $c.clock.paused_since) "clock $(Json $c.clock)"
    Expect 'its colonists get hungry again' ([double] (Person $c $names[0]).hunger -lt [double] $food) "$($names[0]) $food to $((Person $c $names[0]).hunger)"
    GSay 'foundry debug raid state' | Out-Null
    $age = if ($c.raids.active) { [long] $c.raids.active.updated - [long] $c.raids.active.started } else { -1 }
    Expect 'its raid goes on where it stood' ($null -ne $c.raids.active -or (Raiders) -lt $raiders) "raid clock $age ticks"
}

function Part-Night {
    Quiet 'peaceful'
    Go 0.5 -60 0.5 0 40
    Say 'foundry found Home' | Out-Null
    $names = foreach ($n in 1..3) { if ((Say 'foundry recruit') -match '(\w+) joined') { $Matches[1] } }
    Go 96.5 -60 0.5 0 40
    Say 'foundry debug colony Away' | Out-Null
    Go 30.5 -60 0.5 0 40

    # Pace: the day runs as the game does, twenty ticks a second.
    Cmd 'gamerule advance_time true' | Out-Null
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $g0 = Game-Time; $d0 = (Day-Time)
    Ctl sleep 60 | Out-Null
    $g1 = Game-Time; $d1 = (Day-Time)
    $secs = $clock.Elapsed.TotalSeconds
    Expect 'one minute is 1200 ticks of game and of day' ([math]::Abs(($d1 - $d0) - ($g1 - $g0)) -le 3 -and [math]::Abs(($g1 - $g0) / $secs - 20) -lt 1) "$([math]::Round($secs, 1)) s, game $($g1 - $g0), day $($d1 - $d0)"

    # To bed: one well fed, one just above hungry, one hungry already and wounded.
    Cmd 'time set 12700' | Out-Null
    Say "foundry needs $($names[0]) 90 50" | Out-Null
    Say "foundry needs $($names[1]) 41 50" | Out-Null
    Say "foundry needs $($names[2]) 20 50" | Out-Null
    Say "foundry body hit $($names[2]) bite 3" | Out-Null
    $nextBefore = Say 'foundry event next'
    $before = Read-Camps
    $b = Town $before 'Home'; $away = Town $before 'Away'
    Cmd 'setblock 30 -60 3 minecraft:red_bed[part=foot,facing=south]' | Out-Null
    Cmd 'setblock 30 -60 4 minecraft:red_bed[part=head,facing=south]' | Out-Null
    $g0 = Game-Time; $d0 = (Day-Time)
    Ctl interact 30 -60 3 | Out-Null
    $woke = Wait-Until { (Day-Time) % 24000 -lt 1000 } 400 10
    $g1 = Game-Time; $d1 = (Day-Time)
    Expect 'the player sleeps and it is morning' $woke "game $g0 to $g1, time of day $d0 to $d1"
    $nextAfter = Say 'foundry event next'
    $after = Read-Camps
    $a = Town $after 'Home'; $away2 = Town $after 'Away'
    foreach ($n in $names) {
        $x = Person $b $n; $y = Person $a $n
        Note "$n food $($x.hunger) to $($y.hunger), rest $($x.rest) to $($y.rest), recreation $($x.recreation.level) to $($y.recreation.level), break $(Json $x.mind.active) to $(Json $y.mind.active)"
    }
    $p = foreach ($n in $names) { Person $a $n }
    Expect 'everybody lived through the night, and nobody broke down' (@($a.colonists).Count -eq 3 -and -not ($p | Where-Object { $_.mind.active }))
    Expect 'the well fed one ate up food overnight' ([double] $p[0].hunger -lt 85 -and [double] $p[0].hunger -gt 35) "food $($p[0].hunger)"
    Expect 'the one who was not hungry did not wake hungry' ([double] $p[1].hunger -gt 35) "food $($p[1].hunger)"
    Expect 'the hungry one did not fall to starving' ([double] $p[2].hunger -gt 15) "food $($p[2].hunger)"
    Expect 'they slept' (([double] $p[0].rest -gt 50) -and ([double] $p[1].rest -gt 50)) "rest $($p[0].rest), $($p[1].rest)"
    $was = [long] $b.trade.events.next_at; $is = [long] $a.trade.events.next_at
    Expect 'the next event came nearer by the night, not into it' ($is -lt $was -and $is -gt $g1) "due at $was, now at $is; it was $g1 on waking"
    Note "before: $nextBefore; after: $nextAfter"
    Expect 'the settlement whose owner is away stood still through it' ($null -ne $away2.clock.paused_since -and (Text-Of (Ages $away ([long] $away.clock.mark))) -eq (Text-Of (Ages $away2 ([long] $away2.clock.mark)))) "$(Text-Of (Ages $away ([long] $away.clock.mark))) -> $(Text-Of (Ages $away2 ([long] $away2.clock.mark)))"
    Evidence-Shot 'scale867-morning'
}

function Settle-One([int] $n) {
    $x = 96 * (($n - 1) % 8); $z = 96 * [math]::Floor(($n - 1) / 8)
    Cmd "forceload add $($x - 24) $($z - 24) $($x + 24) $($z + 24)" | Out-Null
    Cmd "tp @s $x.5 -60 $z.5" | Out-Null
    $found = $false
    foreach ($try in 1..20) {
        Ctl wait 4 | Out-Null
        if (Is-Block "$x -61 $z" 'minecraft:grass_block') { $found = $true; break }
    }
    if (-not $found) { Note "settlement $n : the ground was not loaded in time" }
    if (((Cmd "foundry found Town$n").chat -join ' ') -notmatch 'Founded') { throw "Town$n was not founded" }
    foreach ($c in 1..3) { Cmd 'foundry recruit' | Out-Null }
    $said = (Cmd "foundry build farm_hut $($x - 14) -60 $($z - 14) 0").chat -join ' '
    if ($said -match '#(\d+)') { Cmd "foundry debug complete $($Matches[1])" | Out-Null } else { Note "Town$n farm hut: $said" }
    Cmd "setblock $($x + 3) -60 $z minecraft:chest{Items:[{Slot:0b,id:`"minecraft:bread`",count:64},{Slot:1b,id:`"minecraft:wheat_seeds`",count:64},{Slot:2b,id:`"minecraft:iron_hoe`",count:1}]}" | Out-Null
    Cmd "foundry zone stockpile $($x + 3) -60 $z $($x + 3) -60 $z" | Out-Null
    Cmd "foundry zone farm $($x + 6) -61 $($z + 6) $($x + 12) -61 $($z + 12)" | Out-Null
}
function Tps-Check([int] $count, [int] $seconds) {
    Cmd "tp @s 336.5 -60 200.5" | Out-Null
    Ctl wait 200 | Out-Null
    $clock = [Diagnostics.Stopwatch]::StartNew(); $g0 = Game-Time; $t0 = $clock.Elapsed.TotalSeconds
    Ctl sleep $seconds | Out-Null
    $g1 = Game-Time; $t1 = $clock.Elapsed.TotalSeconds
    $tps = [math]::Round(($g1 - $g0) / ($t1 - $t0), 2)
    $perf = Say 'foundry perf'
    $tick = Say 'tick query'
    Note "SCALE $count settlements, $(Count-Entity '@e[type=foundry_settlements:colonist]') colonists: $tps ticks per second over $([math]::Round($t1 - $t0, 1)) s"
    Expect "$count settlements hold 20 ticks a second" ($tps -ge 19.5) "$tps"
    Expect "no settlement of the $count stands still" ($perf -notmatch 'stand still')
    # SCALE867_PROFILE=1: where the server's time goes, after the measured stretch (reports/ of the game home).
    if ($env:SCALE867_PROFILE -and $count -ge 40) {
        Ctl profile server start --seconds 15 --threads main | Out-Null
        Ctl sleep 12 | Out-Null
        $file = Ctl profile server stop
        Note "PROFILE $($file | ConvertTo-Json -Compress -Depth 4)"
    }
}
function Part-Many {
    Quiet 'normal'
    Try-Cmd 'effect give @s minecraft:resistance infinite 4 true'
    Say 'foundry config events_enabled true' | Out-Null
    foreach ($n in 1..10) { Settle-One $n }
    Tps-Check 10 20
    foreach ($n in 11..20) { Settle-One $n }
    Tps-Check 20 20
    foreach ($n in 21..40) { Settle-One $n }
    Tps-Check 40 60
    # Two raids and a cold snap on top.
    Say 'foundry cap Town1 raiders 6' | Out-Null
    $came = @()
    foreach ($n in 1, 2) {
        Cmd "tp @s $(96 * ($n - 1)).5 -60 0.5" | Out-Null
        Ctl wait 60 | Out-Null
        # The side a raid comes from is rolled; not every one has room.
        $got = 0
        foreach ($try in 1..6) { if ((Say 'foundry raid barbarian 14') -match 'with (\d+) raiders') { $got = [int] $Matches[1]; break }; Ctl wait 7 | Out-Null }
        $came += $got
    }
    # The chief comes on top of the cap.
    Expect 'of two raids of 14 the cap of 6 holds the one of Town1' ($came[0] -gt 0 -and $came[0] -le 7 -and $came[1] -ge 14) "Town1 $($came[0]), Town2 $($came[1])"
    Cmd 'tp @s 192.5 -60 0.5' | Out-Null
    Ctl wait 10 | Out-Null
    Say 'foundry event fire foundry_settlements:cold_snap' | Out-Null
    Tps-Check 40 60
    Say 'foundry cap Town1' | Out-Null
    $camps = Read-Camps
    $snap = @($camps | Where-Object { @($_.trade.events.temp_offsets).Count -gt 0 } | ForEach-Object { $_.name })
    Expect 'of 40 settlements only Town3 has the cold snap' (@($camps).Count -eq 40 -and "$snap" -eq 'Town3') "$(@($camps).Count) settlements; $snap"
    $raided = @($camps | Where-Object { $_.raids.active } | ForEach-Object { $_.name })
    Expect 'only Town1 and Town2 are raided' (-not ($raided | Where-Object { $_ -notin 'Town1', 'Town2' }) -and $raided.Count -ge 1) "$raided"
    Go 336.5 -20 -40.5 0 25
    Evidence-Shot 'scale867-forty'
}

try {
    switch ($part) {
        1 { Part-Ranks }
        2 { Part-Offline }
        3 { Part-Night }
        4 { Part-Many }
        default { throw 'Set SCALE867_PART to 1, 2, 3 or 4' }
    }
} catch {
    Note "FAIL: part $part stopped: $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"
    $ok = $false
} finally {
    Guest-Leaves
}
Note "SCALE867 part $part $(if ($ok) { 'PASS' } else { 'FAIL' }), $([int] (Seconds-Left)) s left"
