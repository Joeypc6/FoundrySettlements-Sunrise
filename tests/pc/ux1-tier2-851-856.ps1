# UX1 and Tier 2 in the game, dot-sourced by the maintainer's driver in a fresh superflat world; UXT2_PART picks a part the recipes list, UXT2_LANGS the languages of `lang`.
$part = $env:UXT2_PART
$evidence = Join-Path $PSScriptRoot "../evidence/uxt2-$part"
New-Item -ItemType Directory -Force $evidence | Out-Null
. (Join-Path $PSScriptRoot 'tier-common.ps1')

function Away { Click 40 340 }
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
function Husk([string] $at, [string] $tag, [string] $extra = 'NoAI:1b,') { Cmd "summon minecraft:husk $at {$($extra)PersistenceRequired:1b,Tags:[`"foe`",`"$tag`"]}" | Out-Null }
function Standing { Count-Entity '@e[tag=foe,tag=!foundry.downed,tag=!foundry.corpse]' }
function Block-State-Of([string] $at) { ((Ctl block @($at -split ' ')) | ConvertFrom-Json).state }

# ---------------------------------------------------------------------------------------------------------- UX1
function Fill-Colony {
    foreach ($s in @('minecraft:oak_planks', 64), @('minecraft:bread', 32), @('minecraft:iron_ingot', 20), @('minecraft:wheat', 40), @('foundry_settlements:hearth_ale', 4), @('foundry_settlements:brimleaf_tea', 4)) { Stock $s[0] $s[1] }
    Finish-Hut 'farm_hut' -14 -60 -14 0 4 -60 4 | Out-Null
    Finish-Hut 'guard_hut' 12 -61 -12 0 4 -60 4 | Out-Null
    Cmd 'item replace entity @s weapon.mainhand with foundry_settlements:town_hall' | Out-Null
    Go 0.5 -60 -0.5 0 50
    Ctl interact 0 -61 2 up | Out-Null
    Ctl wait 20 | Out-Null
    Close-Windows
    Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
    Ctl wait 100 | Out-Null
}
# Every tab, pressed with the mouse; a long page once more from its end.
function Tab-Shots($tabs, [string] $prefix, [string[]] $long) {
    $n = 0
    foreach ($group in $tabs.Keys) {
        foreach ($key in @($tabs[$group])) {
            $name = Text-Of $key 'en_us'
            Tab-Of $tabs $name
            Away
            $n++
            $label = "$prefix-{0:d2}-$(($name -replace '\W+', '-').ToLower())" -f $n
            Evidence-Shot $label
            if ($name -in $long) { Ctl scroll-at 300 200 -40 | Out-Null; Ctl wait 10 | Out-Null; Evidence-Shot "$label-end" }
            if ((Screen-Name) -eq 'playing') { Note "FAIL: $label closed the window"; $script:ok = $false; return }
        }
    }
}
function Part-Ui {
    $names = @(Colony 'Home' 8)
    Fill-Colony
    Block-Of 'the town hall' {
        Ctl interact 0 -60 2 | Out-Null
        Expect 'pressing the town hall opens its window' (Wait-Until { (Screen-Name) -ne 'playing' } 100 5)
        Ctl wait 20 | Out-Null
        Tab-Shots $hallTabs 'ui-hall' @('Overview', 'Citizens', 'Orders and zones', 'Events')
    }
    Block-Of 'a colonist' {
        Open-Window "foundry menu $($names[0])"
        Tab-Shots $bodyTabs 'ui-body' @('Overview', 'Health', 'Gear and rooms')
    }
    Block-Of 'tooltips of the rail' {
        Open-Window 'foundry hall'
        foreach ($i in 0..5) { Rail $i; Evidence-Shot "ui-rail-$i"; if ($i -eq 4) { Close-Windows; Open-Window 'foundry hall' } }
    }
    Block-Of 'the largest scale' {
        Ctl options-set guiScale 3 | Out-Null
        Ctl wait 20 | Out-Null
        foreach ($m in 'hall', 'menu work', 'menu zones', 'menu stock', 'menu rooms', "menu $($names[0]) overview", "menu $($names[0]) gear") {
            Open-Window "foundry $m"; Evidence-Shot "ui-scale3-$(($m -split ' ')[-1])"; Close-Windows
        }
        Ctl options-set guiScale 2 | Out-Null
        Ctl wait 20 | Out-Null
    }
}
function Part-Lang {
    $names = @(Colony 'Home' 6)
    Fill-Colony
    foreach ($l in "$env:UXT2_LANGS".Split(',')) {
        Block-Of "language $l" {
            Ctl options-set lang $l | Out-Null
            Ctl wait 60 | Out-Null
            $script:lang = $l
            Open-Window 'foundry hall'
            Tab-Shots $hallTabs "lang-$l-hall" @()
            Close-Windows
            Open-Window "foundry menu $($names[0])"
            Tab-Shots $bodyTabs "lang-$l-body" @()
        }
    }
    Ctl options-set lang en_us | Out-Null
    $script:lang = 'en_us'
}

