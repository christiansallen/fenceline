# Fenceline's app icon: a 2x2 corner of the board with one square claimed and walled off.
# nsh makes the favicon and home-screen sizes from the 1024 px PNG this writes.
# Run: python3 scripts/icon.py app/assets/icon.png (needs Pillow)
import sys
from PIL import Image, ImageDraw

S = 1024 * 4  # drawn large, then scaled down for smooth edges
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
u = S / 1024
slate, tile, pink, bone = "#112f2c", "#1f4a44", "#f48067", "#fbe6a0"
d.rounded_rectangle([0, 0, S - 1, S - 1], radius=224 * u, fill=slate)
pad, gap, r = 168 * u, 104 * u, 64 * u
cell = (S - 2 * pad - gap) / 2
def box(row, col):
    x = pad + col * (cell + gap)
    y = pad + row * (cell + gap)
    return [x, y, x + cell, y + cell]
for row in range(2):
    for col in range(2):
        d.rounded_rectangle(box(row, col), radius=r, fill=pink if (row, col) == (0, 0) else tile)
# Walls in the gaps on the claimed square's right and bottom sides.
w = 30 * u
mid = pad + cell + gap / 2
d.rounded_rectangle([mid - w, pad - 8 * u, mid + w, pad + cell + 8 * u], radius=w, fill=bone)
d.rounded_rectangle([pad - 8 * u, mid - w, pad + cell + 8 * u, mid + w], radius=w, fill=bone)
out = img.resize((1024, 1024), Image.LANCZOS)
out.save(sys.argv[1])
