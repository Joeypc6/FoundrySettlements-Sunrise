# Tier 1 colony features in the game (#871, #874, #877, #880, #883), dot-sourced by the maintainer's game driver in a
# fresh superflat creative world. TIER1_PART picks the part, each at most ten minutes:
#   passion   pasts on a traveller's and a prisoner's card, ruled-out work, Save and Quit
#   packs     data packs and /reload, a past without violence, XP by passion
#   fade      a rested high skill fades, a lower one and the level itself do not
#   insp      creativity, the three frenzies and taming, the glint and the sheet
#   insp2     recruitment, trade, refusals and the Events tab
#   sched     the Day plans tab with a real mouse, a night slept away, shifts, a visiting LAN guest
#   bills     production bills on real recipes, stock marks, the floor, rights, Save and Quit
#   story     wealth, raid points, storytellers, raids by points, adaptation, two settlements
$part = $env:TIER1_PART
$evidence = Join-Path $PSScriptRoot "../evidence/tier1-$part"
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
. (Join-Path $PSScriptRoot 'events-common.ps1')
$ok = $true
$works = 'build', 'farm', 'mine', 'haul', 'smith', 'cook', 'guard', 'doctor', 'lumber', 'research', 'ranch', 'operate', 'firefight', 'hunt', 'clean', 'tailor', 'craft', 'art', 'warden', 'fish', 'electrician'
$store = '4 -60 4'

