"""A blocky world of its own: digging, a water-bucket landing, and the creatures that live there.

Only the idea is borrowed from block-building games: the blocks, tools and items are drawn
here in Clawd's own flat pixel style, with no creatures, textures or interface taken from
any game. Clawd wears a miner's hard hat for the digging ones.

Shared look: blocks are 8x8 faces lit from the top left (a light top edge and left
column, a dark bottom edge and right column) with a few specks of texture; tools are drawn
on the diagonal so that turning them by quarter turns keeps their edges crisp.
"""
import math

from engine import Canvas, GROUND, BX, BY, add, clawd, beats, rng
import props as P

# --------------------------------------------------------------------------- colours
# Shades between the engine's palette letters, for blocks and tools. Art strings use these
# characters, mapped through X (the palette letters keep their own meaning).
X = {
    '1': '#a7a397',  # stone between G and g
    '2': '#6c6962',  # stone, deep
    '3': '#b98257',  # dirt, light
    '4': '#4b2f21',  # dirt / bark, deepest
    '5': '#97d27a',  # grass / leaves, light
    'a': '#2f6a3c',  # leaves, deepest
    '7': '#b9844f',  # plank
    '8': '#3f8fae',  # gem, dark
    '9': '#c4862e',  # gold, dark
    'i': '#e3e1da',  # iron, light
    'q': '#f9f1dd',  # paper
    'h': '#2b282b',  # rock in the dark
    'c': '#4f9a3e',  # the green walker, mid
    'v': '#1c1a20',  # the tall one, black
}


def art(f, a, x, y, flip=False):
    f.art(a, int(x), int(y), flip=flip, cmap=X)


def C(c):
    """A colour by art character: a palette letter or one of X."""
    return X.get(c, c)


# --------------------------------------------------------------------------- blocks
S = 8  # a block's side
TEX = {
    'stone': ['GGGGGGG1', 'G111g111', 'G1111112', 'G1g11g12', 'G11111g2', 'Gg111112', 'G11g1112', '1g222222'],
    'dirt': ['333333N3', '3NNnNNNn', '3NNNNnNn', '3nNNNNNn', '3NNNnNNn', '3NnNNNNn', '3NNNNnNn', 'Nnnnnn4n'],
    'grass': ['55555E55', '5EEE5EEe', 'EeEEeEee', 'NeNnNeNn', '3NNNNnNn', '3NnNNNNn', '3NNNnNNn', 'Nnnnnn4n'],
}


def block(f, x, y, kind):
    art(f, TEX[kind], x, y)


def crack(f, x, y, stage):
    """Cracks spreading over a block face, stage 0 (none) to 4 (about to go)."""
    lines = [
        [(3, 3), (4, 3), (4, 4)],
        [(2, 2), (5, 4), (5, 5), (3, 2)],
        [(1, 1), (6, 5), (6, 6), (2, 4), (1, 5), (5, 2), (6, 1)],
        [(1, 6), (3, 5), (4, 6), (6, 3), (2, 6), (3, 1), (0, 2)],
    ]
    for pts in lines[:stage]:
        for dx, dy in pts:
            f.put(x + dx, y + dy, '#2c2a28')


def bits(f, x, y, kind, p, seed=1, count=6):
    """Chips flying off a block that just broke, p from 0 to 1, falling as they go."""
    r = rng(seed)
    cols = [C(c) for c in ''.join(TEX[kind]) if c not in '24n']
    for i in range(count):
        vx, vy = r.uniform(-7, 7), r.uniform(-9, -4)
        px, py = x + 4 + vx * p, y + 4 + vy * p + 14 * p * p
        f.rect(int(px), int(py), 2 if i % 3 == 0 else 1, 2 if i % 3 == 0 else 1, cols[(i * 5) % len(cols)])


