# The paper windows' tabs (#183) and the colonist's pack (#338), run by pc-driver.ps1 on a fresh flat world.
# Four runs, one per part, each within 10 minutes: $env:TABS_PART = 1 (every tab of the hut, colonist and town hall
# windows clicked, plus one tab per window added by a data pack; the default), 2 (pack: loadout rule, window, eating,
# restock, self-tending, one haul filling several slots), 3 (stripping a body, tainted gear on a player and a colonist),
# 4 (the body window's Take and Take all, by real clicks), 5 (looted armour and a sword picked up go to stock, another
# colonist puts the armour on, a bandaged wound reads Bandaged).
# Every screenshot must be looked at: which page a tab opened is read from the picture.

$part = if ($env:TABS_PART) { $env:TABS_PART } else { '1' }
$evidence = Join-Path $PSScriptRoot '../evidence/tabs-183'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$chest = '4 100 4'
Add-Type -AssemblyName System.Drawing

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Screen-Name { "$((Ctl screen | ConvertFrom-Json).screen)" }
function Close-Screen { Ctl close | Out-Null; Ctl wait 10 | Out-Null }
# A body window can open later than a fixed wait, and a click before it is lost.
function Open-Body($at) {
    Ctl interact $at[0] $at[1] $at[2] | Out-Null
    if (-not (Wait-Until { (Screen-Name) -eq 'container' } 400 5)) { throw 'The body window did not open' }
    Ctl wait 20 | Out-Null
}
function Pixel([string] $label, [int] $gx, [int] $gy) {
    $image = [System.Drawing.Bitmap]::new("$log.$label.png")
    try { $c = $image.GetPixel(2 * $gx, 2 * $gy); , @([int] $c.R, [int] $c.G, [int] $c.B) } finally { $image.Dispose() }
}
function Colour-Gap($a, $b) { [math]::Max([math]::Max([math]::Abs($a[0] - $b[0]), [math]::Abs($a[1] - $b[1])), [math]::Abs($a[2] - $b[2])) }
# The page below the header, sampled: two pages with the same words and rows give the same string.
function Page-Print([string] $label) {
    $image = [System.Drawing.Bitmap]::new("$log.$label.png")
    try {
        $sum = [System.Text.StringBuilder]::new()
        for ($y = 100; $y -lt 268; $y += 3) { for ($x = 156; $x -lt 500; $x += 3) { [void] $sum.Append([int] ($image.GetPixel(2 * $x, 2 * $y).GetBrightness() -lt 0.35)) } }
        $sum.ToString()
    } finally { $image.Dispose() }
}
# The open rail entry and the open chip carry a gold edge (compose/nav.rs).
function Gold([string] $label, [int] $gx, [int] $gy) { (Colour-Gap (Pixel $label $gx $gy) @(184, 134, 11)) -lt 30 }
# compose/nav.rs: the rail, one entry per group of tabs, in a 420x244 window centred on 640x360.
function Rail-Y([int] $i, [int] $n) {
    $step = [math]::Min(28, [math]::Floor(208 / [math]::Max($n - 1, 1)))
    [int] [math]::Floor(58 + 10 + $step * $i + [math]::Min($step, 26) / 2)
}
# The default font's advance widths of the characters tab names use.
function Text-Width([string] $text) {
    $width = 0
    foreach ($c in $text.ToCharArray()) {
        $width += if ('i!.,:;|'.IndexOf($c) -ge 0) { 2 } elseif ("l'".IndexOf($c) -ge 0) { 3 } elseif (' It[]()'.IndexOf($c) -ge 0) { 4 } elseif ('fk<>'.IndexOf($c) -ge 0) { 5 } else { 6 }
    }
    $width
}
# compose/nav.rs chips: the header's chips of one group, with chip $open open; the middle of chip $i.
function Chip-X([string[]] $names, [int] $i, [int] $open) {
    $n = $names.Count
    $widths = @($names | ForEach-Object { Text-Width $_ })
    $bare = ($widths | Measure-Object -Sum).Sum + $n * 10 + ($n - 1) * 2
    $look = if ($bare + $n * 15 -le 348) { 'both' } elseif ($bare -le 348) { 'name' } else { 'open' }
    $x = 156
    foreach ($j in 0..($n - 1)) {
        $label = $look -ne 'open' -or $j -eq $open
        $before = if ($look -ne 'name' -and $label) { 20 } else { 5 }
        $w = if ($label) { $before + $widths[$j] + 5 } else { 18 }
        if ($j -eq $i) { return [int] [math]::Floor($x + $w / 2) }
        $x += $w + 2
    }
}
# Opens the window, presses rail entry $g of $count and then, in a group of several tabs, its chip $i.
function Open-Tab([string] $open, [int] $g, [int] $count, [string[]] $names, [int] $i) {
    Say $open | Out-Null
    Ctl wait 15 | Out-Null
    Ctl click-at 119 (Rail-Y $g $count) | Out-Null
    Ctl wait 20 | Out-Null
    if ($i -gt 0) {
        Ctl click-at (Chip-X $names $i 0) 77 | Out-Null
        Ctl wait 20 | Out-Null
    }
    # The pointer goes off the window, or the rail's tooltip lies over the first chip.
    Ctl click-at 600 30 | Out-Null
    Ctl wait 10 | Out-Null
}
function Recruit([int] $count) {
    $names = @()
    foreach ($i in 1..$count) {
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
        $names += $Matches[1]
    }
    foreach ($n in $names) {
        Say "foundry schedule $n day" | Out-Null
        Say "foundry priority $n haul 0" | Out-Null
        Say "foundry priority $n doctor 0" | Out-Null
    }
    $names
}
function Pack-Line([string] $name) { (Cmd "foundry debug pack $name").chat -join ' ' }
function Packed([string] $name, [string] $item) {
    $line = Pack-Line $name
    if ($line -notmatch 'pack \[(.*)\]') { throw "No pack in: $line" }
    if ($Matches[1] -match "(^| )$([regex]::Escape($item))=(\d+)") { [int] $Matches[2] } else { 0 }
}
function Food([string] $name) {
    $roster = (Cmd 'foundry roster').chat -join ' | '
    if ($roster -notmatch "$name \([^)]*\): [^|]*\| food (\d+)") { throw "No food value for $name in: $roster" }
    [int] $Matches[1]
}
function Body-Lines([string] $name) { @((Cmd "foundry body list $name").chat) }
function Run-Group([string] $name, [scriptblock] $body) {
    try { & $body } catch { Note "group $name stopped: $_"; $checks["$name group ran to its end"] = $false }
    finally { try { Ctl key shift up | Out-Null; Ctl close | Out-Null } catch { Note "group $name cleanup: $_" } }
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty peaceful', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Flat-Site
Try-Cmd 'kill @e[type=minecraft:item]'
Go 0.5 100 0.5 0 0
Say 'foundry found TabTest' | Out-Null
Say 'foundry learn outpost' | Out-Null

if ($part -eq '1') {
    $name = @(Recruit 3)[0]
    $store = '8 100 12'
    Cmd "setblock $store minecraft:chest" | Out-Null
    $order = Finish-Hut 'farm_hut' 10 100 12 0 8 100 12
    $huts = Say 'foundry workplaces'
    if ($huts -notmatch '#(\d+) [^|]* hut') { throw "No hut: $huts" }
    $hut = $Matches[1]

    # One tab per window from a data pack, and one file the loader must refuse.
    $pack = Join-Path $instance "saves\$world\datapacks\tabs183"
    New-Item -ItemType Directory -Force "$pack\data\t183\foundry_ui\tabs" | Out-Null
    Set-Content -Encoding ascii "$pack\pack.mcmeta" '{"pack":{"description":"tab test","min_format":121,"max_format":121}}'
    function Tab-File([string] $file, [string] $window, [int] $order, [string] $title) {
        $json = '{"window":"' + $window + '","icon":"stats","title":{"literal":"' + $title + '"},"order":' + $order + ',"rows":[' +
            '{"source":"header","text":{"literal":"Added by a data pack"}},{"source":"stat","stat":"colonists"},' +
            '{"source":"stat","stat":"cap"},{"source":"rule","rule":"raids_enabled","label":{"literal":"Raids"}},{"source":"events"}]}'
        Set-Content -Encoding ascii "$pack\data\t183\foundry_ui\tabs\$file.json" $json
    }
    Tab-File 'town' 'colony' 850 'Pack town tab'
    Tab-File 'hut' 'hut' 450 'Pack hut tab'
    Tab-File 'person' 'colonist' 660 'Pack colonist tab'
    Set-Content -Encoding ascii "$pack\data\t183\foundry_ui\tabs\broken.json" '{"window":"colony","icon":"nothing","title":{"literal":"x"},"order":1,"rows":[]}'
    Try-Cmd 'reload'
    Ctl wait 100 | Out-Null
    $warned = @(Get-Content "$env:APPDATA\sunrise\logs\latest.log" | Where-Object { $_ -match 'foundry: data tab' })
    $warned | ForEach-Object { Note "log: $_" }
    $checks['183 the loader names the bad tab file and only it'] = $warned.Count -eq 1 -and $warned[0] -match 't183:broken'

    # Each window: its rail, top to bottom; each entry the chips of its group, as "file name" = "label shown".
    $windows = @(
        @{ id = 'hut'; open = "foundry menu hut_$hut"; rail = @(
            [ordered]@{ home = 'Hut' }, [ordered]@{ workers = 'Workers' }, [ordered]@{ build = 'Build and repair' }, [ordered]@{ settings = 'Settings' },
            [ordered]@{ requests = 'Orders and requests' }, [ordered]@{ 'pack-tab' = 'Pack hut tab' }) },
        @{ id = 'colonist'; open = "foundry menu $name"; rail = @(
            [ordered]@{ overview = 'Overview' }, [ordered]@{ body = 'Health'; issues = 'Issues'; operations = 'Operations' },
            [ordered]@{ mood = 'Mood'; social = 'Social' }, [ordered]@{ skills = 'Skills' }, [ordered]@{ gear = 'Gear and rooms'; inventory = 'Inventory' },
            [ordered]@{ 'pack-tab' = 'Pack colonist tab' }) },
        @{ id = 'town'; open = 'foundry menu roster'; rail = @(
            [ordered]@{ roster = 'Overview'; permissions = 'Permissions'; activity = 'Activity'; events = 'Events'; tutorial = 'Tutorial' },
            [ordered]@{ citizens = 'Citizens'; work = 'Work'; schedule = 'Day plans'; asks = 'Wishes'; prison = 'Prison' },
            [ordered]@{ orders = 'Orders and zones'; work_orders = 'Work orders'; requests = 'Requests'; rooms = 'Rooms'; areas = 'Areas' },
            [ordered]@{ stock = 'Stock'; trade = 'Trade'; bills = 'Production'; tonics = 'Tonics'; animals = 'Animals' },
            [ordered]@{ research = 'Research' }, [ordered]@{ factions = 'Factions'; caravans = 'Caravans'; quests = 'Quests' },
            [ordered]@{ 'pack-tab' = 'Pack town tab' }) }
    )
    $only = $env:TABS_WINDOW
    foreach ($window in $windows) {
        if ($only -and $window.id -ne $only) { continue }
        Run-Group "183 $($window.id)" {
            $rail = @($window.rail)
            $labels = @()
            $tabs = @()
            $closed = @()
            $unmarked = @()
            foreach ($g in 0..($rail.Count - 1)) {
                $files = @($rail[$g].Keys)
                $names = [string[]] @($rail[$g].Values)
                foreach ($i in 0..($files.Count - 1)) {
                    $tab = $files[$i]
                    $label = '{0}-{1}{2}-{3}' -f $window.id, $g, $i, $tab
                    Open-Tab $window.open $g $rail.Count $names $i
                    if ((Screen-Name) -ne 'container') { $closed += $tab; Note "$label screen: $(Screen-Name)" }
                    Evidence-Shot $label
                    $labels += $label
                    $tabs += $tab
                    # The research tree is a full-screen page without the rail.
                    if ($tab -ne 'research') {
                        if (-not (Gold $label 116 (Rail-Y $g $rail.Count))) { $unmarked += "$tab (rail)" }
                        if ($files.Count -gt 1 -and -not (Gold $label (Chip-X $names $i $i) 84)) { $unmarked += "$tab (chip)" }
                    }
                    Close-Screen
                }
            }
            $checks["183 $($window.id): a window stays open after each of the $($tabs.Count) tabs is pressed"] = $closed.Count -eq 0
            if ($unmarked) { Note "$($window.id) not marked open: $($unmarked -join ', ')" }
            $checks["183 $($window.id): every pressed tab is the one marked open"] = $unmarked.Count -eq 0
            $prints = @($labels | ForEach-Object { Page-Print $_ })
            $same = @()
            foreach ($i in 0..($prints.Count - 1)) { for ($j = $i + 1; $j -lt $prints.Count; $j++) { if ($prints[$i] -ceq $prints[$j]) { $same += "$($tabs[$i])=$($tabs[$j])" } } }
            if ($same) { Note "$($window.id) pages that look alike: $($same -join ', ')" }
            $checks["183 $($window.id): every tab shows its own page"] = $same.Count -eq 0
        }
    }
}

if ($part -eq '2') {
    # A recruit's past can rule a job out, so recruit until three can both haul and doctor.
    $names = @()
    foreach ($i in 1..12) {
        $name = @(Recruit 1)[0]
        try {
            Say "foundry priority $name haul 1" | Out-Null
            Say "foundry priority $name doctor 1" | Out-Null
            $names += $name
        } catch {
            Note "setup: $_"
            Cmd "tp @e[type=foundry_settlements:colonist,name=$name,limit=1] -20 100 -20" | Out-Null
        }
        Say "foundry priority $name haul 0" | Out-Null
        Say "foundry priority $name doctor 0" | Out-Null
        if ($names.Count -eq 3) { break }
    }
    if ($names.Count -ne 3) { throw 'No three recruits can haul and doctor' }
    $keeper, $doctor, $hand = $names
    Cmd "setblock $chest minecraft:chest" | Out-Null
    Cmd "item replace block $chest container.1 with foundry_settlements:herbal_medicine 16" | Out-Null
    Say "foundry zone stockpile $chest $chest" | Out-Null
    # Scrolls the open window and takes its picture.
    function Scroll-Shot([int] $steps, [string] $label) { Ctl scroll-at 320 200 $steps | Out-Null; Ctl wait 10 | Out-Null; Evidence-Shot $label }

    Run-Group '338 loadout' {
        Say "foundry menu $keeper gear" | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '10-gear-tab-default-loadout'
        Say 'foundry debug press Loadout 0' | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '11-gear-tab-four-meals'
        Scroll-Shot -6 '11-gear-tab-loadout-rows'
        Scroll-Shot -30 '11-gear-tab-bottom'
        Close-Screen
        # Bread only now: a pack is topped up once a third or less is left, so the rule has to come first.
        Cmd "item replace block $chest container.0 with minecraft:bread 64" | Out-Null
        $filled = Wait-Until { (Packed $keeper 'minecraft:bread') -eq 4 -and (Packed $doctor 'minecraft:bread') -eq 3 } 2400 40
        Note (Pack-Line $keeper)
        Note (Pack-Line $doctor)
        $checks['338 the loadout rule fills the pack: 4 meals where set, 3 by default'] = $filled
    }

    Run-Group '338 window' {
        Say "foundry menu $keeper gear" | Out-Null
        Ctl wait 15 | Out-Null
        Ctl click-at (Chip-X @('Gear and rooms', 'Inventory') 1 0) 77 | Out-Null
        Ctl wait 20 | Out-Null
        Note "window shows: $(Pack-Line $keeper)"
        Evidence-Shot '20-pack-window'
        Scroll-Shot -7 '21-pack-window-slots'
        $checks['338 the pack window opens over a pack that holds 4 bread (read 20-pack-window)'] = (Screen-Name) -eq 'container' -and (Packed $keeper 'minecraft:bread') -eq 4
        Close-Screen
    }

    Run-Group '338 eat and restock' {
        Cmd "item replace block $chest container.0 with minecraft:air" | Out-Null
        $meals = Packed $keeper 'minecraft:bread'
        Say "foundry needs $keeper 10 100" | Out-Null
        $ate = Wait-Until { (Packed $keeper 'minecraft:bread') -lt $meals -and (Food $keeper) -gt 15 } 1200 20
        Note "ate from pack: bread $meals -> $(Packed $keeper 'minecraft:bread'), food $(Food $keeper)"
        $checks['338 a hungry colonist eats from its pack'] = $meals -gt 0 -and $ate
        foreach ($try in 1..6) {
            if ((Packed $keeper 'minecraft:bread') -le 1) { break }
            Say "foundry needs $keeper 5 100" | Out-Null
            Ctl wait 200 | Out-Null
        }
        $low = Packed $keeper 'minecraft:bread'
        Say "foundry needs $keeper 100 100" | Out-Null
        Cmd "item replace block $chest container.0 with minecraft:bread 64" | Out-Null
        $again = Wait-Until { (Packed $keeper 'minecraft:bread') -eq 4 } 2400 40
        Note "restock: bread $low -> $(Packed $keeper 'minecraft:bread')"
        $checks['338 the pack refills from stock once it runs low'] = $low -le 1 -and $again
    }

    Run-Group '338 haul fills slots' {
        Go 14.5 100 -6 0 45
        foreach ($item in '"minecraft:cobblestone",count:64', '"minecraft:cobblestone",count:64', '"minecraft:oak_log",count:32', '"minecraft:iron_ingot",count:16', '"minecraft:stick",count:20') {
            Cmd "summon minecraft:item 14.5 100.5 -3.5 {Item:{id:$item}}" | Out-Null
        }
        # Far from the drops, or the player picks them up.
        Go -8 100 -8 0 0
        Say "foundry priority $hand haul 1" | Out-Null
        $best = 0
        $held = ''
        foreach ($poll in 1..200) {
            Ctl wait 10 | Out-Null
            $line = Pack-Line $hand
            $kinds = @('cobblestone', 'oak_log', 'iron_ingot', 'stick' | Where-Object { $line -match "minecraft:$_=" }).Count
            if ((Packed $hand 'minecraft:cobblestone') -gt 64) { $kinds++ }
            if ($kinds -gt $best) { $best = $kinds; $held = $line }
            if ($best -ge 4) {
                if ((Text "data get entity @e[type=foundry_settlements:colonist,name=$hand,limit=1] Pos") -match '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') {
                    Cmd "tp @s $($Matches[1]) $([double] $Matches[2] + 1) $([double] $Matches[3] + 3) 180 15" | Out-Null
                    Ctl wait 10 | Out-Null
                    Evidence-Shot '31-hauler-loaded'
                }
                break
            }
        }
        Note "most slots in one trip: $best ($held)"
        Go 8 103 -8 45 25
        Evidence-Shot '30-haul'
        $checks['338 one haul fills several pack slots'] = $best -ge 3
        $stored = Wait-Until { (Text "data get block $chest Items") -match 'iron_ingot' } 1200 40
        $checks['338 and the load is put into stock'] = $stored
        Say "foundry priority $hand haul 0" | Out-Null
    }

    # Medicine is picked up on the way to a job, so each of the two gets an errand while doctoring first.
    Run-Group '338 medicine in the pack' {
        foreach ($n in $doctor, $hand) {
            Say "foundry priority $n doctor 1" | Out-Null
            Say "foundry priority $n haul 1" | Out-Null
            Cmd 'summon minecraft:item 14.5 100.5 -3.5 {Item:{id:"minecraft:flint",count:4}}' | Out-Null
            Cmd 'summon minecraft:item 14.5 100.5 8.5 {Item:{id:"minecraft:feather",count:4}}' | Out-Null
            $got = Wait-Until { (Packed $n 'foundry_settlements:herbal_medicine') -gt 0 } 1200 20
            Note (Pack-Line $n)
            $checks["338 $n carries medicine after an errand"] = $got
            Say "foundry priority $n doctor 0" | Out-Null
            Say "foundry priority $n haul 0" | Out-Null
        }
    }

    Run-Group '338 self-tend' {
        Say "foundry skill set $doctor doctor 10" | Out-Null
        Say "foundry skill set $hand doctor 0" | Out-Null
        foreach ($case in @($doctor, 'skilled'), @($hand, 'unskilled')) {
            $n, $kind = $case
            $medicine = Packed $n 'foundry_settlements:herbal_medicine'
            Say "foundry body hit $n cut 10 left_arm" | Out-Null
            Say "foundry body hit $n blunt 8 right_leg" | Out-Null
            $before = Body-Lines $n
            Note "$kind before: $($before -join ' | ')"
            # A wound line reads "<part>: <wound> <hp>, <tend quality or untended>, <bleeding, tended or dry>, ...".
            $tended = Wait-Until {
                if ($kind -eq 'skilled') { @(Body-Lines $n | Where-Object { $_ -match 'hp, untended' }).Count -eq 0 }
                else { @(Body-Lines $n | Where-Object { $_ -match ', bleeding,' }).Count -eq 0 }
            } 900 20
            Ctl wait 300 | Out-Null
            $after = Body-Lines $n
            $left = @($after | Where-Object { $_ -match 'untended' })
            $used = $medicine - (Packed $n 'foundry_settlements:herbal_medicine')
            Note "$kind after: $($after -join ' | ') | medicine used $used of $medicine"
            if ($kind -eq 'skilled') {
                $checks['338 a skilled doctor tends all its own wounds with medicine from the pack'] = $medicine -gt 0 -and $tended -and $left.Count -eq 0 -and $used -gt 0
            } else {
                $bled = @($before | Where-Object { $_ -match ', bleeding,' }).Count
                $checks['338 an unskilled colonist only bandages the bleeding and uses no medicine'] = $medicine -gt 0 -and $bled -gt 0 -and $tended -and $used -eq 0 -and @($after | Where-Object { $_ -match 'Blunt [\d.]+ hp, untended, dry' }).Count -eq 1
            }
            Say "foundry menu $n body" | Out-Null
            Ctl wait 20 | Out-Null
            Evidence-Shot "40-self-tend-$kind"
            Scroll-Shot -3 "41-self-tend-$kind-wounds"
            Close-Screen
            Say "foundry body heal $n" | Out-Null
        }
    }

    # The packs are saved with the world.
    Run-Group '338 pack saved' {
        foreach ($n in $names) { Say "foundry priority $n haul 0" | Out-Null }
        function Packs { @($names | ForEach-Object { if ((Pack-Line $_) -notmatch 'pack \[(.*)\]') { throw "No pack of $_" }; "$_ $($Matches[1])" }) -join '; ' }
        $before = Packs
        Ctl pause | Out-Null
        Ctl click-button 'Save and Quit' | Out-Null
        Ctl wait-for screen title --timeout 120 | Out-Null
        Ctl open $world | Out-Null
        Ctl wait-for screen playing --timeout 120 | Out-Null
        Ctl wait-ready | Out-Null
        Ctl wait 100 | Out-Null
        $after = Packs
        Note "packs before: $before"
        Note "packs after: $after"
        $checks['338 the packs are the same after save and quit'] = $before -ceq $after -and $before -match 'minecraft:bread='
        Say "foundry menu $keeper gear" | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '50-pack-after-reload'
        Close-Screen
    }
}

if ($part -eq '3') {
    $victim = @(Recruit 1)[0]
    # A recruit's past can rule hauling out, so recruit until one can haul.
    $hauler = $null
    foreach ($i in 1..8) {
        $name = @(Recruit 1)[0]
        try { Say "foundry priority $name haul 1" | Out-Null; $hauler = $name } catch { Note "setup: $_" }
        Say "foundry priority $name haul 0" | Out-Null
        if ($hauler) { break }
        Cmd "tp @e[type=foundry_settlements:colonist,name=$name,limit=1] -20 100 -20" | Out-Null
    }
    if (-not $hauler) { throw 'No recruit can haul' }
    Cmd "setblock $chest minecraft:chest" | Out-Null
    Say "foundry zone stockpile $chest $chest" | Out-Null
    Say 'foundry corpse stripping off' | Out-Null
    function Selector([string] $name) { "@e[type=foundry_settlements:colonist,name=$name,limit=1]" }
    function Armor { if ((Text 'attribute @s minecraft:armor get') -notmatch '(-?[\d.]+)\s*$') { throw 'No armour value' }; [double] $Matches[1] }
    function Slot-Of([string] $item) {
        $data = Text "data get block $chest Items"
        foreach ($start in [regex]::Matches($data, 'Slot: (\d+)b')) {
            # Each entry runs from its own opening brace to the brace that closes it.
            $depth = 0
            for ($from = $start.Index - 1; $from -ge 0; $from--) {
                if ($data[$from] -eq '}') { $depth++ } elseif ($data[$from] -eq '{') { if (-not $depth) { break }; $depth-- }
            }
            $depth = 0
            for ($end = $from; $end -lt $data.Length; $end++) {
                if ($data[$end] -eq '{') { $depth++ } elseif ($data[$end] -eq '}') { if (-not --$depth) { break } }
            }
            $entry = $data.Substring($from, $end - $from + 1)
            if ($entry -match "id: `"$item`"") { Note "stock: $entry"; return [int] $start.Groups[1].Value }
        }
        -1
    }

    # A colonist keeps armour and swords it picks up and stores other tools, so stripped gear can be in four places.
    function Worn([string] $name) { try { Text "data get entity $(Selector $name) equipment" } catch { '' } }
    function Gear-Taken {
        "$(Worn $hauler) $(Pack-Line $hauler) $(Text "data get block $chest Items") $((Ctl entities 32 minecraft:item) -join ' ')" -match 'iron_chestplate|iron_pickaxe'
    }

    Run-Group '338 strip' {
        Cmd "item replace entity $(Selector $victim) weapon.mainhand with minecraft:iron_pickaxe" | Out-Null
        Cmd "item replace entity $(Selector $victim) armor.chest with minecraft:iron_chestplate" | Out-Null
        Cmd "tp $(Selector $victim) 9 100 9" | Out-Null
        Ctl wait 20 | Out-Null
        Cmd "kill $(Selector $victim)" | Out-Null
        Ctl wait 100 | Out-Null
        $listed = Say 'foundry corpses'
        $checks['338 the dead colonist leaves a dressed body'] = $listed -match $victim
        Go 9.5 102 5.5 0 35
        Evidence-Shot '50-body-dressed'
        Say "foundry priority $hauler haul 1" | Out-Null
        Ctl wait 200 | Out-Null
        $checks['338 with stripping off nothing is taken'] = -not (Gear-Taken)
        Say 'foundry corpse stripping on' | Out-Null
        Ctl wait 400 | Out-Null
        $checks['338 a colonist body is left dressed while marked Don''t strip'] = -not (Gear-Taken)
        # A colonist's own body starts marked to keep its clothes; the player switches "Keep this one dressed" off in its window.
        if ((Say 'foundry corpses') -notmatch "$victim \([^)]*\) at (-?\d+) (-?\d+) (-?\d+)") { throw "No body for $victim" }
        $body = @([int] $Matches[1], [int] $Matches[2], [int] $Matches[3])
        try { Cmd 'clear @s' | Out-Null } catch { }
        # The hauler waits elsewhere, or the use lands on it instead of the body.
        Say "foundry priority $hauler haul 0" | Out-Null
        Cmd "tp $(Selector $hauler) -10 100 -10" | Out-Null
        Go ($body[0] + 0.5) $body[1] ($body[2] - 1.5) 0 45
        Open-Body $body
        Evidence-Shot '51-body-window-marked'
        Ctl click-at 475 155 | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '52-body-window-unticked'
        Ctl scroll-at 320 200 -5 | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot '53-body-window-armour'
        Close-Screen
        # The player steps away, or it picks up what comes off the body.
        Go 0.5 101 -6 0 20
        Say "foundry priority $hauler haul 1" | Out-Null
        # Where the gear goes, second by second.
        $last = ''
        foreach ($i in 1..30) {
            $now = "ground $((Ctl entities 32 minecraft:item) -join ' ') | chest $(Text "data get block $chest Items") | $(Pack-Line $hauler)"
            if ($now -cne $last) { Note "t+$($i * 20): $now"; $last = $now }
            Ctl wait 20 | Out-Null
        }
        Say 'foundry stock' | Out-Null
        Say 'foundry jobs' | Out-Null
        try { Note "player: $(Text 'data get entity @s Inventory')" } catch { Note "player: $_" }
        Wait-Until { (Slot-Of 'minecraft:iron_pickaxe') -ge 0 -and (Worn $hauler) -match 'iron_chestplate' } 2400 40 | Out-Null
        $mark = '"foundry_settlements:tainted": \{[^}]*from: "' + $victim + '"'
        $checks['338 a colonist strips the body and stores the tool, marked tainted'] = (Slot-Of 'minecraft:iron_pickaxe') -ge 0 -and (Text "data get block $chest Items") -match $mark
        $worn = Worn $hauler
        $checks['338 and wears the stripped armour, marked tainted'] = $worn -match 'iron_chestplate' -and $worn -match $mark
        # Where the gear is now, whatever the answer above.
        Note "chest: $(Text "data get block $chest Items")"
        Note "ground: $((Ctl entities 32 minecraft:item) -join ' ')"
        Note "hauler: $(Pack-Line $hauler)"
        try { Note "hauler wears: $(Text "data get entity $(Selector $hauler) equipment")" } catch { Note "hauler wears: nothing ($_)" }
        Say 'foundry jobs' | Out-Null
        Say 'foundry roster' | Out-Null
        Say 'foundry corpses' | Out-Null
        Say "foundry priority $hauler haul 0" | Out-Null
        Cmd "tp $(Selector $hauler) -10 100 -10" | Out-Null
        Go ($body[0] + 0.5) $body[1] ($body[2] - 1.5) 0 45
        Open-Body $body
        Evidence-Shot '54-body-window-after'
        Close-Screen
        Say "foundry priority $hauler haul 0" | Out-Null
    }

    Run-Group '338 taint' {
        if ((Worn $hauler) -notmatch 'iron_chestplate') { throw 'The hauler wears no stripped chestplate' }
        Cmd 'gamemode survival' | Out-Null
        try {
            try { Cmd 'clear @s' | Out-Null } catch { }
            Cmd 'item replace entity @s armor.chest with minecraft:iron_chestplate' | Out-Null
            Ctl wait 20 | Out-Null
            $clean = Armor
            # The stripped piece moves from the colonist to the player and back.
            Cmd "item replace entity @s armor.chest from entity $(Selector $hauler) armor.chest" | Out-Null
            Cmd "item replace entity $(Selector $hauler) armor.chest with minecraft:air" | Out-Null
            Ctl wait 20 | Out-Null
            $tainted = Armor
            $worn = Text 'data get entity @s equipment'
            Note "player armour: clean $clean, tainted $tainted; $worn"
            $checks['338 tainted armour protects a player a quarter less'] = $clean -eq 6 -and [math]::Abs($tainted - 4.5) -lt 0.01
            $checks['338 the tainted stack records whose body it came from'] = $worn -match 'taint' -and $worn -match $victim
            Ctl open-inventory | Out-Null
            Ctl wait 20 | Out-Null
            # The pointer stays where it last clicked: pick the chestplate up and put it back, and its tooltip shows.
            Ctl click-at 248 131 | Out-Null
            Ctl wait 20 | Out-Null
            Ctl click-at 248 131 | Out-Null
            Ctl wait 20 | Out-Null
            Evidence-Shot '61-tainted-tooltip'
            Close-Screen
            Ctl wait 300 | Out-Null
            Say "foundry menu $hauler mood" | Out-Null
            Ctl wait 20 | Out-Null
            Evidence-Shot '60-mood-without-the-armour'
            Close-Screen
            Cmd "item replace entity $(Selector $hauler) armor.chest from entity @s armor.chest" | Out-Null
            Cmd 'clear @s' | Out-Null
        } finally { Cmd 'gamemode creative' | Out-Null }
        Ctl wait 300 | Out-Null
        $on = Text "data get entity $(Selector $hauler) equipment"
        Note "colonist wears: $on"
        $checks['338 a colonist wears the tainted piece (mood: compare 60 and 62)'] = $on -match 'iron_chestplate' -and $on -match 'taint'
        Say "foundry menu $hauler mood" | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '62-mood-wearing-dead-mans-armour'
        Close-Screen
        Go 8 101 6 0 20
        Cmd "tp $(Selector $hauler) 8 100 9" | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '63-colonist-in-tainted-armour'
    }
}

if ($part -eq '4') {
    Run-Group '338 loot' {
        $dead = @(Recruit 1)[0]
        $who = "@e[type=foundry_settlements:colonist,name=$dead,limit=1]"
        foreach ($gear in 'weapon.mainhand with minecraft:iron_sword', 'weapon.offhand with minecraft:shield', 'armor.chest with minecraft:iron_chestplate') {
            Cmd "item replace entity $who $gear" | Out-Null
        }
        Cmd "tp $who 9 100 9" | Out-Null
        Ctl wait 20 | Out-Null
        Cmd "kill $who" | Out-Null
        Ctl wait 100 | Out-Null
        if ((Say 'foundry corpses') -notmatch "$dead \([^)]*\) at (-?\d+) (-?\d+) (-?\d+)") { throw "No body for $dead" }
        $body = @([int] $Matches[1], [int] $Matches[2], [int] $Matches[3])
        try { Cmd 'clear @s' | Out-Null } catch { }
        function Held { $data = try { Text 'data get entity @s Inventory' } catch { '' }; @([regex]::Matches($data, 'id: "minecraft:(iron_sword|shield|iron_chestplate)"')).Count }
        Go ($body[0] + 0.5) $body[1] ($body[2] - 1.5) 0 45
        Open-Body $body
        Evidence-Shot '70-loot-window'
        $checks['338 the player holds nothing before looting'] = (Held) -eq 0
        # The first row's Take, then Take all above the rows (graveyard.rs).
        Ctl click-at 469 208 | Out-Null
        Ctl wait 40 | Out-Null
        Evidence-Shot '71-after-take-one'
        $checks['338 Take moves one stack to the player'] = (Held) -eq 1
        Ctl click-at 461 173 | Out-Null
        Ctl wait 40 | Out-Null
        Evidence-Shot '72-after-take-all'
        $checks['338 Take all moves the rest'] = (Held) -eq 3
        Close-Screen
    }
}

if ($part -eq '5') {
    Cmd "setblock $chest minecraft:chest" | Out-Null
    Say "foundry zone stockpile $chest $chest" | Out-Null
    function Selector([string] $name) { "@e[type=foundry_settlements:colonist,name=$name,limit=1]" }
    function Worn([string] $name) { try { Text "data get entity $(Selector $name) equipment" } catch { '' } }
    function Stored([string] $item) { (Text "data get block $chest Items") -match "id: `"$item`"" }
    function No-Guard([string] $name) { try { Say "foundry priority $name guard 0" | Out-Null } catch { Note "setup: $_" } }
    $looter = $null
    foreach ($i in 1..8) {
        $name = @(Recruit 1)[0]
        try { Say "foundry priority $name haul 1" | Out-Null; $looter = $name } catch { Note "setup: $_" }
        Say "foundry priority $name haul 0" | Out-Null
        if ($looter) { break }
        Cmd "tp $(Selector $name) -20 100 -20" | Out-Null
    }
    if (-not $looter) { throw 'No recruit can haul' }

    Run-Group '338 loot to stock' {
        No-Guard $looter
        Cmd "item replace entity $(Selector $looter) armor.chest with minecraft:diamond_chestplate" | Out-Null
        Cmd "tp $(Selector $looter) 9 100 9" | Out-Null
        foreach ($item in 'iron_chestplate', 'iron_sword') { Cmd "summon minecraft:item 9.5 100.5 12.5 {Item:{id:`"minecraft:$item`",count:1}}" | Out-Null }
        Say "foundry priority $looter haul 1" | Out-Null
        $seen = Wait-Until { (Stored 'minecraft:iron_chestplate') -and (Stored 'minecraft:iron_sword') } 2400 40
        Note "chest: $(Text "data get block $chest Items")"
        Note "looter: $(Pack-Line $looter); wears $(Worn $looter)"
        $checks['338 looted armour and a sword picked up reach stock'] = $seen -and (Packed $looter 'minecraft:iron_sword') -eq 0 -and (Packed $looter 'minecraft:iron_chestplate') -eq 0 -and (Worn $looter) -match 'diamond_chestplate' -and (Worn $looter) -notmatch 'iron_'
        Say "foundry priority $looter haul 0" | Out-Null
        Cmd "tp $(Selector $looter) -15 100 -15" | Out-Null
        Go 4.5 101 2.5 0 40
        Ctl interact 4 100 4 | Out-Null
        if (-not (Wait-Until { (Screen-Name) -eq 'container' } 400 5)) { throw 'The chest did not open' }
        Ctl wait 20 | Out-Null
        Evidence-Shot '70-loot-in-stock'
        Close-Screen

        Go 0.5 101 -6 0 20
        $script:wearer = @(Recruit 1)[0]
        No-Guard $wearer
        $on = Wait-Until { (Worn $wearer) -match 'iron_chestplate' } 2400 40
        $checks['338 another colonist takes the stored armour and puts it on'] = $on
        # Nothing goes back and forth afterwards.
        Ctl wait 900 | Out-Null
        Note "chest: $(Text "data get block $chest Items")"
        Note "wearer: $(Pack-Line $wearer); wears $(Worn $wearer)"
        $checks['338 the armour stays on and the sword stays in stock'] = (Worn $wearer) -match 'iron_chestplate' -and -not (Stored 'minecraft:iron_chestplate') -and (Stored 'minecraft:iron_sword') -and (Packed $wearer 'minecraft:iron_sword') -eq 0 -and (Packed $looter 'minecraft:iron_sword') -eq 0
        Go 8.5 101 6 0 20
        Cmd "tp $(Selector $wearer) 8.5 100 9 180 0" | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot '71-armour-on-another-colonist'
    }

    Run-Group '233 bandaged' {
        Say "foundry skill set $wearer doctor 0" | Out-Null
        Say "foundry body hit $wearer cut 10 left_arm" | Out-Null
        $bound = Wait-Until { @(Body-Lines $wearer | Where-Object { $_ -match 'untended, bandaged' }).Count -gt 0 } 900 20
        Note "bandaged: $((Body-Lines $wearer) -join ' | ')"
        $checks['233 an unskilled colonist bandages its cut'] = $bound
        Say "foundry menu $wearer body" | Out-Null
        Ctl wait 20 | Out-Null
        Ctl scroll-at 320 200 -3 | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot '72-health-bandaged'
        Close-Screen
    }
}

foreach ($k in $checks.Keys) { Note ("TABS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
