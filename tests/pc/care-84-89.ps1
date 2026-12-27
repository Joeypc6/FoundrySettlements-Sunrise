# Grave, revival serum and medicine sources in use (#84, #89): ../recipes/care-84-89.md. Flat world, English locale.
# CARE_PART 1: dug up, revived by hand and by a doctor's order, deep-chest medicine, crafting table. CARE_PART 2: the
# serum at the fabrication bench (one long sprint). CARE_PART 3: skills and bonds come back with the revived, and a
# frozen body stays fresh and is revived. No sound is checked: the runs are muted.

$evidence = Join-Path $PSScriptRoot '../evidence/care-84-89'
New-Item -ItemType Directory -Force $evidence | Out-Null
$ns = 'foundry_settlements'
$serum = "$ns`:revival_serum"
$store = '-3 100 0'
$part = if ($env:CARE_PART) { $env:CARE_PART } else { '1' }
$checks = [ordered]@{}
function Expect { foreach ($k in $args) { $checks[$k] = $false } }

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
# A colonist who is down carries that word in its name, so it is selected by a tag set while it stood.
function Sel([string] $n) { "@e[tag=fs_$n,limit=1]" }
function Add-Tag([string] $n) { Cmd "tag @e[type=$ns`:colonist,name=$n,limit=1] add fs_$n" | Out-Null }
function Chat { @((Ctl messages 100 | ConvertFrom-Json).chat) -join "`n" }
function Recruit {
    if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
    $n = $Matches[1]
    Add-Tag $n
    # A recruit with the Night Owl trait sleeps all day.
    Say "foundry schedule $n day" | Out-Null
    $n
}
function Fed { foreach ($n in $args) { Say "foundry needs $n 100 100" | Out-Null } }
# A backstory may refuse a kind of work (a Mercenary never doctors): recruit until one takes it.
function Recruit-For([string] $work) {
    foreach ($try in 1..6) {
        $n = Recruit
        try { Cmd "foundry priority $n $work 1" | Out-Null; return $n } catch { Note "setup: $_" }
    }
    throw "No recruit takes $work work"
}
# A revived colonist may lie down, with that word in its name: count the colonists instead.
function Colonists {
    try { $t = (Cmd "execute if entity @e[type=$ns`:colonist]").chat -join ' ' } catch {
        if ("$_" -notmatch 'Test failed') { throw }
        return 0
    }
    if ($t -notmatch 'count:\s*(\d+)') { throw "No count in: $t" }
    [int] $Matches[1]
}
function Body-Of([string] $n) {
    # The newest body of that name: the list is in the order they fell.
    $m = [regex]::Matches((Say 'foundry corpses'), "$n \((\w+)(, carried)?\) at (-?\d+) (-?\d+) (-?\d+)") | Select-Object -Last 1
    if ($m) {
        [pscustomobject]@{ stage = $m.Groups[1].Value; carried = $m.Groups[2].Success; at = @([int] $m.Groups[3].Value, [int] $m.Groups[4].Value, [int] $m.Groups[5].Value) }
    }
}
function Items-Of([string] $at, [string] $item) {
    $sum = 0
    foreach ($m in [regex]::Matches(((Cmd "data get block $at").chat -join ' '), '\{[^{}]*\}')) {
        if ($m.Value.Contains("`"$item`"") -and $m.Value -match 'count: (\d+)') { $sum += [int] $Matches[1] }
    }
    $sum
}
# Item entities of one kind; a command that matches none answers with a failure.
function Ground([string] $item) {
    try { $t = (Cmd "execute if entity @e[type=minecraft:item,nbt={Item:{id:`"$item`"}}]").chat -join ' ' } catch {
        if ("$_" -notmatch 'Test failed') { throw }
        return 0
    }
    if ($t -match 'count:\s*(\d+)') { [int] $Matches[1] } else { throw "Unread count: $t" }
}
function Held-By-Player([string] $item) {
    try { $t = (Cmd "clear @s $item 0").chat -join ' ' } catch { return 0 }
    if ($t -match 'Found (\d+)') { [int] $Matches[1] } else { 0 }
}
function Kill-Colonist([string] $n) {
    Say "foundry body hit $n stab 100 heart" | Out-Null
    if (-not (Wait-Until { $null -ne (Body-Of $n) } 200 10)) { throw "$n left no corpse" }
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 6000', 'weather clear', 'difficulty peaceful', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
foreach ($y in 100, 104) { Try-Cmd "fill -16 $y -16 16 $($y + 3) 16 minecraft:air" }
Try-Cmd 'fill -16 99 -16 16 99 16 minecraft:stone'
Try-Cmd 'kill @e[type=minecraft:item]'
Go 0.5 100 0.5 0 20
Say 'foundry found Care' | Out-Null
Say 'foundry learn revival_serum' | Out-Null

if ($part -eq '1') {
    Expect 'buried in the grave' 'breaking the grave digs the body up' 'the body lies as a corpse block' 'no second set of gear drops' 'not buried again on its own' `
        'serum in hand: the colonist is alive' 'serum in hand: the corpse is gone' 'doctor by order: the colonist is alive' 'doctor by order: the serum is used' `
        'a dessicated body is refused' 'the refused serum is kept' `
        'deep chests hold 1 or 2 advanced medicine now and then' 'ordinary chests hold none' 'the crafting table shows planks (control)' 'the crafting table makes nothing of herbal medicine, cloth and glowstone'
    try {
        $dead = Recruit; $hauler = Recruit-For haul
        Fed $dead $hauler
        Try-Cmd "item replace entity $(Sel $dead) armor.head with minecraft:iron_helmet"
        Cmd 'setblock 4 100 4 foundry_settlements:grave' | Out-Null
        Cmd "tp $(Sel $dead) 0.5 100 6.5" | Out-Null
        Ctl wait 200 | Out-Null
        Kill-Colonist $dead
        Note "$dead fell: $((Body-Of $dead).at -join ' ')"
        foreach ($i in 1..90) {
            if ((Chat) -match "$dead was laid to rest") { break }
            Ctl wait 20 | Out-Null
            if ($i % 10 -eq 0) { Fed $hauler }
        }
        $checks['buried in the grave'] = (Chat) -match "$dead was laid to rest" -and $null -eq (Body-Of $dead)
        Go 4.5 100 1.5 0 30
        Evidence-Shot '10-buried'
        $helmets = Ground 'minecraft:iron_helmet'
        Note "iron helmets on the ground after the burial: $helmets"
        Ctl break 4 100 4 | Out-Null
        $dug = Wait-Until { (Chat) -match "$dead was dug up" } 120 10
        $checks['breaking the grave digs the body up'] = $checks['buried in the grave'] -and $dug
        Ctl wait 60 | Out-Null
        $body = Body-Of $dead
        if ($body) {
            $block = Block $body.at[0] $body.at[1] $body.at[2]
            Note "dug up: $($body.at -join ' ') $($block.block)"
            $checks['the body lies as a corpse block'] = $block.block -match "$ns`:corpse"
        }
        Evidence-Shot '11-dug-up'
        $after = Ground 'minecraft:iron_helmet'
        Note "iron helmets on the ground after digging: $after"
        $checks['no second set of gear drops'] = $dug -and $helmets -eq 1 -and $after -eq 1
        Ctl wait 600 | Out-Null
        $checks['not buried again on its own'] = $dug -and $null -ne (Body-Of $dead) -and ([regex]::Matches((Chat), "$dead was laid to rest")).Count -eq 1

        $body = Body-Of $dead
        Try-Cmd 'clear @s'
        Cmd "item replace entity @s weapon.mainhand with $serum" | Out-Null
        Go ($body.at[0] + 0.5) 100 ($body.at[2] - 1.5) 0 35
        Evidence-Shot '12-before-serum'
        $count = Colonists
        Ctl interact $body.at[0] $body.at[1] $body.at[2] | Out-Null
        Ctl wait 2 | Out-Null
        Evidence-Shot '13-revival-burst'
        Ctl wait 40 | Out-Null
        Evidence-Shot '14-revived'
        $checks['serum in hand: the colonist is alive'] = (Colonists) -eq $count + 1 -and (Say 'foundry roster') -match $dead
        $checks['serum in hand: the corpse is gone'] = $null -eq (Body-Of $dead)
        Note (Say "foundry body list $dead")
        Say "foundry menu $dead health" | Out-Null
        Ctl wait 30 | Out-Null
        Evidence-Shot '15-revived-health'
        Ctl close | Out-Null
    } catch { Note "grave and serum stopped: $_ ($($_.InvocationInfo.ScriptLineNumber))" }

    try {
        Try-Cmd 'clear @s'
        Go 0.5 100 -4.5 0 25
        Cmd "setblock $store minecraft:chest" | Out-Null
        Say "foundry zone stockpile $store $store" | Out-Null
        $doctor = Recruit-For doctor; $patient = Recruit
        Fed $doctor $patient
        Cmd "item replace block $store container.0 with $serum" | Out-Null
        Cmd "tp $(Sel $patient) 4.5 100 -4.5" | Out-Null
        Ctl wait 200 | Out-Null
        Kill-Colonist $patient
        Say 'foundry memorials' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '20-memorials-revive-button'
        # Counted before the order: the doctor may be done before the shots are.
        $count = Colonists
        # One button for each body that can be revived, in the order they fell: the patient's is the last.
        Say "foundry debug press RevivalMark $([int] ($null -ne (Body-Of $dead)))" | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot '21-marked'
        Ctl close | Out-Null
        Go 4.5 103 -9.5 0 35
        Ctl wait 100 | Out-Null
        # What the doctor has to go on: the job list, the stock and its own line.
        Note (Say 'foundry jobs')
        Note "stockpile: $((Cmd "data get block $store").chat -join ' ')"
        Note (Say 'foundry stock')
        $body = Body-Of $patient
        if ($body) { Note "block under the body: $((Block $body.at[0] $body.at[1] $body.at[2]).block)" }
        Note (Say 'foundry roster')
        $back = $false
        foreach ($i in 1..60) {
            if ($null -eq (Body-Of $patient) -and (Colonists) -eq $count + 1) { $back = $true; break }
            Ctl wait 20 | Out-Null
            if ($i % 10 -eq 0) { Fed $doctor }
        }
        Evidence-Shot '22-revived-by-doctor'
        $checks['doctor by order: the colonist is alive'] = $back
        $checks['doctor by order: the serum is used'] = $back -and (Items-Of $store $serum) -eq 0
        Note (Say 'foundry roster')
    } catch { Note "revival by order stopped: $_ ($($_.InvocationInfo.ScriptLineNumber))"; try { Ctl close | Out-Null } catch { Note "close: $_" } }

    # #84: a dessicated body is refused and the serum stays. The rot clock is run fast only until it is dry.
    try {
        Try-Cmd 'clear @s'
        $old = Recruit
        Cmd "tp $(Sel $old) -6.5 100 6.5" | Out-Null
        Ctl wait 100 | Out-Null
        Kill-Colonist $old
        Say 'foundry rot set 1000' | Out-Null
        $dry = Wait-Until { (Body-Of $old).stage -match 'dessicat' } 600 5
        Say 'foundry rot set 1' | Out-Null
        if (-not $dry) { throw "$old did not dry out: $((Body-Of $old).stage)" }
        $body = Body-Of $old
        Cmd "item replace entity @s weapon.mainhand with $serum" | Out-Null
        Go ($body.at[0] + 0.5) 100 ($body.at[2] - 1.5) 0 35
        $count = Colonists
        Note "interact: $(Ctl interact $body.at[0] $body.at[1] $body.at[2])"
        Ctl wait 5 | Out-Null
        # The refusal is told on the action bar, which is gone after three seconds.
        $bar = "$((Ctl messages 1 | ConvertFrom-Json).actionbar)"
        Note "action bar: $bar"
        Evidence-Shot '23-dessicated-refused'
        Ctl wait 35 | Out-Null
        $checks['a dessicated body is refused'] = (Colonists) -eq $count -and $null -ne (Body-Of $old) -and $bar -match 'too dessicated'
        $checks['the refused serum is kept'] = $checks['a dessicated body is refused'] -and (Held-By-Player $serum) -eq 1
    } catch { Note "dessicated refusal stopped: $_ ($($_.InvocationInfo.ScriptLineNumber))" }

    try {
        Try-Cmd 'clear @s'
        Go 8.5 100 -1.5 0 40
        function Chest-Medicine([string] $table) {
            Try-Cmd 'setblock 8 100 0 minecraft:air'
            Cmd "setblock 8 100 0 minecraft:chest{LootTable:`"minecraft:chests/$table`"}" | Out-Null
            Ctl wait 3 | Out-Null
            Ctl interact 8 100 0 north | Out-Null
            Ctl wait 4 | Out-Null
            if ((Ctl screen | ConvertFrom-Json).screen -eq 'playing') { throw 'The chest did not open' }
            $n = Items-Of '8 100 0' "$ns`:advanced_medicine"
            if ((Items-Of '8 100 0' 'minecraft:book') + (Items-Of '8 100 0' 'minecraft:paper') + (Items-Of '8 100 0' 'minecraft:bread') + (Items-Of '8 100 0' 'minecraft:bone') + (Items-Of '8 100 0' 'minecraft:rotten_flesh') + (Items-Of '8 100 0' 'minecraft:string') + $n -gt 0) { $script:filled++ }
            Ctl close | Out-Null
            $n
        }
        $filled = 0
        $deep = @(foreach ($i in 1..48) { Chest-Medicine 'stronghold_library' })
        $with = @($deep | Where-Object { $_ -gt 0 })
        Note "deep chests with advanced medicine: $($with.Count) of $($deep.Count), counts $($with -join ' '), chests seen filled $filled"
        $checks['deep chests hold 1 or 2 advanced medicine now and then'] = $with.Count -ge 1 -and $with.Count -le 16 -and -not ($with | Where-Object { $_ -gt 2 })
        $filled = 0
        $plain = @(foreach ($i in 1..16) { Chest-Medicine 'simple_dungeon' })
        Note "ordinary chests: $(@($plain | Where-Object { $_ -gt 0 }).Count) of $($plain.Count) with advanced medicine, chests seen filled $filled"
        $checks['ordinary chests hold none'] = $filled -gt 0 -and -not ($plain | Where-Object { $_ -gt 0 })
    } catch { Note "chest loot stopped: $_ ($($_.InvocationInfo.ScriptLineNumber))"; try { Ctl close | Out-Null } catch { Note "close: $_" } }

    try {
        Cmd 'setblock 8 100 0 minecraft:crafting_table' | Out-Null
        Try-Cmd 'kill @e[type=minecraft:item]'
        Try-Cmd 'clear @s'
        Cmd 'item replace entity @s hotbar.0 with minecraft:oak_log' | Out-Null
        Go 8.5 100 -1.5 0 40
        Ctl select 9 | Out-Null
        Ctl interact 8 100 0 north | Out-Null
        Ctl wait 10 | Out-Null
        Ctl click-slot 0 | Out-Null
        Ctl click-slot 100 | Out-Null
        Ctl wait 10 | Out-Null
        Ctl click-slot 200 shift | Out-Null
        Ctl wait 10 | Out-Null
        Ctl close | Out-Null
        Ctl wait 10 | Out-Null
        $checks['the crafting table shows planks (control)'] = (Held-By-Player 'minecraft:oak_planks') -eq 4
        Try-Cmd 'clear @s'
        $parts = "$ns`:herbal_medicine", "$ns`:cloth_bolt", 'minecraft:glowstone_dust'
        for ($i = 0; $i -lt 3; $i++) { Cmd "item replace entity @s hotbar.$i with $($parts[$i])" | Out-Null }
        Ctl wait 10 | Out-Null
        Ctl interact 8 100 0 north | Out-Null
        Ctl wait 10 | Out-Null
        foreach ($i in 0..2) { Ctl click-slot $i | Out-Null; Ctl click-slot (100 + $i) | Out-Null }
        Ctl wait 10 | Out-Null
        Evidence-Shot '30-crafting-nothing'
        Ctl click-slot 200 shift | Out-Null
        Ctl wait 10 | Out-Null
        Ctl close | Out-Null
        Ctl wait 10 | Out-Null
        $held = @($parts | ForEach-Object { Held-By-Player $_ })
        $made = Held-By-Player "$ns`:medicine"
        Note "after the table: ingredients $($held -join ' '), medicine $made"
        $checks['the crafting table makes nothing of herbal medicine, cloth and glowstone'] = $checks['the crafting table shows planks (control)'] -and ($held -join ' ') -eq '1 1 1' -and $made -eq 0
    } catch { Note "crafting stopped: $_ ($($_.InvocationInfo.ScriptLineNumber))"; try { Ctl close | Out-Null } catch { Note "close: $_" } }
}

