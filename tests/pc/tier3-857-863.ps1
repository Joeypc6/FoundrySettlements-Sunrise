# Tier 3 in the game, dot-sourced by the maintainer's driver in a fresh superflat world; T3_PART picks a part the recipes list.
$part = $env:T3_PART
$evidence = Join-Path $PSScriptRoot "../evidence/t3-$part"
New-Item -ItemType Directory -Force $evidence | Out-Null
. (Join-Path $PSScriptRoot 'tier-common.ps1')

function Away { if ((Screen-Name) -ne 'playing') { Click 40 340 } }
function Colony([string] $name, [int] $people, [string] $difficulty = 'peaceful') {
    Setup $difficulty
    Go 0.5 -60 -4.5 0 20
    Say "foundry found $name" | Out-Null
    Store-Here
    if ($people) { Recruit $people }
}
function Selector([string] $name) { "@e[type=foundry_settlements:colonist,name=`"$name`",limit=1,sort=nearest]" }
function Health-Of([string] $selector) {
    try { if (((Cmd "data get entity $selector Health").chat -join ' ') -match ': (-?[\d.]+)f') { return [double] $Matches[1] } } catch { }
    -1
}
# Raiders come for a finished building, and start beyond it on ground that has to be ticking.
function Raid-Ground {
    foreach ($box in '-144 -144 -1 -1', '0 -144 143 -1', '-144 0 -1 143', '0 0 143 143') { Cmd "forceload add $box" | Out-Null }
    Finish-Hut 'farm_hut' -14 -60 -14 0 4 -60 4 | Out-Null
}
# The side a raid comes from is rolled; not every one has room.
function Raid([string] $what) {
    foreach ($try in 1..8) { $said = Ask "foundry raid $what"; if ($said -match 'started') { return }; Ctl wait 7 | Out-Null }
    throw "No raid: $said"
}
function Raid-State { (Cmd 'foundry debug raid state').chat -join ' | ' }
function Pages([string] $label, [int] $pages, [int] $step = -5) {
    Away; Evidence-Shot "$label-1"
    if ($pages -gt 1) { foreach ($k in 2..$pages) { Ctl scroll-at 300 200 $step | Out-Null; Ctl wait 10 | Out-Null; Evidence-Shot "$label-$k" } }
}

# ---------------------------------------------------------------------------------------------------------- #922

$frames = 'blade_stalker', 'arc_marksman', 'siege_bombard', 'dreadnought_golem'
function Frame([string] $kind, [string] $at, [string] $tag, [string] $extra = 'NoAI:1b,') { Cmd "summon foundry_settlements:$kind $at {$($extra)PersistenceRequired:1b,Tags:[`"frame`",`"$tag`"]}" | Out-Null }
# One as a raid sends it, with a raid's health, armour and pace; raids alone send bombards, so that one gets its pace by hand.
function Raid-Frame([string] $kind, [double] $x, [double] $z, [string] $tag) {
    $role = @{ blade_stalker = 'melee'; arc_marksman = 'archer'; dreadnought_golem = 'chief' }[$kind]
    if ($role) {
        Go ($x - 2) -60 $z 0 5
        Cmd "foundry debug raider construct $role" | Out-Null
        Cmd "tag @e[type=foundry_settlements:$kind,limit=1,sort=nearest] add $tag" | Out-Null
        Cmd "tag @e[tag=$tag] add frame" | Out-Null
    } else {
        Frame $kind "$x -60 $z" $tag ''
        Cmd "attribute @e[tag=$tag,limit=1] minecraft:movement_speed base set 0.21" | Out-Null
    }
}
function Hold([string] $item) { Cmd "item replace entity @s weapon.mainhand with $item" | Out-Null }
function Throw-Charge([double[]] $at) {
    Hold 'foundry_settlements:shock_charge 4'
    Ctl look-at $at[0] $at[1] $at[2] | Out-Null
    Ctl use-item | Out-Null
}
# How far an entity goes in so many ticks.
function Moved([string] $selector, [int] $ticks) {
    $a = Entity-Pos $selector; Ctl wait $ticks | Out-Null; $b = Entity-Pos $selector
    if (-not $a -or -not $b) { return -1 }
    [math]::Round([math]::Sqrt([math]::Pow($a[0] - $b[0], 2) + [math]::Pow($a[2] - $b[2], 2)), 2)
}
function Uuid-Ints([string] $text) { $h = $text -replace '-', ''; '[I;' + ((0..3 | ForEach-Object { [Convert]::ToInt32($h.Substring(8 * $_, 8), 16) }) -join ',') + ']' }
# A letter reaches the chat a few ticks after its cause.
function Heard([string] $text) { Wait-Until { Told $text } 60 5 }
function Exposed { Cmd 'gamemode survival' | Out-Null; Try-Cmd 'effect give @s minecraft:resistance infinite 4 true' }
function Part-Frames {
    $names = @(Colony 'Cogwheel' 2 'normal')
    Block-Of 'the four constructs' {
        foreach ($k in 0..3) { Frame $frames[$k] "$(-6 + 4 * $k).5 -60 12.5" "look$k" 'NoAI:1b,Rotation:[180f,0f],' }
        Ctl wait 20 | Out-Null
        Camera 0.5 -59 4.5 0 5; Clean-Shot 'frames-1-row'
        foreach ($k in 0..3) {
            $x = -5.5 + 4 * $k
            Camera ($x) -59 8.5 0 10; Clean-Shot "frames-2-$($frames[$k])-front"
            Camera ($x - 2) -59 9.5 -34 10; Clean-Shot "frames-2-$($frames[$k])-side"
            Camera ($x + 1) -59 16.5 164 10; Clean-Shot "frames-2-$($frames[$k])-back"
        }
        Cmd 'kill @e[tag=frame]' | Out-Null
        Cmd 'kill @e[type=item]' | Out-Null
    }
    Block-Of 'their gait' {
        foreach ($k in 0..3) {
            Exposed
            Raid-Frame $frames[$k] 0.5 34.5 "walk$k"
            Go 0.5 -60 12.5 0 5
            $from = Entity-Pos "@e[tag=walk$k,limit=1]"
            Ctl wait 50 | Out-Null
            foreach ($n in 1..3) { Ctl wait 7 | Out-Null; Clean-Shot "frames-3-$($frames[$k])-walk-$n" }
            $to = Entity-Pos "@e[tag=walk$k,limit=1]"
            Note "$($frames[$k]) from $($from -join ' ') to $($to -join ' ')"
            if ($k -in 0, 3) { Expect "$($frames[$k]) comes for a resident" ($to -and $to[2] -lt 32) }
            Cmd 'kill @e[tag=frame]' | Out-Null
            Cmd 'gamemode creative' | Out-Null
        }
        Cmd 'kill @e[type=item]' | Out-Null
    }
}
function Part-Shock {
    $names = @(Colony 'Cogwheel' 2 'normal')
    foreach ($n in $names) { Cmd "tp $(Selector $n) -30.5 -60 -30.5" | Out-Null }
    foreach ($k in 0, 3) {
        Block-Of "a shock charge at the $($frames[$k])" {
            $sel = "@e[tag=shock$k,limit=1]"
            Exposed
            Raid-Frame $frames[$k] 0.5 40.5 "shock$k"
            # Slowed, so there is time to see it before it is upon the thrower.
            Cmd "attribute $sel minecraft:movement_speed base set 0.12" | Out-Null
            Go 0.5 -60 10.5 0 5
            Expect 'it walks at a resident' (Wait-Until { $p = Entity-Pos $sel; $p -and $p[2] -lt 18.5 } 900 2)
            $free = Moved $sel 20
            $p = Entity-Pos $sel
            Throw-Charge @($p[0], ($p[1] + 0.9), $p[2])
            Ctl wait 25 | Out-Null
            $still = Moved $sel 15
            foreach ($n in 1..2) { Clean-Shot "shock-1-$($frames[$k])-$n" }
            Expect 'the charge stops it' ($free -gt 0.3 -and $still -ge 0 -and $still -lt 0.05) "$free blocks in 20 ticks before, $still in 15 after"
            $again = Wait-Until { (Moved $sel 10) -gt 0.2 } 200 1
            Expect 'it comes to' $again
            $p = Entity-Pos $sel
            if ($p[2] -lt 18) { Go 0.5 -60 ($p[2] - 9) 0 5; $p = Entity-Pos $sel }
            Throw-Charge @($p[0], ($p[1] + 0.9), $p[2])
            Ctl wait 20 | Out-Null
            $proof = Moved $sel 20
            Clean-Shot "shock-2-$($frames[$k])-adapted"
            Expect 'and is proof against a second one' ($proof -gt 0.2) "$proof blocks in 20 ticks"
            $s = @((Read-Camp).shocked)
            Expect 'the save knows' ($s.Count -eq 1) (Json $s)
            Cmd 'kill @e[tag=frame]' | Out-Null
            Cmd 'kill @e[type=item]' | Out-Null
        }
    }
    Block-Of 'what flesh suffers' {
        Frame 'blade_stalker' '0.5 -60 20.5' 'flesh'
        $was = Health-Of '@e[tag=flesh,limit=1]'
        foreach ($d in 'drown', 'freeze', 'magic', 'on_fire') { Try-Cmd "damage @e[tag=flesh,limit=1] 5 minecraft:$d" }
        $said = Ctl command 'effect give @e[tag=flesh,limit=1] minecraft:poison 30 3' | ConvertFrom-Json
        Ctl wait 60 | Out-Null
        Expect 'water, cold, poison and fire do nothing' ((Health-Of '@e[tag=flesh,limit=1]') -eq $was) "health $was to $(Health-Of '@e[tag=flesh,limit=1]'); poison: $($said.chat -join ' ')"
        Cmd 'damage @e[tag=flesh,limit=1] 5 minecraft:player_attack by @s' | Out-Null
        Expect 'a blow does' ((Health-Of '@e[tag=flesh,limit=1]') -lt $was) "health $(Health-Of '@e[tag=flesh,limit=1]')"
        Expect 'and draws no blood' ((Count-Entity '@e[tag=flesh,tag=foundry.downed]') -eq 0)
    }
}
function Part-Shots {
    $names = @(Colony 'Cogwheel' 2 'normal')
    foreach ($n in $names) { Cmd "tp $(Selector $n) -30.5 -60 -30.5" | Out-Null }
    foreach ($k in 1, 2) {
        Block-Of "the $($frames[$k]) shoots from afar" {
            $sel = "@e[tag=shot$k,limit=1]"
            Try-Cmd 'effect clear @s'; Cmd 'gamemode survival' | Out-Null
            Cmd 'attribute @s minecraft:max_health base set 200' | Out-Null
            Cmd 'effect give @s minecraft:instant_health 1 6' | Out-Null
            Raid-Frame $frames[$k] 0.5 40.5 "shot$k"
            Go 0.5 -60 10.5 0 -8
            $was = Health-Of '@s'; $seen = 0
            foreach ($n in 1..40) { if ((Count-Entity '@e[type=minecraft:arrow]') -gt 0) { $seen++; if ($seen -in 1, 3, 5) { Clean-Shot "shots-1-$($frames[$k])-$seen" } }; Ctl wait 5 | Out-Null }
            $p = Entity-Pos $sel; $now = Health-Of '@s'
            Note "arrows seen in $seen of 40 looks; at $($p -join ' '); health $was to $now"
            Expect 'it keeps its distance' ($p -and $p[2] -gt 28) "$($p -join ' ')"
            Expect 'and hits' ($now -lt $was) "health $was to $now"
            Expect 'the ground is whole' ((Is-Block '0 -61 10' 'minecraft:grass_block') -and (Is-Block '0 -61 12' 'minecraft:grass_block'))
            Clean-Shot "shots-2-$($frames[$k])"
            Cmd 'kill @e[tag=frame]' | Out-Null; Try-Cmd 'kill @e[type=minecraft:arrow]'; Try-Cmd 'kill @e[type=item]'
        }
    }
    Cmd 'gamemode creative' | Out-Null
}
function Part-Husks {
    $names = @(Colony 'Cogwheel' 6 'normal')
    Cmd 'setblock 7 -60 4 foundry_settlements:fabrication_bench' | Out-Null
    Say 'foundry grant Metallurgy' | Out-Null
    $crew = Assign $names @('smith', 'haul')
    Say "foundry skill set $($crew['smith']) smith 9" | Out-Null
    Block-Of 'their husks' {
        foreach ($k in 0..3) { Frame $frames[$k] "$(10 + 3 * $k).5 -60 12.5" "dead$k" }
        foreach ($k in 0..3) { Cmd "damage @e[tag=dead$k,limit=1] 1000 minecraft:player_attack by @s" | Out-Null }
        Ctl wait 40 | Out-Null
        foreach ($k in 0..3) { Expect "the $($frames[$k]) drops its husk" ((Count-Entity "@e[type=item,nbt={Item:{id:`"foundry_settlements:$($frames[$k])_husk`"}}]") -eq 1) }
        Expect 'no body stays' ((Count-Entity '@e[tag=frame]') -eq 0)
        Camera 15 -57 7.5 0 28; Clean-Shot 'husks-1-drops'
        Cmd 'kill @e[type=item]' | Out-Null
    }
    Block-Of 'taken apart' {
        foreach ($k in 0..3) { Stock "foundry_settlements:$($frames[$k])_husk" 1; Say "foundry fabricate $($frames[$k])_husk 1" | Out-Null }
        Open-Window 'foundry menu bench'; Pages 'husks-2-bench' 3; Close-Windows
        Camera 10.5 -58 0.5 40 20; Ctl wait 300 | Out-Null; Clean-Shot 'husks-3-smith'
        Refresh $names
        Expect 'steel and components come out' (Wait-Until { (Held 'foundry_settlements:clockwork_component') -ge 5 -and (Held 'foundry_settlements:steel') -ge 21 } 7000 50) "$(Held 'foundry_settlements:clockwork_component') components, $(Held 'foundry_settlements:steel') steel, $(Held 'minecraft:redstone') redstone"
        Note "store: $(Items $store)"
        Go 4.5 -60 1.5 0 40; Ctl interact 4 -60 4 | Out-Null; Ctl wait 15 | Out-Null; Evidence-Shot 'husks-4-parts'; Close-Windows
    }
}
function Member-Uuids { @((Read-Camp).raids.active.points | ForEach-Object { $_.members } | Where-Object { $_.uuid } | ForEach-Object { Uuid-Text $_.uuid }) }
function Part-Remnant {
    $names = @(Colony 'Cogwheel' 6 'normal')
    foreach ($n in $names) { Only $n @('guard') | Out-Null; Say "foundry skill set $n guard 12" | Out-Null; Cmd "effect give $(Selector $n) minecraft:resistance 600 2 true" | Out-Null }
    Raid-Ground
    Cmd 'setblock 0 -60 2 foundry_settlements:town_hall' | Out-Null
    Raid 'construct 6'
    Block-Of 'the raid of the Remnant' {
        Expect 'the letter names them' (Wait-Until { Told 'Clockwork Remnant' } 200 10) (Raid-State)
        $u = @(Member-Uuids)
        $kinds = @($u | ForEach-Object { $id = $_; $frames | Where-Object { (Count-Entity "@e[type=foundry_settlements:$_,nbt={UUID:$(Uuid-Ints $id)}]") -gt 0 } })
        Note "squad: $(($kinds | Group-Object | ForEach-Object { "$($_.Count) $($_.Name)" }) -join ', ')"
        Expect 'constructs only' ($u.Count -eq 6 -and $kinds.Count -eq 6) "$($u.Count) raiders"
        $p = Entity-Pos $u[0]
        Aim ($p[0] + 7) -56 ($p[2] - 7) @($p[0], -59, $p[2]); Clean-Shot 'remnant-1-gather'
        Expect 'they charge' (Wait-Until { (Raid-State) -match ', raiding,' } 6000 40) (Raid-State)
        $shots = 0; $close = $false
        foreach ($k in 1..60) {
            if ($shots -ge 8 -or (Raid-State) -notmatch ' of \d+') { break }
            $folk = @($names | ForEach-Object { $q = Entity-Pos (Selector $_); if ($q) { , $q } })
            $best = $null; $gap = 99
            foreach ($id in $u) { $q = Entity-Pos $id; if (-not $q) { continue }
                foreach ($c in $folk) { $d = [math]::Abs($q[0] - $c[0]) + [math]::Abs($q[2] - $c[2]); if ($d -lt $gap) { $gap = $d; $best = @((($q[0] + $c[0]) / 2), -59, (($q[2] + $c[2]) / 2)) } } }
            if ($best -and $gap -lt 24) { $close = $true; $shots++; Aim ($best[0] + 7) -55 ($best[2] + 7) $best; Clean-Shot "remnant-2-fight-$shots" }
            Ctl wait 20 | Out-Null
        }
        Expect 'they come to blows' $close "$shots pictures"
        Note "state: $(Raid-State)"
        foreach ($n in $names) { Note "${n}: $((Info $n))" }
        $broken = 0
        foreach ($gx in -2..2) { foreach ($gz in 6..10) { if (-not (Is-Block "$gx -61 $gz" 'minecraft:grass_block')) { $broken++ } } }
        Expect 'no shell broke a block' ($broken -eq 0) "$broken of 25 impact-area grass blocks broken"
        foreach ($id in $u) { Try-Cmd "damage $id 2000 minecraft:player_attack by @s" }
        Expect 'beaten, the raid is over' (Wait-Until { (Raid-State) -notmatch ' of \d+' } 1200 20) (Raid-State)
        Expect 'none of them is a body or a captive' (@((Read-Camp).raid_ai.fates.downed).Count -eq 0)
    }
}

# ---------------------------------------------------------------------------------------------------------- #908

function Thoughts([string] $name) { (Cmd "foundry thoughts $name").chat -join ' | ' }
function Free-Hours([string[]] $names) { foreach ($n in $names) { foreach ($h in 6..20) { Cmd "foundry schedule $n hour $h leisure" | Out-Null } } }
function Bond-Of($camp, [string] $a, [string] $b) { $of = Person $camp $a; $to = Person $camp $b; [int] $of.bonds.colonists["$($to.id)"] }
# Everybody back on the green in front of the camera, out of the store's way.
function Muster([string[]] $names, [int] $z) { $k = 0; foreach ($n in $names) { Cmd "tp $(Selector $n) $(-4 + 2 * $k).5 -60 $z.5" | Out-Null; $k++ } }
function Part-Wedding {
    $names = @(Colony 'Rosewood' 0)
    # Newcomers arrive as couples with a bond of 40; of those who haul, the two who warm to each other the fastest are picked.
    Say 'foundry config join_couple_percent 100' | Out-Null
    $looks = @{ beautiful = 2; pretty = 1; kind = 2; ugly = -1; staggeringlyugly = -2; annoyingvoice = -2; creepybreathing = -2 }
    $best = -9
    while ($names.Count -lt 6 -or ($best -lt 3 -and $names.Count -lt 12)) {
        $x, $y = @(Recruit 2); $names += $x, $y
        $can = (Only $x 'haul') -and (Only $y 'haul')
        $camp = Read-Camp
        if (-not $can -or (Bond-Of $camp $x $y) -lt 40) { continue }
        foreach ($pair in @($x, $y), @($y, $x)) {
            $own = @((Person $camp $pair[0]).traits)
            if ($own -contains 'Psychopath' -or $own -contains 'Abrasive') { continue }
            $gain = 1 + [int] ($own -contains 'Kind')
            foreach ($t in @((Person $camp $pair[1]).traits)) { $gain += [int] $looks["$t"] }
            if ($gain -gt $best) { $best = $gain; $a, $b = $pair }
        }
    }
    if (-not $b) { throw 'no couple of haulers came' }
    foreach ($n in $names) { if ($n -notin $a, $b) { Only $n @() | Out-Null } }
    Note "the couple: $a and $b, +$best for each job side by side"
    Block-Of 'the proposal' {
        # Those who finish jobs side by side grow closer.
        Cmd 'tick rate 60' | Out-Null
        foreach ($round in 1..14) {
            foreach ($k in 1..24) { Cmd "summon minecraft:item $(2 + ($k % 5)).5 -60 $(8 + [math]::Floor($k / 5)).5 {Item:{id:`"minecraft:$(('cobblestone', 'dirt', 'sand', 'gravel', 'oak_log', 'coal', 'iron_ingot', 'wheat', 'bread', 'stick', 'clay_ball', 'brick')[$k % 12])`",count:1},Age:-32768}" | Out-Null }
            $t = Game-Time; Wait-Until { (Game-Time) -ge $t + 700 } 1400 60 | Out-Null
            Refresh $names
            $close = Bond-Of (Read-Camp) $a $b
            Note "round ${round}: the bond is $close"
            if ($close -ge 52) { break }
        }
        Cmd 'tick rate 20' | Out-Null
        Expect 'the couple is close' ($close -ge 50) "$close"
        $engaged = { (Told "$a and $b are engaged") -or (Told "$b and $a are engaged") }
        $days = 1
        while (-not (& $engaged) -and $days -lt 70) { Say "foundry debug days $days" | Out-Null; Ctl wait 25 | Out-Null; $days += 3 }
        Expect 'one proposes and they are engaged' (Wait-Until $engaged 60 5) "after $days days"
        Expect 'a hint names the wedding spot' (Wait-Until { Told 'Place a wedding spot' } 60 5)
        Note "thoughts of ${a}: $(Thoughts $a)"
        Open-Window "foundry menu $a social"; Away; Evidence-Shot 'wedding-1-engaged'; Close-Windows
    }
    Block-Of 'the wedding' {
        Cmd 'setblock 0 -60 9 foundry_settlements:wedding_spot' | Out-Null
        Try-Cmd 'time set 4000'
        Refresh $names
        Ctl wait 240 | Out-Null
        Camera 0.5 -58 2.5 0 20; Clean-Shot 'wedding-2-spot'
        Camera 1.5 -59 7.5 30 25; Clean-Shot 'wedding-2-spot-close'
        Ask "foundry wed $a $b" | Out-Null
        Camera 4.5 -57 3.5 35 22
        Expect 'it begins' (Wait-Until { Told 'The wedding of' } 1500 20)
        Ctl wait 200 | Out-Null
        foreach ($k in 1..3) { Clean-Shot "wedding-3-ceremony-$k"; Ctl wait 60 | Out-Null }
        Evidence-Shot 'wedding-3-letter'
        Note "status: $(foreach ($n in $names) { "${n}: $((Person (Read-Camp) $n).status | ConvertTo-Json -Compress -Depth 6)" })"
        Expect 'they are married' (Wait-Until { Told 'got married' } 2400 20)
        Clean-Shot 'wedding-4-married'
        $said = Thoughts $a
        Expect 'the pair takes the mood home' ($said -match 'Just married') $said
        $g = $names | Where-Object { $_ -notin $a, $b } | Where-Object { (Thoughts $_) -match 'Danced at a wedding' }
        Expect 'and so do the guests' (@($g).Count -ge 1) "$(@($g).Count) of $($names.Count - 2)"
        $camp = Read-Camp; $two = (Person $camp $a).id, (Person $camp $b).id
        $c = @($camp.social.couples | Where-Object { $_.a -in $two -and $_.b -in $two })
        Expect 'the save says married' ($c.Count -eq 1 -and $c[0].married) (Json $c)
        Open-Window "foundry menu $a social"; Away; Evidence-Shot 'wedding-5-social-tab'; Close-Windows
        Open-Window "foundry menu $a mood"; Pages 'wedding-6-mood-tab' 2; Close-Windows
    }
}
function Part-Party {
    $names = @(Colony 'Rosewood' 6)
    foreach ($n in $names) { Only $n @('haul') | Out-Null }
    Free-Hours $names
    Cmd 'setblock 0 -60 9 minecraft:campfire' | Out-Null
    Try-Cmd 'time set 4000'
    Ctl wait 260 | Out-Null
    Block-Of 'the party' {
        if ((Ask 'foundry party') -match 'no party yet; ask again in about \d+ hours') { Say 'foundry debug party due' | Out-Null; Ask 'foundry party' | Out-Null }
        Expect 'the letter names the host' (Wait-Until { Told 'is throwing a party!' } 300 10)
        Camera 4.5 -57 3.5 35 22
        Ctl wait 400 | Out-Null
        foreach ($k in 1..3) { Clean-Shot "party-1-$k"; Ctl wait 50 | Out-Null }
        $there = Count-Entity '@e[type=foundry_settlements:colonist,x=0,y=-60,z=9,distance=..8]'
        Expect 'they stand round the fire' ($there -ge 3) "$there of 6"
        Expect 'a second one at once is refused' ((Ask 'foundry party') -match 'already gathering')
        Expect 'it ends' (Wait-Until { -not (Read-Camp).social.gathering } 3000 200)
        Expect 'the next has to wait' ((Ask 'foundry party') -match 'ask again in about \d\d hours')
        $g = @($names | Where-Object { (Thoughts $_) -match 'Had fun at a party' })
        Expect 'the guests take the mood home' ($g.Count -ge 3) "$($g.Count) of 6"
        if ($g) { Open-Window "foundry menu $($g[0]) mood" }; Pages 'party-2-mood-tab' 2; Close-Windows
    }
}
function Part-Funeral {
    $names = @(Colony 'Rosewood' 6)
    $crew = Assign $names @('haul')
    $dead = $names | Where-Object { $_ -ne $crew['haul'] } | Select-Object -First 1
    $rest = @($names | Where-Object { $_ -ne $dead })
    Try-Cmd 'time set 4000'
    Block-Of 'the funeral' {
        Cmd 'setblock 0 -60 9 foundry_settlements:grave' | Out-Null
        Cmd "tp $(Selector $dead) 5.5 -60 6.5" | Out-Null
        Ctl wait 10 | Out-Null
        Cmd "kill $(Selector $dead)" | Out-Null
        Expect 'the body is laid to rest' (Wait-Until { Told "$dead was laid to rest" } 3000 20)
        $before = @{}; foreach ($n in $rest) { $before[$n] = Thoughts $n }
        Expect 'they gather at the grave' (Wait-Until { Told "gathers at the grave of $dead" } 2600 20)
        Evidence-Shot 'funeral-2-letter'
        Camera 4.5 -57 3.5 35 22; Ctl wait 100 | Out-Null
        foreach ($k in 1..3) { Clean-Shot "funeral-1-$k"; Ctl wait 60 | Out-Null }
        Expect 'it ends' (Wait-Until { -not (Read-Camp).social.gathering } 2400 200)
        $g = @($rest | Where-Object { (Thoughts $_) -match 'Said a proper farewell' })
        Expect 'the mourners take their leave' ($g.Count -ge 3) "$($g.Count) of $($rest.Count)"
        if ($g.Count) { Note "before: $($before[$g[0]])"; Note "after: $(Thoughts $g[0])" }
        Expect 'one funeral each' (-not (Read-Camp).social.funerals)
    }
    Block-Of 'the fight' {
        $able = @($rest | Where-Object { (Ruled-Out $_) -notmatch 'violence' })
        if ($able.Count -lt 2) { throw 'nobody to fight' }
        $a = $able[0]; $b = $able[1]
        Cmd "tp $(Selector $a) -6.5 -60 12.5" | Out-Null; Cmd "tp $(Selector $b) -4.5 -60 12.5" | Out-Null
        Ctl wait 20 | Out-Null
        $was = @((Health-Of (Selector $a)), (Health-Of (Selector $b)))
        Ask "foundry brawl $a $b" | Out-Null
        Expect 'the letter names both' (Wait-Until { Told "$a started a fight with $b!" } 100 5)
        Evidence-Shot 'fight-1-letter'
        foreach ($k in 1..6) {
            $p = Entity-Pos (Selector $a); $q = Entity-Pos (Selector $b)
            if ($p -and $q) { Aim (($p[0] + $q[0]) / 2) -58 (($p[2] + $q[2]) / 2 - 4) @((($p[0] + $q[0]) / 2), -59.2, (($p[2] + $q[2]) / 2)) }
            Clean-Shot "fight-1-$k"; Ctl wait 15 | Out-Null
        }
        Expect 'it ends' (Wait-Until { (Told 'cleared the air') -or (Told 'angrier than before') } 900 10)
        $now = @((Health-Of (Selector $a)), (Health-Of (Selector $b)))
        Expect 'both live, at least one of them bruised' ($now[0] -gt 0 -and $now[1] -gt 0 -and ($now[0] -lt $was[0] -or $now[1] -lt $was[1])) "$($was -join ' and '), then $($now -join ' and ')"
        Note "bonds: $(Bond-Of (Read-Camp) $a $b)"
        Evidence-Shot 'fight-2-letter'
        Open-Window "foundry menu $b social"; Away; Evidence-Shot 'fight-3-social-tab'; Close-Windows
        Note "$a thinks: $(Thoughts $a)"; Note "$b thinks: $(Thoughts $b)"
    }
}

