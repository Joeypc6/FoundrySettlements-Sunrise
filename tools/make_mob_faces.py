"""What the game's own skins show of each mob src/engine/mob_wounds.rs marks, adult and young.

python tools/make_mob_faces.py <dir>            writes src/engine/mob_skins.rs and tests/fixtures/mob_boxes.json
python tools/make_mob_faces.py <dir> --check    writes nothing: both must be up to date and every place must be right

<dir> holds the game's own extracted entity-models.json and assets/. Every wound place of every kind is checked against
the skin on all sixteen seeds, and the check itself against the places it must refuse. Safe to run again: same bytes."""
import json
import sys

from mob_marks import SIZES, Body, plan, rows, share
from mob_models import CODES, OVERLAYS, PARTS, ROOT, Models, model_parts

TABLE = ROOT / 'src/engine/mob_skins.rs'
BOXES = ROOT / 'tests/fixtures/mob_boxes.json'
ON = {'front': 'Front', 'right': 'Side', 'left': 'Side', 'top': 'Top'}


def bodies(models):
    """(name, body) of all there are: a sheep also under its wool."""
    for kind, shape, young in models.bodies():
        for shorn in (True, False) if kind == 'sheep' else (True,):
            yield f'{kind}{"_baby" if young else ""}{"" if shorn else " in wool"}', Body(models, kind, shape, young, shorn)


# ---- the table -----------------------------------------------------------------------------------


def entry(skin):
    quad = lambda at: '[' + ', '.join(str(int(v)) for v in at) + ']'
    pair = lambda marks: '[' + ', '.join(quad(at) for _, at in marks) + ']'
    blank = sorted(b for b in skin.paint.blank if b[0] not in OVERLAYS)
    used = {(c.part, c.nth) for c in skin.shape.parts.values()}
    faces = []
    for (part, nth, axis, sign), face in sorted(skin.paint.faces.items()):
        if (part, nth) in used and not face.all():
            lines = ', '.join(str(sum(1 << i for i, on in enumerate(row) if on)) for row in face)
            faces.append(f'        Face {{ part: "{part}", nth: {nth}, axis: {axis}, sign: {sign}, across: {face.shape[1]}, rows: &[{lines}] }},\n')
    out = f'    Skin {{ layer: "{skin.layer}", eyes: ({ON[skin.eyes[0][0]]}, {pair(skin.eyes)}), ears: {pair(skin.ears)}, horned: {str(skin.horns).lower()},\n'
    out += '        blank: &[' + ', '.join(f'("{part}", {nth})' for part, nth in blank) + '],'
    return out + (' faces: &[\n' + ''.join(faces) + '    ] },\n' if faces else ' faces: &[] },\n')


def table(found):
    skins = {skin.layer: skin for _, body in found for skin in body.skins}
    return ('//! Made by `tools/make_mob_faces.py` from the game\'s models and skins: the eyes, ears and painted texels of each model layer.\n\n'
            'use super::mob_face::{\n    Face,\n    On::{Front, Side, Top},\n    Skin,\n};\n\n'
            '#[rustfmt::skip]\npub(super) static SKINS: &[Skin] = &[\n' + ''.join(entry(s) for s in skins.values()) + '];\n')


def boxes(found):
    """The boxes the marks of each body lie on and the texels of its eyes, for the tests of mob_wounds.rs."""
    plain = lambda values: [round(float(v), 3) + 0.0 for v in values]
    out = {}
    for name, body in found:
        cubes, names = [], {}
        for on, cube in body.parts.items():
            box = [cube.skin.layer, cube.part, cube.nth, plain(cube.box[0]), plain(cube.box[1]), [plain(turn) for turn in cube.rest]]
            if box not in cubes:
                cubes.append(box)
            names[on] = cubes.index(box)
        out[name] = {'kind': body.kind, 'woolly': body.woolly, 'eyes': [[list(t) for t in at] for _, at in body.skin.eye_texels], 'names': names, 'boxes': cubes}
    lines = ',\n'.join(f'{json.dumps(name)}: {json.dumps(body, separators=(",", ":"))}' for name, body in out.items())
    return '{\n' + lines + '\n}\n'


# ---- the check -----------------------------------------------------------------------------------


def misses_eye(texels, area, at):
    """Frost lies on `area`, a wound on two texels each way from `at`: both must lie on the eye."""
    in_area = [t for t in texels if area[0] <= t[0] < area[0] + area[2] and area[1] <= t[1] < area[1] + area[3]]
    in_wound = [t for t in texels if 0 <= t[0] - at[0] < 2 and 0 <= t[1] - at[1] < 2]
    wide, high = (min(len({t[i] for t in texels}), 2) for i in (0, 1))
    return len(in_area) < len(texels) or len(in_wound) < min(wide * high, len(texels))