# ---------------------------------------------------------------------------------------------------------- #888
$traps = [ordered]@{ wood_spike_trap = 8; stone_spike_trap = 10; steel_spike_trap = 14; plasteel_spike_trap = 18; blast_mine_trap = 0; flame_mine_trap = 0; pulse_mine_trap = 0; foam_mine_trap = 0 }
function Trap-At([int] $i) { "$(-14 + 4 * $i) -60 14" }
function Armed([string] $at, [string] $id) { Is-Block $at "foundry_settlements:$id[armed=true]" }
function Part-Traps {
    $names = @(Colony 'Bulwark' 5 'normal')
    foreach ($n in $names) { Only $n @('haul') | Out-Null }
    $crew = Assign $names @('build', 'haul')
    Say 'foundry area paint home -30 -61 -10 30 -50 30' | Out-Null
    foreach ($s in @('minecraft:gunpowder', 8), @('minecraft:fire_charge', 4), @('minecraft:redstone', 16), @('minecraft:clay_ball', 16)) { Stock $s[0] $s[1] }
    $ids = @($traps.Keys)
    Block-Of 'arming' {
        foreach ($i in 0..7) { Cmd "setblock $(Trap-At $i) foundry_settlements:$($ids[$i])" | Out-Null }
        Cmd 'setblock 20 -60 6 foundry_settlements:quench_popper' | Out-Null
        Ctl wait 10 | Out-Null
        Expect 'spikes stand ready, mines are empty' ((0..3 | Where-Object { Armed (Trap-At $_) $ids[$_] }).Count -eq 4 -and -not (4..7 | Where-Object { Armed (Trap-At $_) $ids[$_] }))
        Camera 0.5 -55 5.5 0 35; Clean-Shot 'traps-1-placed'
        Go 2.5 -60 11.5 0 45
        Ctl wait 5 | Out-Null
        Ctl interact 2 -60 14 | Out-Null
        Ctl wait 10 | Out-Null
        Expect 'an empty hand reads an empty mine' (Told 'not armed') (Since 'Blast')
        Go 0.5 -60 -4.5 0 20
        Expect 'haulers fill the four mines and the popper' (Wait-Until { -not (4..7 | Where-Object { -not (Armed (Trap-At $_) $ids[$_]) }) -and (Armed '20 -60 6' 'quench_popper') } 3000 20) "gunpowder $(Held 'minecraft:gunpowder'), clay $(Held 'minecraft:clay_ball')"
        Camera 0.5 -55 5.5 0 35; Clean-Shot 'traps-2-armed'
    }
    Block-Of 'friends pass' {
        foreach ($n in $names[4]) {
            Cmd "tp $(Selector $n) 2.5 -60 14.5" | Out-Null
            $was = Health-Of (Selector $n)
            Ctl wait 30 | Out-Null
            Expect 'a colonist on a mine sets nothing off' ((Armed (Trap-At 4) $ids[4]) -and (Health-Of (Selector $n)) -ge $was) "health $was to $(Health-Of (Selector $n))"
            Cmd "tp $(Selector $n) 0.5 -60 0.5" | Out-Null
        }
    }
    Block-Of 'enemies do not' {
        foreach ($i in 0..7) {
            $at = "$(-14 + 4 * $i + 0.5) -60 14.5"
            Husk $at "t$i"
            Ctl wait 8 | Out-Null
            if ($i -in 0, 4, 5, 6, 7) { Camera (-14 + 4 * $i + 0.5) -58 9.5 0 25; Clean-Shot "traps-3-$($ids[$i])" }
            $left = Health-Of "@e[tag=t$i,limit=1]"
            $sprung = -not (Armed (Trap-At $i) $ids[$i])
            if ($i -lt 4) { Expect "$($ids[$i]) goes off and hurts" ($sprung -and $left -lt 20) "health 20 to $left" }
            else { Expect "$($ids[$i]) goes off" ($sprung) "health 20 to $left" }
            if ($i -eq 5) { Expect 'the flame mine sets it alight' (((Cmd "data get entity @e[tag=t$i,limit=1] Fire").chat -join ' ') -match ': [1-9]\d*s') }
        }
        Expect 'no mine broke a block' ((Is-Block '2 -61 14' 'minecraft:grass_block') -and (Is-Block '3 -61 14' 'minecraft:grass_block'))
        Cmd 'kill @e[tag=foe]' | Out-Null
        Go 0.5 -60 -4.5 0 20
        Expect 'builders and haulers set all eight again' (Wait-Until { -not (0..7 | Where-Object { -not (Armed (Trap-At $_) $ids[$_]) }) } 3600 20) "not yet: $(0..7 | Where-Object { -not (Armed (Trap-At $_) $ids[$_]) } | ForEach-Object { $ids[$_] }); $($names | ForEach-Object { "$_ $(Health-Of (Selector $_))" })"
    }
    Block-Of 'the Quench Popper' {
        Cmd 'fill 22 -60 6 24 -60 8 minecraft:oak_planks' | Out-Null
        Camera 21.5 -56 0.5 0 40
        Cmd 'fill 22 -59 6 24 -59 8 minecraft:fire' | Out-Null
        Evidence-Shot 'traps-5-fire'
        $popped = Wait-Until { -not (Armed '20 -60 6' 'quench_popper') } 200 1
        Clean-Shot 'traps-6-burst'
        $out = Wait-Until { -not ((22..24 | ForEach-Object { $x = $_; 6..8 | Where-Object { Is-Block "$x -59 $_" 'minecraft:fire' } })) } 100 2
        Expect 'the popper bursts and the fire is out' ($popped -and $out) "burst $popped, out $out"
        Expect 'the planks still stand' (Is-Block '23 -60 7' 'minecraft:oak_planks')
        Ctl wait 10 | Out-Null
        Clean-Shot 'traps-7-foam'
        Go 0.5 -60 -4.5 0 20
        Expect 'a hauler fills it with clay again' (Wait-Until { Armed '20 -60 6' 'quench_popper' } 2400 20) "clay $(Held 'minecraft:clay_ball')"
    }
    Block-Of 'the guide pages' {
        foreach ($g in @('defences', 'Traps, turrets and mortars'), @('devices', 'Combat devices'), @('areas', 'Allowed areas'), @('tonics', 'Tonics'), @('raids', 'Raids and defence'), @('medicine', 'Medicine')) {
            $page = Say "foundry guide $($g[0])"
            Ctl wait 10 | Out-Null
            Expect "the guide page $($g[0]) reads as text" ($page -match $g[1] -and $page -notmatch 'guide\.foundry')
            Evidence-Shot "guide-$($g[0])"
        }
    }
}
function Fuel([int] $x, [int] $y, [int] $z) {
    Cmd 'item replace entity @s weapon.mainhand with minecraft:coal_block 4' | Out-Null
    Go ($x + 0.5) $y ($z - 1.5) 0 45
    Ctl wait 10 | Out-Null
    foreach ($k in 1..3) { Ctl interact $x $y $z | Out-Null; Ctl wait 5 | Out-Null }
    Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
    Close-Windows
}
function Defence { Ask 'foundry defence' }
function Turrets-Ready([int] $n) { (Cmd 'foundry defence').chat -join ' ' -match "Turrets ready: $n of" }
function Part-Turrets {
    $names = @(Colony 'Bulwark' 5 'normal')
    $crew = Assign $names @('haul', 'smith')
    Say 'foundry config power_enabled true' | Out-Null
    Say 'foundry area paint home -30 -61 -10 30 -50 30' | Out-Null
    foreach ($s in @('minecraft:iron_ingot', 32), @('foundry_settlements:steel', 32), @('foundry_settlements:uranium', 16)) { Stock $s[0] $s[1] }
    Block-Of 'power and rounds' {
        Cmd 'setblock 8 -60 10 foundry_settlements:combustion_generator_lv[facing=east]' | Out-Null
        Cmd 'fill 9 -60 10 11 -60 10 foundry_settlements:tin_cable_4x' | Out-Null
        Cmd 'setblock 12 -60 10 foundry_settlements:sentry_turret' | Out-Null
        Cmd 'setblock -14 -60 10 foundry_settlements:combustion_generator_mv[facing=east]' | Out-Null
        Cmd 'setblock -13 -60 9 foundry_settlements:combustion_generator_mv[facing=south]' | Out-Null
        Cmd 'fill -13 -60 10 -10 -60 10 foundry_settlements:copper_cable_2x' | Out-Null
        Cmd 'setblock -12 -60 11 foundry_settlements:heavy_autocannon' | Out-Null
        Cmd 'setblock -9 -60 10 foundry_settlements:transformer_mv_hv[facing=east]' | Out-Null
        Cmd 'fill -8 -60 10 -6 -60 10 foundry_settlements:gold_cable_1x' | Out-Null
        Cmd 'setblock -5 -60 10 foundry_settlements:longshot_turret' | Out-Null
        Cmd 'item replace entity @s hotbar.8 with foundry_settlements:battery_lv[foundry_settlements:battery={eu:100000L,stamp:0L}]' | Out-Null
        Cmd 'item replace entity @s weapon.mainhand with foundry_settlements:multimeter' | Out-Null
        Go -8.5 -60 7.5 0 40
        Ctl key shift down | Out-Null; Ctl wait 5 | Out-Null
        Ctl interact -9 -60 10 | Out-Null; Ctl wait 10 | Out-Null
        Ctl key shift up | Out-Null
        Expect 'the multimeter turns the transformer to step up' (Told 'step') (Chat-Text).Substring([math]::Max(0, (Chat-Text).Length - 200))
        $empty = Defence
        Expect 'without rounds or power none is ready' ($empty -match 'Turrets ready: 0 of 3') $empty
        Fuel 8 -60 10
        Fuel -14 -60 10
        Fuel -13 -60 9
        Go 0.5 -60 -4.5 0 20
        Expect 'fed and loaded all three are ready' (Wait-Until { Turrets-Ready 3 } 3600 20) (Defence)
        Go 12.5 -60 7.5 0 40
        Ctl interact 12 -60 10 | Out-Null
        Ctl wait 10 | Out-Null
        Expect 'an empty hand reads the rounds' (Told 'ready. Rounds: 200/200')
        foreach ($k in 1, 2) {
            Ctl key shift down | Out-Null; Ctl wait 5 | Out-Null
            Ctl interact 12 -60 10 | Out-Null; Ctl wait 10 | Out-Null
            Ctl key shift up | Out-Null; Ctl wait 5 | Out-Null
            if ($k -eq 1) { $off = (Told 'switched off') -and (Turrets-Ready 2) }
        }
        Expect 'a sneaking one switches it off and on' ($off -and (Wait-Until { Turrets-Ready 3 } 100 10)) (Defence)
        Camera 0.5 -55 -0.5 0 25; Clean-Shot 'turrets-1-ready'
        Open-Window 'foundry menu zones'; Rail 2; Chip @('Orders and zones', 'Work orders', 'Requests', 'Rooms', 'Areas', 'Power') 5; Away; Evidence-Shot 'turrets-2-power-tab'; Close-Windows
    }
    Block-Of 'they shoot' {
        Cmd 'summon minecraft:cow 14.5 -60 22.5 {NoAI:1b,Tags:["calm"]}' | Out-Null
        Camera 0.5 -54 4.5 0 25
        foreach ($k in 0..3) { Husk "$(-9 + 7 * $k).5 -60 24.5" "w$k" 'NoAI:1b,' }
        Husk '-4.5 -60 44.5' 'w4' 'NoAI:1b,'
        foreach ($k in 1..4) { Ctl wait 6 | Out-Null; Clean-Shot "turrets-3-fire-$k" }
        Expect 'the husks fall' (Wait-Until { (Standing) -eq 0 } 1200 10) "$(Standing) left; $(Count-Entity '@e[tag=foe,tag=foundry.downed]') knocked down, $(Count-Entity '@e[tag=foe,tag=foundry.corpse]') dead"
        Expect 'the cow beside them is unhurt' ((Health-Of '@e[tag=calm,limit=1]') -eq 10) "health $(Health-Of '@e[tag=calm,limit=1]')"
        $d = (Read-Camp).defences.turrets
        Note "turrets: $(Json $d)"
        Expect 'every turret spent rounds' (-not ($d | Where-Object { $_.ammo -in 200, 120, 40 })) (($d | ForEach-Object { "$($_.kind) $($_.ammo)" }) -join ', ')
    }
    Block-Of 'cut off they are idle' {
        Cmd 'setblock 10 -60 10 minecraft:air' | Out-Null
        Expect 'without its cable the sentry is not ready' (Wait-Until { Turrets-Ready 2 } 300 10) (Defence)
        Cmd 'setblock 10 -60 10 foundry_settlements:tin_cable_4x' | Out-Null
        Expect 'with it, it is' (Wait-Until { Turrets-Ready 3 } 600 10) (Defence)
    }
    Block-Of 'taken down and blown up' {
        foreach ($at in '12 -60 10', '-12 -60 11', '-5 -60 10') { Cmd "setblock $at minecraft:air" | Out-Null }
        Ctl wait 60 | Out-Null
        Cmd 'kill @e[tag=foe]' | Out-Null
        Cmd 'setblock 20 -60 20 foundry_settlements:sentry_turret' | Out-Null
        Ctl wait 10 | Out-Null
        Husk '22.5 -60 20.5' 'near'
        Go 20.5 -60 17.5 0 30
        Cmd 'gamemode survival' | Out-Null
        Cmd 'item replace entity @s weapon.mainhand with minecraft:diamond_pickaxe' | Out-Null
        Ctl break 20 -60 20 | Out-Null
        Ctl wait 20 | Out-Null
        Cmd 'gamemode creative' | Out-Null
        Expect 'a member takes one down without a bang' ((Is-Block '20 -60 20' 'minecraft:air') -and (Health-Of '@e[tag=near,limit=1]') -eq 20) "husk $(Health-Of '@e[tag=near,limit=1]')"
        Cmd 'kill @e[tag=foe]' | Out-Null
        foreach ($at in '20 -60 20', '22 -60 20', '24 -60 20') { Cmd "setblock $at foundry_settlements:sentry_turret" | Out-Null }
        Ctl wait 10 | Out-Null
        Camera 22.5 -56 11.5 0 25; Clean-Shot 'turrets-4-before'
        Husk '26.5 -60 20.5' 'near'
        Cmd 'setblock 20 -60 20 minecraft:air destroy' | Out-Null
        Ctl wait 3 | Out-Null
        Clean-Shot 'turrets-5-explosion'
        Ctl wait 20 | Out-Null
        Expect 'destroyed, it explodes and takes the two beside it along' ((Is-Block '22 -60 20' 'minecraft:air') -and (Is-Block '24 -60 20' 'minecraft:air'))
        Expect 'the blast hurts an enemy' ((Health-Of '@e[tag=near,limit=1]') -lt 20) "husk $(Health-Of '@e[tag=near,limit=1]')"
        Cmd 'kill @e[tag=foe]' | Out-Null
    }
}
function Volley([string] $victim, [int] $owner, [double] $dz, [int] $count) {
    $p = Entity-Pos $victim
    foreach ($k in 1..$count) {
        Cmd "tp $victim $($p -join ' ')" | Out-Null
        Cmd "summon minecraft:arrow $($p[0]) $($p[1] + 1.2) $($p[2] + 6 * $dz) {Motion:[0.0d,0.05d,$(-1.5 * $dz)d],Owner:[I;8,5,1,$owner],damage:0.01d,Tags:[`"shot`"]}" | Out-Null
        Ctl wait 12 | Out-Null
    }
    Ctl wait 20 | Out-Null
    # An arrow that hit is gone; one that was stopped or missed flew on.
    $on = Count-Entity '@e[tag=shot]'
    try { Cmd 'kill @e[tag=shot]' | Out-Null } catch { }
    $on
}
function Part-Mortar {
    $names = @(Colony 'Bulwark' 6 'normal')
    $crew = Assign $names @('guard', 'haul')
    Say "foundry skill set $($crew['guard']) guard 10" | Out-Null
    foreach ($s in @('foundry_settlements:blast_shell', 12), @('foundry_settlements:flame_shell', 4), @('foundry_settlements:pulse_shell', 4), @('foundry_settlements:starfall_shell', 2)) { Stock $s[0] $s[1] }
    Cmd 'setblock 8 -60 4 foundry_settlements:siege_mortar' | Out-Null
    Ctl wait 20 | Out-Null
    Camera 11.5 -58 1.5 45 20; Clean-Shot 'mortar-1-stands'
    Block-Of 'a bombardment' {
        $near = Ask 'foundry mortar fire 8 -60 9 1 blast'
        Expect 'five blocks away is too near' ($near -match '12 to 180') $near
        foreach ($k in -2..2) { foreach ($m in -1..1) { Husk "$(8 + 2 * $k).5 -60 $(44 + 2 * $m).5" 'camp' } }
        $all = Standing
        Say 'foundry mortar fire 8 -60 44 3 blast' | Out-Null
        Go 0.5 -60 -4.5 0 20
        $loaded = Wait-Until { @((Read-Camp).defences.flights).Count -gt 0 -or (Held 'foundry_settlements:blast_shell') -lt 12 } 900 20
        Camera 11.5 -58 1.5 45 20; Ctl wait 100 | Out-Null; Clean-Shot 'mortar-2-gunner'
        Camera 8.5 -52 32.5 0 30
        foreach ($k in 1..10) { Ctl wait 12 | Out-Null; Clean-Shot "mortar-3-fall-$k" }
        Expect 'three shells are fired' (Wait-Until { (Held 'foundry_settlements:blast_shell') -le 9 } 1600 20) "$(Held 'foundry_settlements:blast_shell') left"
        Ctl wait 160 | Out-Null
        Expect 'the husks at the target fall' ((Standing) -lt $all) "$all standing, then $(Standing)"
        Expect 'the ground is whole' (Is-Block '8 -61 44' 'minecraft:grass_block')
        Say 'foundry mortar fire 8 -60 44 1 flame' | Out-Null
        Expect 'a flame shell sets them alight' (Wait-Until { (Count-Entity '@e[tag=camp,nbt=!{Fire:0s},nbt=!{Fire:-1s}]') -gt 0 } 900 10)
        Clean-Shot 'mortar-4-flame'
        Expect 'hold stops them' ((Ask 'foundry mortar hold') -match 'hold')
        Cmd 'kill @e[tag=foe]' | Out-Null
    }
    Block-Of 'cover' {
        $v = $names | Where-Object { $_ -notin $crew.Values } | Select-Object -First 1
        Post $v '-20.5 -60 0.5'
        Cmd 'summon minecraft:cow -20.5 -60 14.5 {NoAI:1b,UUID:[I;8,5,1,1]}' | Out-Null
        Cmd 'summon minecraft:cow -20.5 -60 -13.5 {NoAI:1b,UUID:[I;8,5,1,2]}' | Out-Null
        Cmd "effect give $(Selector $v) minecraft:resistance infinite 4 true" | Out-Null
        Cmd "attribute $(Selector $v) minecraft:knockback_resistance base set 1" | Out-Null
        $p = Entity-Pos (Selector $v)
        $p = @(([math]::Floor($p[0]) + 0.5), $p[1], ([math]::Floor($p[2]) + 0.5))
        Cmd "tp $(Selector $v) $($p -join ' ')" | Out-Null
        $cell = "$([math]::Floor($p[0])) -60 $([math]::Floor($p[2]) + 1)"
        $clear = { foreach ($n in $names) { if ($n -ne $v) { Cmd "tp $(Selector $n) 16.5 -60 -8.5" | Out-Null } } }
        & $clear; $open = Volley (Selector $v) 1 1 20
        Cmd "setblock $cell foundry_settlements:sandbag_barricade" | Out-Null
        Camera ($p[0] - 5) -58 ($p[2] + 4) -130 20; Clean-Shot 'mortar-5-cover'
        & $clear; $front = Volley (Selector $v) 1 1 20
        & $clear; $back = Volley (Selector $v) 2 -1 20
        Expect 'sandbags stop about half of the arrows from their side' ($open -le 3 -and $front -ge 6 -and $front -le 16) "flew on: $open of 20 in the open, $front behind the bags"
        Expect 'and none from behind' ($back -le 3) "$back of 20"
        $p2 = Entity-Pos (Selector $v)
        Note "the colonist stood at $($p -join ' '), now $($p2 -join ' ')"
    }
}

# ---------------------------------------------------------------------------------------------------------- #892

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
function Raiders { Count-Entity '@e[type=!player,nbt={PersistenceRequired:1b},distance=..200]' }
function Fort([int] $people) {
    $names = @(Colony 'Keep' $people 'normal')
    foreach ($n in $names) { Only $n @() | Out-Null }
    Raid-Ground
    Cmd 'setblock 0 -60 2 foundry_settlements:town_hall' | Out-Null
    $names
}
function Ring([int] $r, [string] $block, [int] $tall) {
    foreach ($box in "-$r -60 -$r $r $(-61 + $tall) -$r", "-$r -60 $r $r $(-61 + $tall) $r", "-$r -60 -$r -$r $(-61 + $tall) $r", "$r -60 -$r $r $(-61 + $tall) $r") { Cmd "fill $box $block" | Out-Null }
}
function Part-Sappers {
    $names = @(Fort 5)
    Ring 24 'minecraft:stone_bricks' 4
    Cmd 'setblock 24 -60 0 minecraft:chest' | Out-Null
    Camera 0.5 -30 0.5 0 60; Clean-Shot 'sappers-1-wall'
    Raid 'tactic sappers 10'
    Block-Of 'the breach' {
        Note "state: $(Raid-State)"
        Expect 'the letter names them' (Wait-Until { Told 'Sapper' } 200 10)
        $dug = Wait-Until { (Raid-State) -match '[1-9]\d* blocks breached' } 5000 20
        $said = Raid-State
        Expect 'they dig through the wall' $dug $said
        Expect 'the chest in the wall stands' (Is-Block '24 -60 0' 'minecraft:chest')
        Expect 'raiders come in through it' (Wait-Until { (Count-Entity '@e[type=!player,type=!item,type=!foundry_settlements:colonist,x=-23,y=-61,z=-23,dx=46,dy=8,dz=46]') -gt 0 } 1600 20)
        $holes = @(foreach ($k in -24..24) { foreach ($side in @($k, -24), @($k, 24), @(-24, $k), @(24, $k)) { if (-not ($side[0] -eq 24 -and $side[1] -eq 0) -and -not (Is-Block "$($side[0]) -60 $($side[1])" 'minecraft:stone_bricks')) { , $side } } })
        Note "holes: $(($holes | ForEach-Object { "$($_[0]) $($_[1])" }) -join ', ')"
        Expect 'the hole is a small one' ($holes.Count -ge 1 -and $holes.Count -le 8) "$($holes.Count) cells"
        if ($holes.Count) { $h = @($holes[0]); $in = @(([math]::Sign($h[0]) * [int] ([math]::Abs($h[0]) -eq 24)), ([math]::Sign($h[1]) * [int] ([math]::Abs($h[1]) -eq 24))); Aim ($h[0] - 9 * $in[0] + 0.5) -55 ($h[1] - 9 * $in[1] + 0.5) @(($h[0] + 0.5), -59, ($h[1] + 0.5)); Clean-Shot 'sappers-2-breach' }
        Clean-Shot 'sappers-3-inside'
        Note "in the wall now: $($holes | ForEach-Object { (Ctl block $_[0] -60 $_[1]) })"
        Say 'foundry raid end' | Out-Null
        Note "after: $(Raid-State)"
    }
}
function Part-Siege {
    $names = @(Fort 4)
    Raid 'tactic siege 12'
    Block-Of 'the camp and its shells' {
        Expect 'the letter names it' (Wait-Until { Told 'Siege' } 200 10)
        Expect 'mortars are raised' (Wait-Until { (Raid-State) -match '[1-9]\d* mortars' } 3000 20) (Raid-State)
        $works = (Read-Camp).raids.active.siege
        Note "works: $(Json $works)"
        $m = @($works.mortars)[0]; if (-not $m) { throw 'no mortar in the save' }
        Aim ($m[0] + 0.5 + 8 * [math]::Sign($m[0])) ($m[1] + 6) ($m[2] + 0.5 + 8 * [math]::Sign($m[2])) @(($m[0] + 0.5), $m[1], ($m[2] + 0.5)); Clean-Shot 'siege-1-camp'
        $before = [int] $works.shells
        # A copy of the hut high above tells what the shells break.
        Cmd 'clone -18 -60 -18 -6 -52 -6 -18 -40 -18' | Out-Null
        $whole = { try { (Cmd 'execute if blocks -18 -60 -18 -6 -52 -6 -18 -40 -18 all').success -ne $false } catch { $false } }
        Expect 'the hut is whole before' (& $whole)
        Aim -4.5 -51 -4.5 @(-11.5, -59, -11.5)
        Expect 'a salvo falls' (Wait-Until { (Raid-State) -match '(\d+) salvos left' -and [int] $Matches[1] -lt $before } 2400 10) "$before salvos, then $(Raid-State)"
        foreach ($k in 1..3) { Clean-Shot "siege-2-shelling-$k"; Ctl wait 8 | Out-Null }
        Expect 'and breaks a building' (Wait-Until { -not (& $whole) } 1800 20)
        Clean-Shot 'siege-3-hut'
        Aim -18.5 -51 -18.5 @(-11.5, -59, -11.5); Clean-Shot 'siege-4-hut-behind'
        foreach ($p in @($works.mortars)) { Cmd "setblock $($p -join ' ') minecraft:air" | Out-Null }
        Expect 'without mortars they charge' (Wait-Until { Told 'left their mortars' } 300 10) (Raid-State)
        Expect 'the raid state says so' ((Raid-State) -match 'raiding') (Raid-State)
        Say 'foundry raid end' | Out-Null
        Ctl wait 120 | Out-Null
        $c = @($works.crates)[0]
        Expect 'their camp is cleared' (-not (Is-Block ($c -join ' ') 'minecraft:hay_block')) (Raid-State)
    }
}
function Part-Counter {
    $names = @(Fort 5)
    Only $names[0] @('guard') | Out-Null
    Say "foundry skill set $($names[0]) guard 20" | Out-Null
    Stock 'foundry_settlements:blast_shell' 16
    Cmd 'setblock 8 -60 4 foundry_settlements:siege_mortar' | Out-Null
    Ask 'foundry mortar hold' | Out-Null
    Raid 'tactic siege 12'
    Block-Of 'counter-mortar fire' {
        Expect 'their mortar is raised' (Wait-Until { (Raid-State) -match '[1-9]\d* mortars' } 3000 20) (Raid-State)
        $works = (Read-Camp).raids.active.siege
        $m = @($works.mortars)[0]
        Note "works: $(Json $works)"
        Aim ($m[0] + 0.5 + 8 * [math]::Sign($m[0])) ($m[1] + 6) ($m[2] + 0.5 + 8 * [math]::Sign($m[2])) @(($m[0] + 0.5), $m[1], ($m[2] + 0.5)); Clean-Shot 'counter-1-before'
        $held = Held 'foundry_settlements:blast_shell'
        Ask 'foundry mortar auto' | Out-Null
        $over = Wait-Until { Told 'left their mortars' } 3000 5
        foreach ($k in 1..3) { Clean-Shot "counter-2-shelled-$k"; Ctl wait 6 | Out-Null }
        Expect 'shells of the settlement drive them to charge' $over (Raid-State)
        $gone = @(@($works.mortars) + @($works.crates) | Where-Object { $id = Block-State-Of ($_ -join ' '); $id -notmatch 'cauldron|hay_block' })
        Expect 'and broke their mortar or supplies' ($gone.Count -gt 0) "$($gone.Count) of $(@($works.mortars).Count + @($works.crates).Count) gone, $(Held 'foundry_settlements:blast_shell') of $held shells left"
        Say 'foundry raid end' | Out-Null
    }
}
function Part-Skyfall {
    $names = @(Fort 4)
    # A courtyard round the town hall, a room under two layers and one under a single layer.
    foreach ($room in @(-12, -57), @(8, -57)) {
        $x = $room[0]
        Cmd "fill $x -60 -4 $($x + 6) -57 2 minecraft:stone_bricks hollow" | Out-Null
        Cmd "setblock $($x + 3) -60 -4 minecraft:oak_door[half=lower]" | Out-Null; Cmd "setblock $($x + 3) -59 -4 minecraft:oak_door[half=upper]" | Out-Null
        Cmd "fill $x -61 -4 $($x + 6) -61 2 minecraft:stone_bricks" | Out-Null
    }
    Cmd 'fill -12 -56 -4 -6 -56 2 minecraft:stone_bricks' | Out-Null
    Camera 0.5 -48 -16.5 0 45; Clean-Shot 'skyfall-1-courtyard'
    Raid 'tactic skyfall 12'
    Block-Of 'the landing' {
        Expect 'the letter warns' (Wait-Until { Told 'Skyfall' } 200 10)
        $l = (Read-Camp).raids.active.landing
        Note "landing: $(Json $l)"
        Ctl wait 60 | Out-Null
        Clean-Shot 'skyfall-2-smoke'
        Expect 'nobody is down during the warning' ($null -ne $l -and (Raid-State) -match '0 of')  (Raid-State)
        Expect 'they land inside' (Wait-Until { Told 'landed inside' } 900 5)
        $spot = @($l.spots)[0]
        Aim ($spot[0] + 12) ($spot[1] + 9) ($spot[2] - 12) @(($spot[0] + 0.5), $spot[1], ($spot[2] + 0.5)); Clean-Shot 'skyfall-3-landed'
        $box = '@e[type=!player,type=!item,type=!foundry_settlements:colonist'
        $in = Count-Entity "$box,x=-20,y=-61,z=-20,dx=40,dy=12,dz=40]"
        Expect 'round the town hall' ($in -gt 0) "$in of them within 20 blocks"
        Expect 'none in the room under two layers' ((Count-Entity "$box,x=-11,y=-60,z=-3,dx=4,dy=2,dz=4]") -eq 0)
        Expect 'whose roof is whole' ((Cmd 'execute if blocks -12 -57 -4 -6 -57 2 -12 -56 -4 all').success -ne $false)
        $holes = @(9..13 | ForEach-Object { $x = $_; -3..1 | Where-Object { Is-Block "$x -57 $_" 'minecraft:air' } }).Count
        Note "holes in the single roof: $holes"
        Say 'foundry raid end' | Out-Null
    }
}
function Part-Split {
    $names = @(Fort 4)
    Raid 'tactic split 16'
    Block-Of 'two or three sides' {
        Expect 'the letter names it' (Wait-Until { Told 'Split' } 200 10)
        $a = (Read-Camp).raids.active
        $at = @($a.points | ForEach-Object { , $_.spawn })
        Note "points: $(Json $at); charge at $($a.charge_at), now $(Game-Time)"
        $angles = @($at | ForEach-Object { [math]::Atan2($_[2] + 0.0, $_[0] + 0.0) * 180 / [math]::PI })
        $least = 360
        foreach ($i in 0..($angles.Count - 1)) { foreach ($j in 0..($angles.Count - 1)) { if ($i -lt $j) { $d = [math]::Abs($angles[$i] - $angles[$j]); $least = [math]::Min($least, [math]::Min($d, 360 - $d)) } } }
        Expect 'they gather on two or three sides at least 60 degrees apart' ($at.Count -in 2, 3 -and $least -ge 58) "$($at.Count) sides, $([int] $least) degrees"
        $wait = [long] $a.charge_at - [long] $a.started
        Expect 'and wait one to two minutes' ($wait -ge 1200 -and $wait -le 2400) "$wait ticks"
        $k = 0
        foreach ($p in $at) { $k++; Aim ($p[0] + 0.5 - 10 * [math]::Sign($p[0])) ($p[1] + 7) ($p[2] + 0.5 - 10 * [math]::Sign($p[2])) @(($p[0] + 0.5), $p[1], ($p[2] + 0.5)); Clean-Shot "split-$k-side" }
        Camera 0.5 -40 0.5 0 60
        Expect 'then all charge together' (Wait-Until { Told 'charging from every side' } 2600 20) (Raid-State)
        Ctl wait 100 | Out-Null
        $p = Entity-Pos (@(Member-Uuids)[0])
        if ($p) { Aim ($p[0] + 10) ($p[1] + 7) ($p[2] + 10) $p; Clean-Shot 'split-4-charge' }
        Say 'foundry raid end' | Out-Null
    }
}

# ---------------------------------------------------------------------------------------------------------- #895
$cowUuid = '00000008-0000-0005-0000-000100000001'
function Shoot([string] $victim, [int] $count, [double] $damage = 1, [int] $gap = 14) {
    foreach ($k in 1..$count) {
        $p = Entity-Pos $victim
        Cmd "summon minecraft:arrow $($p[0]) $($p[1] + 1.2) $($p[2] + 5) {Motion:[0.0d,0.05d,-1.5d],Owner:[I;8,5,1,1],damage:${damage}d,Tags:[`"shot`"]}" | Out-Null
        Ctl wait $gap | Out-Null
    }
    try { Cmd 'kill @e[tag=shot]' | Out-Null } catch { }
}
function Draft([string] $name) { Open-Window "foundry menu $name overview"; Press 'Draft'; Close-Windows }
# Draft twice: the second time they hold the spot they stand on.
function Post([string] $name, [string] $at) {
    if ((Person (Read-Camp) $name).drafted) { Draft $name }
    Cmd "tp $(Selector $name) $at" | Out-Null
    Draft $name
    Ctl wait 20 | Out-Null
}
function Worn([string] $name) { (Person (Read-Camp) $name).utility }
function Wear([string] $name, [string] $gear) {
    if ((Person (Read-Camp) $name).drafted) { Draft $name }
    Say "foundry gear $name $gear" | Out-Null
    Wait-Until { $u = Worn $name; $u -and $u.gear -eq $script:gearNames[$gear] } 1600 100
}
$gearNames = @{ ward_belt = 'WardBelt'; smoke_satchel = 'SmokeSatchel'; stun_arc_rod = 'StunRod'; frenzy_rod = 'FrenzyRod'; triple_blast_launcher = 'TripleLauncher'; siege_launcher = 'SiegeLauncher' }
function Part-Ward {
    $names = @(Colony 'Aegis' 6 'normal')
    Cmd 'setblock 7 -60 4 foundry_settlements:fabrication_bench' | Out-Null
    Say 'foundry grant Metallurgy' | Out-Null
    $crew = Assign $names @('smith', 'haul')
    Say "foundry skill set $($crew['smith']) smith 9" | Out-Null
    foreach ($s in @('foundry_settlements:plasteel', 4), @('minecraft:amethyst_shard', 8), @('minecraft:redstone', 16), @('minecraft:leather', 4), @('minecraft:gunpowder', 4), @('minecraft:charcoal', 4)) { Stock $s[0] $s[1] }
    $v = $names | Where-Object { $_ -notin $crew.Values -and (Ruled-Out $_) -notmatch 'violence' } | Select-Object -First 1
    Block-Of 'made at the fabrication bench' {
        Say 'foundry fabricate smoke_satchel 1' | Out-Null
        Say 'foundry fabricate ward_belt 1' | Out-Null
        Open-Window 'foundry menu bench'; Evidence-Shot 'ward-1-bench'; Close-Windows
        Expect 'a smith makes a satchel' (Wait-Until { (Held 'foundry_settlements:smoke_satchel') -ge 1 } 3000 20)
        Expect 'and a Ward Belt' (Wait-Until { (Held 'foundry_settlements:ward_belt') -ge 1 } 6000 20)
        Note "store: $(Items $store)"
    }
    Block-Of 'the ward' {
        if (-not (Held 'foundry_settlements:ward_belt')) { Stock 'foundry_settlements:ward_belt' 1 }
        Expect 'they put the belt on' (Wear $v 'ward_belt') (Json (Worn $v))
        Open-Window "foundry menu $v gear"; foreach ($k in 1..3) { Ctl scroll-at 300 200 -4 | Out-Null; Away; Evidence-Shot "ward-2-gear-tab-$k" }; Close-Windows
        Post $v '-19.5 -60 0.5'
        Cmd 'summon minecraft:cow -19.5 -60 14.5 {NoAI:1b,UUID:[I;8,5,1,1]}' | Out-Null
        Husk '-19.5 -60 -20.5' 'far'
        Ctl wait 800 | Out-Null
        $was = Health-Of (Selector $v); $w0 = Worn $v
        $p = Entity-Pos (Selector $v)
        Camera ($p[0] - 4) -59 ($p[2] + 3) -127 10
        Ctl wait 10 | Out-Null; Clean-Shot 'ward-3-ring'
        Shoot (Selector $v) 3 1
        $w1 = Worn $v
        Expect 'three arrows cost the ward energy and the wearer nothing' ((Health-Of (Selector $v)) -ge $was -and [double] $w1.ward.energy -gt 0) "health $was to $(Health-Of (Selector $v)); ward $(Json $w0.ward) to $(Json $w1.ward)"
        Cmd "damage $(Selector $v) 2 minecraft:mob_attack" | Out-Null
        Ctl wait 5 | Out-Null
        $blow = Health-Of (Selector $v)
        Expect 'a blow goes through' ($blow -lt $was) "health $was to $blow"
        Cmd "damage $(Selector $v) 1 foundry_settlements:static_surge" | Out-Null
        Ctl wait 2 | Out-Null; Clean-Shot 'ward-4-break'
        $w2 = Worn $v
        Expect 'a surge breaks it' ([bool] $w2.ward.broken) (Json $w2.ward)
        $was = Health-Of (Selector $v)
        Shoot (Selector $v) 2 1
        Expect 'then arrows hurt' ((Health-Of (Selector $v)) -lt $was) "health $was to $(Health-Of (Selector $v))"
        Say "foundry body heal $v" | Out-Null
        Ctl wait 700 | Out-Null
        $was = Health-Of (Selector $v)
        Shoot (Selector $v) 1 1
        Expect 'half a minute later it is up again' ((Health-Of (Selector $v)) -ge $was) "health $was to $(Health-Of (Selector $v))"
    }
}
function Member-Uuids { @((Read-Camp).raids.active.points | ForEach-Object { $_.members } | ForEach-Object { Uuid-Text $_.uuid }) }
function Order-Attack([string] $uuid) {
    $p = Entity-Pos $uuid
    Go ($p[0]) $p[1] ($p[2] - 2.5) 0 10
    Ctl wait 10 | Out-Null
    $near = @((Ctl entities 6 | ConvertFrom-Json).entities | Sort-Object { [math]::Abs($_.pos[0] - $p[0]) + [math]::Abs($_.pos[2] - $p[2]) })
    Ctl interact-entity $near[0].id | Out-Null
    Ctl wait 5 | Out-Null
}
# A colonist who may fight, wearing the device before the raiders come: nobody changes gear in a fight.
function Fighter([string] $gear) {
    $names = @(Colony 'Aegis' 6 'normal')
    foreach ($n in $names) { Only $n @() | Out-Null }
    Raid-Ground
    $v = $names | Where-Object { -not (Ruled-Out $_) } | Select-Object -First 1
    if (-not $v) { $v = $names | Where-Object { (Ruled-Out $_) -notmatch 'violence' } | Select-Object -First 1 }
    Stock "foundry_settlements:$gear" 1
    Expect "they take the $gear" (Wear $v $gear) (Json (Worn $v))
    $v
}
# Raiders in a line that stand still, and the colonist some way from them.
function Line-Up([string] $name, [double] $z) {
    Raid 'barbarian 6'
    Ctl wait 40 | Out-Null
    $u = @(Member-Uuids)
    foreach ($k in 0..($u.Count - 1)) { Cmd "data merge entity $($u[$k]) {NoAI:1b}" | Out-Null; Cmd "tp $($u[$k]) $(-24 + 3 * $k).5 -60 $z" | Out-Null }
    Post $name '-19.5 -60 14.5'
    $u
}
function Part-Devices {
    Block-Of 'smoke' {
        $script:v = Fighter 'smoke_satchel'
        Post $v '-19.5 -60 0.5'
        Cmd 'summon minecraft:cow -19.5 -60 14.5 {NoAI:1b,UUID:[I;8,5,1,1]}' | Out-Null
        Shoot (Selector $v) 1 0.5
        $p = Entity-Pos (Selector $v)
        Camera ($p[0] - 9) -57 ($p[2] + 5) -120 15; Clean-Shot 'devices-1-smoke'
        $s = @((Read-Camp).smoke)
        Expect 'a hit bursts it' ($s.Count -eq 1) (Json $s)
        $missed = 0
        foreach ($k in 1..14) { $h = Health-Of (Selector $v); Shoot (Selector $v) 1 0.5; if ((Health-Of (Selector $v)) -ge $h) { $missed++ } }
        Expect 'most shots through it miss' ($missed -ge 6) "$missed of 14"
        Say "foundry body heal $v" | Out-Null
    }
    Block-Of 'the Stun Arc Rod' {
        Stock 'foundry_settlements:stun_arc_rod' 1
        Expect 'they take the Stun Arc Rod' (Wear $v 'stun_arc_rod') (Json (Worn $v))
        $u = @(Line-Up $v 30.5)
        Order-Attack $u[0]
        $said = Ask "foundry gear $v use"
        Camera -25.5 -57 22.5 -10 20
        Ctl wait 20 | Out-Null; Clean-Shot 'devices-2-rod-charge'
        Expect 'the rod lays a raider down' (Wait-Until { @((Read-Camp).raid_ai.fates.downed).Count -gt 0 -and (Json (Worn $v)) -match '"used":1' } 400 100) $said
        Clean-Shot 'devices-3-rod-down'
        Note "raid_ai: $(Json (Read-Camp).raid_ai)"
        Say 'foundry raid end' | Out-Null
    }
}
function Part-Frenzy {
    Block-Of 'the Frenzy Rod' {
        $v = Fighter 'frenzy_rod'
        $u = @(Line-Up $v 30.5)
        # Kept alive: the colonist strikes the target too.
        Cmd "effect give $($u[1]) minecraft:resistance infinite 4 true" | Out-Null
        $rest = @(0, 2, 3, 4, 5 | Where-Object { $_ -lt $u.Count })
        Order-Attack $u[1]
        $said = Ask "foundry gear $v use"
        Camera -20.5 -56 22.5 0 25
        Ctl wait 30 | Out-Null
        $was = @{}; foreach ($k in $rest) { $was[$k] = Health-Of $u[$k] }
        Cmd "data merge entity $($u[1]) {NoAI:0b}" | Out-Null
        Expect 'the Frenzy Rod turns one, who strikes the others' (Wait-Until { ($rest | Where-Object { (Health-Of $u[$_]) -lt $was[$_] }) } 600 10) $said
        Clean-Shot 'frenzy-1-strikes'
        $f = @((Read-Camp).raid_ai.frenzied | Where-Object { $_ })
        Expect 'and is kept as frenzied in the save' ($f.Count -eq 1) (Json $f)
        Say 'foundry raid end' | Out-Null
    }
}
function Part-Launcher([string] $gear) {
    Block-Of "the $gear" {
        $v = Fighter $gear
        Open-Window "foundry menu $v gear"; Ctl scroll-at 300 200 -8 | Out-Null; Away; Evidence-Shot "launcher-$gear-tab"; Close-Windows
        $u = @(Line-Up $v 42.5)
        $was = @{}; foreach ($m in $u) { $was[$m] = Health-Of $m }
        Order-Attack $u[1]
        Camera -36.5 -55 30.5 -50 15
        $said = Ask "foundry gear $v use"
        foreach ($k in 1..8) { Ctl wait 10 | Out-Null; Clean-Shot "launcher-$gear-$k" }
        Expect 'it fires and hurts' ((Wait-Until { ($u | Where-Object { (Health-Of $_) -lt $was[$_] }) } 300 10) -and $said -match 'uses') $said
        Expect 'and breaks no block' (-not (-24..-8 | Where-Object { -not (Is-Block "$_ -61 42" 'minecraft:grass_block') }))
        $w = Worn $v
        Expect 'it is used up' (-not $w -or $w.gear -ne $gearNames[$gear]) (Json $w)
        Say 'foundry raid end' | Out-Null
    }
}

