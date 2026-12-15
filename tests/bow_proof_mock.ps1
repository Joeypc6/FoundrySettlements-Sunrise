# Offline proof-runner regression. This file never launches Sunrise or opens a socket.
param([Parameter(Mandatory)][string] $OutputRoot)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/../tools/prove_colonist_bow.ps1"

function Test-Case([string] $Name, [string] $ExpectedError) {
    $dir = Join-Path $OutputRoot $Name
    New-Item -ItemType Directory -Path $dir | Out-Null
    $log = Join-Path $dir 'transcript.txt'
    $identity = '00000001-ffff-fffe-0000-000300000004'
    $targetIdentity = '00000005-0000-0006-0000-000700000008'
    $mock = @{ tick = 0; clicked = $false; drafted = $false; aimed = 0; quit = $false; postReads = 0; ownerRead = $false }
    $control = {
        $text = $args -join ' '
        Add-Content -LiteralPath $log -Value "> $text"
        if ($text -match '^command data get entity ' -and
            $args[1] -notmatch '^data get entity @e\[[^\]]*,limit=1\] ' -and
            $text -cnotin "command data get entity $identity equipment", "command data get entity $identity UUID",
                "command data get entity $identity Pos", "command data get entity $targetIdentity Pos") {
            throw 'The pinned /data parser rejects unrestricted entity selectors.'
        }
        switch -Regex ($text) {
            '^execute ' { throw 'Missing command prefix' }
            '^command execute if items entity ' {
                $expected = 'command execute if items entity {0} weapon.mainhand minecraft:bow[minecraft:item_model="foundry_settlements:short_bow",minecraft:item_name={{translate:"item.foundry_settlements.short_bow"}},minecraft:custom_data={{foundry_settlements:{{weapon_profile:"foundry_settlements:short_bow"}}}},minecraft:count=1]' -f $identity
                if ($text -cne $expected) { throw "Wrong actor or incomplete retained bow predicate: $text" }
                if ($Name -in 'post-wrong-item','post-wrong-profile') {
                    return [pscustomobject]@{success = $false; result = 0; chat = @('Test failed')}
                }
                return [pscustomobject]@{success = $true; result = 1}
            }
            '^command execute if entity ' {
                if ($text -match 'limit=') { throw 'A uniqueness count must check all matches.' }
                $duplicate = switch ($Name) {
                    'duplicate-archer' { $text -match 'fs495_archer' }
                    'duplicate-target' { $text -match 'fs495_target' }
                    'duplicate-arrow' { $text -match 'type=minecraft:arrow' }
                    default { $false }
                }
                $count = if ($duplicate) { 2 } else { 1 }
                return [pscustomobject]@{success = $true; result = $count}
            }
            '^entities 16 ' {
                $type = $args[2]
                $id = if ($type -eq 'minecraft:cow') { 17 } else { 12 }
                return [pscustomobject]@{entities = @([pscustomobject]@{type = $type; id = $id})}
            }
            '^command data get entity .* UUID$' {
                if ($mock.ownerRead -and $text -cne "command data get entity $identity UUID") {
                    throw 'Final identity lookup must use the verified UUID without a radius.'
                }
                if ($Name -eq 'post-actor-missing' -and $mock.ownerRead) {
                    return [pscustomobject]@{success = $false; chat = @('No entity was found')}
                }
                $uuid = if ($text -match 'fs495_archer' -or $text -ceq "command data get entity $identity UUID") {
                    if ($Name -eq 'post-actor-swap' -and $mock.ownerRead) { '[I; 9, 9, 9, 9]' } else { '[I; 1, -2, 3, 4]' }
                } else { '[I; 5, 6, 7, 8]' }
                return [pscustomobject]@{success = $true; chat = @($uuid)}
            }
            ' Pos$' {
                $position = if ($text -ceq "command data get entity $targetIdentity Pos") { '[10.5d, 100.0d, 0.5d]' }
                    elseif ($Name -eq 'post-actor-outside' -and $mock.ownerRead) { '[-40.0d, 100.0d, -5.2d]' }
                    elseif ($Name -eq 'post-actor-beyond-observer' -and $mock.ownerRead) { '[-5.207d, 100.0d, -5.207d]' }
                    elseif ($Name -eq 'post-actor-invalid-pos' -and $mock.ownerRead) { '[1e400d, 100d, 0.5d]' }
                    else { '[0.5d, 100.0d, 0.5d]' }
                return [pscustomobject]@{success = $true; chat = @("Entity has the following entity data: $position")}
            }
            'equipment.mainhand$' {
                if ($Name -eq 'missing-live-mainhand' -and $mock.drafted) {
                    return [pscustomobject]@{success = $false; chat = @('Found no elements matching equipment.mainhand')}
                }
                return [pscustomobject]@{success = $true; chat = @('{count: 1, id: "minecraft:bow", components: {"minecraft:custom_data": {foundry_settlements: {weapon_profile: "foundry_settlements:short_bow"}}}}')}
            }
            'equipment.offhand$' {
                return [pscustomobject]@{success = $true; chat = @('{count: 1, id: "minecraft:arrow"}')}
            }
            'equipment$' {
                $mock.postReads++
                if ($Name -eq 'post-never-recovers' -or ($Name -eq 'post-transient' -and $mock.postReads -eq 1)) {
                    return [pscustomobject]@{success = $false; chat = @('Found no elements matching equipment')}
                }
                if ($Name -eq 'post-read-error') {
                    return [pscustomobject]@{success = $false; chat = @('No entity was found')}
                }
                $equipment = if ($Name -eq 'unspent') {
                    '{mainhand: {id: "minecraft:bow"}, offhand: {count: 1, id: "minecraft:arrow"}}'
                } elseif ($Name -eq 'post-wrong-item') { '{mainhand: {id: "minecraft:stick"}}' }
                elseif ($Name -eq 'post-wrong-profile') {
                    '{mainhand: {id: "minecraft:bow", components: {"minecraft:custom_data": {foundry_settlements: {weapon_profile: "foundry_settlements:greatbow"}}}}}'
                } else { '{mainhand: {id: "minecraft:bow"}}' }
                return [pscustomobject]@{success = $true; chat = @($equipment)}
            }
            'Owner$' {
                $mock.ownerRead = $true
                $uuid = if ($Name -eq 'wrong-owner') { '[I; 0, 0, 0, 0]' } else { '[I; 1, -2, 3, 4]' }
                return [pscustomobject]@{success = $true; chat = @($uuid)}
            }
            '^look-at-entity (\d+)$' { $mock.aimed = [int] $Matches[1] }
            '^looking-at$' {
                $type = if ($mock.aimed -eq 12) { 'foundry_settlements:colonist' } else { 'minecraft:cow' }
                return [pscustomobject]@{kind = 'entity'; entity = @{id = $mock.aimed; type = $type; distance = 3}}
            }
            '^key r tap$' { $mock.drafted = $true }
            '^mouse right click$' { $mock.clicked = $true; $mock.clickTick = $mock.tick }
            '^command execute at ' { return [pscustomobject]@{success = $true} }
            '^command foundry info ' {
                if (!$mock.drafted) { throw 'Unexpected pre-draft info command.' }
                $lines = @('Gear: MainHand short_bow, OffHand arrow')
                if ($Name -in 'sheet-missing-mainhand', 'missing-live-mainhand') {
                    $lines = @('Doing: Drafted', 'Gear: OffHand arrow')
                } elseif (!$mock.clicked) {
                    $lines += 'Archer: draw target none, ticks inactive, live ammo minecraft:arrow'
                } elseif ($mock.tick -lt ($mock.clickTick + 81)) {
                    $lines += 'Archer: draw target 00000005000000060000000700000008, ticks 0/81, live ammo minecraft:arrow'
                } elseif ($Name -eq 'post-status-missing') {
                    $lines += 'Archer: draw target none, ticks inactive, live ammo none'
                } elseif ($Name -in 'refusal','post-refusal') {
                    $lines += 'Archer last release: refused: no projectile'
                } else {
                    $lines += @('Archer: draw target none, ticks inactive, live ammo none', 'Archer last release: fired')
                }
                Add-Content -LiteralPath $log -Value $lines
                return [pscustomobject]@{success = $true; chat = $lines}
            }
            '^simulation$' {
                $mock.tick += 10
                $arrows = @()
                if (($mock.clicked -and $mock.tick -ge ($mock.clickTick + 81) -and $Name -ne 'refusal') -or
                    (!$mock.clicked -and $Name -eq 'stale')) {
                    $id = if ($Name -eq 'swapped-arrow' -and $mock.tick -ge ($mock.clickTick + 100)) { 48 } else { 47 }
                    $arrows = @([pscustomobject]@{id = $id; kind = 'Arrow'; player_owned = $false})
                }
                return [pscustomobject]@{game_time = $mock.tick; projectiles = $arrows}
            }
            '^screenshot ' { return [pscustomobject]@{ok = $true} }
            '^quit$' {
                $mock.quit = $true
                return [pscustomobject]@{ok = ($Name -ne 'failed-quit')}
            }
            default { throw "Unexpected mock command: $text" }
        }
    }
    $caught = ''
    try {
        $result = Invoke-Proof $control Ada short_bow $dir
        Complete-Proof $control { $mock.quit -and $Name -ne 'failed-exit' } $dir $result
    } catch { $caught = $_.Exception.Message }
    $transcript = Get-Content -LiteralPath $log -Raw
    if ($ExpectedError) {
        if ($caught -notlike "*$ExpectedError*" -or $transcript -match '(?m)^PASS ') { throw "$Name unexpected result: $caught" }
    } elseif ($caught -or $transcript -notmatch '(?m)^PASS short_bow') { throw "$Name failed: $caught" }
    if ($Name -in 'duplicate-archer', 'duplicate-target' -and
        $transcript -match '(?m)^> (key|mouse|quit|command data get entity)') {
        throw 'Duplicate fixture was controlled or read as a singleton.'
    }
    if ($Name -eq 'duplicate-arrow' -and $transcript -match '(?m)^> (quit|command data get entity .* Owner)') {
        throw 'Duplicate projectiles were read as a singleton.'
    }
    if ($Name -in 'sheet-missing-mainhand', 'missing-live-mainhand') {
        $live = if ($Name -eq 'missing-live-mainhand') { 'False' } else { 'True' }
        $before = '(?m)^MAINHAND before-draft ticks=\d+\.\.\d+ success=True .*weapon_profile'
        $after = "(?m)^MAINHAND failed-draft-gate ticks=\d+\.\.\d+ success=$live "
        if ($transcript -notmatch $before -or $transcript -notmatch $after -or
            $transcript -notmatch '(?m)^Gear: OffHand arrow\r?$' -or
            $transcript -match '(?m)^> mouse right click') {
            throw 'Draft evidence is incomplete or the proof bypassed its equipment gate.'
        }
    }
    if ($Name -eq 'refusal' -and ($transcript -notmatch 'refused: no projectile' -or $transcript -notmatch 'failure.png')) {
        throw 'Refusal diagnostics were not collected.'
    }
    if ($Name -eq 'post-transient' -and
        ([regex]::Matches($transcript, '(?m)^> mouse right click\r?$').Count -ne 1 -or
         $transcript -notmatch '(?m)^POST-RELEASE .*offhand empty, fired')) {
        throw 'Post-release recovery issued another attack or omitted final evidence.'
    }
    if ($Name -in 'post-wrong-item','post-wrong-profile' -and
        ($transcript -notmatch '(?m)^Archer last release: fired\r?$' -or
         [regex]::Matches($transcript, '(?m)^> mouse right click\r?$').Count -ne 1)) {
        throw 'Expected one shot attempt and a false-positive sheet in the rejected live bow case.'
    }
    Write-Output "OK $Name"
}