# ---------------------------------------------------------------------------------------------------------- #912

$commsTabs = "ui.$fs.factions_title", "ui.$fs.tab_caravans", "ui.$fs.quests_tab", "ui.$fs.comms_tab"
function Fuel([int] $x, [int] $y, [int] $z) {
    Hold 'minecraft:coal_block 16'
    Go ($x + 0.5) $y ($z - 1.5) 0 45
    Ctl wait 10 | Out-Null
    foreach ($k in 1..8) { Ctl interact $x $y $z | Out-Null; Ctl wait 4 | Out-Null }
    Hold 'minecraft:air'
    Close-Windows
}
# A generator, a console and a beacon on one cable east of the store, and three tubes under the sky.
function Signal-Hill {
    Say 'foundry config power_enabled true' | Out-Null
    Cmd 'setblock 7 -60 10 foundry_settlements:combustion_generator_lv[facing=east]' | Out-Null
    Cmd 'fill 8 -60 10 12 -60 10 foundry_settlements:tin_cable_4x' | Out-Null
    Cmd 'setblock 11 -60 11 foundry_settlements:radio_telegraph' | Out-Null
    Cmd 'setblock 9 -60 9 foundry_settlements:trade_beacon' | Out-Null
    foreach ($x in 14, 15, 16) { Cmd "setblock $x -60 8 foundry_settlements:launch_tube" | Out-Null }
}
function Use-Console { Go 11.5 -60 13.5 180 40; Ctl wait 10 | Out-Null; Ctl interact 11 -60 11 | Out-Null; Wait-Until { (Screen-Name) -ne 'playing' } 60 5 | Out-Null; Ctl wait 30 | Out-Null }
function Faction-Of($camp, [string] $status) { @($camp.factions.list | Where-Object { $_.status -eq $status }) }
function Part-Console {
    $names = @(Colony 'Beacon_Hill' 3 'normal')
    foreach ($n in $names) { Only $n @() | Out-Null }
    Signal-Hill
    Block-Of 'without power' {
        Ctl wait 60 | Out-Null
        Use-Console
        Expect 'the console says it has no power' ((Screen-Name) -eq 'playing' -and (Told 'The Signal Console has no power.')) (Screen-Name)
        $said = Ask "foundry comms call $((Faction-Of (Read-Camp) 'Neutral')[0].name -replace ' ', '_')"
        Expect 'nor by command' ($said -match 'no power') $said
    }
    Block-Of 'with power' {
        Fuel 7 -60 10
        Camera 13.5 -57 4.5 20 22; Ctl wait 60 | Out-Null; Clean-Shot 'console-1-hill'
        Camera 12.5 -59 13.5 160 25; Clean-Shot 'console-1-close'
        Camera 9.5 -59 6.5 0 25; Clean-Shot 'console-1-beacon'
        Camera 15.5 -58 4.5 0 25; Clean-Shot 'console-1-tubes'
        $rows = Ask 'foundry factions list'
        $script:f = @((Read-Camp).factions.list)
        Note "factions: $(($f | ForEach-Object { "$($_.id) $($_.name) $($_.status) $($_.goodwill)" }) -join '; ')"
        $script:friend = @($f | Where-Object { $_.status -eq 'Neutral' })[0]
        Use-Console
        Expect 'the console opens the Comms tab' ((Screen-Name) -ne 'playing') (Screen-Name)
        Pages 'console-2-tab' 5
        Close-Windows
    }
    Block-Of 'a caravan by radio' {
        Use-Console
        Say 'foundry debug press Caravan 0' | Out-Null
        Ctl wait 20 | Out-Null
        Expect 'the button calls a caravan' (Heard 'will send a caravan within a day.')
        Away; Evidence-Shot 'console-3-called'
        Close-Windows
        $c = Read-Camp
        $now = @($c.factions.list | Where-Object { $_.id -eq $c.trade.called.faction })[0]
        $was = @($f | Where-Object { $_.id -eq $c.trade.called.faction })[0]
        Expect 'it costs 15 goodwill' ([math]::Abs($was.goodwill - $now.goodwill - 15) -lt 1.5) "$($was.name): $($was.goodwill) to $($now.goodwill)"
        $said = Ask "foundry comms call $($now.name -replace ' ', '_')"
        Expect 'a second one is refused' ($said -match 'still on its way') $said
        Sprint 24000
        Expect 'the caravan comes' ([bool]((Read-Camp).trade.caravan) -or ((Chat-Text) -match 'A caravan of .+ came to')) "$(Json (Read-Camp).trade.called)"
        Evidence-Shot 'console-4-caravan-letter'
    }
    Block-Of 'a load by hand' {
        Fuel 7 -60 10; Ctl wait 60 | Out-Null
        Say 'foundry comms load minecraft:wheat 32' | Out-Null
        Say 'foundry comms want minecraft:iron_ingot 8' | Out-Null
        Use-Console; Away; foreach ($k in 1..3) { Ctl scroll-at 300 200 -5 | Out-Null; Ctl wait 10 | Out-Null }; Evidence-Shot 'console-5-desk'; Close-Windows
        Say 'foundry comms clear' | Out-Null
    }
}
function Part-Aid {
    $names = @(Colony 'Beacon_Hill' 5 'normal')
    foreach ($n in $names) { Only $n @() | Out-Null }
    Signal-Hill; Fuel 7 -60 10
    Raid-Ground
    $f = @((Read-Camp).factions.list | Where-Object { $_.status -eq 'Neutral' })[0]
    $word = $f.name -replace ' ', '_'
    Block-Of 'fighters of an ally' {
        Say "foundry goodwill $word 95" | Out-Null
        Expect 'none come without a raid' ((Ask "foundry comms aid $word") -match 'No raid is going on')
        Raid 'barbarian 8'
        Use-Console; Away; Evidence-Shot 'aid-1-tab'
        Say 'foundry debug press Aid 0' | Out-Null
        Ctl wait 10 | Out-Null
        Expect 'the button calls them' (Heard 'fighters.')
        Close-Windows
        Expect 'they come to help' (Wait-Until { Told 'have come to help.' } 1600 20)
        $g = @((Read-Camp).trade.guests | Where-Object { "$($_.role)" -match 'Fighter' -or (Json $_.role) -match 'Fighter' })
        Expect 'three to six of them' ($g.Count -ge 3 -and $g.Count -le 6) "$($g.Count)"
        foreach ($k in 1..5) {
            $p = $g | ForEach-Object { $q = Entity-Pos (Uuid-Text $_.uuid); if ($q) { , $q } } | Select-Object -First 1
            if ($p) { $q = @($p); Aim ($q[0] + 6) -56 ($q[2] + 6) @($q[0], -59, $q[2]); Clean-Shot "aid-2-fighters-$k" }
            Ctl wait 80 | Out-Null
        }
        Note "state: $(Raid-State)"
        Expect 'the same ally is tired for two days' ((Ask "foundry comms aid $word") -match 'not long ago')
        $n = @((Read-Camp).factions.list | Where-Object { $_.id -eq $f.id })[0]
        Expect 'it cost 20 goodwill' ([math]::Abs(95 - $n.goodwill - 20) -lt 2) "$($n.goodwill)"
        Expect 'raiders fall to them' (Wait-Until { $st = Raid-State; ($st -notmatch ' of 8') -or ($st -match '(\d+) of 8' -and [int]$Matches[1] -lt 8) } 2400 40) (Raid-State)
        Say 'foundry raid end' | Out-Null
    }
}
function Part-Ship {
    $names = @(Colony 'Beacon_Hill' 4 'normal')
    foreach ($n in $names) { Only $n @() | Out-Null }
    foreach ($k in 1..6) { Stock 'foundry_settlements:silver' 99 }
    foreach ($i in @('minecraft:wheat', 64), @('minecraft:iron_ingot', 64), @('minecraft:leather', 64)) { Stock $i[0] $i[1] }
    Signal-Hill
    Block-Of 'the ship' {
        Say 'foundry event fire airship_trader' | Out-Null
        Expect 'the letter names the console' (Wait-Until { Told 'A sky-merchant is passing overhead.' } 200 10)
        Use-Console
        Expect 'nothing answers without power' ((Screen-Name) -eq 'playing')
        Close-Windows
        Fuel 7 -60 10
        Ctl wait 60 | Out-Null
        $c = (Read-Camp).trade.caravan
        Note "ship: $(Json $c)"
        Use-Console
        Pages 'ship-1-trade' 3
        Close-Windows
    }
    Block-Of 'a deal' {
        $o = @($c.offers | Where-Object { $_.left -gt 0 })[0]
        Note "offers: $(Json $c.offers)"
        $silver = Held 'foundry_settlements:silver'
        Use-Console; Away
        # The ">" of the first ware and Accept.
        Ctl click-at 433 209 | Out-Null; Ctl wait 10 | Out-Null
        Evidence-Shot 'ship-2-cart'
        Say 'foundry debug press Accept' | Out-Null
        Ctl wait 40 | Out-Null
        Evidence-Shot 'ship-3-accepted'
        Close-Windows
        $paid = $silver - (Held 'foundry_settlements:silver')
        Note "silver $silver, paid $paid"
        Camera 9.5 -56 3.5 0 25
        Expect 'a pod comes down' (Wait-Until { Told 'A cargo pod landed at' } 400 2)
        foreach ($k in 1..4) { Clean-Shot "ship-4-pod-$k"; Ctl wait 4 | Out-Null }
        Expect 'the letter names what came' (Wait-Until { Told 'A cargo pod landed at' } 300 10)
        Evidence-Shot 'ship-5-letter'
        Expect 'the goods are in the store' ($paid -ne 0) "paid $paid; $(Items $store)"
    }
}