# --------------------------------------------------------------------------- tools and items
# Drawn on the diagonal, the handle's end (where the hand is) at the bottom left, the head
# up and to the right. Quarter turns keep them crisp: see `tool`.
PICK = [
    '...SCCCC...',
    '..SC8888CC.',
    '.S8....88CC',
    '......7N8C8',
    '.....7N..C8',
    '....7N...88',
    '...7N.....8',
    '..7N.......',
    '.7N........',
    '7N.........',
    'n..........',
]


def tool(f, a, hand, turn=0, flip=False):
    """Holds a diagonal tool by the end of its handle at `hand`. turn: quarter turns
    clockwise (0 points it up and forward, 1 forward and down, -1 up and back over the
    shoulder, 2 down and back). flip mirrors it first (for Clawd facing left)."""
    rows = [r[::-1] for r in P.parse(a)] if flip else P.parse(a)
    h = len(rows)
    gx, gy = (len(rows[0]) - 1, h - 1) if flip else (0, h - 1)
    L = Canvas(60, 60)
    ox, oy = 20, 20
    L.art(rows, ox - gx, oy - gy, cmap=X)
    L = L.rot90(turn % 4, cx=ox + .5, cy=oy + .5)
    f.blit(L, int(hand[0]) - ox, int(hand[1]) - oy)


HAT = [
    '.....UUUUUU.....',
    '...UUUUUUUUUU...',
    '..UUyUUUUUUUUY..',
    '..UyUUUUUUUUUY..',
    'YYYYYYYYYYYYYYY9',
]
LAMP = ['.ii.', 'iWWi', 'iWWi']


def hard_hat(f, info, lamp=True, lit=False, dy=0, front=None):
    """The miner's hard hat on its head, lamp at the front (the side it faces, or the
    middle when it faces you)."""
    cx, top = info['head']
    x, y = int(round(cx - 8)), int(top) - 5 + dy
    art(f, HAT, x, y)
    if not lamp:
        return
    view = info.get('view', 'front')
    lx = x + 6 if view == 'front' else x + 11 if view.endswith('r') else x + 1
    if front is not None:
        lx = x + front
    art(f, LAMP, lx, y + 1)
    if lit:
        f.put(lx + 1, y + 2, 'U')
        f.put(lx + 2, y + 2, 'U')


def hatted(f, lit=False, hat_dy=0, **kw):
    """Clawd in the hard hat, its arms in front of the hat (a raised arm crosses it).
    Takes clawd()'s arguments; gives its info."""
    L = Canvas()
    info = clawd(L, **kw)
    hard_hat(f, info, lit=lit, dy=hat_dy)
    f.blit(L)
    return info


def sparkle(f, x, y, k):
    """One twinkle: a dot, a small cross, a big cross, a dot."""
    s = k % 4
    if s == 0:
        f.put(x, y, 'W')
    elif s == 1:
        f.art(['.U.', 'UWU', '.U.'], x - 1, y - 1)
    elif s == 2:
        f.art(['..U..', '..W..', 'UWWWU', '..W..', '..U..'], x - 2, y - 2)


def walk_legs(s):
    return (1, 0, 1, 0) if s else (0, 1, 0, 1)


# --------------------------------------------------------------------------- swinging the pickaxe
# One swing in four frames: wind up over the shoulder, swing through, hit, come back.
SWING = (('up', -1), ('high', 0), ('mid', 1), ('high', 0))


def miner(f, x, phase=None, y=BY, eyes=None, lit=False, a=None, view='q2r', ra='side', turn=None, **kw):
    """Clawd in its hard hat with the pickaxe (or tool `a`). phase: a SWING frame (0-3),
    or None for holding it in `ra` turned `turn` quarter turns. Gives clawd()'s info."""
    a = PICK if a is None else a
    if phase is not None:
        ra, turn = SWING[phase]
        x += 1 if phase == 2 else 0
        eyes = eyes or ('squint' if phase == 2 else 'focus')
    info = hatted(f, lit=lit, x=x, y=y, view=view, ra=ra, eyes=eyes or 'normal', **kw)
    if turn is not None:
        tool(f, a, info['rh'], turn, flip=view.endswith('l'))
    return info