if ($part -eq '2') {
    Expect 'a rotting body is revived' 'rule off: the order is refused' 'rule on: the serum is ordered' 'one serum ends up in stock' 'the materials are used up'
    # #84: a rotting body is revived by hand. A side effect is rolled by chance; the health page shows what came.
    try {
        Try-Cmd 'clear @s'
        $old = Recruit
        Cmd "tp $(Sel $old) -6.5 100 6.5" | Out-Null
        Ctl wait 100 | Out-Null
        Kill-Colonist $old
        # At x1000 one pass of the rot clock carries a body from fresh past rotting.
        Say 'foundry rot set 100' | Out-Null
        $rotting = Wait-Until { (Body-Of $old).stage -match 'rotting' } 1400 20
        Say 'foundry rot set 1' | Out-Null
        $body = Body-Of $old
        Note "before the serum: $($body.stage)"
        if (-not $rotting -or $body.stage -notmatch 'rotting') { throw "$old is not rotting: $($body.stage)" }
        Cmd "item replace entity @s weapon.mainhand with $serum" | Out-Null
        Go ($body.at[0] + 0.5) 100 ($body.at[2] - 1.5) 0 35
        $count = Colonists
        Ctl interact $body.at[0] $body.at[1] $body.at[2] | Out-Null
        Ctl wait 40 | Out-Null
        $checks['a rotting body is revived'] = (Colonists) -eq $count + 1 -and $null -eq (Body-Of $old)
        Say "foundry menu $old health" | Out-Null
        Ctl wait 30 | Out-Null
        Ctl scroll-at 320 180 -2 | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot '39-rotting-revived-health'
        Ctl close | Out-Null
    } catch { Note "rotting revival stopped: $_ ($($_.InvocationInfo.ScriptLineNumber))"; try { Ctl close | Out-Null } catch { Note "close: $_" } }

    try {
        Cmd "setblock $store minecraft:chest" | Out-Null
        Say "foundry zone stockpile $store $store" | Out-Null
        Cmd 'setblock 3 100 0 foundry_settlements:fabrication_bench' | Out-Null
        $smith = Recruit-For smith
        Fed $smith
        Say "foundry skill set $smith smith 10" | Out-Null
        $slot = 0
        foreach ($stack in 'minecraft:nether_star 1', 'minecraft:enchanted_golden_apple 2', 'minecraft:echo_shard 8') { Cmd "item replace block $store container.$slot with $stack" | Out-Null; $slot++ }
        Ctl wait 200 | Out-Null
        $refused = ''
        try { Say 'foundry fabricate revival_serum 1' | Out-Null } catch { $refused = "$_" }
        Note "rule off: $refused"
        $checks['rule off: the order is refused'] = $refused -match 'Nobody can make that'
        Say 'foundry menu bench' | Out-Null
        Ctl wait 20 | Out-Null
        # The serum, if offered, stands after the medicines: the list is taken in steps.
        foreach ($step in 1..6) {
            Ctl scroll-at 320 180 -4 | Out-Null
            Ctl wait 5 | Out-Null
            Shot "40-bench-rule-off-$step"
        }
        Ctl close | Out-Null
        Say 'foundry config revival_serum_craftable true' | Out-Null
        # The camp takes the changed rule at its next tick.
        Ctl wait 40 | Out-Null
        Say 'foundry menu bench' | Out-Null
        Ctl wait 20 | Out-Null
        # The serum, if offered, stands after the medicines: the list is taken in steps.
        foreach ($step in 1..6) {
            Ctl scroll-at 320 180 -4 | Out-Null
            Ctl wait 5 | Out-Null
            Shot "41-bench-rule-on-$step"
        }
        Ctl close | Out-Null
        $checks['rule on: the serum is ordered'] = (Say 'foundry fabricate revival_serum 1') -match 'on order: 1'
        Ctl wait 200 | Out-Null
        Note (Say 'foundry jobs')
        Say 'tick sprint 30000' | Out-Null
        $done = $false
        while ((Seconds-Left) -gt 60) {
            if ((Items-Of $store $serum) -ge 1) { $done = $true; break }
            Ctl sleep 5 | Out-Null
            Fed $smith
        }
        Try-Cmd 'tick sprint stop'
        Note "serum made: $done, $([int] (Seconds-Left)) s left; $((Cmd "data get block $store").chat -join ' ')"
        Go 3.5 100 -3.5 0 30
        Evidence-Shot '42-bench-done'
        $checks['one serum ends up in stock'] = $done -and (Items-Of $store $serum) -eq 1
        $checks['the materials are used up'] = $done -and (Items-Of $store 'minecraft:nether_star') -eq 0 -and (Items-Of $store 'minecraft:echo_shard') -eq 0
    } catch { Note "serum bench stopped: $_ ($($_.InvocationInfo.ScriptLineNumber))" }
}

