# Hard random events proof (#175), dot-sourced by the maintainer's game driver. Fresh creative superflat
# world, English locale. One run per part, set EVENTS175_PART to 1, 2, 3 or 4:
#   1: fallen war machine (both effects, waking, destroyed), field fortress
#   2: curse stone, sealed crypt, siege camp
#   3: faction politics, the three narrator styles
#   4: caravan ambush
# Every effect is read from the world or from the saved data, never from the event command's reply.

$part = if ($env:EVENTS175_PART) { $env:EVENTS175_PART } else { '1' }
if ($part -notin '1', '2', '3', '4') { throw "EVENTS175_PART is 1, 2, 3 or 4, not '$part'" }
$evidence = Join-Path $PSScriptRoot '../evidence/events-175'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
. (Join-Path $PSScriptRoot 'events-common.ps1')

function Has-Marker($camp, [string] $id) { @(@($camp.trade.events.markers) | Where-Object { $_.id -eq $id }).Count -gt 0 }
function At-Text($p) { "$($p[0]) $($p[1]) $($p[2])" }
function Air([object] $p) { Cmd "setblock $(At-Text $p) minecraft:air" | Out-Null }
function Count-Item([string] $item) { Count-Entity "@e[type=item,nbt={Item:{id:`"$item`"}}]" }
function Block-Counts([int[]] $box) { Json ((Ctl blocks $box[0] $box[1] $box[2] $box[3] $box[4] $box[5] | ConvertFrom-Json).counts) }

$names = @(New-EventColony 5 80)

if ($part -eq '1') {
    Event-Block 'war_machine' @('the wreck lands as built', 'withering clears the plants and spares leaves', 'standing it lowers the mood', 'breaking a part wakes it with guards', 'destroying it drops rare parts') {
        $parts = @(
            @(@(1, 0, 1), 'minecraft:blast_furnace'), @(@(0, 0, 1), 'minecraft:weathered_cut_copper'), @(@(2, 0, 1), 'minecraft:weathered_cut_copper'),
            @(@(1, 0, 0), 'minecraft:exposed_cut_copper'), @(@(1, 0, 2), 'minecraft:exposed_cut_copper'), @(@(1, 1, 1), 'minecraft:waxed_oxidized_cut_copper'),
            @(@(0, 1, 1), 'minecraft:iron_bars'), @(@(2, 1, 1), 'minecraft:iron_bars'))
        $seen = @{}
        $woken = $false
        # The effect is rolled per wreck, so wrecks are fired until both have been seen.
        foreach ($round in 1..6) {
            if (($seen.Count -eq 2 -and $woken) -or (Seconds-Left) -lt 200) { break }
            Try-Cmd 'difficulty peaceful'
            Go 0.5 100 -6.5 0 25
            Say 'foundry event fire war_machine' | Out-Null
            $camp = Read-Camp
            $wreck = $camp.trade.events.war_machine
            if (-not $wreck) { Note "round $round : no wreck in the save"; continue }
            $at = @($wreck.at)
            $where = @(foreach ($one in $parts) { , @(($at[0] + $one[0][0]), ($at[1] + $one[0][1]), ($at[2] + $one[0][2]), $one[1]) })
            $built = @($where | Where-Object { Is-Block "$($_[0]) $($_[1]) $($_[2])" $_[3] }).Count
            Note "round $round : wreck at $($at -join ' '), phase $($wreck.phase), effect $($wreck.affliction), $built of 8 parts in the world"
            $affliction = "$($wreck.affliction)"
            if ($built -eq 8 -and $wreck.phase -eq 'dormant') { $checks['war_machine the wreck lands as built'] = $true }
            if (-not $seen.ContainsKey($affliction)) {
                Aim ($at[0] + 1.5) ($at[1] + 3) ($at[2] - 6.5) @(($at[0] + 1.5), ($at[1] + 0.5), ($at[2] + 1.5))
                Ctl wait 20 | Out-Null
                Clean-Shot "1-war-machine-$affliction"
                if ($affliction -eq 'wither') {
                    $x = [int] $at[0]; $y = [int] $at[1]; $z = [int] $at[2]
                    $flowers = @(($x - 4), $y, $z, ($x - 2), $y, ($z + 2))
                    $leaves = @(($x + 4), $y, $z, ($x + 6), $y, ($z + 2))
                    # The server's reply counts the plants; the client's copy can still be behind.
                    $hadFlowers = [int] (Cmd "fill $($flowers -join ' ') minecraft:dandelion").result
                    Try-Cmd "fill $($leaves -join ' ') minecraft:oak_leaves[persistent=true]"
                    Ctl wait 20 | Out-Null
                    Clean-Shot '1-war-machine-planted'
                    # The sweep passed this spot before the plants were there: run it one full round.
                    Sprint 5200
                    $hasFlowers = [int] (Ctl blocks @flowers | ConvertFrom-Json).counts.'minecraft:dandelion'
                    $hasLeaves = [int] (Ctl blocks @leaves | ConvertFrom-Json).counts.'minecraft:oak_leaves'
                    Note "dandelions by the wreck $hadFlowers -> $hasFlowers; oak leaves left $hasLeaves of 9"
                    Clean-Shot '1-war-machine-withered'
                    $checks['war_machine withering clears the plants and spares leaves'] = $hadFlowers -ge 1 -and $hasFlowers -eq 0 -and $hasLeaves -eq 9
                    Try-Cmd "fill $($leaves -join ' ') minecraft:air"
                } else {
                    $sad = @(@($camp.colonists) | Where-Object { @($_.thoughts.list | Where-Object { $_.key -eq 'war_machine_dread' }).Count })
                    Note "war machine dread held by $(($sad | ForEach-Object { $_.name }) -join ', ')"
                    $checks['war_machine standing it lowers the mood'] = $sad.Count -ge 1
                    if ($sad.Count) { Window-Shot "foundry menu $($sad[0].name) mood" '1-war-machine-mood' }
                }
                $seen[$affliction] = $true
            }
            Try-Cmd 'difficulty easy'
            if (-not $woken) {
                Go ($at[0] + 1.5) 100 ($at[2] - 8.5) 0 15
                Air @($where[1][0], $where[1][1], $where[1][2])
                Ctl wait 60 | Out-Null
                $camp = Read-Camp
                $guards = Count-Entity '@e[type=minecraft:vindicator]'
                Note "after one part: phase $($camp.trade.events.war_machine.phase), $guards vindicators"
                Clean-Shot '1-war-machine-awake'
                $woken = $camp.trade.events.war_machine.phase -eq 'awake' -and $guards -ge 1 -and (Told 'has woken')
                $checks['war_machine breaking a part wakes it with guards'] = $woken
            }
            foreach ($one in $where) { try { Air @($one[0], $one[1], $one[2]) } catch { Note "part already gone" } }
            $gone = Wait-Until { Told 'The war machine is destroyed' } 100 10
            Try-Cmd 'kill @e[type=minecraft:vindicator]'
            Ctl wait 20 | Out-Null
            $plasteel = Count-Item 'foundry_settlements:plasteel'
            $steel = Count-Item 'foundry_settlements:steel'
            $camp = Read-Camp
            Note "destroyed letter $gone; plasteel stacks $plasteel, steel stacks $steel; wreck in save: $($null -ne $camp.trade.events.war_machine)"
            if ($gone -and $plasteel -ge 1 -and $steel -ge 1 -and -not $camp.trade.events.war_machine -and -not (Has-Marker $camp 'event-war_machine')) {
                if (-not $checks['war_machine destroying it drops rare parts']) {
                    Aim ($at[0] + 1.5) ($at[1] + 3) ($at[2] - 4.5) @(($at[0] + 1.5), $at[1], ($at[2] + 1.5))
                    Clean-Shot '1-war-machine-loot'
                }
                $checks['war_machine destroying it drops rare parts'] = $true
            }
            Try-Cmd 'kill @e[type=item]'
        }
        Note "effects seen: $($seen.Keys -join ', ')"
    }

    Event-Block 'field_fortress' @('the fortress stands as saved', 'it shoots and sends guards', 'removing the core unpowers it', 'taking every part out ends it') {
        Try-Cmd 'difficulty peaceful'
        Say 'foundry event fire field_fortress' | Out-Null
        $camp = Read-Camp
        $fort = $camp.trade.events.fortress
        if (-not $fort) { throw 'no fortress in the save' }
        $where = @($fort.parts)
        $kinds = @{}
        foreach ($p in $where) {
            foreach ($id in 'minecraft:dispenser', 'minecraft:lodestone', 'minecraft:crying_obsidian') {
                if (Is-Block (At-Text $p) $id) { $kinds[$id] = 1 + $kinds[$id]; break }
            }
        }
        $sum = ($kinds.Values | Measure-Object -Sum).Sum
        Note "fortress $($fort.faction): $($where.Count) parts saved; in the world $(Json $kinds)"
        $checks['field_fortress the fortress stands as saved'] = $where.Count -ge 1 -and $sum -eq $where.Count -and (Has-Marker $camp 'event-field_fortress') -and (Told 'An enemy field fortress has dropped')
        $cx = [math]::Round(($where | ForEach-Object { $_[0] } | Measure-Object -Average).Average)
        $cz = [math]::Round(($where | ForEach-Object { $_[2] } | Measure-Object -Average).Average)
        Aim ($cx + 0.5) 116 ($cz - 20.5) @(($cx + 0.5), 101, ($cz + 0.5))
        Ctl wait 40 | Out-Null
        Clean-Shot '1-fortress'
        Try-Cmd 'kill @e[type=minecraft:arrow]'
        Try-Cmd 'difficulty easy'
        Try-Cmd 'effect give @s minecraft:resistance 120 3'
        Try-Cmd 'gamerule natural_health_regeneration false'
        # Far enough out that the walls do not hide the player from the corner turrets.
        Go ($cx + 0.5) 100 ($cz - 17.5) 0 -5
        $health = [int] (Cmd 'data get entity @s Health').result
        Try-Cmd 'gamemode survival'
        Ctl wait 160 | Out-Null
        $arrows = Count-Entity '@e[type=minecraft:arrow]'
        $hurt = $health - [int] (Cmd 'data get entity @s Health').result
        Clean-Shot '1-fortress-fighting'
        Try-Cmd 'gamemode creative'
        Try-Cmd 'gamerule natural_health_regeneration true'
        Try-Cmd 'effect give @s minecraft:instant_health 1 4'
        $camp = Read-Camp
        $fort = $camp.trade.events.fortress
        Note "arrows in the world $arrows; health lost $hurt; next shot tick $($fort.next_shot); waves $(Json $fort.waves)"
        $checks['field_fortress it shoots and sends guards'] = ($arrows -ge 1 -or $hurt -ge 1) -and @($fort.waves).Count -ge 1
        $core = @($where | Where-Object { Is-Block (At-Text $_) 'minecraft:lodestone' })
        foreach ($p in $core) { Air $p }
        $dark = Wait-Until { Told 'The field fortress has lost power' } 100 10
        $checks['field_fortress removing the core unpowers it'] = $core.Count -ge 1 -and $dark
        foreach ($p in $where) { try { Air $p } catch { } }
        $over = Wait-Until { Told 'The field fortress has been taken apart' } 100 10
        Try-Cmd 'kill @e[type=!minecraft:player,type=!foundry_settlements:colonist,distance=..40]'
        Aim ($cx + 0.5) 116 ($cz - 20.5) @(($cx + 0.5), 101, ($cz + 0.5))
        Ctl wait 20 | Out-Null
        Clean-Shot '1-fortress-apart'
        $camp = Read-Camp
        $checks['field_fortress taking every part out ends it'] = $over -and -not $camp.trade.events.fortress -and -not (Has-Marker $camp 'event-field_fortress')
        Try-Cmd 'difficulty peaceful'
    }
} elseif ($part -eq '2') {
    # A grass floor out to where the curse stone rises (96 to 160 blocks), kept loaded while it is built.
    Try-Cmd 'forceload add -170 -170 170 -1'
    Try-Cmd 'forceload add -170 0 170 170'
    Ctl wait 100 | Out-Null
    foreach ($strip in @(-170, -75), @(-74, 21), @(22, 117), @(118, 170)) { Try-Cmd "fill -170 99 $($strip[0]) 170 99 $($strip[1]) minecraft:grass_block" }
    # Ground under the hall deep enough for a buried vault.
    Try-Cmd 'fill -40 92 -40 0 98 40 minecraft:stone'
    Try-Cmd 'fill 1 92 -40 40 98 40 minecraft:stone'

    Event-Block 'curse_stone' @('the stone stands far out', 'its effect is on the colony', 'breaking it lifts the curse') {
        Try-Cmd 'difficulty easy'
        Say 'foundry event fire curse_stone' | Out-Null
        $camp = Read-Camp
        $curse = $camp.trade.events.curse
        if (-not $curse) { throw 'no curse stone in the save' }
        $at = @($curse.at)
        Go ($at[0] + 0.5) 104 ($at[2] - 4.5) 0 30
        Ctl wait 60 | Out-Null
        $camp = Read-Camp
        $curse = $camp.trade.events.curse
        $at = @($curse.at)
        $far = [math]::Round([math]::Sqrt($at[0] * $at[0] + ($at[2] - 6) * ($at[2] - 6)))
        Note "curse stone $($curse.kind) at $($at -join ' '), placed $($curse.placed), $far blocks from the hall"
        $checks['curse_stone the stone stands far out'] = $curse.placed -and (Is-Block "$($at[0]) $($at[1] + 1) $($at[2])" 'minecraft:crying_obsidian') -and (Is-Block (At-Text $at) 'minecraft:polished_blackstone') -and $far -ge 90 -and (Has-Marker $camp 'event-curse_stone')
        Aim ($at[0] + 0.5) ($at[1] + 2) ($at[2] - 4.5) @(($at[0] + 0.5), ($at[1] + 1), ($at[2] + 0.5))
        Ctl wait 20 | Out-Null
        Clean-Shot '2-curse-stone'
        Go 0.5 100 -6.5 0 25
        $cursed = @(@($camp.colonists) | Where-Object { @($_.thoughts.list | Where-Object { $_.key -eq 'cursed' }).Count }).Count
        $effect = switch ("$($curse.kind)") {
            'weather' { Ctl wait 140 | Out-Null; try { ((Cmd 'execute if predicate {type:"minecraft:weather_check",raining:true}').chat -join ' ') -match 'Test passed' } catch { $false } }
            'sickness' { $ill = @(@($camp.colonists) | Where-Object { $_.body.disease }); Note "ill: $(($ill | ForEach-Object { $_.name }) -join ', ')"; $ill.Count -ge 1 }
            'sleeplessness' {
                $one = @($camp.colonists | ForEach-Object { [double] $_.rest })
                Ctl wait 600 | Out-Null
                $two = @((Read-Camp).colonists | ForEach-Object { [double] $_.rest })
                Note "rest $($one -join ', ') -> $($two -join ', ')"
                @(0..($one.Count - 1) | Where-Object { $two[$_] -lt $one[$_] }).Count -ge 1
            }
            'animals' { $wolves = Count-Entity '@e[type=minecraft:wolf]'; Note "wolves: $wolves"; $wolves -ge 1 }
            default { $false }
        }
        Note "curse kind $($curse.kind): $cursed colonists have the cursed thought, effect seen: $effect"
        Window-Shot "foundry menu $($names[0]) mood" '2-curse-mood'
        $checks['curse_stone its effect is on the colony'] = $cursed -ge 1 -and $effect
        Go ($at[0] + 0.5) 104 ($at[2] - 4.5) 0 30
        Ctl wait 40 | Out-Null
        Air @($at[0], ($at[1] + 1), $at[2])
        $lifted = Wait-Until { Told 'The curse is lifted' } 100 10
        Clean-Shot '2-curse-broken'
        Go 0.5 100 -6.5 0 25
        $camp = Read-Camp
        $checks['curse_stone breaking it lifts the curse'] = $lifted -and -not $camp.trade.events.curse -and -not (Has-Marker $camp 'event-curse_stone')
        foreach ($c in 'kill @e[type=minecraft:wolf]', 'weather clear', 'difficulty peaceful') { Try-Cmd $c }
    }

    Event-Block 'sealed_crypt' @('the vault is buried as saved', 'breaking the seal wakes guards over loot') {
        Say 'foundry event fire sealed_crypt' | Out-Null
        $camp = Read-Camp
        $crypt = $camp.trade.events.crypt
        if (-not $crypt) { throw 'no crypt in the save' }
        $at = @($crypt.at)
        $x = [int] $at[0]; $y = [int] $at[1]; $z = [int] $at[2]
        $seal = @(($x + 2), ($y + 3), ($z + 2))
        Note "crypt corner $x $y $z, opened $($crypt.opened), survivor $($crypt.survivor)"
        $built = (Is-Block "$x $y $z" 'minecraft:stone_bricks') -and (Is-Block (At-Text $seal) 'minecraft:chiseled_stone_bricks')
        # Only the soil over the vault and a pit beside it are cleared: the shell stays whole.
        Try-Cmd "fill $x $($y + 4) $z $($x + 4) $($y + 5) $($z + 4) minecraft:air"
        Try-Cmd "fill $($x - 4) $y $z $($x - 1) $($y + 5) $($z + 4) minecraft:air"
        Aim ($x - 2.5) ($y + 7) ($z - 2.5) @(($x + 2.5), ($y + 3), ($z + 2.5))
        Ctl wait 40 | Out-Null
        Clean-Shot '2-crypt-sealed'
        $camp = Read-Camp
        $checks['sealed_crypt the vault is buried as saved'] = $built -and $camp.trade.events.crypt.opened -eq $false -and (Has-Marker $camp 'event-sealed_crypt') -and (Told 'signs of a sealed crypt')
        Try-Cmd 'difficulty easy'
        Air $seal
        $woke = Wait-Until { Told "The crypt's seal is broken" } 100 10
        Ctl wait 20 | Out-Null
        $skeletons = Count-Entity '@e[type=minecraft:skeleton]'
        Try-Cmd "fill $($x + 1) $($y + 3) $($z + 1) $($x + 3) $($y + 3) $($z + 3) minecraft:air"
        Aim ($x + 2.5) ($y + 7) ($z - 0.5) @(($x + 2), ($y + 1), ($z + 2.5))
        Ctl wait 20 | Out-Null
        Clean-Shot '2-crypt-open'
        $crate = (Block ($x + 1) ($y + 1) ($z + 1)).block
        $camp = Read-Camp
        $frozen = @(@($camp.trade.guests) | Where-Object { $_.role -is [Collections.IDictionary] -and $_.role.ContainsKey('Survivor') })
        Note "seal letter $woke; skeletons $skeletons; loot block $crate; opened $($camp.trade.events.crypt.opened); survivor guests: $(($frozen | ForEach-Object { $_.name }) -join ', ')"
        $checks['sealed_crypt breaking the seal wakes guards over loot'] = $woke -and $skeletons -ge 1 -and $crate -match 'barrel|chest' -and $camp.trade.events.crypt.opened -eq $true
        if ($crypt.survivor) { $checks['sealed_crypt a frozen survivor is inside'] = $frozen.Count -ge 1 -and (Told 'was frozen in the crypt') }
        Try-Cmd 'kill @e[type=minecraft:skeleton]'
        Try-Cmd 'difficulty peaceful'
    }

    # The siege goes last: it can kill every colonist, and a colony with only a prisoner left runs no
    # event pass, so nothing fired after it would start.
    Event-Block 'siege_camp' @('the camp stands with barrels and crew', 'its mortars damage the colony', 'a broken barrel costs morale', 'breaking the supplies ends the siege') {
        Finish-Hut 'medievaloak.prison1' 24 100 16 0 -1 100 0 | Out-Null
        Ctl wait 40 | Out-Null
        Try-Cmd 'difficulty easy'
        Say 'foundry event fire siege_camp' | Out-Null
        $camp = Read-Camp
        $siege = $camp.trade.events.siege
        if (-not $siege) { throw 'no siege camp in the save' }
        $barrels = @($siege.supplies)
        $there = @($barrels | Where-Object { Is-Block (At-Text $_) 'minecraft:barrel' }).Count
        Note "siege camp of faction $($siege.faction) at $(At-Text $siege.origin): $there of $($barrels.Count) barrels, crew $(@($siege.crew).Count), morale $($siege.morale)"
        $checks['siege_camp the camp stands with barrels and crew'] = $there -ge 1 -and $there -eq $barrels.Count -and @($siege.crew).Count -ge 1 -and (Has-Marker $camp 'event-siege_camp') -and (Told 'pitching a siege camp')
        $cx = $siege.origin[0] + [math]::Floor($siege.size[0] / 2); $cz = $siege.origin[2] + [math]::Floor($siege.size[2] / 2)
        Aim ($cx + 0.5) 114 ($cz - 18.5) @(($cx + 0.5), 101, ($cz + 0.5))
        Ctl wait 40 | Out-Null
        Clean-Shot '2-siege-camp'
        $boxes = @(@(19, 99, 9, 29, 112, 19), @(-4, 99, 2, 4, 110, 10))
        $before = @($boxes | ForEach-Object { Block-Counts $_ }) -join ' '
        Go 0.5 100 -6.5 0 25
        foreach ($volley in 1..3) { Sprint 620 }
        $after = @($boxes | ForEach-Object { Block-Counts $_ }) -join ' '
        $camp = Read-Camp
        Note "shells fired $($camp.trade.events.siege.shells); blocks before $before after $after"
        $checks['siege_camp its mortars damage the colony'] = $camp.trade.events.siege.shells -ge 1 -and $before -ne $after -and (Told 'mortars are shelling')
        Aim 24.5 112 -2.5 @(24.5, 101, 14.5)
        Clean-Shot '2-siege-damage'
        $barrels = @($camp.trade.events.siege.supplies)
        $morale = $camp.trade.events.siege.morale
        Air $barrels[0]
        $camp = Read-Camp
        Note "morale $morale -> $($camp.trade.events.siege.morale) after one barrel"
        $checks['siege_camp a broken barrel costs morale'] = $barrels.Count -eq 1 -or $morale - $camp.trade.events.siege.morale -ge 20
        foreach ($p in $barrels) { try { Air $p } catch { } }
        $over = Wait-Until { Told 'The siege is over' } 100 10
        $camp = Read-Camp
        $checks['siege_camp breaking the supplies ends the siege'] = $over -and -not $camp.trade.events.siege -and -not (Has-Marker $camp 'event-siege_camp')
        foreach ($d in @($siege.crew)) { Try-Cmd "kill $(Uuid-Text $d.uuid)" }
        Try-Cmd 'difficulty peaceful'
        Try-Cmd 'kill @e[type=item]'
    }
} elseif ($part -eq '3') {
    function World-File { Get-Content -Raw "$instance\saves\$world\foundry_settlements\world.json" }
    function Faction-Rows($camp) { @(@($camp.factions.list) | ForEach-Object { "$($_.id):$($_.status):$($_.goodwill)" }) }

    Event-Block 'faction_politics' @('the change is told and reaches the colony') {
        $before = Faction-Rows (Read-Camp)
        Say 'foundry event fire faction_politics' | Out-Null
        $news = 'have formed an alliance|The alliance between .+? has broken|offer peace and are no longer hostile|has died\. A successor'
        $told = Wait-Until { (Chat-Text) -match $news } 100 10
        $letter = if ((Chat-Text) -match "[^.]*($news)[^.]*") { $Matches[0].Trim() }
        Evidence-Shot '3-politics-letter'
        $after = Faction-Rows (Read-Camp)
        $moved = @($after | Where-Object { $before -notcontains $_ })
        $file = World-File
        Note "politics letter: $letter; faction rows changed: $($moved -join ', ') (before $($before -join ', '))"
        Note "world.json politics: $(if ($file -match '"politics_at":\d+') { $Matches[0] }) $(if ($file -match '"relations":[^\]]*\]+') { $Matches[0] })"
        Window-Shot 'foundry factions' '3-politics-factions'
        $checks['faction_politics the change is told and reaches the colony'] = $told -and $moved.Count -ge 1 -and $file -match '"politics_at":\d+'
    }

    Event-Block 'narrator' @('steady waits two days', 'rising waits longer after quiet is short', 'chaotic waits a random while') {
        foreach ($c in 'foundry config events_difficulty normal', 'foundry config events_enabled true') { Try-Cmd $c }
        Ctl wait 20 | Out-Null
        function Gap([string] $style) {
            Cmd "foundry config events_narrator $style" | Out-Null
            # A picked event with nothing to act on in this world is re-picked later, so ask again.
            foreach ($try in 1..8) {
                $had = [int] (Read-Camp).trade.events.count
                $at = Game-Time
                Say 'foundry debug event due' | Out-Null
                $camp = Read-Camp
                if ([int] $camp.trade.events.count -gt $had) {
                    $gap = [long] $camp.trade.events.next_at - $at
                    Note "$style : event $($camp.trade.events.count) fired at tick $at, the next one is $gap ticks later (planned $(Json $camp.trade.events.planned))"
                    Note (Say 'foundry event next')
                    return $gap
                }
                Note "$style : try $try did not fire (next_at $($camp.trade.events.next_at), planned $(Json $camp.trade.events.planned))"
            }
        }
        $steady = Gap 'steady'
        $checks['narrator steady waits two days'] = $null -ne $steady -and [math]::Abs($steady - 48000) -le 100
        $rising = Gap 'rising'
        $checks['narrator rising waits longer after quiet is short'] = $null -ne $rising -and $rising -gt 48100 -and $rising -le 60100
        $one = Gap 'chaotic'
        $two = Gap 'chaotic'
        $checks['narrator chaotic waits a random while'] = $null -ne $one -and $null -ne $two -and [math]::Abs($one - $two) -gt 100 -and $one -ge 11900 -and $one -le 84100 -and $two -ge 11900 -and $two -le 84100
        Try-Cmd 'foundry config events_narrator steady'
        Try-Cmd 'foundry config events_enabled false'
    }
} else {
    Event-Block 'caravan_ambush' @('an expedition is ambushed on the road', 'the battle opens where the party was caught', 'winning the fight frees the caravan') {
        foreach ($c in 'difficulty easy', 'foundry config caravan_ambush_chance_percent 500', 'kill @e[type=item]') { Try-Cmd $c }
        Say 'foundry expedition alone' | Out-Null
        Say "foundry expedition form 3000 0 $($names[0]) $($names[1])" | Out-Null
        $road = $null
        $opened = $false
        # A fight nobody watches is rolled at once; one the party does not win stays for another hour.
        while (-not $opened -and (Seconds-Left) -gt 120) {
            Sprint 500
            $chat = Chat-Text
            if ($chat.LastIndexOf('has been ambushed') -le $chat.LastIndexOf('has beaten off its ambush')) { continue }
            $camp = Read-Camp
            $car = @($camp.caravans)[0]
            if (-not ($car.trip.ambush -and $car.trip.battle)) { continue }
            $road = $car
            $marked = Has-Marker $camp "caravan-battle-$($car.id)"
            $x = [int] $car.trip.battle.at[0]; $z = [int] $car.trip.battle.at[2]
            Camera ($x + 0.5) 108 ($z - 12.5) 0 35
            Ctl wait 20 | Out-Null
            Try-Cmd "fill $($x - 24) 99 $($z - 24) $($x + 24) 99 $($z + 24) minecraft:grass_block"
            Camera ($x + 0.5) 108 ($z - 12.5) 0 35
            # Unarmed scouts do not last long, so look as soon as the attackers stand.
            $near = "x=$x,y=100,z=$z,distance=..32"
            $opened = Wait-Until { (Count-Entity "@e[type=foundry_settlements:barbarian,$near]") -ge 1 } 160 5
            if (-not $opened) { Note "the fight at $x $z was over before the player got there" }
        }
        if (-not $opened) { Note "caravan: $(Json @((Read-Camp).caravans)[0])"; throw 'no ambush held long enough to visit' }
        Clean-Shot '3-ambush-battle'
        $foes = Count-Entity "@e[type=foundry_settlements:barbarian,$near]"
        $ours = Count-Entity "@e[type=foundry_settlements:colonist,$near]"
        Note "ambushed: state $($road.state), eta $($road.eta_tick); at the site $x $z $foes barbarians and $ours colonists"
        $checks['caravan_ambush an expedition is ambushed on the road'] = (Told 'has been ambushed') -and $marked
        $checks['caravan_ambush the battle opens where the party was caught'] = $ours -ge 1 -and $foes -ge 1
        # Earlier fights are still in chat, so only a win said from here on counts.
        $mark = Mark-Chat
        Try-Cmd 'kill @e[type=foundry_settlements:barbarian]'
        $won = Wait-Until { Told-Since $mark 'has beaten off its ambush' } 200 10
        $camp = Read-Camp
        $car = @($camp.caravans)[0]
        Note "after the fight: won $won, ambush $(Json $car.trip.ambush), state $($car.state), log $(Json $car.log)"
        Clean-Shot '3-ambush-won'
        $checks['caravan_ambush winning the fight frees the caravan'] = $won -and -not $car.trip.ambush
    }
}

foreach ($k in $checks.Keys) { Note ("EVENTS175 part $part $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