function Part-Smoke {
    $names = @(Colony 'Aegis' 4)
    foreach ($n in $names) { Only $n @() | Out-Null }
    $v = $names | Where-Object { (Ruled-Out $_) -notmatch 'violence' } | Select-Object -First 1
    Stock 'foundry_settlements:smoke_satchel' 1
    Block-Of 'smoke hides them from a turret' {
        Expect 'they take the satchel' (Wear $v 'smoke_satchel') (Json (Worn $v))
        Say 'foundry event fire field_fortress' | Out-Null
        $where = @((Read-Camp).trade.events.fortress.parts)
        $guns = @()
        foreach ($p in $where) {
            $at = $p -join ' '
            if (Is-Block $at 'minecraft:crying_obsidian') { Cmd "setblock $at minecraft:stone" | Out-Null } elseif (Is-Block $at 'minecraft:dispenser') { $guns += , $p }
        }
        $cx = ($where | ForEach-Object { $_[0] } | Measure-Object -Average).Average; $cz = ($where | ForEach-Object { $_[2] } | Measure-Object -Average).Average
        $gun = $guns[0]
        $dx = [math]::Sign($gun[0] - $cx + 0.01); $dz = [math]::Sign($gun[2] - $cz + 0.01)
        $x = $gun[0] + 8 * $dx + 0.5; $z = $gun[2] + 8 * $dz + 0.5
        Note "fortress parts $(Json $where), turret $(Json $gun), colonist at $x $z"
        foreach ($n in $names) { if ($n -ne $v) { Post $n "$(-40 * $dx).5 -60 $(-40 * $dz).5" } }
        Post $v "$x -60 $z"
        Aim ($x + 5 * $dx + 5 * $dz) -57 ($z + 5 * $dz - 5 * $dx) @($x, -59, $z)
        Clean-Shot 'smoke-1-before'
        Cmd 'difficulty easy' | Out-Null
        $was = Health-Of (Selector $v)
        $hit = Wait-Until { (Count-Entity '@e[type=minecraft:arrow]') -gt 0 -or (Health-Of (Selector $v)) -lt $was } 600 5
        Ctl wait 60 | Out-Null
        Clean-Shot 'smoke-2-cloud'
        Try-Cmd 'kill @e[type=minecraft:arrow]'
        $was = Health-Of (Selector $v)
        Ctl wait 160 | Out-Null
        $shots = Count-Entity '@e[type=minecraft:arrow]'
        $cloud = @((Read-Camp).smoke)
        Expect 'the first shot of the turret bursts the satchel' ($hit -and $cloud.Count -eq 1) (Json $cloud)
        Expect 'through the smoke the turret does not fire' ($shots -eq 0 -and (Health-Of (Selector $v)) -ge $was) "$shots arrows, health $was to $(Health-Of (Selector $v))"
        Ctl wait 200 | Out-Null
        Expect 'once it has cleared it fires again' (Wait-Until { (Count-Entity '@e[type=minecraft:arrow]') -gt 0 } 400 3) "at $(Game-Time), cloud until $($cloud[0].until)"
        Clean-Shot 'smoke-3-after'
        Cmd 'difficulty peaceful' | Out-Null
    }
}