def impact(f, x, y, k, c='G'):
    """Where the tool bites: a flash and a puff of dust."""
    f.art(['W.W', '.W.', 'W.W'] if k % 2 else ['.U.', 'UWU', '.U.'], x - 1, y - 1)
    f.put(x - 3, y + 1, C(c))
    f.put(x + 2, y - 3, C(c))


# --------------------------------------------------------------------------- digging straight down
GY = 28  # the ground's top in this scene


def dig_down(f, t, n):
    """Digs straight down under its own feet: the blocks give way, it hangs in the air
    for a moment and drops into the pit, and the pickaxe it let go of comes tumbling
    down onto its hat. Bonk. The pickaxe ends up stuck in the grass beside the pit."""
    k = t % n
    hole = k >= 10
    y0 = GY - 15  # its body's top, standing on the ground
    if hole:  # the pit's dark inside
        f.rect(8, GY, 16, 12, C('4'))
    held = None  # the pickaxe, drawn over the ground
    if k < 2:
        info = hatted(f, x=8, y=y0, eyes='focus', lookv=1, ra='high')
        held = (info['rh'], 0)
    elif k < 10:
        if k % 2 == 0:  # up...
            info = hatted(f, x=8, y=y0 - 1, h=13, ra='up', eyes='focus', lookv=1)
            held = (info['rh'], 0)
        else:  # ...and down at its feet
            info = hatted(f, x=7, w=18, y=y0 + 1, h=11, ra='low', eyes='squint')
            held = (info['rh'], 2)
    elif k == 10:  # the ground's gone: a moment in mid-air
        info = hatted(f, x=8, y=y0 - 1, eyes='big', la='up', ra='up', legs=(1, 1, 1, 1))
        f.art(P.EXCL, 29, y0 - 9)
        held = ((26, 10), 0)
    else:
        squash = k == 12
        eyes = {11: 'big', 12: 'squint', 13: 'big', 14: 'squint', 15: 'squint', 16: 'big', 17: 'big'}.get(k, 'line')
        info = hatted(f, x=8 - squash, w=16 + 2 * squash, y=y0 + (6 if k == 11 else 13) + squash, h=12 - squash, eyes=eyes,
                      la='up' if k == 11 else 'side', ra='up' if k == 11 else 'side', lookv=-1 if k in (13, 16, 17) else 0)
        held = {11: ((27, 5), 1), 12: ((25, 6), 2), 13: ((21, 3), 3), 14: ((12, 9), 1)}.get(k, ((27, 18), 1))
    for x in range(0, 40, S):
        if hole and 8 <= x < 24:
            continue
        block(f, x, GY, 'grass')
        block(f, x, GY + S, 'dirt')
    if not hole:
        for x in (8, 16):
            crack(f, x, GY, min(4, (k - 1) // 2))
        if k % 2 and k > 2:
            impact(f, 15, GY + 1, k, c='N')
    if k in (10, 11):
        bits(f, 8, GY, 'grass', 0.35 * (k - 9), seed=7, count=8)
        bits(f, 16, GY, 'dirt', 0.35 * (k - 9), seed=8, count=6)
    tool(f, PICK, held[0], held[1])
    if k == 14:  # bonk
        f.art(['.U.', 'UWU', '.U.'], 8, 17)
        f.art(['.U.', 'UWU', '.U.'], 24, 16)
    if k == 15:
        P.orbit(f, 16, 18, 7, 2, k, 4, ['U'], count=3)
    if k >= 16:
        f.art(P.SWEAT, 26, 24 + (k % 2))


# --------------------------------------------------------------------------- the bucket trick
PAIL = ['g....g', 'gBBBBg', 'g1BB1g', '.g11g.']


def water_bucket(f, t, n):
    """Falls from high up, and just before the ground tips its bucket: a splash of water
    breaks the fall. It climbs out and puts on its sunglasses. Smooth."""
    k = t % n
    if k < 6:
        y = -14 + k * 6
        info = clawd(f, y=y, la='up', ra='low', eyes='big', legs=(1, 1, 1, 1))
        art(f, PAIL, int(info['rh'][0]) - 2, int(info['rh'][1]))
        for i in range(3):
            f.rect(13 + i * 6, y - 6 - (k + i) % 3, 1, 4, 'L')
        return
    if k == 6:  # tip!
        info = clawd(f, y=13, la='up', ra='low', eyes='focus', legs=(1, 1, 1, 1))
        hx, hy = int(info['rh'][0]), int(info['rh'][1])
        art(f, ['.g11g.', 'g1BB1g', 'gBBBBg', 'g....g'], hx - 2, hy)
        f.rect(hx - 1, hy + 4, 4, GROUND - hy - 4, 'B')
        f.rect(hx, hy + 4, 1, GROUND - hy - 4, 'S')
        return
    pool = k < 14
    if k < 11:  # in the water, splashing
        info = clawd(f, y=BY + 3, eyes='squint' if k == 7 else 'happy', la='up' if k < 9 else 'side', ra='up' if k < 9 else 'side')
    else:
        info = clawd(f, x=14 + min(2, k - 11) * 0, y=BY, eyes='normal')
    if pool:
        f.rect(6, 32, 28, 4, 'B')
        f.rect(6, 32, 28, 1, 'S')
        for x in range(8, 34, 5):
            f.put(x + (k % 3), 33, 'S')
    if k in (7, 8):
        r = (k - 6) * 4
        for (dx, dy) in ((-1, -1), (1, -1), (-1, -2), (1, -2), (0, -3)):
            art(f, ['.S.', 'SBS', '.B.'], 20 + dx * (8 + r) - 1, 30 + dy * r // 2)
    if k >= 12:
        P.face(f, info, 'shades')
        if k >= 14:
            sparkle(f, 30, 17, k)
            P.dust(f, 8, GROUND, 0.2)


# --------------------------------------------------------------------------- creatures
# Drawn here in Clawd's own flat style: a green walker that hisses and a tall dark
# wanderer. Each is a function drawing it with its feet on the ground at x.
CREEPER = ['5E5Ec5E5', 'EcE5EEcE', 'EkkEEkkE', 'ckkEckkc', 'EEEkkEEE', 'E5kkkkEc', 'EEkcEkEE', 'cEEEEcEc',
           '.E5cE5E.', '.cEE5Ec.', '.EcEEcE.', '.E5Ec5E.', '.cEE5Ec.', '.EcEEcE.', '.E5EcEE.', '.cEEEEc.',
           'cEc..cEc', 'E5E..E5E', 'acc..cca']


def creeper(f, x, swell=0, step=0, flip=False):
    """The green walker, 8 wide and 19 tall. swell puffs it up (from its feet); step
    (1 or 2) shifts its feet for walking."""
    L = Canvas()
    rows = [r for r in CREEPER]
    if step:
        rows[-3:] = ['.cEc.cEc', '.E5E.E5E', '.acc.cca'] if step == 1 else ['cEc.cEc.', 'E5E.E5E.', 'acc.cca.']
    art(L, rows, x, GROUND - len(rows), flip=flip)
    if swell:
        L = L.scale(1 + swell * 0.12, ax=x + 4, ay=GROUND)
    f.blit(L)


def walker_white(f, x, swell, flip=False):
    """The walker about to go: flashing white, puffed up."""
    L = Canvas()
    art(L, CREEPER, x, GROUND - len(CREEPER), flip=flip)
    L.recolor(lambda c: (255, 255, 255) if c not in ((28, 26, 32), (64, 60, 66)) else c)
    if swell:
        L = L.scale(1 + swell * 0.12, ax=x + 4, ay=GROUND)
    f.blit(L)


def creeper_chase(f, t, n):
    """Runs flat out across the screen, a green walker hopping along right behind."""
    k = t % n
    x = -16 + k * 4
    cx = x - 16
    creeper(f, cx, step=1 + k % 2)
    info = clawd(f, x=x, y=BY - (1 if k % 2 else 0), view='q2r', la='up' if k % 2 else 'high', ra='high' if k % 2 else 'up',
                 eyes='big', legs=walk_legs(k % 2))
    P.speedlines(f, x - 1, 22, k, n=3, length=4, side='l')
    f.art(P.SWEAT, x + 2, BY - 3 + (k % 2))
    if k % 4 < 2:
        f.art(P.EXCL, x + 8, BY - 9)


def creeper_boom(f, t, n):
    """Busy mining, it doesn't hear the walker creep up. Hiss... it turns, too late:
    boom. It lands in a heap, sees stars, and its hard hat comes down last."""
    k = t % n
    if k < 12:
        block(f, 30, 28, 'stone')
        block(f, 30, 20, 'stone')
    if k < 7:  # mining away, the walker creeping in
        miner(f, 13, k % 4)
        creeper(f, -9 + k * 2, step=1 + k % 2)
        return
    if k < 12:
        swell = k - 7
        L = Canvas()
        view = ('q2r', 'qr', 'front', 'ql', 'ql')[k - 7]
        info = hatted(L, x=13, view=view, eyes='normal' if k < 9 else 'big', ra='high' if view == 'q2r' else 'side')
        f.blit(L)
        if k % 2:
            walker_white(f, 4, swell)
        else:
            creeper(f, 4, swell=swell)
        f.text('S' * (1 + min(2, k - 7)), 1, 5 + (k % 2), 'e')
        if k >= 9:
            f.art(P.EXCL, 24, 9)
        return
    if k < 14:  # boom
        r = 8 + (k - 12) * 6
        f.disc(8, 26, r, 'W')
        f.ring(8, 26, r, 'U', t=2)
        f.ring(8, 26, r - 3, 'y')
        for i in range(8):
            a = math.radians(i * 45 + k * 10)
            art(f, ['.LL.', 'LLLL', '.LL.'], 8 + math.cos(a) * (r + 2) - 2, 26 + math.sin(a) * (r + 2) - 1)
        bits(f, 30, 28, 'stone', 0.3 + (k - 12) * 0.3, seed=9)
        L = Canvas()
        clawd(L, x=20, y=BY - 8 - (k - 12) * 4, eyes='squint', la='up', ra='up', legs=(1, 1, 1, 1))
        f.blit(L.rotate(20 + (k - 12) * 30, cx=28, cy=20))
        return
    # the crater, the smoke, the landing
    f.rect(2, GROUND - 1, 12, 1, 'k')
    f.rect(4, GROUND - 2, 8, 1, C('2'))
    if k < 17:
        P.rising(f, P.PUFF, k, 6, 8, 30, count=3, height=16, sway=2, seed=3)
    if k == 14:
        L = Canvas()
        clawd(L, x=22, y=BY - 6, eyes='squint', legs=(1, 1, 1, 1))
        f.blit(L.rotate(110, cx=30, cy=25))
        hard_hat(f, {'head': (30, 4), 'view': 'front'})
        return
    squash = k == 15
    eyes = 'x' if k < 18 else 'line'
    info = clawd(f, x=21 - squash, w=16 + 2 * squash, y=BY + 1 + squash, h=11 - squash, eyes=eyes)
    if 15 <= k < 19:
        P.orbit(f, 29, 18, 7, 2, k, 4, ['.U.', 'UWU', '.U.'], count=3)
    if k < 19:
        hard_hat(f, {'head': (29, 8 + (k - 15) * 3), 'view': 'front'}, lamp=True)
    else:
        hard_hat(f, info)
        if k == 19:
            f.art(['.U.', 'UWU', '.U.'], 19, 14)


# --------------------------------------------------------------------------- iron golem costume
IRON_HEAD = ['...iiiiiiiiii...', '..iGGGGGGGGGGi..', '.iGGGGGGGGGGGGi.', '.G1GGGGGGGGGG1G.', '.ggggggggggggg1.']
VINES = [(0, 0, 5), (2, 1, 3), (13, 0, 6), (15, 2, 3)]


def golem_suit(f, info, swing=0, offer=False, k=0):
    """The iron suit over Clawd: a helmet with a heavy brow and a long nose, vines
    trailing down, and long iron arms hanging to the ground (one held out with a flower
    when `offer`)."""
    x, y, w = int(info['x']), int(info['y']), int(info['w'])
    art(f, IRON_HEAD, x, y - 5)
    f.rect(x + 7, y - 1, 2, 4, 'G')
    f.rect(x + 8, y - 1, 1, 4, C('1'))
    for (dx, dy, ln) in VINES:
        for j in range(ln):
            f.put(x + dx + (j % 2 if dx < 8 else -(j % 2)), y - 4 + dy + j, 'E' if j % 2 else 'e')
    for side, sw in ((-1, swing), (1, -swing)):
        ax = x - 5 if side < 0 else x + w + 1
        if offer and side > 0:
            f.rect(ax, y + 3, 9, 4, C('1'))
            f.rect(ax, y + 3, 9, 1, C('i'))
            f.rect(ax + 9, y + 2, 2, 6, 'g')
            P.item(f, (ax + 10, y + 1), 'rose')
            continue
        f.rect(ax + sw, y + 3, 4, GROUND - y - 4, C('1'))
        f.rect(ax + sw, y + 3, 1, GROUND - y - 4, C('i'))
        f.rect(ax + sw, GROUND - 2, 4, 2, 'g')
        f.put(ax + sw + 2, y + 8 + (k % 3), 'e')


def golem_cos(f, t, n):
    """Dresses up as an iron golem: on goes the helmet, on go the long iron arms. It
    stomps about, arms swinging, the ground thumping; then it stops and, shyly, holds
    out a little red flower."""
    k = t % n
    if k < 2:
        info = clawd(f, eyes='normal', lookv=-1)
        art(f, IRON_HEAD, int(info['x']), BY - 5 - (12 if k == 0 else 6))
        return
    if k < 4:
        info = clawd(f, eyes='squint' if k == 2 else 'happy', la='none', ra='none', y=BY + (1 if k == 2 else 0), h=12 - (1 if k == 2 else 0))
        golem_suit(f, info, k=k)
        f.art(P.PUFF, 4, 26)
        f.art(P.PUFF, 32, 26)
        return
    if k < 12:  # stomp, stomp
        s = k % 2
        info = clawd(f, x=BX - 4 + (k - 4), y=BY + s, h=12 - s, la='none', ra='none', eyes='focus', legs=walk_legs(s))
        golem_suit(f, info, swing=1 if s else -1, k=k)
        if s:
            P.dust(f, BX - 6 + (k - 4), GROUND, 0.3)
            P.dust(f, BX + 18 + (k - 4), GROUND, 0.3, flip=True)
        return
    info = clawd(f, x=BX - 2, la='none', ra='none', eyes='happy' if k > 13 else 'normal')
    golem_suit(f, info, offer=True, k=k)
    if k >= 14:
        f.art(P.HEART, 25, 6 - (k - 14))


# --------------------------------------------------------------------------- the tall one
def tall_one(f, x, eyes='p', mouth=False, hold=None, arms='down'):
    """The tall dark wanderer, 8 wide and 31 tall, feet on the ground at x."""
    top = GROUND - 31
    v, k = C('v'), 'k'
    f.rect(x, top, 8, 7, v)
    f.rect(x, top + 6, 8, 1, k)
    f.rect(x + 1, top + 3, 2, 1, eyes)
    f.rect(x + 5, top + 3, 2, 1, eyes)
    f.put(x + 1, top + 3, 'P' if eyes == 'p' else eyes)
    f.put(x + 6, top + 3, 'P' if eyes == 'p' else eyes)
    if mouth:
        f.rect(x + 2, top + 5, 4, 3, 'k')
    f.rect(x + 2, top + 7, 4, 11, v)
    f.rect(x + 2, top + 18, 1, 13, v)
    f.rect(x + 5, top + 18, 1, 13, v)
    if arms == 'down':
        f.rect(x + 1, top + 8, 1, 15, v)
        f.rect(x + 6, top + 8, 1, 15, v)
    else:  # both held out in front, carrying
        f.rect(x - 4, top + 12, 6, 1, v)
        f.rect(x + 1, top + 8, 1, 5, v)
        f.rect(x + 6, top + 8, 1, 5, v)
        f.rect(x - 4, top + 12, 1, 1, v)
    if hold:
        block(f, x - 8, top + 10, hold)


def specks(f, x, y, k, count=5, c='P', spread=6):
    """Purple specks drifting up around (x, y)."""
    r = rng(11)
    for i in range(count):
        p = ((k / 6) + i / count) % 1
        f.put(x + r.randint(-spread, spread), y - p * 12, c if i % 2 else 'p')


def tall_stare(f, t, n):
    """A tall dark figure stands by. It glances up and their eyes meet: the figure's jaw
    drops, it vanishes in purple specks and is suddenly right beside it. It hides its
    eyes, trembling... and when it peeks, the tall one is holding out a grass block,
    as a gift."""
    k = t % n
    if k < 6:
        tall_one(f, 30, mouth=k >= 4, eyes='p' if k < 4 else 'P')
        specks(f, 34, 20, k)
        clawd(f, x=4, view='q2r' if k < 2 else 'qr', tilt=1 if k >= 2 else 0, eyes='normal' if k < 3 else 'big', lookv=-1 if k >= 2 else 0)
        if k >= 4:
            f.art(P.EXCL, 14, 10)
        return
    if k < 8:  # gone in a puff of specks...
        specks(f, 34, 22 - (k - 6) * 4, k, count=10, spread=5)
        clawd(f, x=4, view='qr', eyes='big', la='high', ra='high')
        return
    if k < 13:  # ...and right here, looming. Eyes covered, trembling
        tall_one(f, 22)
        specks(f, 26, 22, k)
        clawd(f, x=4 + (k % 2), y=BY + (k % 2), h=12 - (k % 2), la='face', ra='face')
        f.art(P.SWEAT, 2, 20 + (k % 2))
        return
    if k < 15:  # a peek
        tall_one(f, 22, arms='out', hold='grass')
        clawd(f, x=4, la='side', ra='face', eyes='big')
        return
    tall_one(f, 26, arms='out', hold='grass')
    clawd(f, x=2, view='qr', eyes='happy', ra='reach' if k >= 17 else 'side', y=BY - (1 if k == 16 else 0))
    if k >= 17:
        f.art(P.HEART, 22, 6 - (k - 17))
        specks(f, 30, 10, k, count=3, spread=4)


add('blk_dig_down', '往脚下挖掉进坑', 'Dug straight down', dig_down, n=20,
    dur=beats(20, 120, {0: 220, 10: 420, 12: 140, 13: 260, 15: 320, 17: 300, 19: 500}))
add('blk_water_bucket', '落地前倒水桶', 'The water bucket trick', water_bucket, n=18, dur=beats(18, 110, {5: 90, 6: 220, 7: 200, 12: 260, 17: 400}))
add('blk_creeper_chase', '被苦力怕追', 'Chased by a creeper', creeper_chase, n=16, dur=100)
add('blk_creeper_boom', '苦力怕在身后嘶嘶……砰', 'Sss... boom', creeper_boom, n=22,
    dur=beats(22, 130, {6: 160, 7: 260, 9: 240, 11: 300, 12: 90, 13: 120, 15: 260, 17: 300, 19: 320, 21: 500}))
add('blk_golem_cos', 'cos 铁傀儡送小红花', 'Iron golem costume', golem_cos, n=18, dur=beats(18, 160, {2: 240, 12: 260, 15: 300, 17: 400}))
add('blk_tall_stare', '和末影人对视', 'Eyes met the tall one', tall_stare, n=20, dur=beats(20, 150, {3: 260, 5: 300, 7: 200, 13: 260, 15: 260, 19: 400}))