function Expect([string] $label, $passed, [string] $seen = '') {
    Note "$(if ($passed) { 'PASS' } else { 'FAIL' }): $label$(if ($seen) { " ($seen)" })"
    if (-not $passed) { $script:ok = $false }
}
# A block of checks that must not take the later ones down with it.
function Block-Of([string] $name, [scriptblock] $body) {
    Note "--- $name ($([int] (Seconds-Left)) s left)"
    try { & $body } catch { Note "FAIL: $name stopped: $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"; $script:ok = $false }
    try { Close-Windows } catch { Note "close after ${name}: $_" }
}
# A command that may be refused; its answer either way.
function Ask([string] $command) {
    $reply = Ctl command $command | ConvertFrom-Json
    $text = $reply.chat -join ' | '
    Note "/$command -> $text"
    $text
}
function Setup([string] $difficulty = 'peaceful') {
    foreach ($c in "difficulty $difficulty", 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'time set 1000', 'weather clear', 'gamemode creative') { Try-Cmd $c }
    foreach ($rule in 'events_enabled false', 'min_colony_distance 4', 'max_sites_per_owner 100') { Say "foundry config $rule" | Out-Null }
}
function Recruit([int] $count) {
    foreach ($n in 1..$count) {
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
        $Matches[1]
    }
}
function Info([string] $name) { (Cmd "foundry info $name").chat -join ' | ' }
function Ruled-Out([string] $name) { if ((Info $name) -match 'Incapable of: ([^|]+)') { $Matches[1].Trim() } else { '' } }
# Only these works, and no needs in the way. False when their past rules one out.
function Only([string] $name, [string[]] $wanted) {
    foreach ($w in $works) { if ($w -notin $wanted) { Cmd "foundry priority $name $w 0" | Out-Null } }
    foreach ($w in $wanted) {
        $reply = Ctl command "foundry priority $name $w 1" | ConvertFrom-Json
        if ($reply.success -eq $false) { return $false }
    }
    Cmd "foundry needs $name 100 100" | Out-Null
    Cmd "foundry recreation $name 100" | Out-Null
    $true
}
# Gives each work of the list to somebody of $names whose past allows it: a table work -> name.
function Assign([string[]] $names, [string[]] $list) {
    $free = [System.Collections.ArrayList]@($names); $table = @{}
    foreach ($w in $list) {
        foreach ($n in @($free)) { if (Only $n $w) { $table[$w] = $n; $free.Remove($n); break } }
        if (-not $table[$w]) { throw "Nobody can $w" }
    }
    foreach ($n in $free) { Only $n @() | Out-Null }
    Note "crew: $(($table.Keys | ForEach-Object { "$_ $($table[$_])" }) -join ', '); idle: $free"
    $table
}
function Refresh([string[]] $names) { foreach ($n in $names) { Try-Cmd "foundry needs $n 100 100"; Try-Cmd "foundry recreation $n 100" } }
function Items([string] $at) { try { (Cmd "data get block $at Items").chat -join ' ' } catch { '' } }
function Held([string] $item, [string] $at = $store) {
    $sum = 0
    foreach ($m in [regex]::Matches((Items $at), "(?:count: (\d+)[^{}]*id: `"$item`"|id: `"$item`"[^{}]*?count: (\d+))")) { $sum += [int] "$($m.Groups[1].Value)$($m.Groups[2].Value)" }
    $sum
}
# One stack into the first free slot below the one Set-Held uses.
function Stock([string] $item, [int] $count, [string] $at = $store) {
    $used = @([regex]::Matches((Items $at), 'Slot: (\d+)b') | ForEach-Object { [int] $_.Groups[1].Value })
    $free = 0..25 | Where-Object { $_ -notin $used } | Select-Object -First 1
    if ($null -eq $free) { throw "No free slot for $item" }
    Cmd "item replace block $at container.$free with $item $count" | Out-Null
}
# Leaves exactly $count of an item in the store.
function Set-Held([string] $item, [int] $count) {
    foreach ($m in [regex]::Matches((Items $store), "Slot: (\d+)b[^{}]*id: `"$item`"|id: `"$item`"[^{}]*Slot: (\d+)b")) { Cmd "item replace block $store container.$($m.Groups[1].Value)$($m.Groups[2].Value) with minecraft:air" | Out-Null }
    if ($count) { Cmd "item replace block $store container.26 with $item $count" | Out-Null }
}
function Store-Here {
    Cmd "setblock $store minecraft:chest" | Out-Null
    Say "foundry zone stockpile $store $store" | Out-Null
}
function Save-And-Quit {
    Ctl pause | Out-Null
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 60 | Out-Null
    Ctl open $world | Out-Null
    Ctl wait-for loaded --timeout 120 | Out-Null
    Ctl wait-ready 120 | Out-Null
    Ctl wait 200 | Out-Null
}
# What the guest or the player was told since a mark.
function Since([string] $mark) { $chat = Chat-Text; $chat.Substring([math]::Max($chat.LastIndexOf($mark), 0)) }
function Click([double] $x, [double] $y, [switch] $right) { if ($right) { Ctl click-at $x $y right | Out-Null } else { Ctl click-at $x $y | Out-Null }; Ctl wait 12 | Out-Null }
# The settlement window: 420x244 at 110 58 of the 640x360 GUI, its strip of $n tabs from y 10 (compose/paper.rs).
function Colony-Tab([int] $i, [int] $n = 14) { Click 124 (58 + 10 + [math]::Min(28, [math]::Floor(208 / ($n - 1))) * $i + 7) }

# --- a second client that joins over LAN, no operator ---
$gctl = "$lab/$key.guest.control.json"
$guest = $null
$marks = 0
function G { $r = & "$build/sunrise-ctl.exe" --socket $gctl --timeout 60 @args; if ($LASTEXITCODE) { throw "Guest command failed: $args : $r" }; $r }
function Guest-Joins {
    if ((Ctl lan open 0) -notmatch '"port"\s*:\s*(\d+)') { throw 'No LAN port' }
    $port = $Matches[1]
    $gdir = "$lab/$key-guest"
    New-Item -ItemType Directory -Force $gdir | Out-Null
    Copy-Item "$instance/options.txt" "$gdir/options.txt" -Force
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
function G-Shot([string] $label) {
    G screenshot "$log.$label.png" | Out-Null
    Copy-Item "$log.$label.png" "$evidence/$label.png" -Force
}

# ---------------------------------------------------------------------------------------------------------- #880
$benches = 'cook', 'smith', 'tailor', 'fabrication', 'craft'
$benchOf = [ordered]@{}
function Bill([string] $bench, [string] $item, [int] $count = 1) {
    if ((Say "foundry bill add $bench $item $count") -notmatch 'Bill #(\d+) was added') { throw "No bill for $item" }
    $id = [int] $Matches[1]; $benchOf["$id"] = $bench; $id
}
function Bill-State([int] $id) { foreach ($l in (Cmd 'foundry bill').chat) { if ($l -match "^#$id (\S+): (.*)$") { return $Matches[2] } } }
function Bill-Reaches([int] $id, [string] $state, [int] $ticks = 1200) {
    $got = Wait-Until { (Bill-State $id) -match $state } $ticks 20
    Note "bill #$id is '$(Bill-State $id)'"
    $got
}
function Press([string] $button) { Say "foundry debug press $button" | Out-Null; Ctl wait 10 | Out-Null }
function Bills-Window { Close-Windows; Open-Window 'foundry menu zones'; Press 'Bills' }
# The bill's own page: the list has the benches in their order, each with its bills.
function Bill-Page([int] $id) {
    $alive = @((Cmd 'foundry bill').chat | ForEach-Object { if ($_ -match '^#(\d+) ') { $Matches[1] } })
    $order = @(foreach ($bench in $benches) { $alive | Where-Object { $benchOf[$_] -eq $bench } })
    Bills-Window
    Press "Bill $([array]::IndexOf($order, "$id"))"
}
function Saved-Bill([int] $id) { @((Read-Camp).bills.list) | Where-Object { $_.id -eq $id } | Select-Object -First 1 }

function Part-Bills {
    Setup
    Go 0.5 -60 -4.5 0 20
    Say 'foundry found Works' | Out-Null
    Say 'foundry grant Metallurgy' | Out-Null
    Store-Here
    Cmd 'setblock 7 -60 4 minecraft:crafting_table' | Out-Null
    Cmd 'setblock 9 -60 4 minecraft:furnace[facing=north]' | Out-Null
    Cmd 'setblock 11 -60 4 foundry_settlements:fabrication_bench' | Out-Null
    $crew = Assign (Recruit 9) @('craft', 'cook', 'smith', 'tailor', 'haul')
    $all = @($crew.Values)
    Ctl wait 100 | Out-Null

    Block-Of 'planks to sticks, planks to a chest' {
        Stock 'minecraft:oak_planks' 32
        $none = Ask 'foundry bill add craft minecraft:bedrock 1'
        Expect 'an item without a recipe is refused' ($none -match 'no recipe') $none
        $s = Bill 'craft' 'minecraft:stick' 3
        $done = Bill-Reaches $s '^Done$'
        Ctl wait 100 | Out-Null
        Expect 'three crafts of sticks: 12 sticks from 6 oak planks' ($done -and (Held 'minecraft:stick') -eq 12 -and (Held 'minecraft:oak_planks') -eq 26) "sticks $(Held 'minecraft:stick'), planks $(Held 'minecraft:oak_planks')"
        $c = Bill 'craft' 'minecraft:chest' 2
        $done = Bill-Reaches $c '^Done$'
        Ctl wait 100 | Out-Null
        Expect 'two chests from 16 planks at the crafting table' ($done -and (Held 'minecraft:chest') -eq 2 -and (Held 'minecraft:oak_planks') -eq 10) "chests $(Held 'minecraft:chest'), planks $(Held 'minecraft:oak_planks')"
    }
    Block-Of 'logs to charcoal' {
        Stock 'minecraft:birch_log' 32
        $b = Bill 'smith' 'minecraft:charcoal' 8
        $done = Bill-Reaches $b '^Done$' 2400
        Ctl wait 100 | Out-Null
        Expect 'eight charcoal from logs, fuel included' ($done -and (Held 'minecraft:charcoal') -eq 8) "charcoal $(Held 'minecraft:charcoal'), logs $(Held 'minecraft:birch_log'), planks $(Held 'minecraft:oak_planks')"
    }
    Block-Of 'bread until 20, on again at 10' {
        Stock 'minecraft:wheat' 64; Stock 'minecraft:wheat' 64
        $script:bread = $b = Bill 'cook' 'minecraft:bread'
        Say "foundry bill until $b 20 10" | Out-Null
        $paused = Bill-Reaches $b '^Paused until 10 are left' 3000
        Ctl wait 100 | Out-Null
        $n = Held 'minecraft:bread'
        Expect 'the bill rests at 20' ($paused -and $n -eq 20) "bread $n, wheat $(Held 'minecraft:wheat')"
        Set-Held 'minecraft:bread' 11
        Ctl wait 400 | Out-Null
        Expect 'at 11 it still rests' ((Bill-State $b) -match '^Paused' -and (Held 'minecraft:bread') -eq 11) "$(Bill-State $b), bread $(Held 'minecraft:bread')"
        Set-Held 'minecraft:bread' 10
        $back = Wait-Until { (Held 'minecraft:bread') -ge 20 } 3000 20
        Ctl wait 120 | Out-Null
        Expect 'at 10 it goes on, up to 20' ($back -and (Held 'minecraft:bread') -eq 20) "$(Bill-State $b), bread $(Held 'minecraft:bread')"
    }
    Refresh $all
    Block-Of 'ingredients' {
        $b = Bill 'craft' 'minecraft:ladder'
        Say "foundry bill remove $b" | Out-Null
        Stock 'minecraft:oak_planks' 16
        Expect 'a removed bill is gone' (-not (Bill-State $b))
        Say "foundry bill ingredient $(($b = Bill 'craft' 'minecraft:oak_door')) deny minecraft:oak_planks" | Out-Null
        Expect 'without its only wood a door has no recipe' (Bill-Reaches $b '^No recipe with the allowed')
        Say "foundry bill ingredient $b clear minecraft:oak_planks" | Out-Null
        Expect 'with it the door is made' (Bill-Reaches $b '^Done$')
        Stock 'minecraft:birch_planks' 16
        Stock 'minecraft:oak_planks' 32
        $said = Ask "foundry bill ingredient $b deny_tag minecraft:no_such_tag"
        Expect 'an unknown tag is refused' ($said -match 'no item or tag') $said
        $was = Held 'minecraft:birch_planks'; $oak = Held 'minecraft:oak_planks'
        $b = Bill 'craft' 'minecraft:crafting_table'
        Say "foundry bill ingredient $b allow minecraft:birch_planks" | Out-Null
        $done = Bill-Reaches $b '^Done$'
        Ctl wait 100 | Out-Null
        Expect 'only the allowed birch went into a table' ($done -and (Held 'minecraft:birch_planks') -eq $was - 4 -and (Held 'minecraft:oak_planks') -eq $oak) "birch $was to $(Held 'minecraft:birch_planks'), oak $oak to $(Held 'minecraft:oak_planks')"
    }
    Block-Of 'the window: lowest skill, the floor' {
        Say "foundry skill set $($crew.craft) craft 3" | Out-Null
        $b = Bill 'craft' 'minecraft:barrel'
        Say "foundry bill ingredient $b deny_tag minecraft:planks" | Out-Null
        Stock 'minecraft:oak_planks' 32; Stock 'minecraft:oak_slab' 8
        Bills-Window
        Evidence-Shot 'bills-1-list'
        Bill-Page $b
        # By mouse: Times left + and -, then below Lowest skill + five times and - once.
        Click 455 152; Click 455 152; Click 404 152
        Evidence-Shot 'bills-2-page'
        Expect 'the + and - buttons set how many times' ((Json (Saved-Bill $b).mode) -match "\b2\b") (Json (Saved-Bill $b))
        Ctl scroll-at 300 180 -6 | Out-Null; Ctl wait 10 | Out-Null
        foreach ($k in 1..5) { Click 455 172 }
        Click 404 172
        Press 'Output'
        Evidence-Shot 'bills-3-page-below'
        Close-Windows
        Say "foundry bill ingredient $b clear minecraft:planks" | Out-Null
        Expect 'nobody at skill 3 may work a bill from skill 4' (Bill-Reaches $b '^No colonist who may work' 400)
        Cmd "foundry priority $($crew.haul) haul 0" | Out-Null
        Say "foundry skill set $($crew.craft) craft 4" | Out-Null
        $done = Bill-Reaches $b '^Done$'
        Ctl wait 60 | Out-Null
        $floor = Count-Entity '@e[type=minecraft:item,nbt={Item:{id:"minecraft:barrel"}}]'
        Expect 'at skill 4 it is made and left on the floor' ($done -and $floor -ge 1 -and (Held 'minecraft:barrel') -eq 0) "on the floor $floor, stored $(Held 'minecraft:barrel')"
        $p = Entity-Pos '@e[type=minecraft:item,nbt={Item:{id:"minecraft:barrel"}},limit=1]'
        Cmd 'gamemode spectator' | Out-Null
        Go $p[0] ($p[1] + 1) ($p[2] - 1.5) 0 65
        Evidence-Shot 'bills-4-floor'
        Cmd 'gamemode creative' | Out-Null
        Go 0.5 -60 -4.5 0 20
        Cmd "foundry priority $($crew.haul) haul 1" | Out-Null
        $away = Wait-Until { (Held 'minecraft:barrel') -eq 2 } 1200 20
        Expect 'a hauler brings it in' $away "stored $(Held 'minecraft:barrel')"
    }
    Refresh $all
    Block-Of 'smith, tailor, fabrication' {
        # The tailor dresses the colony unasked, with leather too, so the hand comes first.
        Cmd "foundry priority $($crew.tailor) tailor 0" | Out-Null
        Stock 'minecraft:iron_ingot' 16; Stock 'minecraft:leather' 4
        $f = Bill 'fabrication' 'foundry_settlements:wooden_hand'
        Expect 'the fabrication bench makes a wooden hand' (Bill-Reaches $f '^Done$' 2000)
        $a = Bill 'smith' 'minecraft:iron_pickaxe'
        Expect 'the smith makes an iron pickaxe' (Bill-Reaches $a '^Done$')
        Stock 'minecraft:white_wool' 64
        Cmd "foundry priority $($crew.tailor) tailor 1" | Out-Null
        $g = Bill 'tailor' 'foundry_settlements:wool_shirt'
        Expect 'the tailor makes a shirt' (Bill-Reaches $g '^Done$')
        Ctl wait 100 | Out-Null
        Note "pickaxes $(Held 'minecraft:iron_pickaxe'), hands $(Held 'foundry_settlements:wooden_hand')"
    }
    Block-Of 'Save and Quit' {
        $was = @((Cmd 'foundry bill').chat)
        $saved = Json (Read-Camp).bills
        Save-And-Quit
        $is = @((Cmd 'foundry bill').chat)
        Note "bills before: $($was -join ' | ')"
        Note "bills after: $($is -join ' | ')"
        Expect 'every bill came back, the resting one still rests' (($was -join '|') -eq ($is -join '|') -and $is.Count -ge 8 -and (Bill-State $bread) -match '^Paused') (Json (Read-Camp).bills.next)
        Expect 'the saved bills are the same' ($saved -eq (Json (Read-Camp).bills))
    }
    Note "store: $(Items $store)"
}

# ---------------------------------------------------------------------------------------------------------- #871
function Xp($camp, [string] $name, [string] $work) { [int] @((Person $camp $name).xp)[[array]::IndexOf($works, $work)] }
function Card-Of([string] $uuid, [string] $label) {
    # A wall may stand on one side of a prisoner.
    foreach ($back in 2.5, 1.5, -1.5, -2.5) {
        $p = Look-At-Entity $uuid $back 0
        if (-not $p) { throw "Nobody at $uuid" }
        $near = (Ctl entities 8 foundry_settlements:colonist | ConvertFrom-Json).entities
        $id = ($near | Sort-Object { [math]::Abs($_.pos[0] - $p[0]) + [math]::Abs($_.pos[2] - $p[2]) } | Select-Object -First 1).id
        try { Ctl interact-entity $id | Out-Null; break } catch { Note "from $back blocks: $_"; if ($back -eq -2.5) { throw } }
    }
    $open = Wait-Until { (Screen-Name) -ne 'playing' } 100 5
    Ctl wait 20 | Out-Null
    Evidence-Shot $label
    Close-Windows
    $open
}
# One work that each kind of incapability rules out.
$forbids = @{ 'violence' = 'guard'; 'firefighting' = 'firefight'; 'plain labor' = 'haul'; 'caring' = 'doctor'; 'social work' = 'warden'; 'intellectual work' = 'research'; 'art' = 'art'; 'animal work' = 'ranch'; 'cooking' = 'cook'; 'plant work' = 'farm'; 'mining' = 'mine' }
function Part-Passion {
    Setup
    Go 0.5 -60 -4.5 0 20
    Say 'foundry found Home' | Out-Null
    Store-Here
    Cmd 'setblock 7 -60 4 minecraft:crafting_table' | Out-Null
    # A traveller only comes where somebody lives, and takes a name nobody there has.
    Recruit 1 | Out-Null
    Say 'foundry visit' | Out-Null
    $script:names = @()
    Block-Of 'a traveller''s card is who joins' {
        $v = $null
        foreach ($try in 1..15) { $v = (Read-Camp).visitor; if ($v) { break } }
        if (-not $v) { throw 'no traveller' }
        Note "traveller: $(Json $v)"
        $uuid = Uuid-Text $v.uuid
        Expect 'the traveller''s card opens' (Card-Of $uuid 'passion-1-traveller-card')
        $asks = Ask 'foundry welcome'
        Cmd "item replace entity @s weapon.mainhand with $($v.wants) $($v.count)" | Out-Null
        Say 'foundry welcome' | Out-Null
        Ctl wait 40 | Out-Null
        # By id: a recruit may carry the same name.
        $c = @((Read-Camp).colonists) | Where-Object { "$($_.uuid)" -eq "$($v.uuid)" } | Select-Object -First 1
        if (-not $c) { throw 'the traveller is not in the camp' }
        Note "joined: backstory $(Json $c.backstory), passions $(Json $c.passions), xp $(Json $c.xp)"
        Note "info: $(Info $v.name)"
        Expect 'the traveller joins with a childhood and an adulthood' ($c.backstory.childhood -and $c.backstory.adulthood)
        Expect 'with the passions seen before' ((Json $c.passions) -eq (Json $v.passions)) (Json $c.passions)
        Expect 'and the offered skill' ((Info $v.name) -match " $($v.level) \(\d+ xp\)") "$($v.skill) $($v.level): $(Info $v.name)"
        Open-Window "foundry menu $($v.name) skills"
        Evidence-Shot 'passion-2-joined-skills'
        Close-Windows
    }
    Block-Of 'ruled-out work' {
        $script:names = @(Recruit 14)
        $past = [ordered]@{}
        foreach ($n in $names) { $past[$n] = Ruled-Out $n }
        Note "ruled out: $(($past.Keys | ForEach-Object { "$_ [$($past[$_])]" }) -join ', ')"
        $everyone = @((Read-Camp).colonists | ForEach-Object { $_.name })
        $limited = $names | Where-Object { $n = $_; $past[$n] -and @($everyone | Where-Object { $_ -eq $n }).Count -eq 1 } | Select-Object -First 1
        $w = $forbids[($past[$limited] -split ', ')[0]]
        Note "info: $(Info $limited); may never $w"
        $said = Ask "foundry hire $limited $w"
        Expect 'they cannot be hired for it' ($said -match 'will never work as') $said
        $said = Ask "foundry priority $limited $w 1"
        Expect 'nor given the priority' ($said -match 'will never work as') $said
        $was = (Person (Read-Camp) $limited)
        Open-Window 'foundry menu work'
        # compose/work.rs: cells of 16 from x 128, 15 jobs at once, rows of 13 from y 116, 7 at once.
        $row = [array]::IndexOf(@((Read-Camp).colonists | ForEach-Object { $_.name }), $limited)
        $down = [math]::Max(0, $row - 6)
        if ($down) { Ctl scroll-at 300 200 (-$down) | Out-Null; Ctl wait 10 | Out-Null }
        $at = [array]::IndexOf($works, $w)
        Note "$limited is row $row of the Work grid, $w column $at"
        if ($at -lt 15) { Click (110 + 128 + 16 * $at + 8) (58 + 116 + 13 * ($row - $down) + 6) }
        Evidence-Shot 'passion-3-work-cell'
        Close-Windows
        $is = (Person (Read-Camp) $limited)
        Expect 'a click on the dead cell changes nothing' ((Json $was.priorities) -eq (Json $is.priorities)) (Json $is.priorities)
    }
    Block-Of 'a prisoner''s card' {
        Finish-Hut 'medievaloak.prison1' 34 -60 20 0 4 -60 4 | Out-Null
        Ctl wait 200 | Out-Null
        Say 'foundry debug captive Grug' | Out-Null
        $p = Person (Read-Camp) 'Grug'
        if (-not $p) { throw 'no prisoner' }
        Note "prisoner: $(Json $p.backstory), $(Json $p.passions)"
        Expect 'the prisoner''s card opens' (Card-Of (Uuid-Text $p.uuid) 'passion-7-prisoner-card')
    }
    Block-Of 'Save and Quit' {
        $was = Read-Camp
        Save-And-Quit
        $is = Read-Camp
        $of = { param($camp) Json @($camp.colonists | ForEach-Object { @{ n = $_.name; b = $_.backstory; p = $_.passions; x = $_.xp } }) }
        Expect 'pasts, passions and XP came back' ((& $of $was) -eq (& $of $is)) "$(@($is.colonists).Count) people"
        Note "after the reload: $(Info $names[0])"
    }
}
function Part-Packs {
    Setup
    Go 0.5 -60 -4.5 0 20
    Say 'foundry found Home' | Out-Null
    Store-Here
    Cmd 'setblock 7 -60 4 minecraft:crafting_table' | Out-Null
    $script:names = @(Recruit 3)
    Block-Of 'a data pack and /reload' {
        $pack = Join-Path $instance "saves\$world\datapacks\tier1"
        $dir = "$pack\data\tier1\foundry_backstories"
        New-Item -ItemType Directory -Force $dir | Out-Null
        Set-Content -Encoding ascii "$pack\pack.mcmeta" '{"pack":{"description":"pasts","min_format":121,"max_format":121}}'
        Set-Content -Encoding ascii "$dir\moon_miner.json" '{"stage":"adulthood","title":"Moon Miner","description":"Dug where nobody hears you.","weight":100000,"skills":{"mine":5},"incapable":["cooking","violence"]}'
        Set-Content -Encoding ascii "$dir\broken.json" '{"stage":"adulthood","title":"Broken","description":"Knows a trade nobody has.","skills":{"juggling":5}}'
        Try-Cmd 'datapack enable "file/tier1"'
        Try-Cmd 'reload'
        Ctl wait 100 | Out-Null
        $warned = @(Get-Content "$env:APPDATA\sunrise\logs\latest.log" | Where-Object { $_ -match 'foundry: backstory' })
        $warned | ForEach-Object { Note "log: $_" }
        Expect 'the log names the bad file and only it' ($warned.Count -ge 1 -and -not ($warned | Where-Object { $_ -notmatch 'broken' }))
        $new = @(Recruit 4)
        $camp = Read-Camp
        $miners = @()
        foreach ($n in $new) {
            $i = Info $n; Note "info: $i"
            if ($i -match 'Moon Miner') { $miners += $n; Expect "$n has the pack's skill and limits" ($i -match 'Miner [6-9]' -and $i -match 'Incapable of: [^|]*violence' -and $i -match 'Incapable of: [^|]*cooking') }
            else { $c = Person $camp $n; Expect "$n was spared it for a passion or as a fighter" ((Json $c.passions) -match 'Cook|Guard|Hunt' -or $i -match 'Brawler') (Json $c.passions) }
        }
        $m = $miners[0]
        $able = @($new | Where-Object { $_ -notin $miners }) + @($names) | Where-Object { (Ruled-Out $_) -notmatch 'violence' } | Select-Object -First 1
        foreach ($w in 'cook', 'guard') { $said = Ask "foundry priority $m $w 1"; Expect "its limit on $w holds" ($said -match 'will never work as .*Moon Miner') $said }
        Open-Window "foundry menu $m overview"; Ctl scroll-at 300 180 -30 | Out-Null; Ctl wait 10 | Out-Null; Evidence-Shot 'passion-8-no-draft'
        Press 'Draft'; Close-Windows
        Open-Window "foundry menu $able overview"; Press 'Draft'; Close-Windows
        $camp = Read-Camp
        Expect 'they cannot be drafted, another can' (-not (Person $camp $m).drafted -and (Person $camp $able).drafted) "$m $((Person $camp $m).drafted), $able $((Person $camp $able).drafted)"
        Open-Window "foundry menu $able overview"; Press 'Draft'; Close-Windows
        Open-Window "foundry menu $m skills"
        Click 300 193
        Evidence-Shot 'passion-5-no-guard'
        Close-Windows
        Remove-Item -Recurse -Force "$pack\data"
        Try-Cmd 'reload'
        Ctl wait 60 | Out-Null
        $i = Info $m
        Note "without the pack: $i"
        Expect 'without the pack nobody breaks' ($i -match 'Skills:')
    }
    Block-Of 'the guide' {
        $page = Say 'foundry guide pasts'
        Expect 'the guide page on pasts reads as text' ($page -match 'Pasts and passions' -and $page -notmatch 'guide\.foundry') ''
        Evidence-Shot 'passion-4-guide'
    }
    Block-Of 'XP by passion on live work' {
        $w = $names | Where-Object { Only $_ 'craft' } | Select-Object -First 1
        foreach ($n in @((Read-Camp).colonists | ForEach-Object { $_.name })) { if ($n -ne $w) { Cmd "foundry priority $n craft 0" | Out-Null } }
        $gain = [ordered]@{}
        foreach ($p in 'none', 'interested', 'burning') {
            Say "foundry skill set $w craft 2" | Out-Null
            Say "foundry passion $w craft $p" | Out-Null
            Refresh $w
            Stock 'minecraft:oak_planks' 64; Stock 'minecraft:oak_planks' 32
            $was = Xp (Read-Camp) $w 'craft'
            if ((Say 'foundry bill add craft minecraft:oak_button 96') -notmatch '#(\d+)') { throw 'no bill' }
            Bill-Reaches ([int] $Matches[1]) '^Done$' 2400 | Out-Null
            Ctl wait 100 | Out-Null
            $gain[$p] = (Xp (Read-Camp) $w 'craft') - $was
        }
        Note "XP for the same 96 crafts: $(Json $gain)"
        Expect 'interested learns faster than none, burning fastest' ($gain.none -lt $gain.interested -and $gain.interested -lt $gain.burning) (Json $gain)
        Open-Window "foundry menu $w skills"
        Ctl scroll-at 300 180 -9 | Out-Null; Ctl wait 10 | Out-Null
        Evidence-Shot 'passion-6-flames'
        Close-Windows
    }
}
# Two crafters above level 7 who rest, one below; five times the pace, so a day is 4800 ticks.
function Part-Fade {
    Setup
    Go 0.5 -60 -4.5 0 20
    Say 'foundry found Home' | Out-Null
    Store-Here
    Cmd 'setblock 7 -60 4 minecraft:crafting_table' | Out-Null
    Stock 'minecraft:oak_planks' 64; Stock 'minecraft:bread' 64
    $crew = @()
    foreach ($k in 1..6) { $n = Recruit 1; if ($crew.Count -lt 2 -and (Only $n 'craft')) { $crew += $n } else { Say "foundry banish $n" | Out-Null } }
    $top, $low = $crew
    foreach ($pair in @($top, 9), @($low, 6)) {
        $n, $level = $pair
        foreach ($m in $crew) { Cmd "foundry priority $m craft $(if ($m -eq $n) { 1 } else { 0 })" | Out-Null }
        Say "foundry skill set $n craft $level" | Out-Null
        Say "foundry passion $n craft burning" | Out-Null
        if ((Say 'foundry bill add craft minecraft:oak_button 24') -notmatch '#(\d+)') { throw 'no bill' }
        Bill-Reaches ([int] $Matches[1]) '^Done$' 2400 | Out-Null
    }
    foreach ($m in $crew) { Cmd "foundry priority $m craft 0" | Out-Null }
    Say 'foundry config skill_decay_percent 500' | Out-Null
    $a = Read-Camp
    $was = @(foreach ($n in $crew) { Xp $a $n 'craft' })
    Note "resting from $($was -join ', ') XP: $(Info $top)"
    $marks = @()
    foreach ($k in 1..3) {
        foreach ($s in 1..2) { Sprint 4000; Refresh $crew }
        $c = Read-Camp
        $marks += Xp $c $top 'craft'
        Note "after $($k * 8000) ticks: $top $(Xp $c $top 'craft') XP, fading $(Json (Person $c $top).fading); $low $(Xp $c $low 'craft') XP"
    }
    Expect 'no XP goes in the first three days of rest' ($marks[0] -eq $was[0]) "$($was[0]) to $($marks[0])"
    Expect 'from the fourth day a level 9 skill loses 1 XP a day' ($marks[2] -lt $was[0] -and $was[0] - $marks[2] -le 3) "$($was[0]) to $($marks[2])"
    $c = Read-Camp
    Expect 'a level 6 skill keeps all of it' ((Xp $c $low 'craft') -eq $was[1]) "$($was[1]) to $(Xp $c $low 'craft')"
    Expect 'the level itself stays' ((Info $top) -match ' 9 \(\d+ xp\)') (Info $top)
    Say 'foundry config skill_decay_percent 0' | Out-Null
    $held = Xp $c $top 'craft'
    Sprint 6000
    Expect 'with the rule at 0 nothing fades' ((Xp (Read-Camp) $top 'craft') -eq $held) "$held"
}

# ---------------------------------------------------------------------------------------------------------- #874
function Inspired($name) { $x = (Person (Read-Camp) $name).inspiration; if ($x) { $x.kind } else { '' } }
# Every garment there is, in store or worn.
function Garments($camp) { @(@($camp.wardrobe) + @($camp.colonists | ForEach-Object { $_.apparel.garments }) | Where-Object { $_ }) }
# Makes $count hats by a bill and gives the qualities of the garments that are new since.
function Hats([int] $count) {
    $known = @(Garments (Read-Camp) | ForEach-Object { $_.id })
    $b = Bill 'tailor' 'foundry_settlements:wool_hat' $count
    if (-not (Bill-Reaches $b '^Done$' 2400)) { throw 'no hat' }
    @(Garments (Read-Camp) | Where-Object { $_.id -notin $known } | Sort-Object { $_.id } | ForEach-Object { $_.quality })
}
function Walk-Time([string] $name, [int] $x) {
    # Counted from the start line to the finish line, so waiting for the order does not count.
    $sel = "@e[type=foundry_settlements:colonist,name=`"$name`",limit=1]"
    $to = if ($x -gt 0) { 24 } else { -24 }
    Cmd "foundry move $name $to -60 -12" | Out-Null
    $t0 = 0; $t1 = 0
    foreach ($k in 1..400) {
        $p = Entity-Pos $sel; $now = Game-Time
        if (-not $p) { throw "no $name" }
        $gone = if ($to -gt 0) { $p[0] + 20 } else { 20 - $p[0] }
        if (-not $t0 -and $gone -gt 0) { $t0 = $now }
        if ($gone -ge 36) { $t1 = $now; break }
        Ctl wait 1 | Out-Null
    }
    if (-not $t1) { throw "$name did not get there" }
    $t1 - $t0
}
function Muse([int] $people, [string[]] $list) {
    Setup
    Go 0.5 -60 -4.5 0 20
    Say 'foundry found Muse' | Out-Null
    Store-Here
    Cmd 'setblock 7 -60 4 minecraft:crafting_table' | Out-Null
    Cmd 'setblock 5 -60 6 minecraft:furnace[facing=north]' | Out-Null
    Say 'foundry grant Metallurgy' | Out-Null
    Assign (Recruit $people) $list
}
function Part-Insp {
    $crew = Muse 8 @('ranch', 'smith', 'guard', 'tailor')
    foreach ($k in 'tailor', 'ranch', 'guard') { Say "foundry skill set $($crew[$k]) $k 4" | Out-Null }

    Block-Of 'work frenzy' {
        $n = $crew.smith
        Stock 'minecraft:birch_log' 64; Stock 'minecraft:coal' 32
        $time = @{}
        foreach ($k in 'plain', 'frenzy') {
            Refresh $n
            if ($k -eq 'frenzy') {
                Say "foundry inspire $n work" | Out-Null
                Ctl wait 40 | Out-Null
                Open-Window "foundry menu $n overview"; Ctl scroll-at 300 180 -9 | Out-Null; Ctl wait 10 | Out-Null; Evidence-Shot 'insp-1-sheet'; Close-Windows
                $p = Look-At-Entity "@e[type=foundry_settlements:colonist,name=`"$n`",limit=1]" 5 0
                foreach ($shot in 'a', 'b', 'c') { Evidence-Shot "insp-2-glint-$shot"; Ctl wait 15 | Out-Null }
                Go 0.5 -60 -4.5 0 20
            }
            $b = Bill 'smith' 'minecraft:charcoal' 16
            if (-not (Wait-Until { (Bill-State $b) -match 'is working on it' } 400 2)) { throw 'the smith never began' }
            $t0 = Game-Time
            if (-not (Wait-Until { (Bill-State $b) -eq 'Done' } 3000 2)) { throw 'no charcoal' }
            $time[$k] = (Game-Time) - $t0
        }
        $ratio = [math]::Round($time.plain / $time.frenzy, 2)
        Expect 'work goes half again as fast, the way to the furnace apart' ($ratio -ge 1.25 -and $ratio -le 1.65) "16 charcoal in $($time.plain) ticks, then $($time.frenzy): x$ratio"
    }
    Block-Of 'creativity' {
        $n = $crew.tailor
        foreach ($k in 1..4) { Stock 'minecraft:white_wool' 64 }
        # First the clothes the tailor makes unasked.
        $last = -1
        foreach ($k in 1..8) { $now = @(Garments (Read-Camp)).Count; if ($now -eq $last) { break }; $last = $now; Ctl wait 200 | Out-Null }
        Note "$last garments before the bills"
        Say "foundry skill set $n tailor 3" | Out-Null
        $plain = @(Hats 5)
        $mark = Mark-Chat
        $best = @()
        foreach ($k in 1..4) {
            Say "foundry skill set $n tailor 3" | Out-Null
            Say "foundry inspire $n creativity" | Out-Null
            $best += @(Hats 1)[0]
            Expect "hat $k used it up" (-not (Inspired $n))
        }
        $scale = 'Awful', 'Poor', 'Normal', 'Good', 'Excellent', 'Masterwork', 'Legendary'
        $of = { param($q) $sum = 0; foreach ($x in $q) { $sum += [array]::IndexOf($scale, "$x") }; [math]::Round($sum / @($q).Count, 2) }
        Expect 'an inspired hat is two levels better' ((Told-Since $mark 'made the most of the moment') -and ((& $of $best) - (& $of $plain)) -ge 1) "plain $($plain -join ' ') = $(& $of $plain); inspired $($best -join ' ') = $(& $of $best)"
    }
    Block-Of 'go frenzy' {
        $n = $crew.smith
        Walk-Time $n -1 | Out-Null
        $a = Walk-Time $n 1
        Say "foundry inspire $n go" | Out-Null
        Ctl wait 40 | Out-Null
        $b = Walk-Time $n -1
        Say "foundry release $n" | Out-Null
        $ratio = [math]::Round($a / $b, 2)
        Expect 'they walk half again as fast' ($ratio -ge 1.3 -and $ratio -le 1.7) "36 blocks in $a ticks, then $b`: x$ratio"
    }
    Block-Of 'shoot frenzy' {
        $said = Say "foundry inspire $($crew.guard) shoot"
        $sheet = Inspired $crew.guard
        Expect 'a guard can have a shoot frenzy' ($sheet -eq 'ShootFrenzy') "$said; $sheet"
    }
    Block-Of 'taming' {
        $n = $crew.ranch
        Say "foundry skill set $n ranch 10" | Out-Null
        Stock 'minecraft:wheat' 64
        Cmd 'fill 13 -60 -3 19 -60 3 minecraft:oak_fence' | Out-Null
        Cmd 'fill 14 -60 -2 18 -60 2 minecraft:air' | Out-Null
        Cmd 'setblock 13 -60 0 minecraft:air' | Out-Null
        Cmd 'summon minecraft:cow 16.5 -60 0.5 {Tags:["t1cow"],PersistenceRequired:1b}' | Out-Null
        Go 15.5 -60 0.5 -90 40
        Say "foundry inspire $n taming" | Out-Null
        $mark = Mark-Chat
        Say 'foundry animal mark tame' | Out-Null
        $done = Wait-Until { Told-Since $mark "$n made the most of the moment" } 2400 20
        $cow = (Ask 'foundry debug animal t1cow')
        Expect 'the first try tames the cow' ($done -and $cow -match '"owner"|tame') "$(Since $mark)"
        Go 0.5 -60 -4.5 0 20
    }
}
function Part-Insp2 {
    $crew = Muse 6 @('warden', 'smith')
    Say "foundry skill set $($crew.warden) warden 4" | Out-Null
    $n = $crew.warden
    Block-Of 'a prisoner to recruit' {
        Finish-Hut 'medievaloak.prison1' 34 -60 20 0 4 -60 4 | Out-Null
        Ctl wait 200 | Out-Null
        Ask "foundry hire $n warden" | Out-Null
        Ask 'foundry debug captive Grug' | Out-Null
        $script:before = (Person (Read-Camp) 'Grug').prisoner
        Say 'foundry prisoner Grug recruit' | Out-Null
        Say "foundry inspire $n recruitment" | Out-Null
        Ctl wait 40 | Out-Null
        Open-Window "foundry menu $n overview"; Ctl scroll-at 300 180 -3 | Out-Null; Ctl wait 10 | Out-Null; Evidence-Shot 'insp-3-warden-sheet'; Close-Windows
    }
    Block-Of 'trade' {
        Stock 'minecraft:gold_ingot' 64; Stock 'foundry_settlements:silver' 64; Stock 'foundry_settlements:silver' 64
        Say 'foundry caravan' | Out-Null
        if (-not (Wait-Until { try { $null -ne (Read-Camp).trade.caravan } catch { $false } } 400 40)) { throw 'no caravan' }
        $car = (Read-Camp).trade.caravan
        $p = Entity-Pos (Uuid-Text $car.uuid)
        Note "caravan $($car.name) at $($p -join ' ')"
        if ($p) { Go ($p[0] + 2) ([math]::Floor($p[1])) $p[2] 90 10 }
        Open-Window 'foundry trade'; Evidence-Shot 'insp-4-trade-plain'; Close-Windows
        Say "foundry inspire $($crew.smith) trade" | Out-Null
        Open-Window 'foundry trade'; Evidence-Shot 'insp-5-trade-inspired'
        $mark = Mark-Chat
        Ctl scroll-at 300 180 -5 | Out-Null; Ctl wait 10 | Out-Null
        Evidence-Shot 'insp-6-trade-goods'
        $silver = Held 'foundry_settlements:silver'
        Click 422 193; Click 422 193
        Evidence-Shot 'insp-6b-cart'
        Click 240 132
        Ctl wait 40 | Out-Null
        Evidence-Shot 'insp-6c-after-deal'
        Close-Windows
        $now = Held 'foundry_settlements:silver'
        Expect 'the deal uses the inspiration up' ((Told-Since $mark "$($crew.smith) made the most of the moment") -and -not (Inspired $crew.smith)) "silver $silver -> $now; $(Since $mark)"
        Open-Window 'foundry trade'; Evidence-Shot 'insp-6d-prices-back'; Close-Windows
    }
    # A warden talks to a prisoner every 3000 ticks at most.
    Block-Of 'recruitment' {
        $done = Wait-Until { -not (Person (Read-Camp) 'Grug').prisoner } 640 40
        $said = "$n made the most of the moment"
        Expect 'the prisoner joins at the first talk' ($done -and (Told $said)) "resistance was $($before.resistance), one talk takes far less"
        Note "Grug: $(Info 'Grug')"
    }
    Block-Of 'refusals, log and sheet' {
        $page = Say 'foundry guide inspirations'
        Expect 'the guide page reads as text' ($page -match 'Inspirations' -and $page -notmatch 'guide\.foundry') ''
        $said = Ask "foundry inspire $($crew.smith) dancing"
        Expect 'an unknown kind is refused with the list' ($said -match 'try creativity, trade') $said
        $said = Ask "foundry inspire $($crew.smith) taming"
        Expect 'one who keeps no animals can''t use taming' ($said -match "can't make use") $said
        $entries = @((Read-Camp).trade.events.log | Where-Object { $_.id -eq 'foundry_settlements:inspiration' })
        Expect 'every inspiration is in the event log' ($entries.Count -ge 2) "$($entries.Count) entries"
        Open-Window 'foundry menu roster'; Colony-Tab 12
        Evidence-Shot 'insp-7-events-tab'
        Ctl scroll-at 300 180 -8 | Out-Null; Ctl wait 10 | Out-Null
        Evidence-Shot 'insp-8-events-tab-below'
        Close-Windows
    }
}

