# Colony care scenario for #752

Run `cargo test --lib care_scenario -- --nocapture --test-threads=1` to reproduce both traces.
The first run enables farming for C5. The second leaves priorities alone.
Both use the same six-person fixture. The morning visit starts with a staged friendship and injury.
The visit, hunger change, rescue, harvest, lesson and journal entries are simulation output.

```text
running 2 tests
test core::tests::care_scenario_tests::care_scenario_with_a_player_priority_order ... t=12000 C0 is down with 2 untended wounds; 6 ripe wheat
t=12000 C1 starts Rescue { patient: 1 }
t=12000 C3 starts Harvest { pos: [3, 64, 2] }
t=12001 player: C5 Farm priority off -> 1
t=12006 C3 harvested a crop (1 so far)
t=12006 C5 starts Harvest { pos: [5, 64, 2] }
t=12012 C5 harvested a crop (1 so far)
t=12015 C3 starts Harvest { pos: [7, 64, 2] }
t=12015 stockpile wheat 2
t=12020 C5 starts Harvest { pos: [6, 64, 2] }
t=12020 stockpile wheat 4
t=12022 C0 laid in bed [0, 64, 6], carried by C1
t=12024 C3 harvested a crop (2 so far)
t=12026 C4 learned mining beside C2, xp 3
t=12028 C3 starts Harvest { pos: [4, 64, 2] }
t=12028 C5 harvested a crop (2 so far)
t=12028 stockpile wheat 6
t=12031 C5 starts Harvest { pos: [2, 64, 2] }
t=12031 stockpile wheat 8
t=12038 C3 harvested a crop (3 so far)
t=12042 C1 starts Treat { patient: 1 }
t=12042 C5 starts FeedPatient { patient: 1 }
t=12042 C5 harvested a crop (3 so far)
t=12043 stockpile wheat 10
t=12073 C0 ate: hunger 25 -> 37, fed by C5
t=12080 stockpile wheat 12
t=12098 C0 tended by C1, 0 wounds left
t=21004 C1 starts FeedPatient { patient: 1 }
t=21024 C0 ate: hunger 15 -> 27, fed by C1
t=23004 C1 starts FeedPatient { patient: 1 }
t=23024 C0 ate: hunger 22 -> 35, fed by C1
t=23056 C1 starts FeedPatient { patient: 1 }
t=23080 C0 ate: hunger 35 -> 47, fed by C1
journal C0 day 1: Rescued { by: Colonist("C1") }
journal C3 day 1: FirstHarvest
journal C4 day 1: FirstLesson { mentor: "C2" }
journal C5 day 1: FirstHarvest
t=25038 C0 visited by C5: hunger 62
ok
test core::tests::care_scenario_tests::care_scenario_without_intervention ... t=12000 C0 is down with 2 untended wounds; 6 ripe wheat
t=12000 C1 starts Rescue { patient: 1 }
t=12000 C3 starts Harvest { pos: [3, 64, 2] }
t=12006 C3 harvested a crop (1 so far)
t=12015 C3 starts Harvest { pos: [7, 64, 2] }
t=12015 stockpile wheat 2
t=12022 C0 laid in bed [0, 64, 6], carried by C1
t=12024 C3 harvested a crop (2 so far)
t=12026 C4 learned mining beside C2, xp 3
t=12028 C3 starts Harvest { pos: [6, 64, 2] }
t=12028 stockpile wheat 4
t=12037 C3 harvested a crop (3 so far)
t=12041 C1 starts Treat { patient: 1 }
t=12041 C5 starts FeedPatient { patient: 1 }
t=12041 stockpile wheat 6
t=12048 C3 starts Harvest { pos: [5, 64, 2] }
t=12057 C3 harvested a crop (4 so far)
t=12061 stockpile wheat 8
t=12066 C3 starts Harvest { pos: [4, 64, 2] }
t=12066 C0 ate: hunger 25 -> 37, fed by C5
t=12076 C3 harvested a crop (5 so far)
t=12081 stockpile wheat 10
t=12097 C0 tended by C1, 0 wounds left
t=12098 C3 starts Harvest { pos: [2, 64, 2] }
t=12109 C3 harvested a crop (6 so far)
t=12115 stockpile wheat 12
t=21003 C1 starts FeedPatient { patient: 1 }
t=21023 C0 ate: hunger 15 -> 27, fed by C1
t=23003 C1 starts FeedPatient { patient: 1 }
t=23023 C0 ate: hunger 22 -> 35, fed by C1
t=23055 C1 starts FeedPatient { patient: 1 }
t=23079 C0 ate: hunger 35 -> 47, fed by C1
journal C0 day 1: Rescued { by: Colonist("C1") }
journal C3 day 1: FirstHarvest
journal C4 day 1: FirstLesson { mentor: "C2" }
t=25041 C0 visited by C5: hunger 62
ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 4401 filtered out; finished in 25.08s
```
