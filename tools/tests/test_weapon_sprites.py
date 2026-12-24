import itertools
import unittest

from PIL import Image

from tools.make_weapon_sprites import MATERIALS, OUT, WEAPONS


def silhouette(image):
    return {(x, y) for y in range(16) for x in range(16) if image.getpixel((x, y))[3]}


class WeaponSprites(unittest.TestCase):
    def test_the_script_draws_the_shipped_pixels(self):
        for material, ramp in MATERIALS.items():
            for weapon in WEAPONS:
                name = f'{material}_{weapon.__name__}'
                shipped = Image.open(OUT / f'{name}.png').convert('RGBA')
                self.assertEqual(shipped.tobytes(), weapon(ramp).image().tobytes(), name)

    def test_sprites_have_hard_pixels_and_few_colours(self):
        for material, ramp in MATERIALS.items():
            for weapon in WEAPONS:
                pixels = weapon(ramp).image().tobytes()
                texels = {pixels[i:i + 4] for i in range(0, len(pixels), 4)}
                self.assertLessEqual({texel[3] for texel in texels}, {0, 255})
                self.assertLessEqual(len(texels), 17, f'{material}_{weapon.__name__}')

    def test_ten_silhouettes_tell_the_weapons_apart(self):
        shapes = {weapon.__name__: silhouette(weapon(MATERIALS['steel']).image()) for weapon in WEAPONS}
        self.assertEqual(len(shapes), 10)
        for (one, a), (other, b) in itertools.combinations(shapes.items(), 2):
            self.assertGreaterEqual(len(a ^ b), 16, f'{one} and {other}')


if __name__ == '__main__':
    unittest.main()
