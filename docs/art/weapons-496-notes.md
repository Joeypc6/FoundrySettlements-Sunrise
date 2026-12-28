# Notes for the weapon sprites (#496)

What we looked at before drawing the ten melee weapons and three bows again, and what each lesson changed. We looked at
gallery pictures and pages only. No mod file was opened, and no pixel of a mod or of vanilla is in our sprites: every
one is a sign in a map in `tools/weapon_shapes.py`. The sheet is `docs/art/weapons-496.png`.

**Shape first, then shading.** Blockbench's [style guide](https://www.blockbench.net/wiki/guides/minecraft-style-guide/)
starts from a silhouette that reads without colour. Our old set failed there: axe, breach axe and club were nearly the
same blob. So each weapon was first drawn as an outline and compared at true size with the nine others and with vanilla.
`tools/tests/test_weapon_sprites.py` keeps any two of them at least 20 pixels apart.

**One shape per weapon, one ramp per material.** [Basic Weapons](https://modrinth.com/mod/basicweapons) and vanilla both
draw one shape and give it each material's colours. A player learns "axe" once and "gold" once. Ours work the same way,
and a new material gets its ramp from the colours of its ingot.

**Few colours, strong contrast.** Vanilla's iron sword uses eleven colours and goes from near black to pure white.
[Faithful's guide](https://docs.faithfulpack.net/pages/textures/f32-texturing-guidelines) and a
[pixel art primer](https://gist.github.com/Pomi108/2257f47eb42350ba39fc6ec32548448c) say the same: smooth metal is a
short ramp with big steps. Our old steel stopped at a light grey and looked like stone. Each metal now has two outline
colours and six fills, and the brightest is almost white.

**Light from the top left, outline included.** In vanilla the outline is lighter on the lit side and nearly black on the
other. We do the same with two outline colours, and never draw a ring of light around the middle ("pillow shading").

**Hues shift along the ramp.** Vanilla gold goes from brown orange shadows to lemon light, not from dark yellow to light
yellow; [this tutorial](https://www.planetminecraft.com/blog/tutorial-palettes-and-hue-shifting/) explains why. Jade now
goes from blue green to mint, uranium from olive to lime and plasteel from navy to ice.

**Steel between iron and plasteel.** Our first steel was a neutral grey with a white edge, and at true size it was iron.
Vanilla's iron has no hue at all, so steel is now slate blue in every tone, its middle is darker, and only a few pixels
come near white. The sheet's true-size rows put it between iron and plasteel to compare without labels.

**Bands, not noise.** [Jappa](https://minecraft.net/article/try-new-minecraft-textures) describes the current vanilla
look as one consistent set of rules. Diagonal blades are bands along the blade. Our old script worked out stripes by
formula and got zigzags. Every pixel is now placed by hand.

**Weapons differ by proportion.** [Simply Swords](https://modrinth.com/mod/simply-swords) tells its swords apart by blade
width, guard and grip. Hence the knife has no guard, the gladius a broad blade with a wooden guard and ball pommel, the
longsword a narrow blade with a long grip and wide metal guard. The
[ikwa](https://en.wikipedia.org/wiki/Iklwa) had a long broad blade on a short shaft. Ours is a leaf: both edges run out
into the socket, as a flat heel made it a trowel, and a bright ridge runs down the middle.

**Long weapons have small heads.** [Spartan Weaponry](https://modrinth.com/mod/spartan-weaponry-unofficial),
[Epic Knights](https://modrinth.com/mod/epic-knights-shields-armor-and-weapons) and vanilla's
[spear](https://minecraft.wiki/w/Spear) use a thin shaft and a small head. Without barbs ours was a trimmed vanilla spear,
so it has two swept-back barbs with a gap to the neck. Vanilla also keeps a second, longer picture of its spear for the
hand. Ours does the same: the script lengthens the shaft of the same map by twelve steps, so nothing is drawn twice.

**Heavy heads need faces.** Vanilla's [mace](https://minecraft.wiki/w/Mace) is a block with a light and a dark side. The
warhammer is one long block across the shaft. Its tones step from a lit striking face to a dark back, and no seam cuts it
in two.

**Spikes need air.** A mace with spikes inside vanilla's outline is vanilla's mace at true size. Ours has a small ball and
eight spikes with gaps between them. Each spike has a bright tip and a darker root, so ball and spikes stay apart in one
colour. Its outline differs from vanilla's by 26 pixels, against 12 before.

**A cudgel is wood.** A metal head with dots read as a seed or an acorn. The club is now wood from grip to crown, wider at
the top, and shows its material in a cap and one band with bare wood between them.

**Axes hang across the shaft.** [Dungeons-style](https://modrinth.com/mod/mcdw) and
[Take's Armory](https://modrinth.com/mod/takesarmory) axes read because the edge stands clear of the shaft. The axe has a
bearded blade on one side and the shaft end above it. The breach axe has a blade twice as large and a spike behind.

**Bows differ by limbs and tips.** [Dungeons Weaponry](https://modrinth.com/mod/dungeons-weaponry) changes the limb
line, not only the colour. The short bow is a small D, the recurve bow bends back into horn hooks, the greatbow has thick
dark limbs that reach the corners. Over the three pull frames the limbs close, the string goes back and the arrow goes
with it, as in vanilla. The string is grey: our old cream one read as part of the wood.
