"""Props for arriving and leaving (arrive.py, leave.py): the box, the manhole, the portal,
the curtains... drawn the same way coming and going."""
import math

from engine import GROUND, Canvas
import props as P

# ---------------------------------------------------------------------- a cardboard box
def box(f, x, y, w=18, h=11, flaps=0.0, tape=True):
    """A cardboard box, its top-left at (x, y). `flaps` 0 shut .. 1 wide open."""
    f.rect(x, y, w, h, 'N')
    f.rect(x, y + h - 1, w, 1, 'n')
    f.rect(x, y, 1, h, 'n')
    if flaps <= 0:
        f.rect(x, y, w, 1, 'n')
        f.rect(x + w // 2, y, 1, 3, 'n')
        if tape:
            f.rect(x + w // 2 - 1, y, 3, 2, 'T')
        return
    half = w // 2
    if flaps < 0.6:  # flaps half up
        for i in range(3):
            f.rect(x + i, y - 1 - i, half - 2 * i, 1, 'Y')
            f.rect(x + half + i, y - 1 - i, half - 2 * i, 1, 'Y')
    else:  # flaps folded out to the sides
        for i in range(4):
            f.rect(x - 1 - i, y - 1 - i, 3, 1, 'Y')
            f.rect(x + w - 2 + i, y - 1 - i, 3, 1, 'Y')
    f.rect(x + 1, y, w - 2, 1, 'n')


# ---------------------------------------------------------------------- a manhole in the floor
def hole(f, cx, w, depth=2):
    """A dark round hole in the floor, centred on cx."""
    x = cx - w // 2
    f.rect(x + 1, GROUND, w - 2, depth, 'k')
    f.rect(x, GROUND, 1, 1, 'k')
    f.rect(x + w - 1, GROUND, 1, 1, 'k')
    f.rect(x + 1, GROUND - 1, w - 2, 1, 'g')


def lid(f, cx, y, w=16, edge=False):
    """A manhole lid: flat (`edge` False, seen from above at a slant) or standing on edge."""
    x = cx - w // 2
    if edge:
        f.rect(cx - 1, y, 2, w // 2, 'g')
        f.rect(cx - 1, y, 1, w // 2, 'G')
        return
    f.rect(x + 1, y, w - 2, 2, 'g')
    f.rect(x, y + 1, w, 1, 'g')
    for i in range(2, w - 2, 3):
        f.put(x + i, y, 'G')


# ---------------------------------------------------------------------- a portal
def portal(f, cx, cy, size, t):
    """A swirling purple portal standing on its edge, `size` 0..1 how far open."""
    if size <= 0:
        return
    rx, ry = max(1, int(7 * size)), max(1, int(11 * size))
    for y in range(-ry, ry + 1):
        for x in range(-rx, rx + 1):
            d = (x / rx) ** 2 + (y / ry) ** 2
            if d > 1:
                continue
            a = math.atan2(y, x) + t * 0.9 + d * 3
            c = 'P' if d > 0.7 else ('p' if math.sin(a * 2) > 0 else 'P') if d > 0.25 else 'b'
            f.put(cx + x, cy + y, c)


# ---------------------------------------------------------------------- balloons
BALLOON = ['.ZZZ.', 'ZWZZZ', 'ZZZZZ', 'ZZZZZ', '.ZZZ.']


def balloons(f, hand, t=0, rise=0, cols='ZBU'):
    """Three balloons on strings from `hand` (x, y)."""
    hx, hy = hand
    for i, (bx, by) in enumerate(((hx - 6, hy - 18), (hx, hy - 21), (hx + 5, hy - 17))):
        bob = (t + i * 2) // 3 % 2
        top = (bx + 2, by + 5 + bob - rise)
        P.balloon_string(f, (hx, hy - rise), top, t=t)
        f.art([r.replace('Z', cols[i]) for r in BALLOON], bx, by + bob - rise)


# ---------------------------------------------------------------------- stage curtains
def curtains(f, shut, t=0):
    """Red stage curtains: `shut` 0 drawn right back .. 1 closed across the middle."""
    reach = int(20 * shut)
    for side in (0, 1):
        for x in range(reach + 1):
            px = x if side == 0 else 39 - x
            c = 'm' if (x + t) % 4 == 0 else 'R'
            f.rect(px, 1, 1, 37, c)
    f.rect(0, 0, 40, 2, 'm')
    for x in range(0, 40, 4):
        f.rect(x, 2, 2, 1, 'm')


# ---------------------------------------------------------------------- a paper plane
PLANE = ['W...........', 'WWW.........', 'WGWWW.......', 'WGGGWWWW....', 'WWWWWWWWWWWW', '..GGGWWW....', '.....GW.....']


def plane(f, x, y, flip=False):
    """A paper plane, nose to the right (or left with `flip`), its top-left at (x, y)."""
    f.art(PLANE, x, y, flip=flip)


# ---------------------------------------------------------------------- a crescent moon
def moon(f, x, y, r=7):
    """A big crescent moon, its bounding box's top-left at (x, y)."""
    L = Canvas()
    L.disc(x + r, y + r, r, 'U')
    L.disc(x + r + 4, y + r - 2, r - 1, 'W')
    for py in range(L.h):
        for px in range(L.w):
            if L.px[py][px] == (255, 255, 255):
                L.px[py][px] = None
    f.blit(L)
    f.put(x + 3, y + r + 2, 'Y')
    f.put(x + 5, y + r + 4, 'Y')


# ---------------------------------------------------------------------- a sleeping bag
def sleeping_bag(f, x, y, w=20, h=7, zip_=1.0):
    """A blue sleeping bag lying on the floor, opening at the right; `zip_` how far the
    zip is done up."""
    f.rect(x + 1, y, w - 2, h, 'B')
    f.rect(x, y + 1, w, h - 2, 'B')
    f.rect(x + 2, y + h - 1, w - 4, 1, 'V')
    f.rect(x + w - 3, y, 2, h, 'V')
    if zip_ > 0:
        f.rect(x + 2, y + 2, int((w - 6) * zip_), 1, 'b')


# ---------------------------------------------------------------------- a spring
def spring(f, cx, top, bottom=GROUND):
    """A grey coil spring from `top` down to the floor."""
    h = max(2, bottom - top)
    for i in range(h):
        y = top + i
        if i % 2 == 0:
            f.rect(cx - 4, y, 9, 1, 'g')
        else:
            f.put(cx - 4 if i % 4 == 1 else cx + 4, y, 'G')


# ---------------------------------------------------------------------- a skateboard
def skateboard(f, x, y, flip=False):
    """Deck 14 wide at row y, wheels under it; nose up at the right end."""
    f.rect(x + 1, y, 12, 1, 'n')
    f.put(x, y - 1 if flip else y, 'n')
    f.put(x + 13, y if flip else y - 1, 'n')
    f.rect(x + 2, y + 1, 2, 1, 'k')
    f.rect(x + 10, y + 1, 2, 1, 'k')


# ---------------------------------------------------------------------- a bubble
def bubble(f, cx, cy, r):
    P.bubble_ring(f, cx, cy, r)


# ---------------------------------------------------------------------- a heap of earth
def mound(f, cx, h, w=None):
    """A heap of freshly dug earth on the floor, `h` rows high."""
    if h <= 0:
        return
    w = w or 6 + h * 2
    for i in range(h):
        rw = max(2, w - 2 * (h - 1 - i) * w // (2 * h + 1))
        f.rect(cx - rw // 2, GROUND - h + i, rw, 1, 'N' if i % 2 else 'n')
    f.put(cx - 2, GROUND - h, 'n')


def clods(f, cx, p, seed=3):
    """Lumps of earth flung up and out, p 0..1 along their flight."""
    for i, (vx, vy) in enumerate(((-6, -9), (5, -11), (-9, -6), (8, -7), (1, -12))):
        x = cx + vx * p * 1.6
        y = GROUND - 2 + vy * p * 2 + 14 * p * p
        f.rect(int(x), int(y), 2 if i % 2 else 1, 1, 'n' if i % 2 else 'N')


# ---------------------------------------------------------------------- a door
def door(f, x, open_=0.0, w=11, h=22):
    """A wooden door standing on the floor, `open_` 0 shut .. 1 open (swung towards us)."""
    y = GROUND - h
    f.rect(x - 1, y - 1, w + 2, h + 1, 'g')
    f.rect(x, y, w, h, 'k')
    dw = max(1, int(w * (1 - open_)))
    f.rect(x, y, dw, h, 'N')
    if dw > 3:
        f.rect(x + dw - 2, y + h // 2, 1, 2, 'U')
        f.rect(x + 2, y + 3, dw - 4, 6, 'n')
        f.rect(x + 2, y + 12, dw - 4, 6, 'n')


# ---------------------------------------------------------------------- a magician's hat
TOPHAT = ['..kkkkkkkkkk..', '..kkkkkkkkkk..', '..kkkkkkkkkk..', '..kkkkkkkkkk..', '..kkkkkkkkkk..', '..kkkkkkkkkk..',
          '..RRRRRRRRRR..', '..kkkkkkkkkk..', 'kkkkkkkkkkkkkk', 'gggggggggggggg']


def tophat(f, x, y, h=None):
    """A big black top hat, brim at the bottom, its top-left at (x, y); `h` crops the crown
    to that many rows above the band (for squashing)."""
    art = TOPHAT if h is None else TOPHAT[max(0, 6 - h):]
    f.art(art, x, y + (len(TOPHAT) - len(art)))


# ---------------------------------------------------------------------- a rolling shutter
def shutter(f, down, sign=None):
    """A grey shop shutter pulled down `down` rows from the top."""
    if down <= 0:
        return
    f.rect(2, 0, 36, 2, 'k')
    f.rect(3, 2, 34, down, 'g')
    for y in range(3, 2 + down, 2):
        f.rect(3, y, 34, 1, 'G')
    f.rect(3, 1 + down, 34, 1, 'k')
    if sign and down > 18:
        P.sign(f, 12, down - 16, sign, stick=False)


# ---------------------------------------------------------------------- a jetpack
def jetpack(f, x, y, flame=0):
    """Two little red tanks on its back showing at both sides, flames below when lit."""
    for tx in (x - 3, x + 17):
        f.rect(tx, y, 2, 7, 'R')
        f.rect(tx, y, 2, 1, 'G')
        f.rect(tx, y + 7, 2, 1, 'g')
        if flame:
            f.rect(tx, y + 8, 2, flame, 'F')
            f.put(tx + (flame % 2), y + 8 + flame, 'U')


# ---------------------------------------------------------------------- a parachute
def chute(f, cx, top, open_):
    """A parachute canopy centred on cx, its top at `top`; `open_` 0..1 how far it opened.
    A dome of red and white panels. Gives its bottom-left corner and width."""
    w = 6 + 2 * int(8 * open_)
    h = 2 + int(3 * open_)
    x = cx - w // 2
    for i in range(h):
        inset = (3, 1, 0, 0, 0)[i] if w > 8 else (1, 0, 0, 0, 0)[i]
        for c in range(x + inset, x + w - inset):
            f.put(c, top + i, 'R' if ((c - x) // 3) % 2 == 0 else 'U')
    f.rect(x, top + h - 1, w, 1, 'R')
    return x, top + h, w


# ---------------------------------------------------------------------- odds and ends
def clip_below(L, y):
    """Drops everything of a layer from row y down (into the floor, behind a box)."""
    for yy in range(max(0, y), L.h):
        L.px[yy] = [None] * L.w
    return L


PLANE_BIG = ['WW......................', 'WWWW....................', 'WGWWWW..................', 'WGGGWWWWW...............',
             'WGGGGGWWWWWWW...........', 'WWWWWWWWWWWWWWWWWWWWWWWW', '...GGGGGWWWWWWWW........', '.........GGWWW..........']


def big_plane(f, x, y, flip=False):
    f.art(PLANE_BIG, x, y, flip=not flip)


def stars(f, t, pts=((4, 4), (34, 8), (9, 13), (30, 2), (24, 14))):
    for i, (x, y) in enumerate(pts):
        if (t + i) % 3:
            f.put(x, y, 'U')
