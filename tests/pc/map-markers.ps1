# Frontier minimap proof (FEATURES rows 109 and 110), dot-sourced by the game driver. Judge every screenshot by eye.

function World-Map([string] $label) {
    Cmd 'frontier map' | Out-Null
    Ctl wait 40 | Out-Null
    Shot $label
    Ctl close | Out-Null
    Ctl wait 10 | Out-Null
}

Flat-Site
Cmd 'tp @s 0 100 0' | Out-Null
Ctl wait 40 | Out-Null
Ctl wait-ready | Out-Null
Say 'foundry found Home' | Out-Null
Ctl wait 60 | Out-Null
Shot 'map-a-mini'
World-Map 'map-a-world'

# Row 110, fire: an F that goes when the fire is out.
Cmd 'setblock 2 100 4 minecraft:oak_planks' | Out-Null
Cmd 'tp @s 2 100 1' | Out-Null
Ctl wait 20 | Out-Null
Ctl look-at block 2 100 4 | Out-Null
Ctl wait 10 | Out-Null
Say 'foundry blaze ignite 0.5' | Out-Null
Ctl wait 40 | Out-Null
Note "fires: $(Say 'foundry fires')"
# Step away, or the player arrow hides the marker.
Cmd 'tp @s 25 100 25' | Out-Null
Ctl wait 40 | Out-Null
Shot 'map-c-mini'
World-Map 'map-c-world'
Note "fires at map-c-world: $(Say 'foundry fires')"
Say 'foundry blaze out' | Out-Null
Ctl wait 100 | Out-Null
World-Map 'map-c-out'
Note "fires at map-c-out: $(Say 'foundry fires')"

# Row 110, raid: nothing while only scheduled, an R once announced, gone when it ends.
Ctl tp 0 100 0 | Out-Null
Say 'foundry recruit' | Out-Null
Say 'foundry recruit' | Out-Null
Cmd 'difficulty normal' | Out-Null
Cmd 'effect give @s minecraft:resistance 600 4 true' | Out-Null
Say 'foundry debug raid tonight' | Out-Null
Ctl wait 40 | Out-Null
World-Map 'map-g-before'
# Raiders start about 150 blocks out, past what this client keeps loaded.
foreach ($box in '-176 -176 -1 -1', '0 -176 176 -1', '-176 0 -1 176', '0 0 176 176') { Cmd "forceload add $box" | Out-Null }
Ctl wait 600 | Out-Null
# Raiders start from a building, on level ground within a few blocks of its height.
Cmd 'setblock 8 100 40 minecraft:chest' | Out-Null
Say 'foundry zone stockpile 7 100 39 9 100 43' | Out-Null
Say 'foundry learn masonry' | Out-Null
Finish-Hut 'medievaloak.residence1' -22 100 -12 0 8 100 40 | Out-Null
foreach ($d in 0..23) {
    $x = [int](-22 + 144 * [math]::Cos($d * [math]::PI / 12)); $z = [int](-12 + 144 * [math]::Sin($d * [math]::PI / 12))
    try { Cmd "fill $($x - 12) 99 $($z - 12) $($x + 12) 99 $($z + 12) minecraft:stone" | Out-Null } catch { Note "pad: $_" }
    try { Cmd "fill $($x - 12) 100 $($z - 12) $($x + 12) 103 $($z + 12) minecraft:air" | Out-Null } catch { Note "pad: $_" }
}
# An immediate raid is announced at once.
Note "raid: $(Say 'foundry raid')"
Ctl wait 100 | Out-Null
Note "raid state: $(Say 'foundry debug raid state')"
Shot 'map-g-mini'
World-Map 'map-g-world'
Note "fires at map-g-world: $(Say 'foundry fires')"
Say 'foundry raid end' | Out-Null
Cmd 'difficulty peaceful' | Out-Null
Ctl wait 100 | Out-Null
World-Map 'map-g-after'
Note "fires at map-g-after: $(Say 'foundry fires')"
Cmd 'forceload remove all' | Out-Null
Note 'MAP scenario done'
