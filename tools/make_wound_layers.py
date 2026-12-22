"""Generate flat wound decals and an optional external review sheet."""
from pathlib import Path
import sys
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / 'assets/foundry_settlements/textures/entity/citizen/wounds'
PATTERNS = {}

def pattern(name, rows, colors):
    PATTERNS[name] = (rows, colors)

pattern('frost_mild', ['11111111','11111111','11111111','11111111','11111111','11111111','21112111','.21..21.'], [(190,205,205),(162,182,187)])
pattern('frost_severe', ['11111111','11111111','11111111','11111111','11111111','11111111','21112111','.21..21.'], [(83,76,91),(157,177,181)])
pattern('infection_mild', ['..11....','.11224..','.12324..','..2244..','...44...'], [(204,126,110,70),(176,84,76,100),(158,64,60,130),(132,56,56,110)])
pattern('infection_severe', ['..1111..','.112224.','11233224','12333324','12333324','.2233244','..22244.','...444..'], [(212,128,110,120),(178,70,64,155),(156,46,46,200),(122,40,44,180)])
pattern('faint_mark', ['........','........','...11...','..1.....'], [(169,137,119)])
pattern('bandage_limb', ['........','11112222','11222211','22221111','22111122','11112222','........','........'], [(211,202,184),(193,183,165)])
pattern('bandage_limb_blood', ['........','11112222','11222211','22221111','22111133','11112223','........','........'], [(211,202,184),(193,183,165),(139,79,71)])
pattern('bandage_diagonal', ['......11','....1122','..112222','11222211','22221111','22111122','11112222','112222..'], [(211,202,184),(193,183,165)])
pattern('bandage_diagonal_blood', ['......11','....1122','..112222','11222211','22221111','22111133','11112223','112222..'], [(211,202,184),(193,183,165),(139,79,71)])

cut_shapes = [ ['...12...','..12....','.12.....','12......'], ['.12.....','..12....','...12...','....12..'], ['....12..','...12...','..12....','..1.....'] ]
burn_shapes = [ ['.111....','12221...','1221....','.11.....'], ['..111...','.12221..','..1221..','...11...'], ['.11.....','1221....','12221...','.111....'] ]
bleed_shapes = [ ['.111....','..2.....','..2.....','..2.....','...2....'], ['..111...','...2....','..2.....','..2.....','..2.....'], ['.111....','.2......','..2.....','..2.....','...2....','...2....'] ]
cloth_blood = [ ['..1.....','.121....','.2321...','12321...','12221...','.11.....'], ['.1......','121.....','1231....','.2321...','12321...','.1211...'], ['...1....','..121...','.1231...','.23321..','12321...','.121....'] ]
for i in range(3):
    pattern(f'cut_skin_{i}', cut_shapes[i], [(100,54,52),(165,111,103)])
    pattern(f'cut_cloth_{i}', cut_shapes[i], [(67,58,52),(156,129,108)])
    pattern(f'burn_mild_{i}', burn_shapes[i], [(158,105,91),(121,73,66)])
    pattern(f'burn_severe_{i}', burn_shapes[i], [(121,82,69),(66,57,53)])
    pattern(f'burn_cloth_{i}', burn_shapes[i], [(103,88,75),(65,59,54)])
    pattern(f'bleed_skin_{i}', bleed_shapes[i], [(100,54,52),(119,53,50)])
    pattern(f'bleed_cloth_{i}', cloth_blood[i], [(151,84,74,80),(122,62,55,170),(92,44,42,230)])

def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name, (rows, colors) in PATTERNS.items():
        im = Image.new('RGBA', (8, 8))
        for y, row in enumerate(rows):
            for x, value in enumerate(row):
                if value != '.':
                    color = colors[int(value) - 1]
                    im.putpixel((x, y), color if len(color) == 4 else (*color, 255))
        im.save(OUT / f'{name}.png')
    if len(sys.argv) > 1:
        sheet(sys.argv[1])