def bare(cube, grid, canvas):
    """Less than half of a wound would lie on painted skin."""
    return share(cube, grid, canvas) < 0.5 * canvas[2] * canvas[3] - 0.01


def overlap(leg, foot):
    return min(leg[1], foot[1]) - max(leg[0], foot[0]) > 1e-3


def problems(name, body):
    """What is wrong with the places of the wounds of a body, in words."""
    out = []
    for part in plan(body.kind):
        on, cube = body.find(part)
        if part == 'tail' and not cube:
            continue  # A chicken's and a strider's model has none.
        if not cube:
            out.append(f'{name} {part}: no box')
            continue
        if (cube.part, cube.nth) in cube.skin.paint.blank:
            out.append(f'{name} {part}: on a box no skin paints')
        for seed in range(16):
            found = body.place(part, seed)
            if not found:
                out.append(f'{name} {part}: no place')
                break
            *_, limb, at = found
            if bare(cube, at.grid, at.canvas(bool(limb))):
                out.append(f'{name} {part} seed {seed}: on bare texels at {at.at}')
            if part.endswith(('eye', 'sensor')) and misses_eye(body.skin.eye_texels['left' in part][1], at.area, at.at):
                out.append(f'{name} {part} seed {seed}: off the eye, at {at.at}')
            if limb and part.endswith('leg'):
                foot = body.place(part[:-3] + 'foot', seed)[4]
                x, y, w, h = at.canvas(True)
                if at.area[1] + at.area[3] > 1 and (overlap((at.area[1], at.area[1] + at.area[3]), (foot.area[1], foot.area[1] + foot.area[3])) or overlap((y, y + h), (foot.area[1], foot.area[1] + foot.area[3]))):
                    out.append(f'{name} {part} seed {seed}: on the rows of the foot')
    return out


# Places a judge refused, and why: they were an adult's, scaled to the young head. (side, right area, left area)
REFUSED_EYES = {
    'fox_baby': ((0, 3, 2, 1), (4, 3, 2, 1)), 'horse_baby': ((4, 1, 3, 1), (2, 1, 3, 1)), 'donkey_baby': ((4, 1, 3, 1), (2, 1, 3, 1)),
    'mule_baby': ((4, 1, 3, 1), (2, 1, 3, 1)), 'hoglin_baby': ((0, 4, 1, 1), (9, 4, 1, 1)), 'zoglin_baby': ((0, 4, 1, 1), (9, 4, 1, 1)),
    'turtle_baby': ((2, 1, 1, 1), (0, 1, 1, 1)), 'armadillo_baby': ((2, 1, 2, 1), (0, 1, 2, 1)), 'panda_baby': ((1, 2, 1, 1), (5, 2, 1, 1)),
}
REFUSED_EARS = {'skeleton_horse': ('left_ear', 'right_ear'), 'skeleton_horse_baby': ('left_ear', 'right_ear'), 'zombified_piglin': ('right_ear',), 'zombified_piglin_baby': ('right_ear_r1',)}
# The rows of leg and foot on the three-row front leg of an armadillo.
REFUSED_ROWS = ((0, 3), (1, 3))


def refuses(found):
    """What the check would let pass of the places it must refuse."""
    out = []
    for name, areas in REFUSED_EYES.items():
        for (_, texels), area in zip(found[name].skin.eye_texels, areas):
            if not misses_eye(texels, area, area[:2]):
                out.append(f'{name}: an eye at {area}')
    for name, ears in REFUSED_EARS.items():
        out += [f'{name}: {ear}' for ear in ears if (ear, 0) not in found[name].skin.paint.blank]
    if not overlap(*REFUSED_ROWS) or overlap(rows('Any', True, False, 3.0), rows('Foot', True, False, 3.0)):
        out.append('a leg of three rows')
    return out


def main():
    args = [a for a in sys.argv[1:] if a != '--check']
    assert len(args) == 1, __doc__
    found = list(bodies(Models(args[0])))
    made = {TABLE: table(found), BOXES: boxes(found)}
    wrong = [p for name, body in found for p in problems(name, body)] + [f'the check passes {what}' for what in refuses(dict(found))]
    if '--check' in sys.argv:
        wrong += [f'{path.name} is out of date' for path, text in made.items() if not path.exists() or path.read_text(encoding='utf-8') != text]
    else:
        for path, text in made.items():
            path.write_text(text, encoding='utf-8', newline='\n')
            print(path.relative_to(ROOT), len(text))
    print(*wrong, sep='\n')
    print(len(found), 'bodies,', sum(len(plan(b.kind)) for _, b in found) * 16, 'places,', len(wrong), 'wrong')
    sys.exit(bool(wrong))


if __name__ == '__main__':
    main()