# ---------------------------------------------------------------------------------------------------------- #915

function Quest-Of($camp, [int] $id) { @($camp.quest_board.list | Where-Object { $_.id -eq $id })[0] }
function Board-Shot([string] $label, [int] $pages = 2) { Open-Window 'foundry menu'; Hall-Tab 'Quests'; Pages $label $pages; Close-Windows }
# Puts a quest on the board and returns its number.
function Offer([string] $kind) {
    $said = Say "foundry quest offer $kind"
    if ($said -notmatch 'Quest #(\d+)') { throw "No $kind offered: $said" }
    [int] $Matches[1]
}
function Part-Stash {
    $names = @(Colony 'Fernwick' 5 'easy')
    foreach ($n in $names) { Only $n @() | Out-Null }
    Block-Of 'the board' {
        $script:id = Offer 'stash'
        $script:vein = Offer 'vein'
        Expect 'the offer is a letter' (Wait-Until { Told 'New quest: Guarded stash.' } 60 5)
        Ask 'foundry quest' | Out-Null
        Board-Shot 'stash-1-board'
        Open-Window 'foundry menu'; Hall-Tab 'Quests'
        Say 'foundry debug press Custom 0' | Out-Null; Ctl wait 20 | Out-Null
        Expect 'the button accepts it' (Heard 'Quest accepted: Guarded stash.')
        Away; Evidence-Shot 'stash-2-accepted'; Close-Windows
        Say "foundry quest decline $vein" | Out-Null
        Expect 'the other is declined' (Wait-Until { Told 'Quest declined: Rich vein.' } 60 5)
    }
    Block-Of 'its place' {
        $c = Read-Camp; $q = Quest-Of $c $id
        $p = @($q.site.pos)
        $away = [math]::Max([math]::Abs($p[0]), [math]::Abs($p[2] + 5))
        Note "stash: $(Json $q)"
        Expect 'at least 96 blocks from the land' ($away -ge 96) "$away"
        Expect 'nothing stands there yet' (-not $q.site.built)
        Go ($p[0] + 0.5) -50 ($p[2] - 20.5) 0 30
        Expect 'it is built when somebody comes' (Wait-Until { (Quest-Of (Read-Camp) $id).site.built } 600 20)
        $script:q = Quest-Of (Read-Camp) $id; $p = @($q.site.pos)
        foreach ($k in 0..3) {
            $a = $k * [math]::PI / 2
            Aim ($p[0] + 12 * [math]::Cos($a)) -53 ($p[2] + 12 * [math]::Sin($a)) @(($p[0] + 0.5), -59, ($p[2] + 0.5)); Clean-Shot "stash-3-place-$k"
        }
        $script:p = $p
    }
    Block-Of 'driving the guards off' {
        $script:foes = "@e[x=$($p[0]),y=-60,z=$($p[2]),distance=..24,type=!player,type=!item,type=!item_frame,type=!armor_stand]"
        Note "$(Count-Entity $foes) beside the goods"
        Expect 'guards stand there' ((Count-Entity $foes) -ge 2) "$(Count-Entity $foes)"
        Cmd "kill $foes" | Out-Null
        Go ($p[0] + 0.5) -60 ($p[2] - 6.5) 0 15
        Expect 'the quest is done' (Wait-Until { Told 'Quest done: Guarded stash.' } 800 20)
        Evidence-Shot 'stash-4-goods'
        Expect 'the goods lie there' ((Count-Entity "@e[type=item,x=$($p[0]),y=-60,z=$($p[2]),distance=..12]") -gt 0)
        Aim ($p[0] + 12) -53 ($p[2]) @(($p[0] + 0.5), -59, ($p[2] + 0.5)); Clean-Shot 'stash-5-cleared'
    }
    Block-Of 'the reward' {
        Go 0.5 -60 -4.5 0 20
        Board-Shot 'stash-6-choose'
        $silver = Held 'foundry_settlements:silver'
        Open-Window 'foundry menu'; Hall-Tab 'Quests'
        Say 'foundry debug press Custom 0' | Out-Null; Ctl wait 40 | Out-Null
        Expect 'the picked reward is on its way' (Heard 'Reward on its way')
        Close-Windows
        Expect 'and comes' (Wait-Until { Told 'Reward for Guarded stash' } 200 10)
        Evidence-Shot 'stash-7-reward'
        $now = Held 'foundry_settlements:silver'
        Expect 'the silver is in the store' ($now -gt $silver) "$silver to $now"
        Expect 'the board is empty' ((Ask 'foundry quest') -match 'Nobody has asked for help')
        Aim ($p[0] + 12) -53 ($p[2]) @(($p[0] + 0.5), -59, ($p[2] + 0.5))
        Expect 'the place is gone and the ground as before' (Wait-Until { $script:left = @(Try-Count-Blocks $p); $script:left[0] -eq 0 } 600 60) "$($script:left[0]) of $($script:left[1]) columns differ"
        Clean-Shot 'stash-8-gone'
    }
}
# Columns of the 17x17 round a place on the flat world where grass or the air over it is missing.
function Try-Count-Blocks($p) {
    $bad = 0
    foreach ($dx in -8..8) { foreach ($dz in -8..8) { if ($dx % 2 -or $dz % 2) { continue }; if (-not (Is-Block "$($p[0] + $dx) -61 $($p[2] + $dz)" 'minecraft:grass_block') -or -not (Is-Block "$($p[0] + $dx) -60 $($p[2] + $dz)" 'minecraft:air')) { $bad++ } } }
    $bad, 81
}
function Part-Trade {
    $names = @(Colony 'Fernwick' 5 'easy')
    foreach ($n in $names) { Only $n @() | Out-Null }
    Block-Of 'goods wanted' {
        $script:id = Offer 'trade'
        $script:q = Quest-Of (Read-Camp) $id
        $want = $q.kind.Trade
        Note "trade: $(Json $q)"
        Stock $want.item ([int] $want.count + 5)
        Board-Shot 'trade-1-offer' 1
        Say "foundry quest accept $id" | Out-Null
        $had = Held $want.item
        $said = Say "foundry quest send $id $($names[1])"
        Ctl wait 40 | Out-Null
        $c = Read-Camp
        Expect 'a courier is on the road' (@($c.caravans).Count -eq 1) (Json $c.caravans)
        Expect 'with the goods' (($had - (Held $want.item)) -eq [int] $want.count) "$had to $(Held $want.item)"
        Board-Shot 'trade-2-courier' 1
        Open-Window 'foundry menu'; Hall-Tab 'Caravans'; Away; Evidence-Shot 'trade-3-caravan'; Close-Windows
        foreach ($k in 1..6) { if (Told 'Quest done: Goods wanted.') { break }; Sprint 8000 }
        Expect 'the goods arrive' (Heard 'Quest done: Goods wanted.')
        Board-Shot 'trade-4-choose' 1
        $f = [int] $q.asker
        $was = @((Read-Camp).factions.list | Where-Object { $_.id -eq $f })[0].goodwill
        $k = 1 + [array]::IndexOf(@($q.rewards | ForEach-Object { [bool] $_.goodwill }), $true)
        Say "foundry quest claim $id $k" | Out-Null
        Ctl wait 40 | Out-Null
        $is = @((Read-Camp).factions.list | Where-Object { $_.id -eq $f })[0].goodwill
        Expect 'their goodwill grows by the reward' ([math]::Abs($is - $was - $q.rewards[$k - 1].goodwill) -lt 1.5) "$was to $is, promised $($q.rewards[$k - 1].goodwill)"
        Evidence-Shot 'trade-5-reward'
    }
}
function Part-Mast {
    $names = @(Colony 'Fernwick' 5 'easy')
    foreach ($n in $names) { Only $n @() | Out-Null }
    Block-Of 'a mast' {
        $script:id = Offer 'mast'
        $q = Quest-Of (Read-Camp) $id
        Note "mast: $(Json $q)"
        Expect 'it starts by itself' ($q.state -eq 'Active')
        Board-Shot 'mast-1-board' 1
        Open-Window 'foundry menu'; Away; Evidence-Shot 'mast-2-overview'; Close-Windows
        $p = @($q.site.pos)
        Go ($p[0] + 0.5) -50 ($p[2] - 20.5) 0 30
        Expect 'the mast stands when somebody comes' (Wait-Until { (Quest-Of (Read-Camp) $id).site.built } 600 20)
        $q = Quest-Of (Read-Camp) $id; $p = @($q.site.pos)
        Aim ($p[0] + 13) -52 ($p[2] + 9) @(($p[0] + 0.5), -57, ($p[2] + 0.5)); Clean-Shot 'mast-3-place'
        Aim ($p[0] - 9) -54 ($p[2] - 11) @(($p[0] + 0.5), -57, ($p[2] + 0.5)); Clean-Shot 'mast-3-back'
        $core = @($q.site.marks | Where-Object { $_[1] -eq 'minecraft:lodestone' })[0]
        Note "core: $(Json $core)"
        Cmd "setblock $($core[0] -join ' ') minecraft:air destroy" | Out-Null
        Expect 'breaking its core ends it' (Wait-Until { (Chat-Text) -match 'Quest done: (Frost|Heat|Dread) mast' } 400 20)
        Clean-Shot 'mast-4-broken'
        Go 0.5 -60 -4.5 0 20; Ctl wait 200 | Out-Null
        Aim ($p[0] + 13) -52 ($p[2] + 9) @(($p[0] + 0.5), -57, ($p[2] + 0.5))
        Expect 'once everybody has left the ground is as before' (Wait-Until { (Try-Count-Blocks $p)[0] -eq 0 } 600 60) "$((Try-Count-Blocks $p)[0]) columns differ"
        Clean-Shot 'mast-4-gone'
    }
    Block-Of 'a vein' {
        $v = Offer 'vein'
        Say "foundry quest accept $v" | Out-Null
        $p = @((Quest-Of (Read-Camp) $v).site.pos)
        Go ($p[0] + 0.5) -50 ($p[2] - 20.5) 0 30
        Expect 'the outcrop stands when somebody comes' (Wait-Until { (Quest-Of (Read-Camp) $v).site.built } 600 20)
        $q = Quest-Of (Read-Camp) $v; $p = @($q.site.pos)
        Aim ($p[0] + 10) -54 ($p[2] + 8) @(($p[0] + 0.5), -59, ($p[2] + 0.5)); Clean-Shot 'mast-5-vein'
        foreach ($m in $q.site.marks) { Cmd "setblock $($m[0] -join ' ') minecraft:air destroy" | Out-Null }
        Expect 'mined out, it is done' (Wait-Until { Told 'Quest done: Rich vein.' } 400 20)
    }
}