# ---------------------------------------------------------------------------------------------------------- #898
function Inside([string] $name, [int[]] $a, [int[]] $b) { $p = Entity-Pos (Selector $name); $p -and $p[0] -ge $a[0] -and $p[0] -lt $b[0] + 1 -and $p[2] -ge $a[1] -and $p[2] -lt $b[1] + 1 }
function Area([string] $name) { @((Read-Camp).areas.list) | Where-Object { $_.name -eq $name } | Select-Object -First 1 }
function Corner([double] $x, [double] $z) { Go $x -60 ($z - 2.5) 0 40; Ctl wait 10 | Out-Null; Ctl look-at $x -60.05 $z | Out-Null; Ctl wait 8 | Out-Null; Ctl mouse left click | Out-Null; Ctl wait 12 | Out-Null }
# The colony and its yard: nine by seven blocks, and one more colonist of every trade the areas are about.
function Fold {
    $script:names = @(Colony 'Fold' 7 'normal')
    $script:crew = Assign $names @('haul', 'clean', 'firefight', 'guard')
    Raid-Ground
    $script:free = @($names | Where-Object { $_ -notin $crew.Values })
}
function Yard {
    Say 'foundry area add Yard' | Out-Null
    Say 'foundry area paint Yard 10 -61 8 18 -56 14' | Out-Null
}
function In-Yard([string] $name) { Inside $name 10, 8 18, 14 }
function Part-Areas {
    Fold
    Block-Of 'painting with the mouse' {
        Open-Window 'foundry hall'; Hall-Tab 'Areas'; Away; Evidence-Shot 'areas-1-empty'
        Press 'Add'; Away; Evidence-Shot 'areas-2-new'
        Press 'Paint'
        Ctl wait 10 | Out-Null
        Expect 'the window makes way for the brush' ((Screen-Name) -eq 'playing')
        Corner 10.5 8.5; Corner 18.5 14.5
        Go 14.5 -57 4.5 0 40
        Evidence-Shot 'areas-3-painted'
        Ctl mouse right click | Out-Null; Ctl wait 20 | Out-Null
        $a = @((Read-Camp).areas.list)[0]
        Note "area: $(Json $a)"
        Expect 'two corners paint a box' ($null -ne $a -and (Json $a) -match '\d') (Ask 'foundry area')
        $script:yard = $a.name
        Expect 'of nine by seven' ((Ask 'foundry area') -match '\b(\d+) blocks' -and [int] $Matches[1] % 63 -eq 0) "$($Matches[1]) blocks"
    }
    $word = $yard -replace ' ', '_'
    Block-Of 'a colonist keeps to it' {
        $v = $free[0]
        Open-Window "foundry menu $v gear"; Press 'Colonist'; Ctl scroll-at 300 200 -40 | Out-Null; Away; Evidence-Shot 'areas-4-picker'; Close-Windows
        Expect 'the Gear tab sets the area' ((Ask 'foundry area') -match 'kept to by 1')
        Expect 'they walk in' (Wait-Until { In-Yard $v } 1200 20) "at $((Entity-Pos (Selector $v)) -join ' ')"
        $out = 0
        foreach ($k in 1..30) { Ctl wait 20 | Out-Null; if (-not (In-Yard $v)) { $out++ } }
        Expect 'and stay' ($out -eq 0) "outside $out of 30 looks"
        $h = $crew['haul']
        # Any other colonist picks up what it walks past, so all of them stay in.
        foreach ($n in $names) { Say "foundry area colonist $n $word" | Out-Null }
        Expect 'the others go in too' (Wait-Until { -not ($names | Where-Object { -not (In-Yard $_) }) } 1600 20)
        Cmd 'setblock 16 -60 12 minecraft:barrel' | Out-Null
        Say 'foundry zone stockpile 16 -60 12 16 -60 12' | Out-Null
        Cmd 'summon minecraft:item 12.5 -60 10.5 {Item:{id:"minecraft:apple",count:3},Tags:["in"]}' | Out-Null
        Cmd 'summon minecraft:item -12.5 -60 -10.5 {Item:{id:"minecraft:carrot",count:3},Tags:["out"]}' | Out-Null
        $in = Wait-Until { (Count-Entity '@e[tag=in]') -eq 0 } 1200 20
        $out = 0
        foreach ($k in 1..20) { Ctl wait 20 | Out-Null; if (-not (In-Yard $h)) { $out++ } }
        $left = Count-Entity '@e[tag=out]'
        Expect 'a hauler with an area works only inside it' ($in -and $left -eq 1 -and $out -eq 0) "the item inside fetched: $in, the one outside left: $left, the hauler outside $out of 20 looks"
        Say "foundry area colonist $h unrestricted" | Out-Null
        Expect 'without one it fetches the other too' (Wait-Until { (Count-Entity '@e[tag=out]') -eq 0 } 1600 20)
    }
}
function Part-Herd {
    Fold
    Yard
    Block-Of 'an animal keeps to it' {
        Cmd 'summon minecraft:cow 0.5 -60 8.5 {Tags:["pet"]}' | Out-Null
        Ctl wait 10 | Out-Null
        Go 0.5 -60 6.5 0 30
        Cmd 'item replace entity @s weapon.mainhand with minecraft:wheat 16' | Out-Null
        Say 'foundry config tame_revenge_percent 0' | Out-Null
        Say 'foundry config player_tame_skill 20' | Out-Null
        Ctl key shift down | Out-Null
        foreach ($k in 1..8) { $c = @((Ctl entities 6 minecraft:cow | ConvertFrom-Json).entities)[0]; Ctl interact-entity $c.id | Out-Null; Ctl wait 25 | Out-Null; if ((Read-Camp).herd.Count) { break } }
        Ctl key shift up | Out-Null
        Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
        $r = @((Read-Camp).herd)[0]
        Note "herd: $(Json $r)"
        if (-not $r) { throw 'the cow was not tamed' }
        $where = { $q = Entity-Pos '@e[tag=pet,limit=1]'; '{0:n1} {1:n1}' -f $q[0], $q[2] }
        Go 0.5 -60 -4.5 0 20
        Note "free it stands at $(1..6 | ForEach-Object { Ctl wait 40 | Out-Null; "$(& $where);" })"
        Open-Window 'foundry hall'; Hall-Tab 'Areas'; Press 'Open'; Ctl scroll-at 300 200 -40 | Out-Null; Away; Evidence-Shot 'herd-1-page'; Close-Windows
        $tag = if ($r.name) { $r.name } else { 'cow' }
        Say "foundry area animal $($tag -replace ' ', '_') Yard" | Out-Null
        Note "then at $(1..12 | ForEach-Object { Ctl wait 20 | Out-Null; "$(& $where);" })"
        Note "cow: $((Cmd 'data get entity @e[tag=pet,limit=1]').chat -join ' ')"
        $home9 = { $p = Entity-Pos '@e[tag=pet,limit=1]'; $p[0] -ge 10 -and $p[0] -lt 19 -and $p[2] -ge 8 -and $p[2] -lt 15 }
        Expect 'the cow walks in' (Wait-Until $home9 2000 20) "at $((Entity-Pos '@e[tag=pet,limit=1]') -join ' ')"
        $out = 0; foreach ($k in 1..20) { Ctl wait 20 | Out-Null; if (-not (& $home9)) { $out++ } }
        Expect 'and stays' ($out -eq 0) "outside $out of 20 looks"
        Camera 14.5 -54 2.5 0 40; Clean-Shot 'herd-2-inside'
    }
}
function Part-Panic {
    Fold
    Yard
    Block-Of 'panic in a raid' {
        Open-Window 'foundry hall'; Hall-Tab 'Areas'; Away; Evidence-Shot 'panic-1-off'; Press 'Open'; Press 'Safe'; Close-Windows
        Raid 'barbarian 4'
        Open-Window 'foundry hall'; Hall-Tab 'Areas'; Press 'Panic'; Away; Evidence-Shot 'panic-2-on'; Close-Windows
        $civil = @($names | Where-Object { $_ -ne $crew['guard'] })
        Expect 'one press and everyone but the guard is inside' (Wait-Until { -not ($civil | Where-Object { -not (In-Yard $_) }) } 1200 20) (($names | ForEach-Object { "$_ $(((Entity-Pos (Selector $_)) | ForEach-Object { '{0:n1}' -f $_ }) -join ' ')" }) -join ', ')
        Camera 14.5 -54 2.5 0 40; Clean-Shot 'panic-3-lockdown'
        $out = 0; foreach ($k in 1..10) { Ctl wait 20 | Out-Null; if ($civil | Where-Object { -not (In-Yard $_) }) { $out++ } }
        Expect 'and stays there' ($out -eq 0) "someone outside in $out of 10 looks"
        Say 'foundry raid end' | Out-Null
        Expect 'off, they go back to work' ((Ask 'foundry area panic off') -match 'over')
    }
}
function Part-HomeArea {
    Fold
    Block-Of 'the home area' {
        Say 'foundry area home auto off' | Out-Null
        Say 'foundry area erase home -40 -61 -40 40 -50 40' | Out-Null
        Say 'foundry area paint home -16 -61 0 -8 -55 10' | Out-Null
        foreach ($x in -12, 12) {
            Cmd "setblock $x -60 4 foundry_settlements:vomit" | Out-Null
            Cmd "setblock $x -60 8 minecraft:oak_log" | Out-Null
            Cmd "setblock $x -59 8 minecraft:fire" | Out-Null
        }
        Camera 0.5 -54 -2.5 0 35; Clean-Shot 'homearea-1-before'
        $in = Wait-Until { (Is-Block '-12 -59 8' 'minecraft:air') -and (Is-Block '-12 -60 4' 'minecraft:air') } 2400 20
        Expect 'inside it the fire is put out and the dirt cleaned' ($in -and (Is-Block '-12 -60 8' 'minecraft:oak_log')) "fire $(-not (Is-Block '-12 -59 8' 'minecraft:air')), log $(Is-Block '-12 -60 8' 'minecraft:oak_log'), dirt $(-not (Is-Block '-12 -60 4' 'minecraft:air'))"
        $burnt = Wait-Until { -not (Is-Block '12 -60 8' 'minecraft:oak_log') } 4800 40
        Expect 'outside nobody fights the fire or cleans' ($burnt -and -not (Is-Block '12 -60 4' 'minecraft:air')) "log burnt $burnt, dirt $(-not (Is-Block '12 -60 4' 'minecraft:air'))"
        Expect 'and inside it stays out' (Is-Block '-12 -60 8' 'minecraft:oak_log')
        Clean-Shot 'homearea-2-after'
    }
}