# #84: what a colonist knew and felt comes back with them, and a frozen body does not rot.
if ($part -eq '3') {
    Expect 'the tending makes a bond between the two' 'the skills come back with the revived' 'the bonds of the revived come back' 'the other one still holds the bond' `
        'a frozen body stays fresh while another rots' 'the frozen body is revived'
    try {
        $doctor = Recruit-For doctor; $patient = Recruit; $other = Recruit
        Fed $doctor $patient
        Say "foundry skill set $doctor doctor 10" | Out-Null
        Say "foundry skill set $patient smith 7" | Out-Null
        Say "foundry skill set $patient cook 4" | Out-Null
        Cmd "setblock $store minecraft:chest" | Out-Null
        Say "foundry zone stockpile $store $store" | Out-Null
        Cmd "tp $(Sel $other) 10.5 100 10.5" | Out-Null
        Cmd "tp $(Sel $patient) -10.5 100 -10.5" | Out-Null
        # Each tending brings the two closer.
        foreach ($round in 1..4) {
            Say "foundry body hit $patient cut 6 torso" | Out-Null
            $tended = Wait-Until { ((Cmd "foundry body list $patient").chat -join ' ') -match '\btended \d' } 900 20
            Note "tending ${round}: $tended"
            Fed $doctor $patient
            Say "foundry body heal $patient" | Out-Null
        }
        Say "foundry priority $doctor doctor 0" | Out-Null
        Cmd "tp $(Sel $patient) -10.5 100 -10.5" | Out-Null
        Ctl wait 100 | Out-Null
        # Levels only: experience grows with work, and is not what is asked.
        function Sheet-Of([string] $n) {
            $text = Say "foundry info $n"
            $skills = @([regex]::Matches(($text -replace '^.*?Skills: ', '' -replace '\s\|.*$', ''), '([A-Za-z][A-Za-z ]*?) (\d+) \(') | ForEach-Object { "$($_.Groups[1].Value) $($_.Groups[2].Value)" }) -join ', '
            $bonds = if ($text -match 'Bonds: ([^|]*)') { $Matches[1].Trim() } else { '' }
            [pscustomobject]@{ skills = $skills; bonds = $bonds }
        }
        $before = Sheet-Of $patient
        $friend = Sheet-Of $doctor
        Note "before the death: $patient skills $($before.skills); bonds $($before.bonds)"
        Note "before the death: $doctor bonds $($friend.bonds)"
        $checks['the tending makes a bond between the two'] = $before.bonds -match "$doctor " -and $friend.bonds -match "$patient "

        Kill-Colonist $patient
        $cold = Body-Of $patient
        # Below freezing round the one body; the other lies well outside that reach.
        Say "foundry debug temp at $($cold.at -join ' ') -20" | Out-Null
        Cmd "tp $(Sel $other) 10.5 100 10.5" | Out-Null
        Kill-Colonist $other
        Say 'foundry rot set 100' | Out-Null
        $rotted = Wait-Until { (Body-Of $other).stage -match 'rott' } 1500 20
        Ctl wait 200 | Out-Null
        Say 'foundry rot set 1' | Out-Null
        $cold = Body-Of $patient
        $warm = Body-Of $other
        Note "after the fast rot: $patient (cold) $($cold.stage), $other $($warm.stage)"
        Note (Say 'foundry corpses')
        $checks['a frozen body stays fresh while another rots'] = $rotted -and $cold.stage -match 'fresh' -and $warm.stage -match 'rott'

        Try-Cmd 'clear @s'
        Cmd "item replace entity @s weapon.mainhand with $serum" | Out-Null
        Go ($cold.at[0] + 0.5) 100 ($cold.at[2] - 1.5) 0 35
        Evidence-Shot '50-frozen-body'
        $count = Colonists
        Ctl interact $cold.at[0] $cold.at[1] $cold.at[2] | Out-Null
        Ctl wait 40 | Out-Null
        Evidence-Shot '51-frozen-revived'
        $checks['the frozen body is revived'] = (Colonists) -eq $count + 1 -and $null -eq (Body-Of $patient)
        $after = Sheet-Of $patient
        $then = Sheet-Of $doctor
        Note "after the revival: $patient skills $($after.skills); bonds $($after.bonds)"
        Note "after the revival: $doctor bonds $($then.bonds)"
        $checks['the skills come back with the revived'] = $before.skills -match 'Smith 7' -and $after.skills -eq $before.skills
        $checks['the bonds of the revived come back'] = $before.bonds -ne '' -and $after.bonds -eq $before.bonds
        $held = [regex]::Match($friend.bonds, "$patient [^,]*\(-?\d+\)").Value
        $checks['the other one still holds the bond'] = $held -ne '' -and $then.bonds.Contains($held)
        Say "foundry menu $patient skills" | Out-Null
        Ctl wait 30 | Out-Null
        Evidence-Shot '52-revived-skills'
        Ctl close | Out-Null
        Say "foundry menu $patient social" | Out-Null
        Ctl wait 30 | Out-Null
        Evidence-Shot '53-revived-bonds'
        Ctl close | Out-Null
    } catch { Note "kept skills and frozen body stopped: $_ ($($_.InvocationInfo.ScriptLineNumber))" }
}

foreach ($k in $checks.Keys) { Note ("CARE $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = $checks.Count -gt 0 -and -not ($checks.Values -contains $false)
