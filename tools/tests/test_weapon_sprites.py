import itertools
import json
import os
import unittest
from pathlib import Path

from PIL import Image

from tools.make_weapon_sprites import ASSETS, BOWS, LONG, MATERIALS, OUT, WEAPONS, bow, in_hand, material_weapon, palette_from

VANILLA = Path(os.environ.get('SUNRISE_TEST_RESOURCES', 'missing')) / 'assets/minecraft/textures/item'

LIGHT = lambda c: 299 * c[0] + 587 * c[1] + 114 * c[2]


def silhouette(image):
    return {(x, y) for y in range(16) for x in range(16) if image.getpixel((x, y))[3]}


def sprites():
    for material in MATERIALS:
        for name in WEAPONS:
            yield f'{material}_{name}', material_weapon(material, name)
            if name in LONG:
                yield f'{material}_{name}_in_hand', in_hand(material_weapon(material, name), LONG[name])
    for frame in BOWS:
        yield frame, bow(frame)


class WeaponSprites(unittest.TestCase):
    def test_the_script_draws_the_shipped_pixels(self):
        for name, image in sprites():
            shipped = Image.open(OUT / f'{name}.png').convert('RGBA')
            self.assertEqual(shipped.tobytes(), image.tobytes(), name)

    def test_sprites_have_hard_pixels_and_few_colours(self):
        for name, image in sprites():
            pixels = image.tobytes()
            texels = {pixels[i:i + 4] for i in range(0, len(pixels), 4)}
            self.assertLessEqual({texel[3] for texel in texels}, {0, 255})
            self.assertLessEqual(len(texels), 17, name)

    def test_ten_silhouettes_tell_the_weapons_apart(self):
        shapes = {name: silhouette(material_weapon('steel', name)) for name in WEAPONS}
        self.assertEqual(len(shapes), 10)
        for (one, a), (other, b) in itertools.combinations(shapes.items(), 2):
            self.assertGreaterEqual(len(a ^ b), 20, f'{one} and {other}')

    @unittest.skipUnless(VANILLA.is_dir(), 'vanilla 26.3 textures not present')
    def test_no_silhouette_is_vanillas(self):
        """The mace shares the most with a vanilla weapon by its nature, so its spikes have to leave vanilla's head."""
        tools = [Image.open(path).convert('RGBA') for kind in ('sword', 'axe', 'spear', 'pickaxe', 'shovel', 'hoe') for path in VANILLA.glob(f'*_{kind}.png')]
        self.assertGreater(len(tools), 30)
        tools += [Image.open(VANILLA / f'{name}.png').convert('RGBA') for name in ('mace', 'trident')]
        for name in WEAPONS:
            own = silhouette(material_weapon('steel', name))
            nearest = min(len(own ^ silhouette(tool)) for tool in tools)
            self.assertGreaterEqual(nearest, {'mace': 24}.get(name, 16), name)

    def test_a_long_weapon_keeps_its_head_and_gets_more_shaft_in_the_hand(self):
        for name, steps in LONG.items():
            for material in MATERIALS:
                icon = Image.open(OUT / f'{material}_{name}.png').convert('RGBA')
                hand = Image.open(OUT / f'{material}_{name}_in_hand.png').convert('RGBA')
                self.assertEqual(hand.size, (32, 32))
                self.assertEqual(hand.crop((18, 0, 32, 12)).tobytes(), icon.crop((2, 0, 16, 12)).tobytes(), 'the same head')
                self.assertEqual(hand.getbbox(), (16 - steps, 0, 32, 16 + steps))
                shaft = [sum(hand.getpixel((x, y))[3] > 0 for x in range(32)) for y in range(12, 15 + steps)]
                self.assertEqual(set(shaft), {3}, 'the shaft has no gap and no step')
                model = json.loads((ASSETS / f'items/{material}_{name}.json').read_text(encoding='utf-8'))['model']
                self.assertEqual(model['property'], 'minecraft:display_context')
                self.assertEqual([case['when'] for case in model['cases']], [['gui', 'ground', 'fixed', 'on_shelf']], "as vanilla's spears")
                self.assertEqual(model['cases'][0]['model']['model'], f'foundry_settlements:item/{material}_{name}')
                self.assertEqual(model['fallback']['model'], f'foundry_settlements:item/{material}_{name}_in_hand')

    def test_the_outline_is_lit_from_the_upper_left(self):
        """Every metal edge open to the lower right is an outline, and the outline there is the darker one."""
        for name, shape in WEAPONS.items():
            rows = shape.split()
            at = lambda x, y: rows[y][x] if 0 <= x < 16 and 0 <= y < 16 else '.'
            for y, x in itertools.product(range(15), range(15)):
                if at(x, y) in '123456' and '.' in (at(x + 1, y), at(x, y + 1)):
                    self.fail(f'{name}: fill at {x},{y} has no outline below or to its right')
        for material, ramp in MATERIALS.items():
            self.assertLess(LIGHT(ramp[0]), LIGHT(ramp[1]), material)
            self.assertEqual(list(ramp[2:]), sorted(ramp[2:], key=LIGHT), material)
            self.assertGreater(LIGHT(ramp[-1]) - LIGHT(ramp[0]), 150_000, f'{material}: vanilla-like contrast')

    def test_a_pull_draws_the_nock_back_and_bends_the_limbs(self):
        for name in ('short_bow', 'recurve_bow', 'greatbow'):
            heads, nocks, strings = [], [], []
            for pull in range(3):
                rows = BOWS[f'{name}_pulling_{pull}'].split()
                heads.append(next(i for i in range(16) if rows[i][i] == 'x'))
                nocks.append(max(i for i in range(16) if rows[i][i] in 'bc'))
                strings.append({(x, y) for y in range(16) for x in range(16) if rows[y][x] == 's'})
            self.assertEqual([b - a for a, b in zip(heads, heads[1:])], [1, 1], name)
            self.assertEqual([b - a for a, b in zip(nocks, nocks[1:])], [1, 1], name)
            self.assertEqual({nock - head for head, nock in zip(heads, nocks)}, {nocks[0] - heads[0]}, 'the arrow keeps its length')
            rest = {(x, y) for y, row in enumerate(BOWS[name].split()) for x, sign in enumerate(row) if sign == 's'}
            for before, after in itertools.pairwise([rest, *strings]):
                self.assertNotEqual(before, after, name)
            for string in (rest, *strings):
                self.assertEqual(string, {(y, x) for x, y in string}, f'{name}: the string is even about the aiming line')

    def test_the_bows_differ_from_each_other(self):
        shapes = {name: silhouette(bow(name)) for name in ('short_bow', 'recurve_bow', 'greatbow')}
        for (one, a), (other, b) in itertools.combinations(shapes.items(), 2):
            self.assertGreaterEqual(len(a ^ b), 30, f'{one} and {other}')

    def test_every_material_holds_a_shape_the_same_way(self):
        for name in [*WEAPONS, *(f'{long}_in_hand' for long in LONG)]:
            poses = [json.loads((ASSETS / f'models/item/{material}_{name}.json').read_text(encoding='utf-8')).get('display') for material in MATERIALS]
            self.assertTrue(all(pose == poses[0] for pose in poses), name)

    def test_a_ramp_from_an_ingot_runs_dark_to_light(self):
        for material in ('steel', 'plasteel', 'uranium', 'jade'):
            ramp = palette_from(Image.open(OUT / f'{material}.png'))
            self.assertEqual(len(ramp), 8)
            self.assertEqual(list(ramp), sorted(ramp, key=LIGHT), material)


if __name__ == '__main__':
    unittest.main()