Test-Case 'success' ''
Test-Case 'stale' 'Stale arrow'
Test-Case 'duplicate-archer' 'Expected one tagged'
Test-Case 'duplicate-target' 'Expected one tagged'
Test-Case 'duplicate-arrow' 'must match exactly one server arrow'
Test-Case 'wrong-owner' 'different shooter'
Test-Case 'swapped-arrow' 'changed across'
Test-Case 'unspent' 'offhand to be empty'
Test-Case 'failed-quit' 'did not acknowledge quit'
Test-Case 'failed-exit' 'did not exit cleanly'
Test-Case 'refusal' 'one fresh non-player arrow'
Test-Case 'sheet-missing-mainhand' 'Expected a freshly drafted archer'
Test-Case 'missing-live-mainhand' 'Expected a freshly drafted archer'
Test-Case 'post-transient' ''
Test-Case 'post-never-recovers' 'Post-release gear and fired outcome were not verified'
Test-Case 'post-read-error' 'Post-release equipment read failed'
Test-Case 'post-actor-swap' 'Archer identity changed after release'
Test-Case 'post-refusal' 'server reported a refused release'
Test-Case 'post-wrong-item' 'does not contain the exact expected bow'
Test-Case 'post-wrong-profile' 'does not contain the exact expected bow'
Test-Case 'post-status-missing' 'Post-release gear and fired outcome were not verified'
Test-Case 'post-actor-beyond-observer' ''
Test-Case 'post-actor-missing' 'No entity was found'
Test-Case 'post-actor-outside' 'left the bounded proof arena'
Test-Case 'post-actor-invalid-pos' 'Non-finite entity position'