# ---------------------------------------------------------------------------------------------------------- #877
# compose/schedule.rs in the window at 110 58: hour cells of 10 from x 128, rows of 13 from y 74, the legend at y 46.
function Hour-X([int] $h) { 110 + 128 + 10 * $h + 5 }
function Row-Y([int] $r) { 58 + 74 + 13 * $r + 6 }
# A plan of nothing but Anything is not saved.
function Plan($camp, [string] $name) { $plan = @((Person $camp $name).day_plan | Where-Object { $_ }); if ($plan.Count) { ($plan | ForEach-Object { "$_".Substring(0, 1) }) -join '' } else { 'A' * 24 } }
function Doing([string] $name) { if ((Info $name) -match 'Doing: ([^|]+)') { $Matches[1].Trim() } }
function Brush([int] $k) { Click (110 + 44 + 88 * $k + 40) (58 + 46 + 5) }
function Part-Sched {
    Setup
    Go 0.5 -60 -4.5 0 20
    Say 'foundry found Clock' | Out-Null
    Store-Here
    Stock 'minecraft:bread' 64
    foreach ($x in -4, -6, -8) {
        Cmd "setblock $x -60 1 foundry_settlements:single_bed[facing=north,part=foot]" | Out-Null
        Cmd "setblock $x -60 0 foundry_settlements:single_bed[facing=north,part=head]" | Out-Null
    }
    $names = @(Recruit 3)
    $a, $b, $c = $names

    Block-Of 'the Day plans tab, by mouse' {
        Open-Window 'foundry menu roster'
        Colony-Tab 9
        Evidence-Shot 'sched-1-tab'
        Brush 2
        Ctl drag-at (Hour-X 2) (Row-Y 0) (Hour-X 5) (Row-Y 0) (Hour-X 9) (Row-Y 0) | Out-Null
        Ctl wait 15 | Out-Null
        Evidence-Shot 'sched-2-painted'
        $camp = Read-Camp
        Expect 'a drag of the Sleep brush over 02 to 09 paints them' ((Plan $camp $a) -eq 'AASSSSSSSSAAAAAAAAAAAAAA') (Plan $camp $a)
        Expect 'and nobody else' ((Plan $camp $b) -eq ('A' * 24)) (Plan $camp $b)
        Click (Hour-X 4) (Row-Y 0) -right
        Expect 'a right click clears one hour' ((Plan (Read-Camp) $a) -eq 'AASSASSSSSAAAAAAAAAAAAAA') (Plan (Read-Camp) $a)
        Brush 1
        Ctl drag-at (Hour-X 20) (Row-Y 1) (Hour-X 12) (Row-Y 1) | Out-Null
        Ctl wait 15 | Out-Null
        Expect 'a stroke to the left works too' ((Plan (Read-Camp) $b) -eq 'AAAAAAAAAAAAWWWWWWWWWAAA') (Plan (Read-Camp) $b)
        Brush 1
        Click (Hour-X 0) (Row-Y 2)
        Click (Hour-X 0) (Row-Y 2)
        Click (Hour-X 1) (Row-Y 2) -right
        Expect 'without a brush clicks step through the kinds' ((Plan (Read-Camp) $c) -eq 'SLAAAAAAAAAAAAAAAAAAAAAA') (Plan (Read-Camp) $c)
        # The name, then the presets: three a row from x 44, y 180.
        Click (110 + 60) (Row-Y 0)
        Evidence-Shot 'sched-3-presets'
        $want = 'SSSSSSWWWWWWWWWWWWLLLLSS', 'WWWWWWWWSSSSSSSSSLLLLWWW', 'WWWWWWLLLLSSSSSSSSWWWWWW', 'SSWWWWWWWWLLSSSSWWWWLLSS', ('A' * 24)
        foreach ($k in 0..4) {
            Click (110 + 44 + 120 * ($k % 3) + 50) (58 + 180 + 17 * [math]::Floor($k / 3) + 8)
            $got = Plan (Read-Camp) $a
            Expect "preset $k" ($got -eq $want[$k]) $got
        }
        Click (110 + 44 + 50) (58 + 180 + 8)
        Click (110 + 44 + 240 + 50) (58 + 180 + 17 + 8)
        Click (110 + 60) (Row-Y 2)
        Evidence-Shot 'sched-4-copied'
        Expect 'Copy plan gives it to the third' ((Plan (Read-Camp) $c) -eq $want[0]) (Plan (Read-Camp) $c)
        Close-Windows
    }
    Block-Of 'shifts by the clock' {
        Say "foundry schedule $a day" | Out-Null
        Say "foundry schedule $b owl" | Out-Null
        Say "foundry schedule $c clear" | Out-Null
        foreach ($h in 0..23) { if ($h -in 11..13) { Cmd "foundry schedule $c hour $h recreation" | Out-Null } }
        foreach ($n in $names) { Say "foundry needs $n 100 60" | Out-Null; Cmd "foundry recreation $n 50" | Out-Null }
        Cmd 'time set 6000' | Out-Null
        Wait-Until { (Doing $b) -eq 'Sleeping' } 1200 20 | Out-Null
        Ctl wait 200 | Out-Null
        $noon = @(foreach ($n in $names) { Doing $n })
        $camp = Read-Camp
        $s = @(foreach ($n in $names) { "$n $(Doing $n), rest $([math]::Round([double] (Person $camp $n).rest)), recreation $([math]::Round([double] (Person $camp $n).recreation.level))" }) -join '; '
        Expect 'at noon the night owl sleeps and the standard day does not' ($noon[1] -eq 'Sleeping' -and $noon[0] -ne 'Sleeping') $s
        Expect 'a Recreation hour is played away' ([double] (Person $camp $c).recreation.level -gt 50) $s
        Look-At-Entity "@e[type=foundry_settlements:colonist,name=`"$b`",limit=1]" 3 2 | Out-Null
        Evidence-Shot 'sched-4b-owl-at-noon'
        Go 0.5 -60 -4.5 0 20
        foreach ($n in $names) { Say "foundry needs $n 100 60" | Out-Null }
        Cmd 'time set 18000' | Out-Null
        Wait-Until { (Doing $a) -eq 'Sleeping' } 1200 20 | Out-Null
        Ctl wait 100 | Out-Null
        $late = @(foreach ($n in $names) { Doing $n })
        Expect 'at midnight it is the other way round' ($late[0] -eq 'Sleeping' -and $late[1] -ne 'Sleeping') "$a $($late[0]); $b $($late[1])"
    }
    Block-Of 'a night slept away' {
        Say "foundry schedule $c guard" | Out-Null
        Cmd 'time set 12600' | Out-Null
        foreach ($n in $names) { Say "foundry needs $n 100 60" | Out-Null; Cmd "foundry recreation $n 50" | Out-Null }
        Cmd 'gamerule advance_time true' | Out-Null
        Cmd 'setblock 0 -60 -8 minecraft:red_bed[part=foot,facing=south]' | Out-Null
        Cmd 'setblock 0 -60 -7 minecraft:red_bed[part=head,facing=south]' | Out-Null
        $was = Read-Camp
        Go 1.5 -60 -9.5 0 40
        Ctl interact 0 -60 -8 | Out-Null
        $woke = Wait-Until { ([long] (Ctl status | ConvertFrom-Json).day_time) % 24000 -lt 1000 } 600 10
        Cmd 'gamerule advance_time false' | Out-Null
        $is = Read-Camp
        $rest = @{}
        foreach ($n in $names) { $rest[$n] = [double] (Person $is $n).rest; Note "$n rest $((Person $was $n).rest) to $($rest[$n]), recreation $((Person $was $n).recreation.level) to $((Person $is $n).recreation.level), food $((Person $was $n).hunger) to $((Person $is $n).hunger)" }
        Expect 'the night passed' $woke
        Expect 'the standard day woke rested' ($rest[$a] -gt 90) "$($rest[$a])"
        Expect 'the guard on night shift is more tired than before' ($rest[$c] -lt [double] (Person $was $c).rest) "$((Person $was $c).rest) to $($rest[$c])"
        Expect 'the standard day had its evening of play' ([double] (Person $is $a).recreation.level -gt [double] (Person $was $a).recreation.level) "$((Person $was $a).recreation.level) to $((Person $is $a).recreation.level)"
    }
    Block-Of 'a visitor is kept out, an ally only looks' {
        Say "foundry schedule $a day" | Out-Null
        Guest-Joins
        Cmd 'gamemode survival Guest' | Out-Null
        Cmd 'tp Guest 2.5 -60 -4.5 0 20' | Out-Null
        Say 'foundry rank Guest visitor' | Out-Null
        G wait 20 | Out-Null
        try { G command foundry menu schedule | Out-Null } catch { Note "visitor: $_" }
        G wait 30 | Out-Null
        $seen = "$((G screen | ConvertFrom-Json).screen)"
        Expect 'a visitor has no way into the window' ($seen -eq 'playing') $seen
        $told = GSay "foundry schedule $a owl"
        Expect 'nor the command' ($told -match 'no camp') $told
        Say 'foundry rank Guest friend' | Out-Null
        G command foundry menu schedule | Out-Null
        G wait 30 | Out-Null
        $seen = "$((G screen | ConvertFrom-Json).screen)"
        Expect 'an ally may open it' ($seen -ne 'playing') $seen
        G-Shot 'sched-5-ally'
        $before = Plan (Read-Camp) $a
        G click-at (110 + 44 + 88 * 2 + 40) (58 + 46 + 5) | Out-Null
        G drag-at (Hour-X 6) (Row-Y 0) (Hour-X 12) (Row-Y 0) | Out-Null
        G click-at (Hour-X 14) (Row-Y 0) | Out-Null
        G click-at (110 + 60) (Row-Y 0) | Out-Null
        G wait 10 | Out-Null
        G click-at (110 + 44 + 120 + 50) (58 + 180 + 8) | Out-Null
        G wait 10 | Out-Null
        G-Shot 'sched-6-ally-pressed'
        $after = Plan (Read-Camp) $a
        Expect 'an ally sees the grid, and strokes, clicks and presets change nothing' ($before -eq $after) "$before, $after"
        G close | Out-Null
        $told = GSay "foundry schedule $a owl"
        Expect 'nor does the command' ($told -match 'may not change day plans') $told
        Say 'foundry rank Guest member' | Out-Null
        Open-Window 'foundry menu schedule'
        G command foundry menu schedule | Out-Null
        G wait 30 | Out-Null
        G click-at (110 + 44 + 88 * 3 + 40) (58 + 46 + 5) | Out-Null
        G wait 10 | Out-Null
        G drag-at (Hour-X 6) (Row-Y 1) (Hour-X 9) (Row-Y 1) | Out-Null
        G wait 20 | Out-Null
        G-Shot 'sched-7-member-paints'
        Ctl wait 40 | Out-Null
        Evidence-Shot 'sched-8-host-sees'
        $got = Plan (Read-Camp) $b
        Expect 'a member''s stroke counts' ($got.Substring(6, 4) -eq 'LLLL') $got
        G close | Out-Null
        Close-Windows
    }
}

# ---------------------------------------------------------------------------------------------------------- #883
function Status { if ((Say 'foundry raids status') -match 'Storyteller (.+?), difficulty (.+?): (\d+) raid points, wealth (\d+), adaptation (\d+)%') { [pscustomobject] @{ teller = $Matches[1]; level = $Matches[2]; points = [int] $Matches[3]; wealth = [int] $Matches[4]; adaptation = [int] $Matches[5] } } else { throw 'no storyteller in the status' } }
function Town([string] $name) { (Read-Camps) | Where-Object { $_.name -eq $name } | Select-Object -First 1 }
function Gap($story) { [math]::Round(([long] $story.next.at - [long] $story.planned_from) / 24000, 2) }
function Part-Story {
    Setup 'normal'
    Try-Cmd 'effect give @s minecraft:resistance infinite 4 true'
    Go 200.5 -60 -4.5 0 20
    Say 'foundry found Brook' | Out-Null
    Recruit 3 | Out-Null
    Go 0.5 -60 -4.5 0 20
    Say 'foundry found Home' | Out-Null
    Store-Here
    $names = @(Recruit 5)
    $script:poor = $null
    Block-Of 'wealth and raid points' {
        Ctl wait 1300 | Out-Null
        $script:poor = Status
        $s = (Town 'Home').story
        Note "poor: $(Json $s)"
        Expect 'five colonists are worth 5000 and points come from it' ($poor.wealth -ge 5000 -and $s.wealth.colonists_and_animals -eq 5000 -and $poor.points -ge 60) "$(Json $poor)"
        foreach ($k in 1..20) { Stock 'minecraft:diamond' 64 }
        Ctl wait 1300 | Out-Null
        $rich = Status
        $s = (Town 'Home').story
        Note "rich: $(Json $s)"
        Expect 'a chest of diamonds raises wealth and raid points' ($rich.wealth -gt $poor.wealth + 10000 -and $rich.points -gt $poor.points) "$(Json $poor) to $(Json $rich)"
        $script:rich = $rich
    }
    Block-Of 'the Events tab' {
        Open-Window 'foundry menu roster'; Colony-Tab 12
        Evidence-Shot 'story-1-threats'
        Ctl scroll-at 300 180 -7 | Out-Null; Ctl wait 10 | Out-Null
        Evidence-Shot 'story-2-tellers'
        $gaps = [ordered]@{}
        foreach ($t in @(1, 'Quiet Steward', 7, 12.01), @(2, 'Fickle Fortune', 0.4, 9.01), @(0, 'Steady Chronicler', 2.5, 6.01)) {
            Press "Custom $($t[0])"
            $s = (Town 'Home').story
            $gap = Gap $s
            $gaps[$t[1]] = $gap
            $st = Status
            Expect "$($t[1]) takes over" ($st.teller -eq $t[1] -and $gap -ge $t[2] -and $gap -le $t[3]) "saved $($s.teller), next $($s.next.kind) after $gap days, strength $($s.next.strength)"
        }
        Note "gaps in days: $(Json $gaps)"
        Press 'Custom 3'
        $hard = Status
        Expect 'a step up in difficulty raises the points by half' ($hard.level -eq 'Hard' -and [math]::Abs($hard.points / $rich.points - 1.5) -lt 0.03) "$($rich.points) to $($hard.points)"
        Evidence-Shot 'story-3-hard'
        Close-Windows
    }
    Block-Of 'two settlements' {
        $home1 = Status
        Go 200.5 -60 -4.5 0 20
        Ctl wait 1300 | Out-Null
        $brook = Status
        Expect 'Brook keeps its own storyteller, difficulty, wealth and points' ($brook.level -eq 'Fair fight' -and $brook.wealth -lt $home1.wealth -and $brook.points -lt $home1.points) "Home $(Json $home1); Brook $(Json $brook)"
        Open-Window 'foundry menu roster'; Colony-Tab 12; Press 'Custom 1'; Close-Windows
        $all = Read-Camps
        $t = @($all | ForEach-Object { "$($_.name) $($_.story.teller)" }) -join ', '
        Expect 'a choice at Brook is not Home''s' ($t -match 'Brook steward' -and $t -match 'Home chronicler') $t
        Go 0.5 -60 -4.5 0 20
    }
    Block-Of 'a raid by points' {
        $was = Status
        $s0 = (Town 'Home').story
        Finish-Hut 'farm_hut' -14 -60 -14 0 4 -60 4 | Out-Null
        $came = 0
        foreach ($try in 1..6) { if ((Say 'foundry raid') -match 'with (\d+) raiders') { $came = [int] $Matches[1]; break }; Ctl wait 7 | Out-Null }
        $want = [math]::Floor($was.points * [double] $s0.next.strength / 60)
        Expect 'a raid has about one raider per 60 points' ($came -ge [math]::Max(1, $want * 0.8) -and $came -le $want * 1.8 + 2) "$came raiders for $($was.points) points at strength $($s0.next.strength)"
        Say 'foundry debug raid state' | Out-Null
        $s1 = (Town 'Home').story
        Note "after the raid came: $(Json $s1)"
        Expect 'the next threat is planned anew from the raid' ([long] $s1.last -gt 0 -and [long] $s1.planned_from -eq [long] $s1.last -and (Gap $s1) -ge 1.2) "next in $(Gap $s1) days"
        Cmd "gamemode spectator" | Out-Null
        Evidence-Shot 'story-4-raid'
        $before = Status
        Say "foundry body down $($names[0])" | Out-Null
        Ctl wait 40 | Out-Null
        $down = Status
        Expect 'a colonist going down lowers adaptation at once' ($down.adaptation -lt $before.adaptation) "$($before.adaptation)% to $($down.adaptation)%"
        Cmd "kill @e[type=foundry_settlements:colonist,name=`"$($names[1])`",distance=..100,sort=nearest,limit=1]" | Out-Null
        Ctl wait 60 | Out-Null
        $dead = Status
        Expect 'a death lowers it further, and the points with it' ($dead.adaptation -lt $down.adaptation -and $dead.points -lt $before.points) "$($down.adaptation)% to $($dead.adaptation)%, points $($before.points) to $($dead.points)"
        Say 'foundry raid end' | Out-Null
        Ctl wait 40 | Out-Null
        $s2 = (Town 'Home').story
        $quiet = [math]::Round(([long] $s2.quiet_until - (Game-Time)) / 24000, 2)
        Expect 'after losses the next threat waits' ($quiet -ge 1.3 -and [long] $s2.next.at -ge [long] $s2.quiet_until) "quiet for $quiet more days, next at $($s2.next.at)"
        $brook = Town 'Brook'
        Expect 'Brook felt none of it' ($brook.story.adaptation -ge 1 -and -not $brook.raids.active) "adaptation $($brook.story.adaptation)"
        Cmd 'gamemode creative' | Out-Null
        Open-Window 'foundry menu roster'; Colony-Tab 12; Evidence-Shot 'story-5-after'; Close-Windows
    }
}

try {
    switch ($part) {
        'passion' { Part-Passion }
        'packs' { Part-Packs }
        'fade' { Part-Fade }
        'insp' { Part-Insp }
        'insp2' { Part-Insp2 }
        'sched' { Part-Sched }
        'bills' { Part-Bills }
        'story' { Part-Story }
        default { throw 'Set TIER1_PART to passion, packs, fade, insp, insp2, sched, bills or story' }
    }
} catch {
    Note "FAIL: part $part stopped: $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))"
    $ok = $false
} finally { Guest-Leaves }
Note "TIER1 $part $(if ($ok) { 'PASS' } else { 'FAIL' }), $([int] (Seconds-Left)) s left"
