import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MODELS = ROOT / 'assets/foundry_settlements/models/block'
SHAPES = ROOT / 'data/foundry_settlements/sunrise/block'
NAMES = ('feed_trough', 'feeding_spot', 'animal_sleeping_spot', 'boss_remains_dragon', 'boss_remains_wither', 'boss_remains_warden')


def read(path):
    return json.loads(path.read_text(encoding='utf-8'))


def default_uv(side, low, high):
    (x0, y0, z0), (x1, y1, z1) = low, high
    return {
        'up': (x0, z0, x1, z1), 'down': (x0, 16 - z1, x1, 16 - z0),
        'north': (16 - x1, 16 - y1, 16 - x0, 16 - y0), 'south': (x0, 16 - y1, x1, 16 - y0),
        'west': (z0, 16 - y1, z1, 16 - y0), 'east': (16 - z1, 16 - y1, 16 - z0, 16 - y0),
    }[side]


def covered(boxes, x, y, z):
    return any(b[0] <= x <= b[3] and b[1] <= y <= b[4] and b[2] <= z <= b[5] for b in boxes)


class BlockModels(unittest.TestCase):
    def test_every_face_reads_inside_its_texture(self):
        for name in NAMES:
            for part in read(MODELS / f'{name}.json')['elements']:
                for side, face in part['faces'].items():
                    uv = face.get('uv', default_uv(side, part['from'], part['to']))
                    self.assertTrue(all(0 <= value <= 16 for value in uv), f'{name} {side} {part["from"]} {uv}')

    def test_the_outline_turns_with_the_block_and_covers_its_wood_and_hay(self):
        for name in ('feed_trough', 'feeding_spot'):
            shapes = read(SHAPES / f'{name}.json')['shapes']
            self.assertEqual(shapes['properties'], ['facing'])
            parts = [p for p in read(MODELS / f'{name}.json')['elements'] if p['faces']['up']['texture'] != '#iron']
            for quarters, facing in enumerate(('north', 'east', 'south', 'west')):
                boxes = [[value * 16 for value in box] for box in shapes['values'][facing]]
                corners = []
                for part in parts:
                    for x, z in ((part['from'][0], part['from'][2]), (part['to'][0], part['to'][2])):
                        for _ in range(quarters):
                            x, z = 16 - z, x
                        corners += [(x, part['from'][1], z), (x, part['to'][1], z)]
                self.assertTrue(all(covered(boxes, *corner) for corner in corners), f'{name} {facing}')
                for axis in range(3):
                    self.assertEqual(min(box[axis] for box in boxes), min(corner[axis] for corner in corners), f'{name} {facing}')
                    self.assertEqual(max(box[axis + 3] for box in boxes), max(corner[axis] for corner in corners), f'{name} {facing}')


if __name__ == '__main__':
    unittest.main()