# ---------------------------------------------------------------------------------------------------------- #902
function Tonics([string] $name) { (Person (Read-Camp) $name).tonics }
function Takes([string] $name, [string] $kind, [int] $ticks = 1200) {
    $item = "foundry_settlements:$kind"
    if (-not (Held $item)) { Stock $item 16 }
    [void] (Wait-Until { $script:told = Ask "foundry tonic take $name $kind"; $script:told -notmatch 'none in stock' } 800 100)
    $was = Held $item
    [void] (Wait-Until { (Held $item) -lt $was } $ticks 10)
    Ctl wait 260 | Out-Null
    $script:told
}
function Part-Tonics {
    $names = @(Colony 'Still' 5)
    $crew = Assign $names @('cook', 'haul')
    Cmd 'setblock 7 -60 4 minecraft:crafting_table' | Out-Null
    Cmd 'setblock 9 -60 4 minecraft:furnace[facing=north]' | Out-Null
    Cmd 'setblock 4 -60 8 minecraft:barrel' | Out-Null
    Say 'foundry zone stockpile 4 -60 8 4 -60 8' | Out-Null
    $free = @($names | Where-Object { $_ -notin $crew.Values })
    Block-Of 'brewing' {
        Stock 'minecraft:wheat' 12; Stock 'minecraft:sugar' 4
        Say 'foundry bill add cook foundry_settlements:hearth_mash 2' | Out-Null
        Expect 'a cook makes mash' (Wait-Until { (Held 'foundry_settlements:hearth_mash') + (Held 'foundry_settlements:hearth_mash' '4 -60 8') -ge 3 } 2400 20) "chest $(Held 'foundry_settlements:hearth_mash'), barrel $(Held 'foundry_settlements:hearth_mash' '4 -60 8')"
        Set-Held 'foundry_settlements:hearth_mash' 0
        Cmd 'item replace block 4 -60 8 container.0 with foundry_settlements:hearth_mash 6' | Out-Null
        $c = Wait-Until { @((Read-Camp).casks).Count -gt 0 } 600 100
        $k = @((Read-Camp).casks)
        Expect 'mash in a barrel ferments for two days' ($c -and [math]::Abs([long] $k[0].ready - (Game-Time) - 48000) -lt 1500) "$(Json $k), now $(Game-Time)"
        Open-Window 'foundry hall'; Hall-Tab 'Tonics'; Away; Evidence-Shot 'tonics-1-tab'
        Ctl scroll-at 300 200 -40 | Out-Null; Ctl wait 10 | Out-Null; Evidence-Shot 'tonics-2-tab-end'; Close-Windows
        Camera 4.5 -58 5.5 0 45; Clean-Shot 'tonics-3-barrel'
    }
    Block-Of 'policies' {
        Open-Window 'foundry hall'; Hall-Tab 'Tonics'; Press 'Open' ; Away; Evidence-Shot 'tonics-4-policy'; Close-Windows
        $v = $free[0]
        Say "foundry tonic policy $v no_tonics" | Out-Null
        Say "foundry tonic policy $($free[1]) social_only" | Out-Null
        $b = $free[1]
        foreach ($n in $names) { if ($n -ne $b) { Say "foundry tonic policy $n no_tonics" | Out-Null } }
        Stock 'foundry_settlements:hearth_ale' 8
        Ctl wait 260 | Out-Null
        # Nobody drinks for fun in their working hours, nor once they have played enough.
        Cmd 'time set 12600' | Out-Null
        foreach ($n in $v, $b) { Say "foundry recreation $n 5" | Out-Null }
        $drank = Wait-Until { (Held 'foundry_settlements:hearth_ale') -lt 8 } 1200 20
        Ctl wait 400 | Out-Null
        Cmd 'time set 25000' | Out-Null
        Expect 'Social Only drinks an ale for recreation' ($drank -and (Json (Tonics $b)) -match 'hearth_ale') (Json (Tonics $b))
        Expect 'No Tonics does not' ((Json (Tonics $v)) -notmatch 'hearth_ale') (Json (Tonics $v))
        Expect 'an ale at its safe interval makes nobody dependent' ((Json (Tonics $b)) -notmatch '"dependent":true')
        Open-Window "foundry menu $b body"; Away; Evidence-Shot 'tonics-5-health'; Ctl scroll-at 300 200 -40 | Out-Null; Ctl wait 10 | Out-Null; Evidence-Shot 'tonics-6-health-end'; Close-Windows
    }
    Block-Of 'Save and Quit' {
        $was = Json @((Read-Camp).colonists | ForEach-Object { $_.tonics.policy })
        Save-And-Quit
        $c = Read-Camp
        Expect 'policies and barrels came back' ((Json @($c.colonists | ForEach-Object { $_.tonics.policy })) -eq $was -and @($c.casks).Count -gt 0) $was
    }
    Block-Of 'two days later' {
        foreach ($n in $names) { Say "foundry tonic policy $n no_tonics" | Out-Null }
        Skip-Ticks 48200
        Expect 'the mash is ale' ((Held 'foundry_settlements:hearth_ale' '4 -60 8') -ge 1) (Items '4 -60 8')
        Camera 4.5 -58 5.5 0 45; Ctl interact 4 -60 8 | Out-Null; Ctl wait 20 | Out-Null; Evidence-Shot 'tonics-8-ale'; Close-Windows
    }
}
function Part-Draughts {
    $names = @(Colony 'Still' 4)
    foreach ($n in $names) { Only $n @() | Out-Null; Say "foundry tonic policy $n no_tonics" | Out-Null }
    Block-Of 'Vigor Draught and Feverbane' {
        $v = $names[0]
        Cmd "tp $(Selector $v) -23.5 -60 -11.5" | Out-Null
        $was = Walk-Time $v 1
        Say "foundry release $v" | Out-Null
        $said = Takes $v 'vigor_draught'
        Expect 'told to, they drink a Vigor Draught' ((Json (Tonics $v).doses) -match 'vigor_draught') "$said $(Json (Tonics $v))"
        Cmd "tp $(Selector $v) -23.5 -60 -11.5" | Out-Null
        $now = Walk-Time $v 1
        Say "foundry release $v" | Out-Null
        Expect 'which makes them walk faster' ($was / $now -gt 1.1) "$was ticks for 36 blocks, then $now"
        Note "thoughts: $(Ask "foundry thoughts $v")"
        $said = Takes $v 'feverbane'
        Expect 'and Feverbane' ((Json (Tonics $v).doses) -match 'feverbane') "$said $(Json (Tonics $v))"
        Open-Window "foundry menu $v body"; Ctl scroll-at 300 200 -40 | Out-Null; Away; Evidence-Shot 'tonics-7-active'; Close-Windows
    }
    Block-Of 'an outbreak passes over them' {
        $ill = @()
        foreach ($k in 1..4) {
            Say 'foundry event fire disease_outbreak' | Out-Null
            Ctl wait 60 | Out-Null
            foreach ($c in @((Read-Camp).colonists | Where-Object { $_.body.disease -or $_.body.conditions })) { $ill += $c.name; Say "foundry debug illness $($c.name) none" | Out-Null }
        }
        Expect 'Feverbane keeps every outbreak off them' ($ill.Count -ge 4 -and $ill -notcontains $names[0]) "ill in four outbreaks: $($ill -join ', ')"
    }
}
# Many ticks at once. Coming back into the world leaves the client nothing to catch up with.
function Skip-Ticks([int] $ticks, [scriptblock] $then) {
    $from = Game-Time
    Cmd "tick sprint $ticks" | Out-Null
    while ((Game-Time) - $from -lt $ticks -and (Seconds-Left) -gt 60) { Ctl sleep 2 | Out-Null }
    try { Cmd 'tick sprint stop' | Out-Null } catch { }
    Note "$((Game-Time) - $from) ticks passed, $([int] (Seconds-Left)) s left"
    if ($then) { & $then }
    Save-And-Quit
}
function Page-Shots([string] $command, [string] $label, [int] $pages) {
    Open-Window $command; Away; Evidence-Shot "$label-1"
    foreach ($k in 2..$pages) { Ctl scroll-at 300 200 -5 | Out-Null; Ctl wait 10 | Out-Null; Evidence-Shot "$label-$k" }
    Close-Windows
}
function Part-Habit {
    $names = @(Colony 'Still' 2)
    foreach ($n in $names) { Only $n @() | Out-Null; Say "foundry tonic policy $n no_tonics" | Out-Null }
    $v = $names | Where-Object { (Info $_) -notmatch 'Abstainer' } | Select-Object -First 1
    Stock 'minecraft:bread' 64; Stock 'minecraft:bread' 64; Stock 'foundry_settlements:glimmer_dust' 32
    Block-Of 'dependence' {
        Cmd 'tick rate 60' | Out-Null
        $dep = $false; $over = $false
        foreach ($k in 1..24) {
            [void] (Takes $v 'glimmer_dust' 600)
            $t = Tonics $v
            if ($t.overdose) { $over = $true }
            if ($t.habits | Where-Object { $_.dependent }) { $dep = $true; break }
        }
        $script:t = Tonics $v
        Note "after $k doses: $(Json $t)"
        Expect 'doses make them used to it and in the end dependent' ($dep -and [double] @($t.habits)[0].tolerance -gt 0) "$k doses"
        Note "overdose on the way: $over"
        Cmd 'tick rate 20' | Out-Null
        Page-Shots "foundry menu $v body" 'habit-1-dependent' 2
        Expect 'the chat told it' (Told 'Glimmer Dust')
    }
    Block-Of 'withdrawal and recovery' {
        $last = [long] @($t.habits)[0].last
        Skip-Ticks 25000
        $h = @((Tonics $v).habits)[0]
        Note "a day later: $(Json $h)"
        Expect 'a day without it the withdrawal starts' ([long] $h.clean -gt 0) "clean $($h.clean)"
        Page-Shots "foundry menu $v body" 'habit-2-withdrawal' 2
        Open-Window "foundry menu $v mood"; Away; Evidence-Shot 'habit-3-mood'; Close-Windows
        Refresh $names
        Skip-Ticks 122000
        $t = Tonics $v
        $past = (Game-Time) - $last
        Expect 'after three to five days they are free of it' (-not (@($t.habits | Where-Object { $_ }) | Where-Object { $_.dependent })) "$([math]::Round($past / 24000, 1)) days after the last dose; $(Json $t)"
        Open-Window "foundry menu $v body"; Away; Evidence-Shot 'habit-4-free'; Close-Windows
    }
}


