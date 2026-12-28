# Weapon, animal and boss art in the game (#360, #388, #496, #237): ../recipes/art-360-388-496.md. Flat world.

$evidence = Join-Path $PSScriptRoot '../evidence/art-360-388-496'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$ns = 'foundry_settlements'
$weapons = 'knife', 'gladius', 'longsword', 'ikwa', 'spear', 'axe', 'breach_axe', 'club', 'mace', 'warhammer'
$bows = 'short_bow', 'recurve_bow', 'greatbow'
$materials = 'steel', 'plasteel', 'uranium', 'jade', 'gold'

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
// The pixels of the missing texture: magenta, also when a face is shaded. A model that does not exist draws nothing
// on this engine, so a chest slot (GUI scale 2, 1280x720) is also counted for what it draws over the slot's grey.
public static class FsMagenta {
    public static int Drawn(string path, int slot) {
        using (var image = new Bitmap(path)) {
            int x = 480 + 36 * (slot % 9), y = 230 + 36 * (slot / 9), n = 0;
            for (int i = x + 2; i < x + 30; i++)
                for (int j = y; j < y + 28; j++) {
                    var c = image.GetPixel(i, j);
                    if (Math.Max(Math.Abs(c.R - 139), Math.Max(Math.Abs(c.G - 139), Math.Abs(c.B - 139))) > 6) n++;
                }
            return n;
        }
    }
    public static int Count(string path) {
        using (var image = new Bitmap(path)) {
            var data = image.LockBits(new Rectangle(0, 0, image.Width, image.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            var bytes = new byte[data.Stride * data.Height];
            Marshal.Copy(data.Scan0, bytes, 0, bytes.Length);
            image.UnlockBits(data);
            int n = 0;
            for (int i = 0; i + 3 < bytes.Length; i += 4) {
                int b = bytes[i], g = bytes[i + 1], r = bytes[i + 2];
                if (r > 100 && b > 100 && g < 20 && Math.Abs(r - b) < 12) n++;
            }
            return n;
        }
    }
}
'@

# A Foundry bow is a vanilla bow with its own model and profile.
function Bow-Item([string] $name) { "minecraft:bow[minecraft:item_model=`"${ns}:$name`",minecraft:custom_data={${ns}:{weapon_profile:`"${ns}:$name`"}}]" }
function Expect([string[]] $names) { foreach ($n in $names) { $checks[$n] = $false } }
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Holds([string] $what, [string] $id) {
    try { ((Cmd "data get $what").chat -join ' ').Contains("`"$id`"") } catch { Note "${what}: $_"; $false }
}
function Magenta([string] $label) { $n = [FsMagenta]::Count("$log.$label.png"); Note "$label has $n missing-texture pixels"; $n }
# The slots of an open chest's picture that draw something.
function Drawn-Slots([string] $label) { $found = @(0..26 | Where-Object { [FsMagenta]::Drawn("$log.$label.png", $_) -gt 0 }); Note "$label draws slots $($found -join ',')"; $found -join ',' }
function Open-Chest([int] $x, [string] $label) {
    Go $x 100 -2 180 40
    Ctl interact $x 100 -4 | Out-Null
    Ctl wait 10 | Out-Null
    Evidence-Shot $label
    Ctl close | Out-Null
}
function Placed([string] $pos, [string] $state) {
    try { Cmd "setblock $pos $state" | Out-Null; Cmd "execute if block $pos $state" | Out-Null; $true } catch { Note "$state at ${pos}: $_"; $false }
}
function Look-At([double] $x, [double] $y, [double] $z, [double] $yaw, [double] $pitch, [string] $label) {
    Go $x $y $z $yaw $pitch
    Ctl wait 10 | Out-Null
    Evidence-Shot $label
}
# Whether the open window has that button: the two pages of #388 are told apart by their own buttons.
function Page-Has([string] $button) {
    $reply = Ctl command "foundry debug press $button" | ConvertFrom-Json
    $text = $reply.chat -join ' '
    Ctl wait 10 | Out-Null
    if ($reply.success -ne $false -and $text -match "Pressed $button") { return $true }
    # A greyed button (no research yet) is on the page: the server refuses its press.
    if ($text -match "Sent $button; the server refused it") { return $true }
    if ($text -match "has no $button button") { return $false }
    throw "debug press ${button}: $text"
}

foreach ($c in 'gamerule spawn_mobs false', 'time set noon', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'gamemode creative') { Try-Cmd $c }
# The floor comes first: a player sent into empty air falls far below.
Try-Cmd 'fill -20 100 -20 20 108 20 minecraft:air'
Cmd 'fill -20 99 -20 20 99 20 minecraft:smooth_stone' | Out-Null
Cmd 'tp @s 0 100 0' | Out-Null
Ctl wait 40 | Out-Null
Ctl wait-ready | Out-Null
# Clear pictures: no chat lines, no recipe toasts later on. A command's reply must still arrive.
try {
    Ctl options-set chatVisibility 2 | Out-Null
    if (-not (Cmd 'data get entity @s Pos').chat) { Note 'setup: hidden chat hides the replies too, so it stays'; Ctl options-set chatVisibility 0 | Out-Null }
} catch { Note "setup: $_"; Ctl options-set chatVisibility 0 | Out-Null }
Try-Cmd 'recipe give @s *'

# The control for the slot count: a model that does not exist leaves its slot undrawn, a real item draws.
Expect 'the slot count sees a missing model'
try {
    Cmd 'setblock -10 100 -4 minecraft:chest[facing=south]' | Out-Null
    Cmd "item replace block -10 100 -4 container.0 with minecraft:stick[minecraft:item_model=`"${ns}:pc_missing_control`"]" | Out-Null
    Cmd 'item replace block -10 100 -4 container.1 with minecraft:stick' | Out-Null
    Open-Chest -10 '00-missing-control'
    $checks['the slot count sees a missing model'] = (Holds 'block -10 100 -4 Items[{Slot:0b}].id' 'minecraft:stick') -and (Drawn-Slots '00-missing-control') -eq '1'
    if (-not $checks['the slot count sees a missing model']) { Note 'INCONCLUSIVE: the no-missing-art checks prove nothing' }
} catch { Note "control stopped: $_" }

# #496, the inventory: a chest for each material, its last row the vanilla items for size and angle.
$vanilla = 'iron_sword', 'iron_axe', 'iron_spear', 'trident', 'mace', 'bow', 'diamond_sword', 'golden_sword', 'golden_axe'
for ($m = 0; $m -lt $materials.Count; $m++) {
    $material = $materials[$m]
    Expect "#496 ten $material weapons", "#237 three bows beside the $material weapons", "#496 the vanilla items beside the $material weapons", "#496 no missing texture beside $material"
    try {
        $x = 2 * $m - 4
        Cmd "setblock $x 100 -4 minecraft:chest[facing=south]" | Out-Null
        $slot = 0
        foreach ($weapon in $weapons) { Cmd "item replace block $x 100 -4 container.$slot with ${ns}:${material}_$weapon" | Out-Null; $slot++ }
        foreach ($bow in $bows) { Cmd "item replace block $x 100 -4 container.$slot with $(Bow-Item $bow)" | Out-Null; $slot++ }
        $slot = 18
        foreach ($item in $vanilla) { Cmd "item replace block $x 100 -4 container.$slot with minecraft:$item" | Out-Null; $slot++ }
        $checks["#496 ten $material weapons"] = @(0..9 | Where-Object { -not (Holds "block $x 100 -4 Items[{Slot:$($_)b}].id" "${ns}:${material}_$($weapons[$_])") }).Count -eq 0
        $data = (Cmd "data get block $x 100 -4").chat -join ' '
        $checks["#237 three bows beside the $material weapons"] = @($bows | Where-Object { -not $data.Contains("${ns}:$_") }).Count -eq 0
        $checks["#496 the vanilla items beside the $material weapons"] = @(0..8 | Where-Object { -not (Holds "block $x 100 -4 Items[{Slot:$(18 + $_)b}].id" "minecraft:$($vanilla[$_])") }).Count -eq 0
        Open-Chest $x "10-inventory-$material"
        $filled = (@(0..12) + @(18..26)) -join ','
        $checks["#496 no missing texture beside $material"] = $checks['the slot count sees a missing model'] -and (Drawn-Slots "10-inventory-$material") -eq $filled -and (Magenta "10-inventory-$material") -eq 0
    } catch { Note "chest $material stopped: $_" }
}

# #496, the hand: every shape once, a new material each time, then vanilla's own.
Expect '#496 every shape and the vanilla weapons are held'
$held = @(for ($i = 0; $i -lt $weapons.Count; $i++) { "${ns}:$($materials[$i % $materials.Count])_$($weapons[$i])" }) + 'minecraft:iron_sword', 'minecraft:iron_axe', 'minecraft:iron_spear', 'minecraft:mace'
try {
    # Facing east the light falls on the side of the item that shows. A slow weapon takes over a second to come up.
    Go 0 100 8 -90 0
    $wrong = 0
    foreach ($item in $held) {
        Cmd "item replace entity @s weapon.mainhand with $item" | Out-Null
        Ctl wait 35 | Out-Null
        if (-not (Holds 'entity @s SelectedItem.id' $item)) { $wrong++ }
        Evidence-Shot "20-hand-$($item.Split(':')[1])"
    }
    $checks['#496 every shape and the vanilla weapons are held'] = $wrong -eq 0
} catch { Note "hands stopped: $_" }

# #237 and #496: the bows at rest and at each pull stage (from 0, 13 and 18 ticks), first the vanilla one. Judged by eye.
$view = 0 # 0 first person, 1 from behind, 2 from the front
function Next-View { Ctl key f5 tap | Out-Null; $script:view = ($script:view + 1) % 3; Ctl wait 3 | Out-Null }
function Draw-Bow([string] $item, [int] $ticks, [string] $label) {
    Cmd "item replace entity @s weapon.mainhand with $item" | Out-Null
    Ctl wait 15 | Out-Null
    if ($ticks) { Ctl mouse right down | Out-Null; Ctl wait $ticks | Out-Null }
    Evidence-Shot $label
    # Another item in hand lets the bow down without a shot.
    Cmd 'item replace entity @s weapon.mainhand with minecraft:stick' | Out-Null
    if ($ticks) { Ctl mouse right up | Out-Null }
    Ctl wait 3 | Out-Null
}
try {
    Cmd 'item replace entity @s inventory.0 with minecraft:arrow 16' | Out-Null
    foreach ($bow in @('bow') + $bows) {
        $item = if ($bow -eq 'bow') { 'minecraft:bow' } else { Bow-Item $bow }
        Draw-Bow $item 0 "25-$bow-rest"
        Draw-Bow $item 4 "26-$bow-pull-0"
        Draw-Bow $item 14 "26-$bow-pull-1"
        Draw-Bow $item 26 "26-$bow-pull-2"
    }
    # The player from the front, the bow drawn.
    Next-View
    Next-View
    foreach ($bow in @('bow') + $bows) { Draw-Bow $(if ($bow -eq 'bow') { 'minecraft:bow' } else { Bow-Item $bow }) 26 "27-$bow-drawn-front" }
} catch { Note "bows stopped: $_" }
while ($view) { Next-View }

# #237: a breach axe cuts, so the sharp factor of its material applies: 6 x 7.5 x factor / 23, gold 0.75, steel 1.
Expect '#237 the gold breach axe has the sharp factor', '#237 the steel breach axe differs'
try {
    foreach ($row in @{ material = 'gold'; factor = 0.75; name = '#237 the gold breach axe has the sharp factor' }, @{ material = 'steel'; factor = 1.0; name = '#237 the steel breach axe differs' }) {
        Cmd "item replace entity @s weapon.mainhand with ${ns}:$($row.material)_breach_axe" | Out-Null
        Ctl wait 10 | Out-Null
        $attack = (Say 'attribute @s minecraft:attack_damage get')
        if ($attack -notmatch 'is (-?[\d.]+)\s*$') { throw "No damage: $attack" }
        $checks[$row.name] = [math]::Abs([double] $Matches[1] - 6 * 7.5 * $row.factor / 23) -lt 0.001
    }
} catch { Note "damage stopped: $_" }

# #496, others: armour stands, seen from their right side, hold every shape beside vanilla weapons.
Expect '#496 every stand holds its weapon'
try {
    Cmd 'item replace entity @s weapon.mainhand with minecraft:air' | Out-Null
    # A narrow view from further off keeps the outer stands upright.
    Ctl options-set fov 50 | Out-Null
    $wrong = 0
    $rows = [ordered]@{
        '30-stands-blades' = @($held[0..4]) + 'minecraft:iron_sword'
        '31-stands-heads'  = @($held[5..9]) + 'minecraft:iron_axe'
        # The shapes drawn last, all in steel beside vanilla's mace.
        '33-stands-steel'  = @('ikwa', 'club', 'warhammer', 'spear', 'mace' | ForEach-Object { "${ns}:steel_$_" }) + 'minecraft:mace'
        '32-stands-bows'   = @('minecraft:bow') + @($bows | ForEach-Object { Bow-Item $_ })
    }
    foreach ($label in $rows.Keys) {
        $row = $rows[$label]
        for ($i = 0; $i -lt $row.Count; $i++) {
            $at = (2 * $i - $row.Count + 1.5).ToString([Globalization.CultureInfo]::InvariantCulture)
            Cmd "summon minecraft:armor_stand $at 100 14.5 {ShowArms:1b,NoBasePlate:1b,Rotation:[90f,0f],Tags:[`"stand$i`"]}" | Out-Null
            Cmd "item replace entity @e[tag=stand$i,limit=1] weapon.mainhand with $($row[$i])" | Out-Null
            if (-not (Holds "entity @e[tag=stand$i,limit=1] equipment.mainhand.id" $row[$i].Split('[')[0])) { $wrong++ }
        }
        Look-At 0.5 100 $(if ($row.Count -gt 4) { 7 } else { 9 }) 0 5 $label
        Cmd 'kill @e[type=minecraft:armor_stand]' | Out-Null
        Ctl wait 25 | Out-Null
    }
    $checks['#496 every stand holds its weapon'] = $wrong -eq 0
} catch { Note "stands stopped: $_" }
finally { Ctl options-set fov 70 | Out-Null }
Try-Cmd 'kill @e[type=minecraft:armor_stand]'

# #360: the animal blocks, with prison furniture and hay as neighbours.
try {
    $animal = [ordered]@{
        'feed trough' = "-6 100 14 ${ns}:feed_trough"; 'feeding spot' = "-4 100 14 ${ns}:feeding_spot"; 'sleeping spot' = "-2 100 14 ${ns}:animal_sleeping_spot"
        'small animal bed' = "0 100 14 ${ns}:animal_bed"; 'food trough' = "2 100 14 ${ns}:food_trough"
    }
    foreach ($name in $animal.Keys) {
        $words = $animal[$name].Split(' ')
        $checks["#360 $name stands"] = Placed ($words[0..2] -join ' ') $words[3]
    }
    Cmd 'setblock 4 100 14 minecraft:hay_block' | Out-Null
    # The big beds are laid by their items, cell by cell, as a player lays them.
    foreach ($bed in @{ item = 'medium_animal_bed'; x = -10; cells = 4 }, @{ item = 'large_animal_bed'; x = 10; cells = 9 }) {
        Expect "#360 $($bed.item) lies on $($bed.cells) blocks"
        Go $bed.x 100 9 0 45
        Cmd "item replace entity @s weapon.mainhand with ${ns}:$($bed.item)" | Out-Null
        Ctl wait 5 | Out-Null
        Ctl interact $bed.x 99 12 | Out-Null
        Ctl wait 10 | Out-Null
        $cells = 0
        foreach ($dx in -3..3) { foreach ($z in 9..16) { if ((Ctl block ($bed.x + $dx) 100 $z) -match "${ns}:$($bed.item)") { $cells++ } } }
        $checks["#360 $($bed.item) lies on $($bed.cells) blocks"] = $cells -eq $bed.cells
        Look-At $bed.x 102 7 0 40 "40-$($bed.item)"
    }
    Look-At -5 101 11 0 35 '41-feeding-blocks'
    Look-At 0 101 11 0 35 '42-beds-and-troughs'
    Look-At -4 102 14.5 0 90 '43-from-above'
} catch { Note "animal blocks stopped: $_"; $checks['#360 the animal blocks group ran'] = $false }

# #360 and #388, the items: oil, guano, jelly and the two golem page icons in one chest.
Expect '#360 oil and #388 guano are items', '#388 no missing texture among the items'
try {
    Cmd 'setblock 8 100 -4 minecraft:chest[facing=south]' | Out-Null
    $items = @('volatile_oil', 'guano', 'hive_jelly', 'medicine', 'steel' | ForEach-Object { "${ns}:$_" }) + @('page_iron_golem', 'page_snow_golem' | ForEach-Object { "minecraft:stick[minecraft:item_model=`"${ns}:$_`"]" })
    for ($slot = 0; $slot -lt $items.Count; $slot++) { Cmd "item replace block 8 100 -4 container.$slot with $($items[$slot])" | Out-Null }
    $checks['#360 oil and #388 guano are items'] = (Holds 'block 8 100 -4 Items[{Slot:0b}].id' "${ns}:volatile_oil") -and (Holds 'block 8 100 -4 Items[{Slot:1b}].id' "${ns}:guano")
    Open-Chest 8 '50-items'
    $checks['#388 no missing texture among the items'] = $checks['the slot count sees a missing model'] -and (Drawn-Slots '50-items') -eq ((0..6) -join ',') -and (Magenta '50-items') -eq 0
} catch { Note "items stopped: $_" }

# #388: the remains from the front, the side and behind.
$x = -14
foreach ($boss in 'dragon', 'wither', 'warden') {
    Expect "#388 $boss remains stand"
    try {
        $checks["#388 $boss remains stand"] = Placed "$x 100 -14" "${ns}:boss_remains[boss=$boss]"
        Look-At ($x + 0.5) 100.5 -16.5 0 35 "60-$boss-front"
        Look-At ($x + 2.5) 100.5 -15.5 45 35 "61-$boss-side"
        Look-At ($x + 0.5) 100.5 -10.5 180 35 "62-$boss-back"
    } catch { Note "$boss stopped: $_" }
    $x += 6
}

# #388: the herd page and the golem page, each with its own buttons and icons.
Expect '#388 the herd page holds the herd and no golem order', '#388 the golem page holds golem orders and no herd row'
try {
    Go 0 100 0 180 0
    Say 'foundry found ArtTest' | Out-Null
    Cmd 'summon minecraft:cow 0 100 -2 {NoAI:1b,Tags:["art_cow"]}' | Out-Null
    Say 'foundry animal tame' | Out-Null
    # The herd list takes a tamed animal on the tick after the command.
    Ctl wait 20 | Out-Null
    foreach ($page in @{ name = 'herd'; has = 'SetOrder'; lacks = 'OrderGolem'; check = '#388 the herd page holds the herd and no golem order' }, @{ name = 'golems'; has = 'OrderGolem'; lacks = 'SetOrder'; check = '#388 the golem page holds golem orders and no herd row' }) {
        Say "foundry menu $($page.name)" | Out-Null
        Ctl wait 20 | Out-Null
        Evidence-Shot "70-page-$($page.name)"
        if ($page.name -eq 'golems') {
            Ctl scroll-at 320 200 -4 | Out-Null
            Ctl wait 10 | Out-Null
            Evidence-Shot '71-page-golems-scrolled'
        }
        $checks[$page.check] = (Page-Has $page.has) -and -not (Page-Has $page.lacks) -and (Magenta "70-page-$($page.name)") -eq 0
        Ctl close | Out-Null
    }
} catch { Note "pages stopped: $_" }
Try-Cmd 'kill @e[tag=art_cow]'

# #237: a guard takes up a spear.
Expect '#237 a guard takes the spear from stock', '#496 a colonist holds every shape'
try {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $who = $Matches[1]
    Cmd 'setblock 0 100 4 minecraft:chest' | Out-Null
    Cmd "item replace block 0 100 4 container.0 with ${ns}:steel_spear" | Out-Null
    Say 'foundry zone stockpile 0 100 4 0 100 4' | Out-Null
    Say "foundry priority $who guard 1" | Out-Null
    foreach ($poll in 1..45) {
        try { $checks['#237 a guard takes the spear from stock'] = ((Cmd "data get entity @e[type=${ns}:colonist,limit=1] equipment.mainhand.id").chat -join ' ').Contains("${ns}:steel_spear") } catch { }
        if ($checks['#237 a guard takes the spear from stock']) { break }
        Ctl wait 20 | Out-Null
    }
    # Frozen, facing south, after the look (with the item) reached the client; from four sides, so the hand is not behind the body.
    # A colonist with somewhere to go is moved there even so, so its place is read again for every picture.
    $colonist = "@e[type=${ns}:colonist,limit=1]"
    function Look-Colonist([double] $dx, [double] $dz, [double] $yaw, [string] $label) {
        # Fails when it already stands so.
        try { Cmd "data merge entity $colonist {NoAI:1b,Rotation:[0f,0f]}" | Out-Null } catch { }
        $at = (Cmd "data get entity $colonist Pos").chat -join ' '
        if ($at -notmatch '\[(-?[\d.]+)d?, (-?[\d.]+)d?, (-?[\d.]+)d?\]') { throw "No place of the colonist: $at" }
        Look-At ([double] $Matches[1] + $dx) ([double] $Matches[2]) ([double] $Matches[3] + $dz) $yaw 10 $label
    }
    Cmd "data merge entity $colonist {NoAI:1b,Rotation:[0f,0f]}" | Out-Null
    Ctl wait 120 | Out-Null
    Look-Colonist 0 2.2 180 '80-guard-front'
    Look-Colonist -2.2 0 -90 '81-guard-right-side'
    Look-Colonist 2.2 0 90 '82-guard-left-side'
    Look-Colonist -1.6 1.6 -135 '83-guard-front-right'
    # #496: the same colonist with every shape and the bows in the hand. An item can be taken from the hand meanwhile, so it gets three tries.
    # Not vanilla's spear: the mod does not count it as a weapon (`is_combat_weapon`), and it was gone from the hand every time.
    $melee = @($held | Where-Object { $_ -ne 'minecraft:iron_spear' })
    $row = $melee + 'minecraft:bow' + @($bows | ForEach-Object { Bow-Item $_ })
    $names = @($melee | ForEach-Object { $_.Split(':')[1] }) + 'bow' + $bows
    $missing = @(for ($i = 0; $i -lt $row.Count; $i++) {
        $has = $false
        foreach ($try in 1..3) {
            Cmd "item replace entity $colonist weapon.mainhand with $($row[$i])" | Out-Null
            Ctl wait 10 | Out-Null
            Look-Colonist -2.2 0 -90 "84-colonist-$($names[$i])"
            # Only a hand that still holds the item after the picture counts.
            $has = Holds "entity $colonist equipment.mainhand.id" $row[$i].Split('[')[0]
            if ($has) { break }
        }
        if (-not $has) { $names[$i] }
    })
    if ($missing) { Note "the colonist did not hold $($missing -join ', ')" }
    $checks['#496 a colonist holds every shape'] = -not $missing
} catch { Note "guard stopped: $_" }

foreach ($k in $checks.Keys) { Note ("ART $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
Note 'LOOK the shots in evidence/art-360-388-496 are for a person: shapes, shading, size beside vanilla.'
$ok = -not ($checks.Values -contains $false)
