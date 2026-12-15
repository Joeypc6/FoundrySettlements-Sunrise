# Offline proof-runner regression. This file never launches Sunrise or opens a socket.
param([Parameter(Mandatory)][string] $OutputRoot)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/../tools/prove_colonist_bow.ps1"

function Test-Case([string] $Name, [string] $ExpectedError) {
    $dir = Join-Path $OutputRoot $Name
    New-Item -ItemType Directory -Path $dir | Out-Null
    $log = Join-Path $dir 'transcript.txt'
    $mock = @{ tick = 0; clicked = $false; drafted = $false; aimed = 0; quit = $false }
    $control = {
        $text = $args -join ' '
        Add-Content -LiteralPath $log -Value "> $text"
        if ($text -match '^command data get entity ' -and $args[1] -notmatch '^data get entity @e\[[^\]]*,limit=1\] ') {
            throw 'The pinned /data parser rejects unrestricted entity selectors.'
        }
        switch -Regex ($text) {
            '^execute ' { throw 'Missing command prefix' }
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
                $uuid = if ($text -match 'fs495_archer') { '[I; 1, -2, 3, 4]' } else { '[I; 5, 6, 7, 8]' }
                return [pscustomobject]@{success = $true; chat = @($uuid)}
            }
            'equipment.offhand$' {
                return [pscustomobject]@{success = $true; chat = @('{count: 1, id: "minecraft:arrow"}')}
            }
            'equipment$' {
                $equipment = if ($Name -eq 'unspent') {
                    '{mainhand: {id: "minecraft:bow"}, offhand: {count: 1, id: "minecraft:arrow"}}'
                } else { '{mainhand: {id: "minecraft:bow"}}' }
                return [pscustomobject]@{success = $true; chat = @($equipment)}
            }
            'Owner$' {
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
                if (!$mock.clicked) {
                    $lines += 'Archer: draw target none, ticks inactive, live ammo minecraft:arrow'
                } elseif ($mock.tick -lt ($mock.clickTick + 81)) {
                    $lines += 'Archer: draw target 00000005000000060000000700000008, ticks 0/81, live ammo minecraft:arrow'
                } elseif ($Name -eq 'refusal') {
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
    if ($Name -eq 'refusal' -and ($transcript -notmatch 'refused: no projectile' -or $transcript -notmatch 'failure.png')) {
        throw 'Refusal diagnostics were not collected.'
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