def sheet(path):
    canvas = Image.new('RGB', (1200, 1030), (216,210,199))
    draw = ImageDraw.Draw(canvas)
    for i, name in enumerate(PATTERNS):
        x, y = 15 + (i % 8) * 145, 20 + (i // 8) * 105
        im = Image.open(OUT / f'{name}.png')
        canvas.paste(im, (x, y), im)
        large = im.resize((64, 64), Image.Resampling.NEAREST)
        canvas.paste(large, (x + 15, y), large)
        draw.text((x, y + 68), name, fill=(40,35,32))
    for index, (label, shape, markings) in enumerate([
        ('front: nose, arm, leg', 'front', [('frost_mild',8,5,(9,5,11,8)),('cut_skin_0',2,12,(2,10,6,22)),('bandage_limb',10,22,(10,22,14,34))]),
        ('back: arms and legs', 'back', [('burn_mild_1',14,11,(14,10,18,22)),('bleed_skin_1',6,22,(6,22,10,34))]),
        ('quadruped: side', 'animal', [('frost_severe',6,25,(6,19,9,32)),('infection_severe',10,8,(6,7,25,20)),('cut_skin_2',11,9,(6,7,25,20))]),
    ]):
        body = Image.new('RGBA', (30,36))
        d = ImageDraw.Draw(body)
        if shape == 'animal':
            d.rectangle((6,7,24,19), fill=(167,142,118)); d.rectangle((1,5,8,13), fill=(167,142,118))
            for x in (6,11,18,23): d.rectangle((x,19,x+2,31),fill=(151,127,105))
        else:
            d.rectangle((6,2,13,9),fill=(177,145,117)); d.rectangle((6,10,13,21),fill=(165,132,104))
            for x in (2,14): d.rectangle((x,10,x+3,21),fill=(156,124,96))
            for x in (6,10): d.rectangle((x,22,x+3,33),fill=(150,118,92))
        for name,x,y,box in markings:
            im = Image.open(OUT / f'{name}.png')
            layer = Image.new('RGBA', body.size)
            layer.alpha_composite(im,(x,y))
            clipped = Image.new('RGBA', body.size)
            clipped.paste(layer.crop(box),box[:2])
            body.alpha_composite(clipped)
        x = 30 + index * 340
        canvas.paste(body,(x,530),body)
        big = body.resize((180,216),Image.Resampling.NEAREST)
        canvas.paste(big,(x+45,530),big)
        draw.text((x,755),label,fill=(40,35,32))
    for i,name in enumerate(('shirt','trousers','jacket')):
        box = (4,20,8,32) if name == 'trousers' else (20,20,28,32)
        im = Image.open(OUT.parent / f'garment_{name}.png').crop(box)
        x = 30 + i * 180
        canvas.paste(im,(x,810),im)
        big = im.resize((64,96),Image.Resampling.NEAREST)
        canvas.paste(big,(x+20,810),big)
        draw.text((x,910),name,fill=(40,35,32))
        sample = im.copy()
        decal = Image.open(OUT / f'{("cut_cloth_0", "bleed_cloth_1", "burn_cloth_2")[i]}.png')
        sample.alpha_composite(decal, (0, 2))
        canvas.paste(sample,(x+90,810),sample)
        marked = sample.resize((64,96),Image.Resampling.NEAREST)
        canvas.paste(marked,(x+105,810),marked)
        draw.text((x+90,910),('tear','stain','char')[i],fill=(40,35,32))
    draw.text((650, 800), 'Front and side: wraps, infected cut, stained shirt', fill=(40,35,32))
    for index, label in enumerate(('front', 'side')):
        body = Image.new('RGBA', (24, 36))
        d = ImageDraw.Draw(body)
        d.rectangle((8,2,15,9), fill=(177,145,117))
        d.rectangle((8,10,15,21), fill=(145,139,126))
        d.rectangle((4,10,7,21), fill=(156,124,96))
        d.rectangle((16,10,19,21), fill=(156,124,96))
        d.rectangle((8,22,15,33), fill=(105,101,93))
        if label == 'side':
            d.rectangle((8,2,15,9), fill=(164,132,108))
            d.rectangle((8,10,15,21), fill=(132,127,116))
        for name, pos, box in [('bandage_limb',(4,12),(4,10,8,22)), ('bandage_diagonal',(8,10),(8,10,16,22)), ('infection_mild',(16,13),(16,10,20,22)), ('cut_skin_0',(16,13),(16,10,20,22)), ('bleed_cloth_1',(8,16),(8,10,16,22))]:
            layer = Image.new('RGBA', body.size)
            layer.alpha_composite(Image.open(OUT / f'{name}.png'), pos)
            clipped = Image.new('RGBA', body.size)
            clipped.paste(layer.crop(box), box[:2])
            body.alpha_composite(clipped)
        x = 650 + index * 210
        canvas.paste(body, (x, 825), body)
        large = body.resize((144,216), Image.Resampling.NEAREST)
        canvas.paste(large, (x + 30, 810), large)
        draw.text((x, 1008), label, fill=(40,35,32))
    canvas.save(path)

if __name__ == '__main__':
    main()