# ---------------------------------------------------------------------------------------------------------- #919

function Overview([string] $label) { Open-Window 'foundry menu'; Away; Evidence-Shot $label; Close-Windows }
function Ripeness([string[]] $cells, [string] $crop = 'minecraft:wheat') { $sum = 0; foreach ($at in $cells) { foreach ($a in 7..0) { if (Is-Block $at "$crop[age=$a]") { $sum += $a; break } } }; $sum }
function Row-Of([int] $z, [int] $y = -60, [int] $from = 20, [int] $to = 27) { foreach ($x in $from..$to) { "$x $y $z" } }
# Farmland under the open sky with water beside it, on the soil named.
function Bed([int] $z, [string] $soil, [string] $crop = 'minecraft:wheat') {
    Cmd "fill 20 -62 $z 27 -62 $z $soil" | Out-Null
    Cmd "fill 20 -61 $($z + 1) 27 -61 $($z + 1) minecraft:water" | Out-Null
    Cmd "fill 20 -61 $z 27 -61 $z minecraft:farmland[moisture=7]" | Out-Null
    Cmd "fill 20 -60 $z 27 -60 $z $crop[age=0]" | Out-Null
}
function Fast([int] $ticks, [int] $speed = 120) { Cmd "gamerule random_tick_speed $speed" | Out-Null; Sprint $ticks; Cmd 'gamerule random_tick_speed 0' | Out-Null }
function Outdoors { $t = (Cmd 'foundry temp').chat -join ' '; Note "temp: $t"; if ($t -match '(-?\d+(?:\.\d+)?)') { [double] $Matches[1] } else { throw "No temperature: $t" } }
function Part-Year {
    $names = @(Colony 'Fourfields' 2)
    Cmd 'gamerule random_tick_speed 0' | Out-Null
    $row = Row-Of 12
    $seen = @{}
    # Noon of the third day of each season (five days each).
    foreach ($s in @('Spring', 2), @('Summer', 7), @('Autumn', 12), @('Winter', 17)) {
        Block-Of $s[0] {
            Cmd "time set $($s[1] * 24000 + 6000)" | Out-Null
            Ctl wait 250 | Out-Null
            $list = Ask 'foundry event list'
            Expect "it is $($s[0]), day 3 of 5" ($list -match "Season: $($s[0]), day 3 of 5")
            Bed 12 'minecraft:dirt'
            Go 0.5 -60 -4.5 0 20
            $seen[$s[0]] = Outdoors
            Overview "year-$($s[0].ToLower())-overview"
            Fast 60 1000
            $grown = Ripeness $row
            Note "$($s[0]): $($seen[$s[0]]) C, wheat grew $grown stages in 8 plants"
            if ($s[0] -eq 'Winter') {
                Expect 'the frost stops the crops' ($grown -eq 0) "$grown"
                Expect 'but they live' (@($row | Where-Object { Is-Block $_ 'minecraft:wheat[age=0]' }).Count -eq 8)
                Go 23.5 -58 8.5 0 25; Clean-Shot 'year-winter-field'
            } else { Expect 'crops grow' ($grown -gt 0) "$grown" }
        }
    }
    Expect 'summer is warmest and winter far below frost' ($seen.Summer -gt $seen.Spring -and $seen.Summer -gt $seen.Autumn -and $seen.Winter -lt 0) "$(Json $seen)"
    Block-Of 'the rules' {
        Say 'foundry config winter_crop_freeze false' | Out-Null
        Bed 12 'minecraft:dirt'; Ctl wait 60 | Out-Null; Fast 60 1000
        Note "winter_crop_freeze off: $(Ripeness $row) stages"
        Say 'foundry config winter_crop_freeze true' | Out-Null
        Say 'foundry config seasonal_temperature false' | Out-Null
        Ctl wait 60 | Out-Null
        $t = Outdoors
        Expect 'without the season swing winter is mild' ($t -gt $seen.Winter + 15) "$t"
        Say 'foundry config seasonal_temperature true' | Out-Null
        Cmd "time set $(20 * 24000 + 6000)" | Out-Null; Ctl wait 250 | Out-Null
        Bed 12 'minecraft:dirt'; Fast 60 1000
        Expect 'the next spring crops grow again' ((Ask 'foundry event list') -match 'Season: Spring' -and (Ripeness $row) -gt 0) "$(Ripeness $row)"
    }
}
function Part-Soil {
    $names = @(Colony 'Fourfields' 2)
    Cmd 'gamerule random_tick_speed 0' | Out-Null
    Cmd "time set $(7 * 24000 + 6000)" | Out-Null
    Block-Of 'four beds' {
        Bed 10 'minecraft:coarse_dirt'; Bed 13 'minecraft:dirt'; Bed 16 'minecraft:podzol'
        Cmd 'fill 20 -61 19 27 -61 19 foundry_settlements:rich_loam' | Out-Null
        Cmd 'fill 20 -60 19 27 -60 19 minecraft:wheat[age=0]' | Out-Null
        Camera 24.5 -55 6.5 0 35; Clean-Shot 'soil-1-sown'
        $sum = @{ 10 = 0; 13 = 0; 16 = 0; 19 = 0 }
        foreach ($k in 1..16) {
            foreach ($z in 10, 13, 16, 19) { Cmd "fill 20 -60 $z 27 -60 $z minecraft:wheat[age=0]" | Out-Null }
            Fast 60 1000
            foreach ($z in 10, 13, 16, 19) { $sum[$z] += Ripeness (Row-Of $z) }
            if ($k -eq 1) { Camera 24.5 -55 6.5 0 35; Clean-Shot 'soil-2-grown' }
        }
        Note "stages grown by 128 plants: coarse dirt $($sum[10]), dirt $($sum[13]), podzol $($sum[16]), Rich Loam $($sum[19])"
        Expect 'poor soil is slower than plain, rich soil and Rich Loam faster' ($sum[10] -lt $sum[13] -and $sum[13] -lt $sum[16] -and $sum[13] -lt $sum[19])
        Camera 26.5 -58 17.5 45 35; Clean-Shot 'soil-3-loam-close'
    }
    Block-Of 'Rich Loam in hand and by recipe' {
        Go 24.5 -60 21.5 180 30
        Hold 'foundry_settlements:rich_loam 16'; Ctl wait 10 | Out-Null; Evidence-Shot 'soil-4-in-hand'; Hold 'minecraft:air'
        Craft-Shot 'soil-5-recipe' 'rich_loam' @('minecraft:dirt', 'minecraft:bone_meal')
    }
}
# Shows a crafting table with the ingredients the recipe book fills in, and takes the result.
function Craft-Shot([string] $label, [string] $what, [string[]] $goods) {
    Try-Cmd 'clear @s'
    foreach ($g in $goods) { Cmd "give @s $g 64" | Out-Null }
    Note "$what recipe: $((Get-Content -LiteralPath (Join-Path $PSScriptRoot "../../data/foundry_settlements/recipe/$what.json") -Raw) -replace '\s+', ' ')"
    Say "recipe give @s foundry_settlements:$what" | Out-Null
    Try-Cmd 'clear @s'
}
function Greenhouse {
    Say 'foundry config power_enabled true' | Out-Null
    foreach ($x in 18, 19) { Cmd "setblock $x -60 $(if ($x -eq 18) { 11 } else { 9 }) foundry_settlements:combustion_generator_lv[facing=$(if ($x -eq 18) { 'east' } else { 'south' })]" | Out-Null }
    Cmd 'setblock 19 -60 10 foundry_settlements:tin_cable_4x' | Out-Null
    Cmd 'fill 19 -60 11 27 -60 11 foundry_settlements:tin_cable_4x' | Out-Null
    Cmd 'fill 21 -60 12 26 -60 12 foundry_settlements:hydroponic_basin' | Out-Null
    Cmd 'setblock 23 -60 10 foundry_settlements:sun_lamp' | Out-Null
    # A roof of stone on glass, so nothing but the lamp lights the basins.
    Cmd 'fill 20 -56 8 28 -56 15 minecraft:smooth_stone' | Out-Null
    Cmd 'fill 20 -60 15 28 -57 15 minecraft:glass' | Out-Null
    Cmd 'fill 28 -60 8 28 -57 15 minecraft:glass' | Out-Null
}
$basins = foreach ($x in 21..26) { "$x -59 12" }
function Plant { Cmd 'fill 21 -59 12 26 -59 12 minecraft:wheat[age=0]' | Out-Null }
function Meter([string] $at) {
    Cmd 'item replace entity @s weapon.mainhand with foundry_settlements:multimeter' | Out-Null
    $p = $at -split ' '
    Ctl interact $p[0] $p[1] $p[2] up | Out-Null; Ctl wait 15 | Out-Null
    Hold 'minecraft:air'
    ((Chat-Text) -split 'Basin|Lamp')[-1]
}
function Part-Basin {
    $names = @(Colony 'Fourfields' 3)
    Cmd 'gamerule random_tick_speed 0' | Out-Null
    Cmd "time set $(7 * 24000 + 6000)" | Out-Null
    Greenhouse
    Cmd 'give @s foundry_settlements:battery_lv 1' | Out-Null
    Bed 20 'minecraft:dirt'
    Block-Of 'before the power' {
        Plant; Fast 60 1000
        Expect 'the lamp is dark' (Is-Block '23 -60 10' 'foundry_settlements:sun_lamp[lit=false]')
        Expect 'nothing grows in a dead basin' ((Ripeness $basins) -eq 0) "$(Ripeness $basins)"
        Camera 24.5 -58 5.5 0 20; Clean-Shot 'basin-1-dark'
    }
    Block-Of 'powered at noon' {
        Fuel 18 -60 11; Fuel 19 -60 9
        Ctl wait 200 | Out-Null
        Camera 24.5 -58 5.5 0 20; Clean-Shot 'basin-2-lit'
        Camera 24.5 -58 14.5 160 35; Clean-Shot 'basin-2-close'
        Expect 'the lamp is lit' (Is-Block '23 -60 10' 'foundry_settlements:sun_lamp[lit=true]')
        Note "power: $(Say 'foundry debug power')"
        $in = 0; $out = 0
        foreach ($k in 1..3) {
            Plant; Bed 20 'minecraft:dirt'; Fast 40 1000
            $in += Ripeness $basins; $out += Ripeness (Row-Of 20 -60 21 26)
            if ($k -eq 1) { Camera 24.5 -58 5.5 0 20; Clean-Shot 'basin-3-grown' }
        }
        Note "18 plants each: basins under the lamp $in stages, moist farmland in the sun $out"
        Expect 'the basins are far faster' ($in -gt 1.5 * $out) "$in against $out"
    }
    Block-Of 'in midwinter' {
        # Crops learn the weather every 200 ticks.
        Cmd "time set $(17 * 24000 + 6000)" | Out-Null; Ctl wait 250 | Out-Null
        Plant; Bed 20 'minecraft:dirt'; Fast 60 1000
        $in = Ripeness $basins; $out = Ripeness (Row-Of 20 -60 21 26)
        Expect 'the lamp keeps the crops growing while the field stands still' ($in -gt 0 -and $out -eq 0) "$in in the basins, $out outside"
        Camera 24.5 -58 5.5 0 20; Clean-Shot 'basin-4-winter'
        Plant
        Cmd "time set $(17 * 24000 + 18000)" | Out-Null; Ctl wait 250 | Out-Null
        Camera 24.5 -58 5.5 0 20; Clean-Shot 'basin-5-night'
        Fast 60 1000
        Note "at night: $(Ripeness $basins) stages in the basins"
    }
    Block-Of 'a farmer at the basins' {
        Cmd "time set $(7 * 24000 + 2000)" | Out-Null
        Cmd 'fill 21 -59 12 26 -59 12 minecraft:wheat[age=7]' | Out-Null
        Say 'foundry zone farm 21 -60 12 26 -60 12' | Out-Null
        $crew = Assign $names @('farm')
        $had = Held 'minecraft:wheat'
        $done = Wait-Until { @($basins | Where-Object { Is-Block $_ 'minecraft:wheat[age=7]' }).Count -eq 0 } 2400 20
        Expect 'the farmer harvests the basins' $done
        Expect 'and sows them again' (Wait-Until { @($basins | Where-Object { Is-Block $_ 'minecraft:air' }).Count -eq 0 } 2400 20)
        Camera 24.5 -58 5.5 0 20; Clean-Shot 'basin-6-farmer'
        Only $crew.farm @() | Out-Null
    }
    Block-Of 'an outage' {
        Plant
        Cmd 'setblock 20 -60 11 minecraft:air' | Out-Null
        Sprint 17000
        Expect 'after 14 minutes every crop still stands' (@($basins | Where-Object { Is-Block $_ 'minecraft:air' }).Count -eq 0)
        Sprint 7500
        $gone = @($basins | Where-Object { Is-Block $_ 'minecraft:air' }).Count
        Expect 'after 20 minutes they have wilted' ($gone -eq 6) "$gone of 6"
        Camera 24.5 -58 5.5 0 20; Clean-Shot 'basin-7-wilted'
    }
    Block-Of 'the build menu' {
        Open-Window 'foundry menu build_1'; Evidence-Shot 'basin-8-menu'
        Say 'foundry debug pick block__foundry_settlements__hydroponic_basin' | Out-Null; Ctl wait 20 | Out-Null; Evidence-Shot 'basin-8-menu-basin'; Close-Windows
    }
}

