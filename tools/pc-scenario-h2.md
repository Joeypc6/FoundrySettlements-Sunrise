# H2 hut modules: PC scenario (peaceful, day, advance_time false, heal)

1. Found a camp, recruit 4 colonists, place + finish a Baker hut (`hut_baker`), a Fisherman hut and a Farmer hut.
2. `/foundry menu orders`: click the Baker icon (row 5) -> hut page. Slot 0 "Working", slot 1 "Hiring", slot 2 "Crafting recipes": left click cycles, right click goes back; hover shows "Now: ...".
3. Fisherman hut page: "Catch" cycles any/cod/salmon/tropical fish/pufferfish. Farmer: "Crop".
4. Hiring: a free colonist shows in row 3; click hires; hired shows in row 2; click takes off. Set Hiring=Automatic: free colonists fill the hut within ~5 s.
5. Empty stockpile, wait ~5 s: `/foundry menu requests` lists "wheat x8 - From Bakery (#id) - The hut has run out". Put 8 wheat in the stockpile: it disappears. Left click a request: "Delivered" and not asked again for 2 min. Right click: withdrawn.
6. Research page: Metallurgy shows "Needs the Masonry research first" and a barrier; Tactics "Needs a staffed university". Order a Barracks hut before Tactics: refused "the Barracks needs the Tactics research". Staff a University, study Tactics, then the order is accepted.
