# The paper windows' tabs (#183) and the colonist's pack (#338), run by pc-driver.ps1 on a fresh flat world.
# Three runs, one per part, each within 10 minutes: $env:TABS_PART = 1 (every tab of the hut, colonist and town hall
# windows clicked, plus one tab per window added by a data pack; the default), 2 (pack: loadout rule, window, eating,
# restock, self-tending, one haul filling several slots), 3 (stripping a body, tainted gear on a player and a colonist).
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
function Pixel([string] $label, [int] $gx, [int] $gy) {
    $image = [System.Drawing.Bitmap]::new("$log.$label.png")
    try { $c = $image.GetPixel(2 * $gx, 2 * $gy); , @([int] $c.R, [int] $c.G, [int] $c.B) } finally { $image.Dispose() }
}
function Colour-Gap($a, $b) { [math]::Max([math]::Max([math]::Abs($a[0] - $b[0]), [math]::Abs($a[1] - $b[1])), [math]::Abs($a[2] - $b[2])) }
# The paper's own area of the 640x360 GUI, sampled: two pages with the same words and rows give the same string.
function Page-Print([string] $label) {
    $image = [System.Drawing.Bitmap]::new("$log.$label.png")
    try {
        $sum = [System.Text.StringBuilder]::new()
        for ($y = 70; $y -lt 270; $y += 3) { for ($x = 156; $x -lt 500; $x += 3) { [void] $sum.Append([int] ($image.GetPixel(2 * $x, 2 * $y).GetBrightness() -lt 0.35)) } }
        $sum.ToString()
    } finally { $image.Dispose() }
}
# compose/paper.rs: a 420x244 window centred on 640x360, tabs from y 10, at most 28 apart and 26 high.
function Tab-Y([int] $i, [int] $n) {
    $step = [math]::Min(28, [math]::Floor(208 / ($n - 1)))
    [int] [math]::Floor(58 + 10 + $step * $i + [math]::Min($step, 26) / 2)
}
# Clicks tab $i of the $n a window shows. The window is reopened first, because some tabs open a page without a strip.
function Click-Tab([string] $open, [int] $i, [int] $n) {
    Say $open | Out-Null
    Ctl wait 15 | Out-Null
    Ctl click-at 119 (Tab-Y $i $n) | Out-Null
    Ctl wait 20 | Out-Null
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

    $windows = @(
        @{ id = 'hut'; open = "foundry menu hut_$hut"; tabs = 'home', 'workers', 'build', 'settings', 'pack-tab', 'requests' },
        @{ id = 'colonist'; open = "foundry menu $name"; tabs = 'overview', 'body', 'issues', 'operations', 'mood', 'skills', 'gear', 'inventory', 'pack-tab', 'social' },
        @{ id = 'town'; open = 'foundry menu roster'; tabs = 'roster', 'citizens', 'orders', 'stock', 'requests', 'research', 'rooms', 'permissions', 'work', 'pack-tab', 'activity', 'animals', 'events', 'tutorial' }
    )
    foreach ($window in $windows) {
        Run-Group "183 $($window.id)" {
            $tabs = @($window.tabs)
            $n = $tabs.Count
            $labels = @()
            $opened = @()
            foreach ($i in 0..($n - 1)) {
                $label = '{0}-{1:00}-{2}' -f $window.id, $i, $tabs[$i]
                Click-Tab $window.open $i $n
                if ((Screen-Name) -eq 'container') { $opened += $i } else { Note "$label screen: $(Screen-Name)" }
                Evidence-Shot $label
                $labels += $label
                Close-Screen
            }
            $checks["183 $($window.id): a window stays open after each of the $n tab clicks"] = $opened.Count -eq $n
            # The open tab is drawn pushed in, so 3 GUI pixels from the window's left edge it is missing.
            $pushed = @()
            foreach ($i in 0..($n - 1)) {
                $y = Tab-Y $i $n
                $other = if ($i -eq 0) { 1 } else { 0 }
                $gap = Colour-Gap (Pixel $labels[$i] 113 $y) (Pixel $labels[$other] 113 $y)
                Note "$($labels[$i]): edge colour differs by $gap"
                if ($gap -gt 24) { $pushed += $i }
            }
            $checks["183 $($window.id): every clicked tab becomes the pushed-in one"] = $pushed.Count -eq $n
            $prints = @($labels | ForEach-Object { Page-Print $_ })
            $same = @()
            foreach ($i in 0..($n - 1)) { for ($j = $i + 1; $j -lt $n; $j++) { if ($prints[$i] -ceq $prints[$j]) { $same += "$($tabs[$i])=$($tabs[$j])" } } }
            if ($same) { Note "$($window.id) pages that look alike: $($same -join ', ')" }
            $checks["183 $($window.id): every tab shows its own page"] = $same.Count -eq 0
        }
    }
}