# ---------------------------------------------------------------------------------------------------------- #926

function Ash-Of($camp, [string] $name) { $c = Person $camp $name; if ($null -ne $c.ash) { [double] $c.ash } else { 0.0 } }
function Mood-Of([string] $name) { $t = Thoughts $name; Note "$name thinks: $t"; $t }
function Part-Jade {
    if (-not (Test-Path "$build\mod_jade.dll")) { throw 'needs the Jade build' }
    # Jade's Narrate Target key says the box's text, and the game keeps what its narrator was asked to say.
    Ctl options-set narrator 3 | Out-Null
    $names = @(Colony 'Fourfields' 2)
    Cmd 'gamerule random_tick_speed 0' | Out-Null
    Cmd "time set $(7 * 24000 + 6000)" | Out-Null
    Greenhouse; Plant
    Block-Of 'the soils' {
        Bed 20 'minecraft:coarse_dirt'; Bed 23 'minecraft:dirt'; Bed 26 'minecraft:podzol'
        Cmd 'fill 20 -61 29 27 -61 29 foundry_settlements:rich_loam' | Out-Null
        Cmd 'fill 20 -60 29 26 -60 29 minecraft:wheat[age=3]' | Out-Null
        foreach ($b in @(20, 'coarse', 0, 70), @(23, 'dirt', 0, 100), @(26, 'podzol', 0, 140), @(29, 'loam', 42, 140)) {
            Look-Shot "jade-1-$($b[1])" 24 -60 $b[0] 0.06 'minecraft:wheat' "Growth: $($b[2])%.*Fertility $($b[3])%"
        }
        Look-Shot 'jade-1-loam-bare' 27 -61 29 1 'foundry_settlements:rich_loam' 'Rich Loam.*Fertility 140%'
    }
    Block-Of 'basin and lamp' {
        Look-Shot 'jade-2-basin-dead' 24 -59 12 0.06 'minecraft:wheat' 'Basin has no power.*Fertility 0%'
        Fuel 18 -60 11; Fuel 19 -60 9; Ctl wait 200 | Out-Null
        Look-Shot 'jade-2-basin-lit' 24 -59 12 0.06 'minecraft:wheat' 'Growth: 0%.*Fertility 280%'
        Look-Shot 'jade-2-basin-block' 24 -60 12 0.5 'foundry_settlements:hydroponic_basin' 'Hydroponic Basin.*Fertility 280%'
    }
}
function Read-Box {
    $before = @((Ctl narration | ConvertFrom-Json).recent) -join "`n"
    Ctl key 'key.keyboard.keypad.5' down | Out-Null; Ctl wait 4 | Out-Null; Ctl key 'key.keyboard.keypad.5' up | Out-Null; Ctl wait 6 | Out-Null
    $after = @((Ctl narration | ConvertFrom-Json).recent)
    if (($after -join "`n") -eq $before) { '' } else { ($after[-1] -split "`n") -join ' | ' }
}
# Looks at a crop, or from above at a solid block, `up` above its floor, and reads Jade's box there.
function Look-Shot([string] $label, [int] $x, [int] $y, [int] $z, [double] $up, [string] $block, [string] $says) {
    Go ($x + 0.5) ($y + $(if ($up -lt 0.5) { 0 } else { 1 })) ($z - 0.9) 0 30
    Ctl look-at ($x + 0.5) ($y + $up) ($z + $(if ($up -eq 0.5) { 0 } else { 0.5 })) | Out-Null
    Ctl wait 40 | Out-Null
    $at = (Ctl looking-at | ConvertFrom-Json).block
    $box = Read-Box
    Evidence-Shot $label
    Expect "$label looks at $block" ($at.block -eq $block -and ($at.pos -join ' ') -eq "$x $y $z") "$($at.block) at $($at.pos -join ' ')"
    Expect "$label reads '$says'" ($box -match $says) $box
    Expect "$label has no second plain growth line" ($box -notmatch 'Growth \d+%\.') $box
}
function Part-Hazards {
    $names = @(Colony 'Cinderford' 3)
    foreach ($n in $names) { Only $n @() | Out-Null }
    # One stands in the open, one under a roof.
    Cmd 'fill 8 -57 8 14 -57 14 minecraft:oak_planks' | Out-Null
    foreach ($c in '8 8', '14 8', '8 14', '14 14') { $x, $z = $c -split ' '; Cmd "fill $x -60 $z $x -58 $z minecraft:oak_log" | Out-Null }
    $open = $names[0]; $safe = $names[1]
    # Areas keep each where they belong.
    Say 'foundry area add Field' | Out-Null; Say 'foundry area paint Field -12 -61 8 -6 -57 14' | Out-Null; Say "foundry area colonist $open Field" | Out-Null
    Say 'foundry area add Shelter' | Out-Null; Say 'foundry area paint Shelter 9 -61 9 13 -58 13' | Out-Null; Say "foundry area colonist $safe Shelter" | Out-Null
    $place = { Cmd "tp $(Selector $open) -8.5 -60 11.5" | Out-Null; Cmd "tp $(Selector $safe) 11.5 -60 11.5" | Out-Null }
    Block-Of 'toxic ash' {
        & $place
        Fire 'ash_fall' 'Toxic ash is falling'
        Cmd 'time set 6000' | Out-Null; Ctl wait 100 | Out-Null
        Camera 0.5 -58 2.5 0 5; Clean-Shot 'ash-1-sky'
        foreach ($k in 1..5) { & $place; Sprint 3000 }
        $c = Read-Camp
        Note "$open in the open: $(Json (Person $c $open).ash_sickness); $safe under a roof: $(Json (Person $c $safe).ash_sickness)"
        Open-Window "foundry menu $open body"; Pages 'ash-2-open' 2; Close-Windows
        Open-Window "foundry menu $safe body"; Away; Evidence-Shot 'ash-3-roof'; Close-Windows
        $script:sick = Info $open; $script:well = Info $safe
        Note "open: $sick"; Note "roof: $well"
        Open-Window 'foundry menu'; Hall-Tab 'Events'; Pages 'ash-4-events' 2; Close-Windows
        foreach ($k in 1..5) { & $place; Sprint 3200 }
        Expect 'who stays out grows seriously sick' (Told "$open is seriously sick from the toxic ash.")
        $c = Read-Camp
        Expect 'who is under a roof stays well' ([double] (Person $c $safe).ash_sickness -lt 0.1) "$open $((Person $c $open).ash_sickness), $safe $((Person $c $safe).ash_sickness)"
    }
}
function Part-Skies {
    $names = @(Colony 'Cinderford' 3)
    foreach ($n in $names) { Only $n @() | Out-Null }
    Cmd 'time set 6000' | Out-Null
    Block-Of 'haze' {
        $was = Outdoors
        Camera 0.5 -58 2.5 0 5; Clean-Shot 'skies-1-clear'
        Fire 'long_winter' 'Volcanic haze hides the sun'
        Ctl wait 200 | Out-Null
        $is = Outdoors
        Expect 'it is colder' ($is -lt $was - 3) "$was to $is"
        Camera 0.5 -58 2.5 0 5; Clean-Shot 'skies-2-haze'
    }
    foreach ($h in @('eerie_hum', 'A dread hum settles', 'dread', 'Dread hum'), @('calm_wind', 'A soothing hum drifts', 'soothing', 'Soothing hum')) {
        Block-Of "the $($h[2]) hum" {
            $was = Info $names[2]
            Fire $h[0] $h[1]
            Ctl wait 260 | Out-Null
            Note "before: $was"; Note "after: $(Info $names[2])"
            $moods = @(0..2 | ForEach-Object { Mood-Of $names[$_] })
            $allFelt = ($moods | Where-Object { $_ -match [regex]::Escape($h[3]) }).Count -eq 3
            Expect 'everybody at home feels it' $allFelt ($moods -join ' || ')
            Open-Window "foundry menu $($names[2]) mood"; Away; Evidence-Shot "skies-3-$($h[2])"; Close-Windows
        }
    }
    Block-Of 'dry lightning' {
        Fire 'lightning_storm' 'lightning'
        $bolts = 0
        # A bolt is gone before a picture is taken, so the game stands still while there is one.
        $bolt = '@e[type=minecraft:lightning_bolt,limit=1]'
        foreach ($k in 1..120) {
            Ask "execute if entity $bolt run tick freeze" | Out-Null
            if ((Count-Entity '@e[type=minecraft:lightning_bolt]') -gt 0) {
                $bolts++
                $said = (Cmd "data get entity $bolt Pos").chat -join ' '
                if ($bolts -le 4 -and $said -match '\[(-?[\d.]+)d, (-?[\d.]+)d, (-?[\d.]+)d\]') {
                    Camera ([double] $Matches[1]) -54 ([double] $Matches[3] - 24) 0 5; Clean-Shot "skies-4-bolt-$bolts"
                }
                Cmd 'tick unfreeze' | Out-Null; Ctl wait 20 | Out-Null
            }
            Ctl wait 4 | Out-Null
        }
        Expect 'bolts strike' ($bolts -gt 0) "$bolts seen"
        $said = (Cmd 'execute if predicate {type:"minecraft:weather_check",raining:false}').chat -join ' '
        Expect 'without rain' ($said -match 'Test passed') $said
    }
}
$relics = @{
    spire = @{ told = 'Dread Spire'; core = 'minecraft:amethyst_block' }
    hulk = @{ told = 'Blight Hulk'; core = 'minecraft:blast_furnace' }
}
function Part-Relic {
    Say 'foundry config initial_colony_size 4' | Out-Null
    $names = @(Colony 'Cinderford' 5 'normal')
    foreach ($n in $names) { Only $n @() | Out-Null }
    $seen = @{}
    foreach ($try in 1..8) {
        if ($seen.Count -eq 2 -or (Seconds-Left) -lt 150) { break }
        Ctl wait 13 | Out-Null
        Cmd 'fill -44 -60 -44 44 -60 -8 minecraft:air' | Out-Null
        Say 'foundry event fire war_machine' | Out-Null
        $w = (Read-Camp).trade.events.war_machine
        if (-not $w) { Note 'no room for it this time'; continue }
        $kind = if ($w.affliction -match 'dread') { 'spire' } else { 'hulk' }
        $at = @($w.at)
        $core = (@($w.intact) | Measure-Object).Count
        Note "$kind at $($at -join ' '): $(Json $w)"
        $first = -not $seen[$kind]; $seen[$kind] = $true
        $mid = @(($at[0] + 1.5), ($at[1] + 2), ($at[2] + 1.5))
        if ($first) { Block-Of "the $kind" {
            Expect 'the letter' (Heard 'An ancient relic has crashed nearby')
            Expect 'and what it does' (Told $relics[$kind].told)
            Aim ($mid[0] + 9) -56 ($mid[2] - 9) $mid; Clean-Shot "relic-$kind-1"
            Aim ($mid[0] - 9) -56 ($mid[2] - 9) $mid; Clean-Shot "relic-$kind-2"
            Expect 'its guards sleep' ((Count-Entity '@e[type=minecraft:vindicator]') -eq 0)
            if ($kind -eq 'spire') {
                Ctl wait 250 | Out-Null
                $t = Mood-Of $names[0]
                Expect 'its drone weighs on them' ($t -match 'drone|Spire|dread') $t
            } else {
                Cmd "fill $($at[0] - 6) -60 $($at[2] - 4) $($at[0] - 3) -60 $($at[2] + 4) minecraft:poppy" | Out-Null
                Sprint 1200
                $left = 0; foreach ($x in ($at[0] - 6)..($at[0] - 3)) { foreach ($z in ($at[2] - 4)..($at[2] + 4)) { if (Is-Block "$x -60 $z" 'minecraft:poppy') { $left++ } } }
                Expect 'plants round it wither' ($left -le 12) "$left of 36 poppies left"
                Aim ($mid[0] - 9) -55 ($mid[2] - 9) $mid; Clean-Shot 'relic-hulk-3-blight'
            }
            Aim ($mid[0]) -60 ($mid[2] - 4.5) $mid
            Expect 'coming close wakes three guards' (Wait-Until { (Count-Entity '@e[type=minecraft:vindicator]') -ge 3 } 400 10) "$(Count-Entity '@e[type=minecraft:vindicator]')"
            Expect 'and says so' (Told "The relic's guards have woken!")
            Aim ($mid[0] + 8) -56 ($mid[2] - 8) $mid; Clean-Shot "relic-$kind-4-guards"
            Open-Window 'foundry menu'; Hall-Tab 'Events'; Away; Evidence-Shot "relic-$kind-5-events"; Close-Windows
        } }
        Try-Cmd 'kill @e[type=minecraft:vindicator]'
        $found = $null
        foreach ($x in $at[0]..($at[0] + 6)) { foreach ($y in $at[1]..($at[1] + 6)) { foreach ($z in $at[2]..($at[2] + 6)) { if (-not $found -and (Is-Block "$x $y $z" $relics[$kind].core)) { $found = "$x $y $z" } } } }
        Cmd "setblock $found minecraft:air destroy" | Out-Null
        $down = Wait-Until { Told 'The core is smashed' } 400 10
        Ctl wait 40 | Out-Null
        if ($first) {
            Block-Of "the end of the $kind" {
                Expect 'smashing the core ends it' $down
                Expect 'its hull is gone' (-not (Read-Camp).trade.events.war_machine)
                Expect 'rare parts lie there' ((Count-Entity "@e[type=item,x=$($at[0]),y=$($at[1]),z=$($at[2]),distance=..12]") -ge 3)
                Aim ($mid[0] + 4) -58 ($mid[2] - 4) @($mid[0], -60, $mid[2]); Clean-Shot "relic-$kind-6-parts"
                Evidence-Shot "relic-$kind-7-letter"
            }
        }
        Try-Cmd 'kill @e[type=item]'
        Try-Cmd 'kill @e[type=minecraft:vindicator]'
    }
    Expect 'both hulls were seen' ($seen.Count -eq 2) "$($seen.Keys -join ', ')"
}
# The middles of the nearest squares of seed 424242 whose land holds a vault (ruin_vaults::site); the four round the spawn are sea and shore.
$ruins = @(-823, 673), @(-844, -176), @(-184, -866), @(1271, -416)
function Part-Vault {
    if ($drv.worldKind -ne 'normal') { throw 'The vaults need natural ground: run this part with -World normal' }
    Setup 'normal'
    Say 'foundry found Delvers' | Out-Null
    Recruit 1 | Out-Null
    $script:bulbs = @()
    Block-Of 'a ruin on the way' {
        $vault = $null
        foreach ($r in $ruins) {
            Go ($r[0] - 40.5) 150 ($r[1] + 0.5) -90 40
            Ctl wait-ready 120 | Out-Null; Ctl wait 160 | Out-Null
            $all = (World-File 'world.json').vaults
            Note "at $($r -join ' '): $(Json $all)"
            $vault = @($all.built)[0]
            if ($vault) { break }
        }
        if (-not $vault) { throw 'no vault was buried' }
        $script:at = @($vault.at)
        $script:top = $at[1] + 6
        $script:bulbs = @($vault.caskets | ForEach-Object { , @($_) })
        Go ($at[0] - 11.5) ($top + 6) ($at[2] + 4.5) -90 22; Ctl wait 60 | Out-Null
        Expect 'two to four caskets lie under one of them' ($bulbs.Count -ge 2 -and $bulbs.Count -le 4) "$($bulbs.Count)"
        Note "vault corner $($at -join ' ')"
        Clean-Shot 'vault-1-pillars-far'
        Go ($at[0] - 3.5) ($top + 3) ($at[2] - 3.5) -45 15
        Expect 'the ruin warns whoever comes near' (Wait-Until { Told 'A chill runs down your spine.' } 200 10)
        Clean-Shot 'vault-2-pillars'; Evidence-Shot 'vault-2-warning'
    }
    Block-Of 'inside' {
        # From within, before anything is broken.
        Cmd 'gamemode spectator' | Out-Null
        Cmd 'effect give @s minecraft:night_vision infinite 0 true' | Out-Null
        Go ($at[0] + 4.5) ($at[1] + 1.2) ($at[2] + 1.6) 0 15; Clean-Shot 'vault-3-sealed'
        Expect 'loot crates stand there' ((Is-Block "$($at[0] + 1) $($at[1] + 1) $($at[2] + 1)" 'minecraft:barrel') -or (Is-Block "$($at[0] + 1) $($at[1] + 1) $($at[2] + 1)" 'minecraft:chest'))
        foreach ($x in 1, 7) { Note "crate: $(Items "$($at[0] + $x) $($at[1] + 1) $($at[2] + 1)")" }
        Cmd 'gamemode creative' | Out-Null
        $guards = "@e[x=$($at[0] + 4),y=$($at[1] + 2),z=$($at[2] + 4),distance=..12"
        Expect 'its guards are not there yet' ((Count-Entity "$guards,type=minecraft:husk]") -eq 0)
        Go ($at[0] + 4.5) ($top + 2) ($at[2] + 4.5) 0 90
        Cmd "fill $($at[0] + 3) $($at[1] + 4) $($at[2] + 3) $($at[0] + 5) $($top) $($at[2] + 5) minecraft:air destroy" | Out-Null
        Expect 'breaking the shell wakes them' (Wait-Until { Told 'The sealed vault is breached' } 200 10)
        Ctl wait 40 | Out-Null
        Expect 'three husks and two strays' ((Count-Entity "$guards,type=minecraft:husk]") -eq 3 -and (Count-Entity "$guards,type=minecraft:stray]") -eq 2) "$(Count-Entity "$guards,type=minecraft:husk]") and $(Count-Entity "$guards,type=minecraft:stray]")"
        Go ($at[0] + 4.5) ($top + 1) ($at[2] + 1.5) 0 65; Clean-Shot 'vault-4-guards'
        Cmd 'gamemode spectator' | Out-Null
        Go ($at[0] + 4.5) ($at[1] + 1.6) ($at[2] + 7.4) 180 15; Clean-Shot 'vault-4-guards-inside'
        Cmd 'gamemode creative' | Out-Null
        Cmd 'kill @e[type=minecraft:husk]' | Out-Null; Cmd 'kill @e[type=minecraft:stray]' | Out-Null
    }
    Block-Of 'the caskets' {
        Go ($at[0] + 4.5) ($at[1] + 1) ($at[2] + 2.5) 0 20
        $k = 0
        foreach ($b in $bulbs) {
            $k++
            Cmd "setblock $($b -join ' ') minecraft:air destroy" | Out-Null
            Ctl wait 80 | Out-Null
            Evidence-Shot "vault-5-casket-$k"
            Try-Cmd 'kill @e[type=minecraft:vindicator]'
        }
        $said = Chat-Text
        $woke = [regex]::Matches($said, 'wakes in a rage|hoping to join|walks off into the wild').Count
        Expect 'every casket woke its sleeper' ($woke -eq $bulbs.Count) "$woke of $($bulbs.Count): $(([regex]::Matches($said, 'wakes in a rage|hoping to join|walks off into the wild') | ForEach-Object { $_.Value }) -join ', ')"
        Expect 'they lie open' (@($bulbs | Where-Object { Is-Block "$($_[0]) $($_[1] + 1) $($_[2])" 'minecraft:waxed_copper_grate' }).Count -eq 0)
    }
}

