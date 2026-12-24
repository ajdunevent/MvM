#!/usr/bin/env python3
"""Regenerates data/game from a checkout of https://gitlab.com/neopar/mvm.

Needs inkscape, rsvg-convert and python3-pil.
Usage: build-aux/import-assets.py /path/to/mvm
"""
import json
import pathlib
import shutil
import subprocess
import sys

from PIL import Image

src = pathlib.Path(sys.argv[1])
pack_src = src / 'data/levelpacks/machines-vs-machines'
built = src / 'data/lpbuild/machines-vs-machines'
gfx = src / 'app/graphics'
out = pathlib.Path(__file__).resolve().parent.parent / 'data/game'
BOARD_WIDTH = 3072

if out.exists():
    shutil.rmtree(out)
for d in ('levels', 'boards', 'previews', 'towers', 'enemies', 'sounds', 'ui', 'tutorial'):
    (out / d).mkdir(parents=True)


def svg(path, dest, width):
    subprocess.run(['rsvg-convert', '-w', str(width), '-a', '-o', str(dest), str(path)], check=True)


for name in ('levelpack.json',):
    shutil.copy(built / name, out / name)
shutil.copy(built / 'towers/towers.json', out / 'towers.json')
shutil.copy(built / 'enemies/enemies.json', out / 'enemies.json')

n = 1
while (pack_src / f'level{n}').exists():
    shutil.copy(pack_src / f'level{n}/level.json', out / f'levels/level{n}.json')
    png = out / f'boards/level{n}.png'
    subprocess.run(['inkscape', '--export-area-page', '--export-type=png', f'--export-width={BOARD_WIDTH}',
                    '-o', str(png), str(pack_src / f'level{n}/board.svg')], check=True, capture_output=True)
    Image.open(png).convert('RGB').save(out / f'boards/level{n}.jpg', quality=88)
    png.unlink()
    Image.open(built / f'level{n}/board-preview.png').convert('RGB').save(out / f'previews/level{n}.jpg', quality=88)
    n += 1

for f in (built / 'towers').iterdir():
    if f.suffix in ('.png', '.wav'):
        shutil.copy(f, out / 'towers' / f.name)
for f in (built / 'enemies').iterdir():
    if f.suffix in ('.png', '.wav'):
        shutil.copy(f, out / 'enemies' / f.name)
for f in (built / 'sounds').iterdir():
    shutil.copy(f, out / 'sounds' / f.name)

pack = json.load(open(built / 'levelpack.json'))
svg(pack_src / 'machines-vs-machines.svg', out / 'title.png', 1600)
for diff in ('easy', 'medium', 'hard'):
    svg(pack_src / f'finish-{diff}.svg', out / f'finish-{diff}.png', 2048)

icons = ['1x-button', '1x-button-pushed', '2x-button', '2x-button-pushed', 'dark-star', 'dollar', 'heart',
         'levels-view-button', 'lock', 'main-menu-button', 'pause-button', 'pause-button-pushed', 'play-button',
         'play-button-pushed', 'reset-button', 'selection-rectangle', 'settings', 'sound-off-button',
         'sound-off-button-pushed', 'sound-on-button', 'sound-on-button-pushed', 'sound-settings', 'star',
         'star-fail', 'three-stars-0', 'three-stars-1', 'three-stars-2', 'three-stars-3', 'tower-info',
         'trashcan', 'difficulty-selector', 'credits', 'license']
for i in icons:
    svg(gfx / f'{i}.svg', out / f'ui/{i}.png', 256)
ours = pathlib.Path(__file__).resolve().parent / 'tutorial'
for i in range(1, 7):
    name = f'tutorial-{i}.svg'
    svg(ours / name if (ours / name).exists() else gfx / name, out / f'tutorial/tutorial-{i}.png', 2048)
for i in ('donate', 'close-button', 'close-button-pushed', 'restore-button', 'restore-button-pushed',
          'unfullscreen-button', 'unfullscreen-button-pushed'):
    svg(pathlib.Path(__file__).resolve().parent / f'ui/{i}.svg', out / f'ui/{i}.png', 256)
shutil.copy(gfx / 'notification@30.png', out / 'ui/notification.png')
print('levels:', n - 1)