if ($part -eq '2') {
    $names = @(Recruit 3)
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
        Click-Tab "foundry menu $keeper" 7 9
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
            Scroll-Shot -9 "41-self-tend-$kind-wounds"
            Close-Screen
            Say "foundry body heal $n" | Out-Null
        }
    }
}

if ($part -eq '3') {
    $names = @(Recruit 2)
    $hauler, $victim = $names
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

    Run-Group '338 strip' {
        Cmd "item replace entity $(Selector $victim) weapon.mainhand with minecraft:iron_sword" | Out-Null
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
        $checks['338 with stripping off nothing is taken'] = (Slot-Of 'minecraft:iron_chestplate') -lt 0
        Say 'foundry corpse stripping on' | Out-Null
        Ctl wait 400 | Out-Null
        $checks['338 a colonist body is left dressed while marked Don''t strip'] = (Slot-Of 'minecraft:iron_chestplate') -lt 0
        # A colonist's own body starts marked "Don't strip"; the player unticks it in the body's window.
        if ((Say 'foundry corpses') -notmatch "$victim \([^)]*\) at (-?\d+) (-?\d+) (-?\d+)") { throw "No body for $victim" }
        $body = @([int] $Matches[1], [int] $Matches[2], [int] $Matches[3])
        try { Cmd 'clear @s' | Out-Null } catch { }
        Go ($body[0] + 0.5) $body[1] ($body[2] - 1.5) 0 45
        Ctl interact $body[0] $body[1] $body[2] | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '51-body-window-marked'
        Ctl click-at 240 153 | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '52-body-window-unticked'
        Ctl scroll-at 320 200 -5 | Out-Null
        Ctl wait 10 | Out-Null
        Evidence-Shot '53-body-window-armour'
        Close-Screen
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
        $done = Wait-Until { (Slot-Of 'minecraft:iron_chestplate') -ge 0 -and (Slot-Of 'minecraft:iron_sword') -ge 0 } 2400 40
        $checks['338 a colonist strips the body and stores the gear'] = $done
        # Where the gear is now, whatever the answer above.
        Note "chest: $(Text "data get block $chest Items")"
        Note "ground: $((Ctl entities 32 minecraft:item) -join ' ')"
        Note "hauler: $(Pack-Line $hauler)"
        try { Note "hauler wears: $(Text "data get entity $(Selector $hauler) equipment")" } catch { Note "hauler wears: nothing ($_)" }
        Say 'foundry jobs' | Out-Null
        Say 'foundry roster' | Out-Null
        Say 'foundry corpses' | Out-Null
        Ctl interact $body[0] $body[1] $body[2] | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '54-body-window-after'
        Close-Screen
        Say "foundry priority $hauler haul 0" | Out-Null
    }

    Run-Group '338 taint' {
        $slot = Slot-Of 'minecraft:iron_chestplate'
        if ($slot -lt 0) { throw 'No stripped chestplate in stock' }
        Say "foundry menu $hauler mood" | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot '60-mood-before'
        Close-Screen
        Cmd 'gamemode survival' | Out-Null
        try {
            try { Cmd 'clear @s' | Out-Null } catch { }
            Cmd 'item replace entity @s armor.chest with minecraft:iron_chestplate' | Out-Null
            Ctl wait 20 | Out-Null
            $clean = Armor
            Cmd "item replace entity @s armor.chest from block $chest container.$slot" | Out-Null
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

foreach ($k in $checks.Keys) { Note ("TABS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