# ---------------------------------------------------------------------------------------------------------- #929

$arkTabs = 'Factions', 'Caravans', 'Quests'
function Build-Ark {
    # A keel of twelve, a thruster under each corner, the reactor, the helm and two berths on it.
    Cmd 'fill 20 -59 10 25 -59 11 foundry_settlements:structural_keel' | Out-Null
    foreach ($c in '20 10', '25 10', '20 11', '25 11') { $x, $z = $c -split ' '; Cmd "setblock $x -60 $z foundry_settlements:sky_thruster" | Out-Null }
    Cmd 'setblock 22 -58 11 foundry_settlements:aether_reactor' | Out-Null
    Cmd 'setblock 24 -58 10 foundry_settlements:stasis_berth' | Out-Null
    Cmd 'setblock 24 -58 11 foundry_settlements:stasis_berth' | Out-Null
}
function Use-Helm { Cmd 'fill 19 -60 13 21 -59 13 minecraft:oak_planks' | Out-Null; Go 20.5 -58 13.5 180 35; Ctl wait 10 | Out-Null; Ctl interact 20 -58 10 | Out-Null; Wait-Until { (Screen-Name) -ne 'playing' } 60 5 | Out-Null; Ctl wait 30 | Out-Null }
# Sprints until $wanted waves have come or only $left seconds are left; each wave is pictured and called off.
function Await-Waves([string[]] $names, [int] $wanted, [int] $left, [string] $label) {
    $script:waves = 0; $spent = 0
    while ($waves -lt $wanted -and (Seconds-Left) -gt $left) {
        Sprint 6000; $spent += 6000
        foreach ($n in $names) { Try-Cmd "foundry needs $n 100 100"; Try-Cmd "foundry recreation $n 100" }
        if (-not (Told "Raiders follow the reactor's light: wave $($waves + 1).")) { continue }
        $script:waves++
        $m = @(Member-Uuids)
        Note "wave $waves after $spent ticks: $($m.Count) raiders; $(Raid-State)"
        $p = if ($m.Count) { Entity-Pos $m[0] }
        if ($p) { Aim ([math]::Floor($p[0]) + 5) -57 ([math]::Floor($p[2]) - 5) $p; Clean-Shot "$label-7-wave-$waves" }
        if ($waves -eq 1) { Use-Helm; Away; Evidence-Shot "$label-8-countdown"; Close-Windows; Go 0.5 -60 -4.5 0 20 }
        Try-Cmd 'foundry raid end'
    }
    Note "after $spent ticks: $waves waves, $([int] (Seconds-Left)) s left"
}
# The siege for as long as a game may last.
function Part-Waves {
    $names = @(Colony 'Skyhold' 3 'easy')
    foreach ($n in $names) { Only $n @() | Out-Null }
    Cmd "time set $(6 * 24000 + 1000)" | Out-Null
    foreach ($k in 1..6) { Stock 'minecraft:bread' 64 }
    Raid-Ground
    foreach ($r in 'sky_framing', 'stasis_berths', 'sky_thrusters', 'aether_reactor', 'helm_console') { Say "foundry learn $r" | Out-Null }
    Cmd 'setblock 20 -58 10 foundry_settlements:helm_console' | Out-Null
    Build-Ark
    Block-Of 'wave after wave' {
        Use-Helm; Close-Windows
        Expect 'the owner starts the reactor by command' ((Ask 'foundry ark start') -match 'starting up' -or (Told 'The Aether Reactor is starting up.'))
        Cmd "effect give @e[type=foundry_settlements:colonist] minecraft:resistance infinite 4 true" | Out-Null
        Await-Waves $names 3 60 'waves'
        Expect 'waves come one after another' ($waves -ge 2) "$waves"
        Note "ark: $(Json (Read-Camp).endgame)"
    }
}
function Part-Ark {
    $names = @(Colony 'Skyhold' 3 'easy')
    foreach ($n in $names) { Only $n @() | Out-Null }
    Say 'foundry config dormant_ark false' | Out-Null
    # Midsummer, so nobody freezes on the way; food for a week.
    Cmd "time set $(6 * 24000 + 1000)" | Out-Null
    foreach ($k in 1..6) { Stock 'minecraft:bread' 64 }
    # Raiders come to a settlement that has built something.
    Raid-Ground
    Block-Of 'an unfinished ark' {
        Cmd 'setblock 20 -58 10 foundry_settlements:helm_console' | Out-Null
        Cmd 'fill 20 -59 10 25 -59 11 foundry_settlements:structural_keel' | Out-Null
        Use-Helm
        Expect 'the helm stays silent before its research' (Told 'It stays silent')
        Evidence-Shot 'ark-1-unresearched'; Close-Windows
        Ask 'foundry ark' | Out-Null
        foreach ($r in 'sky_framing', 'stasis_berths', 'sky_thrusters', 'aether_reactor', 'helm_console') { Say "foundry learn $r" | Out-Null }
        Use-Helm; Ctl wait 120 | Out-Null; Away
        Evidence-Shot 'ark-2-missing-parts'; Close-Windows
        Expect 'the helm counts what is missing' ((Ask 'foundry ark') -match 'Sky-Thruster: 0 of 4 joined to the helm')
        Expect 'the reactor does not start' ((Ask 'foundry ark start') -notmatch 'starting up')
    }
    Block-Of 'the whole ark' {
        Build-Ark
        Camera 27.5 -56 4.5 25 20; Clean-Shot 'ark-3-front'
        Camera 17.5 -56 17.5 -140 20; Clean-Shot 'ark-3-back'
        Camera 22.5 -57 7.5 0 25; Clean-Shot 'ark-3-close'
        Use-Helm; Ctl wait 120 | Out-Null
        Pages 'ark-4-complete' 2
        Say "foundry debug press Custom 1" | Out-Null; Ctl wait 20 | Out-Null
        Say "foundry debug press Custom 2" | Out-Null; Ctl wait 20 | Out-Null
        Pages 'ark-5-passengers' 2
        Say 'foundry debug press Custom 0' | Out-Null; Ctl wait 60 | Out-Null
        Expect 'the button starts the reactor' (Heard 'The Aether Reactor is starting up.')
        Away; Evidence-Shot 'ark-6-running'; Close-Windows
        Expect 'it cannot leave yet' ((Ask 'foundry ark launch') -match 'still needs: \d+')
        Note "ark: $(Json (Read-Camp).endgame)"
    }
    Block-Of 'the siege' {
        Cmd "effect give @e[type=foundry_settlements:colonist] minecraft:resistance infinite 4 true" | Out-Null
        Await-Waves $names 1 200 'ark'
        Expect 'raiders follow its light' ($waves -ge 1) "$waves"
        Expect 'the rest is skipped' ((Say 'foundry debug reactor due') -match 'stable in an hour')
        Sprint 2000
        Expect 'the reactor becomes stable' (Heard 'The Aether Reactor is stable.')
    }
    Block-Of 'the launch' {
        Use-Helm; Away; Evidence-Shot 'ark-9-stable'
        Say 'foundry debug press Custom 0' | Out-Null; Ctl wait 100 | Out-Null
        Close-Windows
        Expect 'the world hears of it' (Heard 'has left the world behind')
        Evidence-Shot 'ark-10-broadcast'
        Camera 27.5 -56 4.5 25 20; Clean-Shot 'ark-11-gone'
        $c = Read-Camp
        Note "endgame: $(Json $c.endgame)"
        Expect 'the ark is gone' (-not (Is-Block '20 -58 10' 'foundry_settlements:helm_console') -and -not (Is-Block '22 -59 10' 'foundry_settlements:structural_keel'))
        $plaque = @((Ctl find-block foundry_settlements:victory_plaque 48 | ConvertFrom-Json).nearest | Where-Object { $_ })[0]
        Expect 'a Victory Plaque marks the place' ([bool] $plaque) (Json $plaque)
        Expect 'the chosen left, the others stayed' (@($c.colonists).Count -eq 1) "$(($c.colonists | ForEach-Object { $_.name }) -join ', ')"
        if ($plaque) {
            $p = @($plaque.pos)
            Cmd 'fill 19 -60 13 21 -59 13 minecraft:air' | Out-Null; Aim ($p[0] + 3) ($p[1] + 1) ($p[2] - 3) @(($p[0] + 0.5), ($p[1] + 0.5), ($p[2] + 0.5)); Clean-Shot 'ark-12-plaque'
            Go ($p[0] + 0.5) $p[1] ($p[2] - 1.5) 0 40; Ctl interact $p[0] $p[1] $p[2] | Out-Null; Ctl wait 40 | Out-Null
            Pages 'ark-13-chronicle' 2; Close-Windows
        }
        Ask 'foundry ark chronicle' | Out-Null
    }
    Block-Of 'life goes on' {
        $who = (Recruit 1)
        Sprint 1000
        $c = Read-Camp
        Expect 'the settlement plays on' (@($c.colonists).Count -eq 2) "$(($c.colonists | ForEach-Object { $_.name }) -join ', ')"
        Open-Window 'foundry menu'; Away; Evidence-Shot 'ark-14-after'; Close-Windows
    }
}