# ---------------------------------------------------------------------------------------------------------- #905
function Illness([string] $name) { (Person (Read-Camp) $name).body.disease }
function Part-Illness {
    $names = @(Colony 'Ward' 7)
    $crew = Assign $names @('doctor', 'haul')
    Say "foundry skill set $($crew['doctor']) doctor 14" | Out-Null
    Hospital
    foreach ($s in @('foundry_settlements:medicine', 32), @('minecraft:bread', 64)) { Stock $s[0] $s[1] }
    Block-Of 'the outbreak' {
        Say 'foundry event fire disease_outbreak' | Out-Null
        Ctl wait 40 | Out-Null
        # An outbreak can also be parasites or cramps, which are conditions.
        $sick = @((Read-Camp).colonists | Where-Object { $_.body.disease -or $_.body.conditions })
        Expect 'an outbreak makes some ill' ($sick.Count -ge 1 -and $sick.Count -le 3 -and (Told 'come down with an illness')) (($sick | ForEach-Object { "$($_.name) $(Json $_.body.disease) $(Json $_.body.conditions)" }) -join '; ')
        Evidence-Shot 'illness-1-letter'
        $script:v = $names | Where-Object { $_ -notin $crew.Values -and $_ -notin $sick.name } | Select-Object -First 1
        foreach ($s in $sick) { Say "foundry debug illness $($s.name) none" | Out-Null }
        Say "foundry debug illness $v plague" | Out-Null
        $script:u = $names | Where-Object { $_ -notin $crew.Values -and $_ -ne $v } | Select-Object -First 1
    }
    Block-Of 'the race in a hospital bed' {
        $script:near = { $p = Entity-Pos (Selector $v); $p -and $p[0] -gt -14 -and $p[0] -lt -4 -and $p[2] -gt 5 -and $p[2] -lt 9 -and $p[1] -gt -59.9 }
        [void] (Wait-Until $near 2000 20)
        Ctl wait 200 | Out-Null
        $d = Person (Read-Camp) $v
        Expect 'the patient lies in a hospital bed' (& $near) ("$(Entity-Pos (Selector $v))")
        Camera -8.5 -60 2.5 0 15; Clean-Shot 'illness-2-bed'
        Page-Shots "foundry menu $v body" 'illness-3-health' 2
        Go 0.5 -60 -4.5 0 20
        $track = @()
        Cmd 'tick rate 100' | Out-Null
        while ((Seconds-Left) -gt 200 -and $d.body.disease -and $track.Count -lt 6) {
            $d = Person (Read-Camp) $v
            if (-not $d) { break }
            $x = $d.body.disease
            if ($x) { $track += "$([math]::Round([double] $x.severity, 2))/$([math]::Round([double] $x.immunity, 2))/$(if ($null -eq $x.tended_q) { '-' } else { [math]::Round([double] $x.tended_q, 2) })" }
            if ($track.Count -eq 4) { Open-Window "foundry menu $v body"; Away; Evidence-Shot 'illness-4-race'; Close-Windows }
            Refresh $names
            Ctl wait 1500 | Out-Null
        }
        Cmd 'tick rate 20' | Out-Null
        Note "severity/immunity/tending: $($track -join ', ')"
        Expect 'a doctor tends them' (@($track | Where-Object { $_ -notmatch '-$' }).Count -gt 0)
        $a, $b, $null = $track[-1] -split '/'
        Expect 'tended, immunity wins' ((Person (Read-Camp) $v) -and ($null -eq (Illness $v) -or [double] $b -ge [double] $a)) "$($track[-1]); now $(Json (Illness $v))"
    }
}
# Two people only, so that three days pass in time.
function Part-Recovery {
    $names = @(Colony 'Ward' 2)
    $crew = Assign $names @('doctor')
    Say "foundry skill set $($crew['doctor']) doctor 14" | Out-Null
    Hospital
    foreach ($s in @('foundry_settlements:medicine', 32), @('minecraft:bread', 64)) { Stock $s[0] $s[1] }
    $v = $names | Where-Object { $_ -notin $crew.Values } | Select-Object -First 1
    Block-Of 'getting well again' {
        Say "foundry debug illness $v none" | Out-Null
        Say "foundry debug illness $v flu" | Out-Null
        $heard = $false; $most = 0
        while ((Seconds-Left) -gt 90) {
            Refresh $names
            Sprint 6000
            $heard = $heard -or (Told 'has recovered from an illness')
            $d = Person (Read-Camp) $v
            if (-not $d -or -not $d.body.disease) { break }
            $most = [math]::Max($most, [double] $d.body.disease.severity)
            Note "$(Game-Time): $(Json $d.body.disease)"
        }
        Expect 'a tended patient gets well and the chat says so' ($d -and -not $d.body.disease -and $heard -and $most -gt 0) "alive $([bool] $d), chat $heard, worst $most, $(Json $d.body.disease)"
        Open-Window "foundry menu $v body"; Away; Evidence-Shot 'illness-5-well'; Close-Windows
    }
}
# The place of a body part among the parts of the Operations tab: depth first, as the body hangs together.
function Part-Place($body, [string] $kind, [string] $side) {
    $parts = @($body.parts); $order = [System.Collections.ArrayList]@()
    function Walk([int] $i) { [void] $order.Add($i); foreach ($k in 0..($parts.Count - 1)) { if ($null -ne $parts[$k].parent -and $parts[$k].parent -eq $i) { Walk $k } } }
    foreach ($k in 0..($parts.Count - 1)) { if ($null -eq $parts[$k].parent) { Walk $k } }
    foreach ($n in 0..($order.Count - 1)) { $q = $parts[$order[$n]]; if ("$($q.kind)" -eq $kind -and "$($q.side)" -eq $side) { return $n } }
    throw "No $side $kind"
}
function Hospital {
    # Loose beds count within 16 blocks of where the settlement was founded.
    Cmd 'fill -14 -61 1 -4 -57 11 minecraft:oak_planks hollow' | Out-Null
    Cmd 'fill -9 -60 1 -9 -59 1 minecraft:air' | Out-Null
    foreach ($k in 0..2) { foreach ($half in @(6, 'foot'), @(7, 'head')) { Cmd "setblock $(-12 + 3 * $k) -60 $($half[0]) foundry_settlements:hospital_bed[facing=south,part=$($half[1])]" | Out-Null } }
    foreach ($k in 0..4) { Cmd "setblock $(-13 + 2 * $k) -60 10 minecraft:lantern" | Out-Null }
    Ctl wait 100 | Out-Null
}
function Part-Chronic {
    $names = @(Colony 'Ward' 7)
    $crew = Assign $names @('doctor', 'haul')
    Say "foundry skill set $($crew['doctor']) doctor 20" | Out-Null
    Hospital
    foreach ($s in @('foundry_settlements:medicine', 32), @('foundry_settlements:advanced_medicine', 16), @('foundry_settlements:bionic_eye', 1), @('foundry_settlements:bionic_eye', 1), @('minecraft:bread', 64)) { Stock $s[0] $s[1] }
    $v = $names | Where-Object { $_ -notin $crew.Values } | Select-Object -First 1
    Block-Of 'cataracts and a new eye' {
        Say "foundry debug illness $v none" | Out-Null
        Say "foundry debug illness $v cataracts" | Out-Null
        Ctl wait 40 | Out-Null
        $c = @((Person (Read-Camp) $v).body.conditions | Where-Object { $_.kind -eq 'Cataracts' })
        Expect 'cataracts sit in one eye' ($c.Count -eq 1 -and $c[0].part) (Json $c)
        Open-Window "foundry menu $v body"; Away; Evidence-Shot 'chronic-1-health'
        Body-Tab 'Issues'; Away; Evidence-Shot 'chronic-2-issues'
        Body-Tab 'Operations'; Away; Evidence-Shot 'chronic-3-operations'
        $eye = "OperationPart $(Part-Place (Person (Read-Camp) $v).body 'Eye' "$($c[0].part.side)")"
        Body-Tab 'Health'
        Press $eye
        Away; Evidence-Shot 'chronic-4-eye'
        # The first row takes the eye out.
        Press 'Add 1'
        $ops = @((Person (Read-Camp) $v).ops)
        Close-Windows
        Expect 'the bionic eye is ordered from the window' (@($ops | Where-Object { $_.item -eq 'foundry_settlements:bionic_eye' }).Count -eq 1) (Json $ops)
        Refresh $names
        Cmd 'tick rate 60' | Out-Null
        $done = $false
        foreach ($k in 1..20) { if ((Json (Person (Read-Camp) $v).body.parts).Contains('foundry_settlements:bionic_eye')) { $done = $true; break } }
        Cmd 'tick rate 20' | Out-Null
        Expect 'a doctor fits it' $done (Json (Person (Read-Camp) $v).ops)
        $left = @((Person (Read-Camp) $v).body.conditions | Where-Object { $_.kind -eq 'Cataracts' })
        Expect 'and the cataracts are gone' ($left.Count -eq 0) (Json $left)
        Open-Window "foundry menu $v body"; Away; Evidence-Shot 'chronic-5-cured'; Close-Windows
        Camera -8.5 -60 2.5 0 15; Clean-Shot 'chronic-6-ward'
    }
}
function Part-Asthma {
    $names = @(Colony 'Ward' 5)
    $crew = Assign $names @('doctor', 'haul')
    Say "foundry skill set $($crew['doctor']) doctor 14" | Out-Null
    Hospital
    Stock 'foundry_settlements:medicine' 32
    Block-Of 'a condition that needs care' {
        $u = $names | Where-Object { $_ -notin $crew.Values } | Select-Object -First 1
        Say "foundry debug illness $u none" | Out-Null
        Say "foundry debug illness $u asthma" | Out-Null
        $care = $false
        foreach ($k in 1..25) { if (@((Person (Read-Camp) $u).body.conditions | Where-Object { $_.kind -eq 'Asthma' -and $_.tended_left -gt 0 }).Count) { $care = $true; break } }
        Expect 'a doctor tends the asthma' $care (Json (Person (Read-Camp) $u).body.conditions)
        Open-Window "foundry menu $u body"; Away; Evidence-Shot 'chronic-7-asthma'; Close-Windows
    }
}