# ---------------------------------------------------------------------------------------------------------- #912, the tubes and the neighbours

function World-File([string] $name) {
    try { Ctl save-all | Out-Null } catch { Note "save-all: $_" }
    Ctl wait 20 | Out-Null
    foreach ($f in @(Get-ChildItem "$instance\saves\$world\foundry_settlements\$name" -ErrorAction SilentlyContinue)) { Get-Content -LiteralPath $f.FullName -Raw | ConvertFrom-Json }
}
function Part-Pods {
    $names = @(Colony 'Beacon_Hill' 4 'peaceful')
    foreach ($n in $names) { Only $n @() | Out-Null }
    Signal-Hill; Fuel 7 -60 10
    foreach ($i in @('foundry_settlements:cargo_pod', 16), @('foundry_settlements:volatile_oil', 64), @('minecraft:wheat', 64), @('foundry_settlements:silver', 200)) { Stock $i[0] ([math]::Min(64, $i[1])) }
    Block-Of 'to open land' {
        Say 'foundry comms load minecraft:wheat 32' | Out-Null
        Use-Console; Pages 'pods-1-desk' 4; Close-Windows
        $pods = Held 'foundry_settlements:cargo_pod'; $oil = Held 'foundry_settlements:volatile_oil'; $wheat = Held 'minecraft:wheat'
        Camera 15.5 -58 2.5 0 5
        Say 'foundry pod coords 150 150' | Out-Null
        foreach ($k in 1..4) { Clean-Shot "pods-2-launch-$k"; Ctl wait 3 | Out-Null }
        Expect 'the closed window stays closed' ((Screen-Name) -eq 'playing') (Screen-Name)
        Expect 'the pod leaves' (Wait-Until { Told 'Cargo pods away' } 100 5)
        $used = @(($pods - (Held 'foundry_settlements:cargo_pod')), ($oil - (Held 'foundry_settlements:volatile_oil')), ($wheat - (Held 'minecraft:wheat')))
        Expect 'for one pod and three volatile oil' ($used[0] -eq 1 -and $used[1] -eq 3 -and $used[2] -eq 32) "$($used -join ', ')"
        Go 150.5 -57 142.5 0 25
        Expect 'it lands there' (Wait-Until { Told 'A cargo pod landed at' } 1200 10)
        Clean-Shot 'pods-3-landed'
        $found = @((Ctl find-block minecraft:barrel 32 | ConvertFrom-Json).nearest | Where-Object { $_ })[0]
        Expect 'and leaves the wheat in a barrel' ((Items ($found.pos -join ' ')) -match 'minecraft:wheat') (Items ($found.pos -join ' '))
        Evidence-Shot 'pods-3-letter'
    }
    Block-Of 'refusals' {
        Go 0.5 -60 -4.5 0 20
        Expect 'not out of range' ((Ask 'foundry pod coords 9000 0') -match 'out of range')
        Go 400.5 -60 0.5; Say 'foundry debug colony Farhold' | Out-Null; Go 0.5 -60 -4.5 0 20; Ctl wait 200 | Out-Null
        Expect 'not onto the land of strangers' ((Ask 'foundry pod coords 400 0') -match "another settlement's land")
        Cmd 'fill 13 -55 7 17 -55 9 minecraft:stone' | Out-Null
        Say 'foundry pod coords 150 150' | Out-Null
        Expect 'not under a roof' (Wait-Until { Told 'must stand under the open sky.' } 100 5)
        Cmd 'fill 13 -55 7 17 -55 9 minecraft:air' | Out-Null
        Say 'foundry comms clear' | Out-Null
    }
    Block-Of 'a gift to a faction' {
        foreach ($r in 'faction_expansion_percent 100', 'faction_expansion_days 1', 'debug_faction_speed 1000') { Say "foundry config $r" | Out-Null }
        Ctl wait 200 | Out-Null
        Say 'foundry config debug_faction_speed 1' | Out-Null
        $friends = @((Read-Camp).factions.list | Where-Object { $_.status -ne 'Hostile' })
        $site = @(World-File 'regions\*.json' | ForEach-Object { $_.sites } | Where-Object { $_.faction -in $friends.id -and $_.state -in 'Planned', 'Inhabited' } | Sort-Object { [math]::Abs($_.pos[0]) + [math]::Abs($_.pos[1]) })[0]
        if (-not $site) { throw 'no friendly faction site in reach' }
        $f = @($friends | Where-Object { $_.id -eq $site.faction })[0]
        $to = @($site.pos)
        Note "the nearest: $(Json $site)"
        Cmd "forceload add $($to[0] - 56) $($to[1] - 56) $($to[0] + 56) $($to[1] + 56)" | Out-Null
        $arg = $f.name -replace ' ', '_'
        Say 'foundry comms load foundry_settlements:silver 64' | Out-Null
        Expect 'an unknown base cannot be reached' ((Ask "foundry pod gift $arg") -match 'You know no settlement of')
        Go ($to[0] + 0.5) -20 ($to[1] - 40.5) 0 40
        Expect 'seen once, the base is known' (Wait-Until { @((Read-Camp).known | Where-Object { $_.faction -eq $f.id -and $_.state -eq 'Inhabited' }).Count -gt 0 } 1200 40) (Json (Read-Camp).known)
        Go 0.5 -60 -4.5 0 20; Ctl wait 40 | Out-Null
        $was = @((Read-Camp).factions.list | Where-Object { $_.id -eq $f.id })[0].goodwill
        Use-Console; Pages 'pods-4-desk' 4; Close-Windows
        Say "foundry pod gift $arg" | Out-Null
        Expect 'the gift leaves' (Wait-Until { Told 'Cargo pods away' } 100 5)
        $now = 0
        Expect 'and raises goodwill' (Wait-Until { $script:now = @((Read-Camp).factions.list | Where-Object { $_.id -eq $f.id })[0].goodwill; $script:now -gt $was } 2400 40) "$was to $script:now"
        Evidence-Shot 'pods-4-gift-letter'
    }
}
function Part-Peers {
    $names = @(Colony 'Beacon_Hill' 3 'peaceful')
    foreach ($n in $names) { Only $n @() | Out-Null }
    Signal-Hill; Fuel 7 -60 10
    foreach ($i in @('minecraft:wheat', 64), @('minecraft:iron_ingot', 64)) { Stock $i[0] $i[1] }
    Guest-Joins
    Block-Of 'a neighbour' {
        Cmd 'gamemode creative Guest' | Out-Null
        Cmd 'forceload add 160 0 240 48' | Out-Null
        Cmd 'tp Guest 200.5 -60 0.5' | Out-Null; G wait 60 | Out-Null; G wait-ready | Out-Null
        $said = GSay 'foundry found Farwatch'
        Expect 'the guest founds a settlement of their own' ($said -match 'Founded Farwatch')
        Cmd 'setblock 204 -60 4 minecraft:chest' | Out-Null
        Cmd 'item replace block 204 -60 4 container.0 with minecraft:iron_ingot 32' | Out-Null
        GSay 'foundry zone stockpile 204 -60 4 204 -60 4' | Out-Null
        GSay 'foundry recruit' | Out-Null
        Cmd 'setblock 207 -60 10 foundry_settlements:combustion_generator_lv[facing=east]' | Out-Null
        Cmd 'fill 208 -60 10 211 -60 10 foundry_settlements:tin_cable_4x' | Out-Null
        Cmd 'setblock 211 -60 11 foundry_settlements:radio_telegraph' | Out-Null
        Cmd 'item replace entity Guest weapon.mainhand with minecraft:coal_block 16' | Out-Null
        Cmd 'tp Guest 207.5 -60 8.5 0 45' | Out-Null; G wait 40 | Out-Null
        foreach ($k in 1..6) { G interact 207 -60 10 | Out-Null; G wait 4 | Out-Null }
        Cmd 'item replace entity Guest weapon.mainhand with minecraft:air' | Out-Null
        Ctl wait 200 | Out-Null
    }
    Block-Of 'on the radio' {
        Use-Console; Pages 'peers-1-tab' 5; Close-Windows
        Say 'foundry comms alliance Farwatch' | Out-Null
        G wait 60 | Out-Null
        Cmd 'tp Guest 211.5 -60 13.5 180 40' | Out-Null; G wait 40 | Out-Null
        G interact 211 -60 11 | Out-Null; G wait 60 | Out-Null
        G-Shot 'peers-2-guest-offer'
        G close | Out-Null; G wait 10 | Out-Null
        GSay 'foundry comms accept Beacon_Hill' | Out-Null
        Ctl wait 60 | Out-Null
        $all = Read-Camps
        Expect 'the alliance holds on both sides' (@($all | Where-Object { (Json $_.permissions) -match 'Friend' }).Count -eq 2) "$(Json ($all | ForEach-Object { $_.permissions.players }))"
        Use-Console; Pages 'peers-2-allied' 3; Close-Windows
        Ctl wait 220 | Out-Null
        Say 'foundry comms pact Farwatch' | Out-Null; G wait 60 | Out-Null
        GSay 'foundry comms accept Beacon_Hill' | Out-Null
        Ctl wait 60 | Out-Null
        $all = Read-Camps
        Expect 'so does the pact' (@($all | Where-Object { @($_.comms.pacts).Count -eq 1 }).Count -eq 2) "$(Json ($all | ForEach-Object { $_.comms.pacts }))"
    }
    Block-Of 'a trade' {
        Ctl wait 220 | Out-Null
        $wheat = Held 'minecraft:wheat'; $iron = Held 'minecraft:iron_ingot'
        Say 'foundry comms load minecraft:wheat 20' | Out-Null
        Say 'foundry comms want minecraft:iron_ingot 10' | Out-Null
        Use-Console; Pages 'peers-3-desk' 5; Close-Windows
        Say 'foundry comms offer Farwatch' | Out-Null; Ctl wait 60 | Out-Null
        Expect 'the goods are put aside at once' ((Held 'minecraft:wheat') -eq $wheat - 20) "$wheat to $(Held 'minecraft:wheat')"
        G interact 211 -60 11 | Out-Null; G wait 60 | Out-Null; G-Shot 'peers-4-guest-trade'; G close | Out-Null; G wait 10 | Out-Null
        GSay 'foundry comms accept Beacon_Hill' | Out-Null
        Ctl wait 100 | Out-Null
        $there = Items '204 -60 4'
        Expect 'both sides get their goods' ((Wait-Until { (Held 'minecraft:iron_ingot') -eq $iron + 10 } 800 20) -and (Wait-Until { (Items '204 -60 4') -match 'minecraft:wheat' } 800 20)) "iron $iron to $(Held 'minecraft:iron_ingot'); there: $(Items '204 -60 4')"
        Evidence-Shot 'peers-5-letters'
    }
    Block-Of 'a pod to a friend' {
        foreach ($i in @('foundry_settlements:cargo_pod', 4), @('foundry_settlements:volatile_oil', 16)) { Stock $i[0] $i[1] }
        Say 'foundry comms clear' | Out-Null
        Say 'foundry comms load minecraft:wheat 16' | Out-Null
        Ctl wait 100 | Out-Null
        Say 'foundry pod send Farwatch' | Out-Null
        Expect 'the pod leaves' (Wait-Until { Told 'Cargo pods away' } 100 5)
        Expect 'and lands with them' (Wait-Until { (Items '204 -60 4') -match 'minecraft:wheat[^}]*count: 36|count: 36[^}]*minecraft:wheat' } 1200 20) (Items '204 -60 4')
        G-Shot 'peers-6-guest-letter'
    }
}

try {
    switch ($part) {
        'frames' { Part-Frames }
        'shock' { Part-Shock }
        'shots' { Part-Shots }
        'husks' { Part-Husks }
        'remnant' { Part-Remnant }
        'wedding' { Part-Wedding }
        'party' { Part-Party }
        'funeral' { Part-Funeral }
        'console' { Part-Console }
        'aid' { Part-Aid }
        'ship' { Part-Ship }
        'peers' { Part-Peers }
        'pods' { Part-Pods }
        'stash' { Part-Stash }
        'trade' { Part-Trade }
        'mast' { Part-Mast }
        'year' { Part-Year }
        'soil' { Part-Soil }
        'basin' { Part-Basin }
        'jade' { Part-Jade }
        'hazards' { Part-Hazards }
        'skies' { Part-Skies }
        'relic' { Part-Relic }
        'vault' { Part-Vault }
        'ark' { Part-Ark }
        'waves' { Part-Waves }
        default { throw "No part $part" }
    }
} catch {
    Note "FAIL: part $part stopped: $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"
    $ok = $false
} finally { Guest-Leaves }
Note "T3 $part $(if ($ok) { 'PASS' } else { 'FAIL' }), $([int] (Seconds-Left)) s left"