# --------------------------------------------------------------------------------------------- rights on the windows
function Part-Rank {
    $names = @(Colony 'Home' 6)
    Fill-Colony
    Block-Of 'an ally sees and may not press' {
        Guest-Joins
        Cmd 'gamemode survival Guest' | Out-Null
        Cmd 'tp Guest 2.5 -60 -4.5 0 20' | Out-Null
        Say 'foundry rank Guest friend' | Out-Null
        foreach ($m in 'hall', 'menu work', 'menu zones', 'menu orders', 'menu permissions', 'menu stock', 'menu herd', "menu $($names[0]) gear") {
            try { G command "foundry $m" | Out-Null } catch { Note "guest ${m}: $_" }
            G wait 30 | Out-Null
            Note "$m opens $((G screen | ConvertFrom-Json).screen)"
            G-Shot "rank-$(($m -split ' ')[-1])"
            G close | Out-Null
            G wait 5 | Out-Null
        }
        G command 'foundry menu work' | Out-Null
        G wait 30 | Out-Null
        $was = Json @((Read-Camp).colonists | ForEach-Object { $_.priorities })
        foreach ($x in 250, 290, 330, 370, 410) { G click-at $x 170 | Out-Null; G wait 6 | Out-Null }
        G-Shot 'rank-pressed'
        Expect 'presses of an ally change no priority' ((Json @((Read-Camp).colonists | ForEach-Object { $_.priorities })) -eq $was)
        G close | Out-Null
    }
}

try {
    switch ($part) {
        'ui' { Part-Ui }
        'lang' { Part-Lang }
        'traps' { Part-Traps }
        'turrets' { Part-Turrets }
        'mortar' { Part-Mortar }
        'sappers' { Part-Sappers }
        'siege' { Part-Siege }
        'counter' { Part-Counter }
        'skyfall' { Part-Skyfall }
        'split' { Part-Split }
        'rank' { Part-Rank }
        'ward' { Part-Ward }
        'devices' { Part-Devices }
        'frenzy' { Part-Frenzy }
        'triple' { Part-Launcher 'triple_blast_launcher' }
        'siegegun' { Part-Launcher 'siege_launcher' }
        'smoke' { Part-Smoke }
        'areas' { Part-Areas }
        'herd' { Part-Herd }
        'panic' { Part-Panic }
        'homearea' { Part-HomeArea }
        'tonics' { Part-Tonics }
        'draughts' { Part-Draughts }
        'habit' { Part-Habit }
        'illness' { Part-Illness }
        'recovery' { Part-Recovery }
        'chronic' { Part-Chronic }
        'asthma' { Part-Asthma }
        default { throw "No part $part" }
    }
} catch {
    Note "FAIL: part $part stopped: $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"
    $ok = $false
} finally { Guest-Leaves }
Note "UXT2 $part $(if ($ok) { 'PASS' } else { 'FAIL' }), $([int] (Seconds-Left)) s left"
