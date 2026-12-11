"""A blocky world of its own: digging, the hot place, wings, and the creatures that live there.

Only the idea is borrowed from block-building games: the blocks, tools and items are drawn
here in Clawd's own flat pixel style, with no creatures, textures or interface taken from
any game. Clawd wears a miner's hard hat for the digging ones.

Shared look: blocks are 8x8 faces lit from the top left (a light top edge and left
column, a dark bottom edge and right column) with a few specks of texture; tools are drawn
on the diagonal so that turning them by quarter turns keeps their edges crisp.
"""
import colorsys
import math

from engine import Canvas, GROUND, BX, BY, add, clawd, beats, col, rng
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
    '6': '#2a1f3d',  # obsidian
    '0': '#7a3236',  # netherrack
    'j': '#c79a74',  # the trader's face
    'x': '#ece6d2',  # bone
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
    """Runs flat out across the screen, a green walker hopping along right behind,
    hissing and flashing white whenever it gets close."""
    k = t % n
    x = -16 + k * 4
    cx = x - 16 + (2 if k % 4 == 3 else 0)
    if k % 4 == 3:
        walker_white(f, cx, 1)
    else:
        creeper(f, cx, step=1 + k % 2)
    if k % 4 >= 2:
        f.text('S' * (k % 4), cx - 1, GROUND - 25, 'e')
    P.dust(f, x - 2, GROUND, (k % 3) / 3)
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


# --------------------------------------------------------------------------- more blocks and helpers
TEX['obsidian'] = ['6666666v', '6P66v66v', '66v66p6v', '6666666v', 'v66P666v', '666v66Pv', '6p6666vv', 'vvvvvvvv']
TEX['nether'] = ['0000000M', '0m00M00M', '00M0m00M', '000000mM', 'M00m0M0M', '00000m0M', '0M00000M', 'MMMMMMMM']
TEX['gravel'] = ['GGGGGGG1', 'G1g1L1g2', 'Gg11g112', 'G1L1g1g2', 'Gg1g11L2', 'G11g1g12', 'G1g1L112', '12222222']
TEX['plank'] = ['77777777', '7777N777', 'nnnnnnnn', '77N77777', '77N77777', 'nnnnnnnn', '777777N7', 'nnnnnnnn']


def floor(f, top='grass', under='dirt', gy=GY, xs=range(0, 40, S)):
    for x in xs:
        block(f, x, gy, top)
        if under:
            block(f, x, gy + S, under)


def mix(a, b, p):
    """Blends two colours (palette letters, X characters or tuples), p from 0 (a) to 1 (b)."""
    a, b = col(C(a)) if isinstance(a, str) else a, col(C(b)) if isinstance(b, str) else b
    return tuple(int(round(u + (v - u) * p)) for u, v in zip(a, b))


def lerp(a, b, p):
    return a + (b - a) * p


def flame(f, x, y, k, big=False):
    """A flickering flame, its base at (x, y) (bottom-left)."""
    if big:
        rows = ['..U...', '.UFU..', '.FRFU.', 'UFRRFU', 'FRRRRF'] if k % 2 else ['...U..', '..UFU.', '.UFRF.', 'UFRRFU', 'FRRRRF']
    else:
        rows = ['.U.', 'UFU', 'FRF'] if k % 2 else ['U..', 'UFU', 'FRF']
    f.art(rows, x, y - len(rows))


def wisp(f, x, y, k, count=2, c='L'):
    """Smoke curling up from (x, y)."""
    for i in range(count):
        p = ((k / 4) + i / count) % 1
        f.art(['.' + c, c + c] if p < .5 else [c + '.', '.' + c], int(x + math.sin(p * 6 + i) * 2), int(y - p * 10))


def flipped(L, x, w):
    """Mirrors layer L about the middle of the span x..x+w-1."""
    return L.flipx().shift(2 * x + w - 1 - 39, 0)


# --------------------------------------------------------------------------- the nether portal
FLINT = ['.GGG.', 'G...G', 'G....', '.GG.k', '...kk']


def portal_frame(f):
    """A tall frame of dark stone, x 22-37 and y 5-35; the inside is x 25-34, y 8-32."""
    for (x, y, w, h) in ((22, 5, 3, 31), (35, 5, 3, 31), (22, 5, 16, 3), (22, 33, 16, 3)):
        for yy in range(y, y + h):
            for xx in range(x, x + w):
                v = (xx * 3 + yy * 5) % 7
                f.put(xx, yy, C('6' if v else 'P' if (xx + yy) % 3 else 'v'))
        f.rect(x, y + h - 1, w, 1, C('v'))


def portal_face(f, k, fill=1.0):
    """The swirling purple inside the frame, filled from the bottom up to `fill`."""
    x0, y0, w, h = 25, 8, 10, 25
    top = y0 + int(round(h * (1 - fill)))
    cols = 'b6PPpPPb'
    for y in range(top, y0 + h):
        for x in range(x0, x0 + w):
            v = math.sin((x - x0) * 0.8 + k * 0.9 + y * 0.3) + math.cos((y - y0) * 0.5 - k * 0.8 + x * 0.25)
            f.put(x, y, C(cols[min(len(cols) - 1, int((v + 2) / 4 * len(cols)))]))
    for i in range(4):
        py = y0 + h - 1 - ((k * 3 + i * 7) % h)
        if py >= top:
            f.put(x0 + (i * 3 + k) % w, py, 'W')


def nether_portal(f, t, n):
    """Strikes its flint and steel inside a dark stone frame: the purple swirl fills it
    from the bottom up. It steps in, wobbles, and is gone... and a moment later comes
    shooting back out with its backside on fire, and sits down to put it out."""
    k = t % n
    portal_frame(f)
    if k >= 4:
        portal_face(f, k, min(1, (k - 3) / 3))
    if k < 4:  # the strike
        info = clawd(f, x=1, view='q2r', ra='reach' if k == 2 else 'mid', eyes='focus' if k else 'normal')
        hx, hy = info['rh']
        art(f, FLINT, hx - 1, hy - 3)
        if k == 2:
            f.art(['U..W..U', '.U.U.U.', '..WUW..', 'UWUWUWU', '..WUW..', '.F.U.F.'], 23, 25)
        if k == 3:
            flame(f, 28, 33, k)
        return
    if k < 9:  # it lights up
        clawd(f, x=1, view='q2r', eyes='big' if k < 7 else 'happy', tilt=1)
        specks(f, 21, 22, k, count=4, spread=3)
        if k >= 6:
            sparkle(f, 18, 9, k)
        return
    if k < 15:  # in it goes: stands in the swirl, turning purple, rippling, gone
        x = (8, 15, 21, 21, 21, 21)[k - 9]
        L = Canvas()
        clawd(L, x=x, y=BY - (2 if x > 14 else 0), view='q2r' if k < 11 else 'front', eyes='happy' if k < 12 else 'closed',
              legs=walk_legs(k % 2) if k < 11 else (0, 0, 0, 0))
        p = max(0, k - 11) / 3
        if p:
            L.recolor(lambda c: mix(c, 'P', p))
            L = L.wave(1 + (k - 12), 5, k / 4)
        if k < 14:
            f.blit(L)
        else:
            specks(f, 29, 26, k, count=10, spread=7)
        if k >= 12:  # the whole view wobbles
            f.px = f.wave(1, 14, k / 5).px
        return
    # out it shoots, tail on fire
    if k < 19:
        x = (16, 9, 3, 0)[k - 15]
        clawd(f, x=x, y=BY - (1 if k % 2 else 0), view='q2l', eyes='big', la='up', ra='up', legs=walk_legs(k % 2))
        flame(f, x + 15, BY + 7, k, big=True)
        wisp(f, x + 19, BY + 2, k)
        P.speedlines(f, x + 18, 22, k, n=2, length=4, side='r')
        if k == 15:
            specks(f, 24, 24, k, count=6, spread=5)
        return
    squash = k == 19
    clawd(f, x=1, w=16 + squash, y=BY + 2 + squash, h=10 - squash, eyes='squint' if k < 20 else 'line', view='qr')
    wisp(f, 16, BY + 4, k, count=3, c='g')
    f.art(P.SWEAT, 1, BY - 2 + (k % 2))
    f.rect(14, BY + 8, 2, 2, 'd')


# --------------------------------------------------------------------------- sleeping in the hot place
BED = ['.WWWW...........', 'WWWWWRRRRRRRRRRR', 'WwwWWRRRRRRRRRRm', '7777777777777777', 'N7............7N']


def embers(f, k):
    for i in range(5):
        x = (i * 9 + 3 + k) % 40
        y = GY - 2 - ((k * 2 + i * 6) % 24)
        f.put(x, y, 'F' if i % 2 else 'U')


def bed_boom(f, t, n):
    """Somewhere hot and red, it sets down its bed and tucks itself in, yawning. Zzz...
    BOOM. The bed goes off; it comes down blackened, blinking, as the pillow's feathers
    drift down around it."""
    k = t % n
    y0 = GY - 15
    floor(f, 'nether', 'nether')
    embers(f, k)
    if k < 3:  # carries the bed in over its head
        info = clawd(f, x=-6 + k * 6, y=y0, view='q2r', la='up', ra='up', eyes='closed' if k == 2 else 'normal', legs=walk_legs(k % 2))
        art(f, BED, int(info['x']), y0 - 8)
        return
    if k < 8:  # tucked in
        art(f, ['WWWW', 'WwwW', 'WWWW'], 9, GY - 7)
        L = Canvas()
        clawd(L, x=11, y=GY - 15 + (1 if k % 4 == 3 else 0), eyes='closed' if k > 3 else 'blink', la='none', ra='none')
        f.blit(L)
        f.rect(11, GY - 6, 19, 4, 'R')
        f.rect(11, GY - 6, 19, 1, 'm')
        f.rect(13, GY - 4, 1, 2, 'm')
        art(f, ['7' * 21, 'N7' + '.' * 17 + '7N'], 9, GY - 2)
        if k > 3:
            P.zzz(f, {'head': (20, GY - 15)}, k, 4)
        return
    # the feathers, from the moment it goes off
    for i in range(6):
        p = min(1, (k - 8) / 2)
        fx = 20 + (i - 2.5) * 6 * p + math.sin((k + i) * 0.9) * 2
        fy = GY - 8 - (8 + i * 2) * p + max(0, k - 10) * 1.6
        if fy < GY - 1:
            art(f, ['wG'] if (k + i) % 2 else ['Gw'], int(fx), int(fy))
    if k < 10:  # boom
        r = 7 + (k - 8) * 6
        f.disc(20, GY - 4, r, 'W')
        f.ring(20, GY - 4, r, 'U', t=2)
        f.ring(20, GY - 4, r - 3, 'F')
        bits(f, 16, GY - 8, 'nether', 0.4 + (k - 8) * 0.3, seed=4)
        L = Canvas()
        clawd(L, x=14, y=BY - 14 - (k - 8) * 6, eyes='squint', la='up', ra='up', legs=(1, 1, 1, 1))
        f.blit(L.rotate(-20 - (k - 8) * 40, cx=22, cy=12))
        return
    # where the bed was
    f.rect(10, GY - 1, 20, 1, 'k')
    if k < 16:
        flame(f, 11, GY, k)
        flame(f, 26, GY, k + 1)
    if k == 10:  # coming down
        L = Canvas()
        clawd(L, x=12, y=BY - 12, eyes='x', la='up', ra='up', legs=(1, 1, 1, 1), body='k', shade='K', eye_col='W')
        f.blit(L.rotate(160, cx=20, cy=14))
        return
    squash = k == 11
    eyes = 'x' if k < 13 else 'blink' if k in (15, 18) else 'big' if k < 17 else 'line'
    clawd(f, x=12 - squash, w=16 + 2 * squash, y=y0 + squash, h=12 - squash, eyes=eyes, body='k', shade='K', eye_col='W')
    wisp(f, 22, y0 - 1, k, count=2, c='g')
    if k >= 17:
        art(f, ['wG'], 15, y0 - 1)  # the last feather, on its head
        f.art(['K.K.K'], 30, y0 - 4)


# --------------------------------------------------------------------------- the floating white one
FIREBALL = ['.RFR.', 'RFUFR', 'FUWUF', 'RFUFR', '.RFR.']
TEAR = ['.W.', 'WSW', 'SSS', '.S.']


def ghast(f, x, y, k, face='calm'):
    """The big floating white cube with dangling tentacles, 12 wide."""
    for i in range(6):
        ln = (4, 6, 5, 7, 4, 6)[i] + (k + i) % 2
        f.rect(x + 1 + i * 2, y + 11, 1, ln, 'w' if i % 2 else 'G')
    f.rect(x, y, 12, 11, 'W')
    f.rect(x + 11, y + 1, 1, 10, 'w')
    f.rect(x, y + 10, 12, 1, 'w')
    if face == 'calm':
        f.rect(x + 2, y + 4, 2, 1, 'g')
        f.rect(x + 8, y + 4, 2, 1, 'g')
        f.rect(x + 5, y + 7, 2, 1, 'g')
    elif face == 'shoot':
        f.rect(x + 2, y + 3, 2, 2, 'k')
        f.rect(x + 8, y + 3, 2, 2, 'k')
        f.rect(x + 4, y + 6, 4, 3, 'k')
        f.rect(x + 5, y + 7, 2, 1, 'R')
    elif face == 'hurt':
        f.art(['k.k', '.k.', 'k.k'], x + 1, y + 2)
        f.art(['k.k', '.k.', 'k.k'], x + 8, y + 2)
        f.art(['k.k.k', '.k.k.'], x + 3, y + 7)
    else:  # crying
        f.art(['.k.', 'k.k'], x + 1, y + 3)
        f.art(['.k.', 'k.k'], x + 8, y + 3)
        f.art(['.kk.', 'k..k'], x + 4, y + 7)
        for i, tx in enumerate((x + 2, x + 9)):
            f.put(tx, y + 5 + (k + i) % 4, 'S')


def toast(f, y):
    """A little achievement card."""
    f.rect(1, y, 23, 9, 'k')
    f.box(1, y, 23, 9, 'g')
    f.art(P.STAR5, 3, y + 2)
    f.rect(10, y + 2, 11, 1, 'U')
    f.rect(10, y + 5, 8, 1, 'W')


def ghast_tennis(f, t, n):
    """A great white cube floats overhead. It opens its eyes and spits a fireball;
    Clawd winds up and punches it straight back. Smack, right in the face. The cube
    flees in tears, and one of its tears floats down into Clawd's hand, with an
    achievement card to go with it."""
    k = t % n
    bob = (0, 1, 1, 0)[k % 4]
    gx, gy = 26, 2 + bob
    fist = (20, 22)
    if k < 11:
        face = 'shoot' if k in (3, 4) else 'hurt' if k == 10 else 'calm'
        ghast(f, gx + (2 if k == 10 else 0), gy, k, face)
    elif k < 14:
        ghast(f, gx + (k - 10) * 2, gy - (k - 10) * 3, k, 'cry')
    if k < 3:
        clawd(f, x=2, view='q2r', tilt=1, eyes='normal')
        if k:
            f.art(P.QMARK, 13, 11)
        return
    if k < 11:
        wind, hit = k == 6, k == 7
        clawd(f, x=2, view='q2r', ra='up' if wind else 'reach' if hit else 'side', eyes='focus' if k < 8 else 'big' if k < 10 else 'happy',
              tilt=1)
        if k < 7:
            p = (k - 3) / 4
            bx, by = lerp(gx + 4, fist[0], p), lerp(gy + 8, fist[1] - 2, p)
        elif k == 7:
            bx, by = fist[0], fist[1] - 3
            f.art(['U...U', '.W.W.', '..W..', '.W.W.', 'U...U'], fist[0] + 2, fist[1] - 6)
        else:
            p = (k - 7) / 3
            bx, by = lerp(fist[0], gx + 4, p), lerp(fist[1] - 3, gy + 5, p)
        if k < 10:
            back = -1 if k < 7 else 1
            for i in range(1, 3):
                f.art(['LL', 'LL'] if i == 1 else ['L'], int(bx + 2 - back * i * 3), int(by + 1 + back * i * 2))
            art(f, FIREBALL, bx, by)
        else:
            f.ring(gx + 8, gy + 5, 8, 'U')
            f.ring(gx + 8, gy + 5, 6, 'F')
        return
    # the tear floats down; it holds it up
    caught = k >= 17
    info = clawd(f, x=2, view='q2r' if not caught else 'front', ra='up' if caught else 'side', eyes='happy' if caught else 'big', tilt=1,
                 y=BY - (1 if caught and k % 2 else 0))
    if caught:
        art(f, TEAR, info['rh'][0] - 1, info['rh'][1] - 5)
        sparkle(f, int(info['rh'][0]) + 4, int(info['rh'][1]) - 6, k)
        toast(f, min(1, -8 + (k - 17) * 4))
    else:
        art(f, TEAR, 30 - (k - 14) * 4, 6 + (k - 14) * 5 + (k % 2))


# --------------------------------------------------------------------------- the bony archer
SHIELD = ['GGGGGGG', 'G77N77G', 'G77N77G', 'GNNNNNG', 'G7ggg7G', 'G7gWg7G', 'G7ggg7G', 'GNNNNNG', 'G77N77G', '.G7N7G.', '..GGG..']


def skeleton(f, x, k, draw=0, jaw=False, hand_up=False, wave=False):
    """The bony archer facing left, its bow held out in front; draw pulls the string
    back (0-2). Feet on the ground at x..x+8."""
    top = GROUND - 27
    rattle = k % 2
    f.rect(x + 3, top + 18, 1, 9, 'G')
    f.rect(x + 6, top + 18, 1, 9, 'G')
    f.rect(x + 2, top + 17, 6, 2, 'w')
    f.rect(x + 4, top + 7, 2, 10, 'G')
    for i in range(3):
        f.rect(x + 2, top + 9 + i * 3, 6, 1, 'w')
    if hand_up or wave:
        f.line(x + 7, top + 9, x + 10, top + 4 - (rattle if wave else 0), 'G')
    else:
        f.line(x + 7, top + 9, x + 8, top + 15, 'G')
    f.rect(x + 1, top, 8, 7, 'w')
    f.rect(x + 1, top + 6, 8, 1, 'G')
    f.rect(x + 2, top + 2, 2, 2, 'k')
    f.rect(x + 6, top + 2, 2, 2, 'k')
    f.put(x + 4, top + 4, 'k')
    if jaw:
        f.rect(x + 2, top + 7, 6, 2, 'k')
        f.rect(x + 2, top + 9, 6, 1, 'w')
    else:
        f.art(['k.k.k'], x + 3, top + 6)
    bx = x - 3
    f.line(bx, top + 6, bx - 2, top + 9, 'N')
    f.line(bx - 2, top + 9, bx - 2, top + 13, 'N')
    f.line(bx - 2, top + 13, bx, top + 16, 'N')
    f.line(x + 2, top + 10, bx, top + 11, 'G')
    sx = bx + draw * 2
    f.line(bx, top + 6, sx, top + 11, 'w')
    f.line(sx, top + 11, bx, top + 16, 'w')
    if draw:
        f.rect(bx - 4, top + 11, sx - bx + 4, 1, 'N')
        f.put(bx - 5, top + 11, 'G')
    if hand_up:
        f.art(P.SWEAT, x + 10, top - 2)


def stuck(f, sx, sy, count):
    """Arrows sticking out of the shield's face, pointing back the way they came."""
    for i, (dy, ln) in enumerate(((3, 3), (7, 4), (1, 3), (5, 4), (9, 3))[:count]):
        f.rect(sx + 7, sy + dy, ln, 1, 'N')
        f.put(sx + 7 + ln, sy + dy - 1, 'W')
        f.put(sx + 7 + ln, sy + dy, 'w')


def skeleton_shield(f, t, n):
    """A bony archer lets fly; Clawd gets its shield up just in time. Thunk. Thunk,
    thunk, thunk, until the shield looks like a pincushion. The archer reaches for
    another arrow, finds none, and scratches its skull. They wave at each other."""
    k = t % n
    shots = [3, 5, 7, 9, 11]
    hits = sum(1 for s in shots if k > s)
    draw = 2 if k in [s - 1 for s in shots] else 1 if k in shots else 0
    if k < 13:
        skeleton(f, 31, k, draw=draw if k >= 1 else 0)
    elif k < 17:
        skeleton(f, 31, k, jaw=k >= 14, hand_up=k >= 15)
    else:
        skeleton(f, 31, k, wave=True)
    up = 2 <= k < 17
    peek = k in (6, 10, 14, 15, 16)
    crouch = up and not peek
    clawd(f, x=0, y=BY + (2 if crouch else 0), h=12 - (2 if crouch else 0), view='q2r', ra='mid' if up else 'side',
          la='wave' if k >= 17 else 'side', eyes='happy' if k >= 17 else 'big' if k < 3 else 'focus' if peek else 'squint')
    if k == 1:
        f.art(P.EXCL, 10, 12)
    shake = 1 if k - 1 in shots else 0
    sx, sy = (14 - shake, BY + 1) if up else (14, 25)
    art(f, SHIELD, sx, sy)
    stuck(f, sx, sy, hits)
    for s in shots:
        if k == s:  # in flight
            ay = sy + (3, 7, 1, 5, 9)[shots.index(s)]
            f.rect(22, ay, 5, 1, 'N')
            f.put(21, ay, 'G')
            f.put(27, ay - 1, 'W')
        if k == s + 1:
            f.art(['.U.', 'UWU', '.U.'], sx + 6, sy + (3, 7, 1, 5, 9)[shots.index(s)] - 1)
    if 13 <= k < 17:
        f.art(P.QMARK, 36, 2)
    if k >= 17:
        f.art(P.SWEAT, 27, 10 + (k % 2))


# --------------------------------------------------------------------------- the white wolf
BONE = ['x...x', 'xxxxx', 'x...x']


def wolf(f, x, k, tame=False, sit=False, eat=False, step=0, wag=0, hop=0):
    """A white wolf facing left, its snout at x-2. Feet on the ground."""
    g = GROUND - hop
    hy = g - 11 + (2 if eat else 0)
    if sit:  # sitting up: front legs straight, haunch on the ground, tail swishing
        f.rect(x + 4, g - 11, 6, 8, 'w')
        f.rect(x + 8, g - 6, 7, 6, 'w')
        f.rect(x + 8, g - 1, 7, 1, 'G')
        f.rect(x + 5, g - 3, 1, 3, 'w')
        f.rect(x + 7, g - 3, 1, 3, 'w')
        tx = x + 15
        f.rect(tx, g - 3 - wag, 3, 1, 'G')
        f.rect(tx + 2, g - 5 - wag, 1, 2, 'G')
    else:
        f.rect(x + 4, g - 9, 11, 5, 'w')
        f.rect(x + 7, g - 9, 6, 1, 'G')
        f.rect(x + 4, g - 5, 11, 1, 'G')
        for i, lx in enumerate((5, 7, 12, 14)):
            lift = 1 if step and i % 2 == step - 1 else 0
            f.rect(x + lx, g - 4, 1, 4 - lift, 'w')
        if tame:
            f.rect(x + 15, g - 10 - wag, 2, 1, 'G')
            f.rect(x + 16, g - 12 - wag, 1, 2, 'G')
        else:
            f.rect(x + 15, g - 8, 2, 1, 'G')
            f.rect(x + 16, g - 7, 1, 3, 'G')
    f.rect(x, hy, 6, 5, 'w')
    f.rect(x + 1, hy - 2, 1, 2, 'w')
    f.rect(x + 4, hy - 2, 1, 2, 'w')
    f.put(x + 1, hy - 1, 'G')
    f.put(x + 4, hy - 1, 'G')
    f.rect(x - 2, hy + 2, 2, 2, 'w')
    f.put(x - 2, hy + 2, 'k')
    f.put(x + 1, hy + 1, 'K' if not tame else 'k')
    if tame:
        f.rect(x + 4, hy + (4 if sit else 2), 2, 1 if sit else 2, 'R')
        if not eat:
            f.put(x - 1, hy + 4, 'Z')


def wolf_tame(f, t, n):
    """A white wolf trots up. A bone: munch... grey smoke. Another: smoke again. The
    third time, hearts: a red collar appears, its tail goes up. It sits and wags while
    Clawd pats its head, and they hop about together."""
    k = t % n
    wx = 22
    if k < 3:
        wolf(f, 40 - k * 6, k, step=1 + k % 2)
        clawd(f, x=2, view='q2r', eyes='normal' if k < 2 else 'happy')
        return
    tries = [(3, 5), (6, 8), (9, 11)]  # (held out, eaten)
    tame = k >= 11
    held = any(a <= k < b for a, b in tries)
    eat = any(b - 1 == k for a, b in tries)
    if k < 13:
        wolf(f, wx, k, tame=tame, eat=eat or k in (5, 8, 11))
    elif k < 18:
        wolf(f, wx, k, tame=True, sit=True, wag=k % 2)
    else:
        wolf(f, wx, k, tame=True, hop=3 if k % 2 else 0, wag=k % 2)
    pet = 13 <= k < 18
    jump = k >= 18 and k % 2 == 0
    info = clawd(f, x=6 if pet else 4, view='q2r', ra='reach' if held or pet else 'side',
                 eyes='focus' if k in (6, 7) else 'squint' if k in (9, 10) else 'happy' if k >= 11 else 'normal',
                 y=BY - (3 if jump else 0), legs=(1, 1, 1, 1) if jump else (0, 0, 0, 0))
    if held and not eat:
        art(f, BONE, info['rh'][0], info['rh'][1] - 2)
    if k in (5, 6, 8, 9):  # grey smoke: not yet
        P.rising(f, ['gg', 'gg'], k, 3, wx + 6, GROUND - 12, count=3, height=8, seed=k)
        if k in (6, 9):
            f.art(P.QMARK if k == 6 else ['K.K.K'], 12, 12)
    if k >= 11:
        for i in range(3):
            p = ((k - 11) / 4 + i / 3) % 1
            f.art(P.HEART, wx + 2 + i * 5, int(GROUND - 14 - p * 10))
    if k == 11:
        sparkle(f, wx + 5, GROUND - 8, k)


# --------------------------------------------------------------------------- the rainbow sheep
TAG = ['..k...', 'YYYYYk', 'YNNNYY', 'YYYYYY']


def rainbow(h, s=0.55, v=1.0):
    return tuple(int(c * 255) for c in colorsys.hsv_to_rgb(h % 1, s, v))


def sheep(f, x, k=0, wool=None, step=0):
    """A woolly sheep facing left, its face at x-2."""
    g = GROUND
    w1, w2 = wool or ('W', 'w')
    for i, lx in enumerate((3, 5, 11, 13)):
        lift = 1 if step and i % 2 == step - 1 else 0
        f.rect(x + lx, g - 4, 2, 4 - lift, 'T')
    f.rect(x + 2, g - 12, 14, 8, w1)
    f.rect(x + 3, g - 13, 12, 1, w1)
    f.rect(x + 16, g - 11, 1, 6, w1)
    f.rect(x + 2, g - 5, 14, 1, w2)
    for (dx, dy) in ((5, -10), (9, -8), (13, -11), (7, -7), (11, -12)):
        f.put(x + dx, g + dy, w2)
    f.rect(x - 2, g - 13, 6, 6, 'T')
    f.rect(x - 2, g - 14, 6, 2, w1)
    f.put(x - 1, g - 11, 'k')
    f.put(x + 2, g - 11, 'k')
    f.rect(x - 1, g - 9, 2, 1, 'r')


def jeb_sheep(f, t, n):
    """Writes a name on a name tag, letter by letter: J, E, B, _. It hangs the tag on
    a sheep, and the sheep's wool starts cycling through every colour of the rainbow.
    Then Clawd notices its own arm doing the same..."""
    k = t % n
    name = 'JEB_'
    sx = 23
    wool = None
    if k >= 7:
        h = (k - 7) * 0.09
        wool = (rainbow(h), rainbow(h, 0.7, 0.85))
    sheep(f, sx, k, wool=wool)
    if k >= 6:  # its name over its head
        w = len(name) * 4 + 3
        f.rect(sx + 8 - w // 2, 9, w, 7, 'k')
        f.text(name, sx + 10 - w // 2, 10, 'W')
    kw = {}
    if k >= 13:
        h = (k - 13) * 0.11 + 0.5
        kw = dict(body=rainbow(h, 0.6), shade=rainbow(h, 0.7, 0.8))
    if k < 4:  # writing the name
        info = clawd(f, x=1, view='q2r', ra='mid', eyes='focus')
        art(f, TAG, info['rh'][0] - 1, info['rh'][1] - 3)
        typed = name[:k + 1]
        f.rect(1, 3, 20, 9, 'W')
        f.box(1, 3, 20, 9, 'g')
        f.text(typed, 4, 5, 'k')
        if k % 2:
            f.rect(4 + len(typed) * 4, 5, 1, 5, 'k')
        return
    if k < 7:
        info = clawd(f, x=4, view='q2r', ra='reach' if k < 6 else 'side', eyes='happy' if k < 6 else 'normal')
        if k < 6:
            art(f, TAG, info['rh'][0], info['rh'][1] - 3)
        else:
            f.art(P.QMARK, 14, 12)
        return
    if k < 13:
        hop = k % 2
        clawd(f, x=4, view='q2r', eyes='big' if k < 9 else 'happy', y=BY - hop, legs=(1, 1, 1, 1) if hop else (0, 0, 0, 0),
              la='up' if k >= 9 else 'side', ra='up' if k >= 9 else 'side')
        sparkle(f, 36, 14, k)
        sparkle(f, 21, 20, k + 2)
        return
    if k < 16:  # wait... its own arm
        clawd(f, x=4, view='q2r', ra='mid', eyes='big', lookv=1, **kw)
        if k == 14:
            f.art(P.EXCL, 14, 11)
        return
    hop = k % 2
    clawd(f, x=4, view='front', eyes='happy', y=BY - hop, la='up' if hop else 'high', ra='high' if hop else 'up',
          legs=(1, 1, 1, 1) if hop else (0, 0, 0, 0), **kw)
    f.art(P.NOTE, 1 + (k % 3), 8)
    sparkle(f, 36, 14, k)


# --------------------------------------------------------------------------- the green one at the door
def zombie(f, x, k, swing=0, fire=False, flip=False, step=0, hop=0, arms_up=False):
    """A green shambler in a blue shirt facing left, arms held straight out; swing 1
    bangs them forward. Feet on the ground."""
    L = Canvas()
    top = GROUND - 26 - hop
    for i, lx in enumerate((0, 5)):
        lift = 1 if step and i == step - 1 else 0
        L.rect(x + lx, top + 22, 3, 4 - lift, 'b')
    L.rect(x, top + 17, 8, 5, 'b')
    L.rect(x, top + 8, 8, 9, 'C')
    L.rect(x + 7, top + 8, 1, 9, 'B')
    L.rect(x, top, 8, 8, 'E')
    L.rect(x + 5, top + 1, 2, 2, 'e')
    L.put(x + 1, top + 6, 'e')
    L.rect(x + 1, top + 3, 2, 2, 'k')
    L.rect(x + 5, top + 3, 2, 2, 'k')
    L.rect(x + 2, top + 6, 4, 1, 'e')
    if arms_up:  # flailing
        L.rect(x - 2, top + 2 + (k % 2), 3, 8, 'E')
        L.rect(x + 7, top + 3 - (k % 2), 3, 8, 'E')
    else:
        reach = 7 + swing * 2
        L.rect(x - reach, top + 9, reach + 2, 3, 'E')
        L.rect(x - reach, top + 11, reach + 2, 1, 'e')
        L.rect(x, top + 9, 2, 3, 'C')
    if fire:
        for i, (fx, fy) in enumerate(((x, top + 2), (x + 4, top), (x + 2, top + 11), (x + 5, top + 16))):
            flame(L, fx, fy, k + i, big=i == 1)
    f.blit(flipped(L, x, 8) if flip else L)


DOOR = ['nnnnnnnn', 'n7hh7hhn', 'n7hh7hhn', 'n777777n', 'n7N77N7n', 'n777777n', 'nNNNNNNn', 'n777777n', 'n7N77N7n',
        'g777777n', 'g777777n', 'n7N77N7n', 'n777777n', 'nNNNNNNn', 'n777777n', 'n7N77N7n', 'n777777n', 'nnnnnnnn']


def zombie_door(f, t, n):
    """Night. Something green bangs at the door: thud, thud, the planks start to
    crack, and Clawd throws its weight against it, sweating. Then the sun comes up,
    the green one catches fire and runs for it, and Clawd peeks out, very relieved."""
    k = t % n
    if k < 10:  # the moon and stars
        f.disc(35, 4, 3, 'w')
        f.disc(34, 3, 2, 'W')
        for (sx, sy) in ((30, 9), (5, 3), (14, 8), (38, 12)):
            f.put(sx, sy, 'W' if (sx + k) % 3 else 'L')
    else:  # the sun coming up
        r = min(4, k - 9)
        f.disc(5, 7 - r // 2, 3, 'U')
        f.ring(5, 7 - r // 2, 4 + (k % 2), 'Y')
    for y in (2, 10):  # the wall over the door
        block(f, 19, y, 'plank')
    shake = 1 if 2 <= k < 10 and k % 2 else 0
    stage = min(4, max(0, (k - 2) // 2))
    if k < 18:
        art(f, DOOR, 19 + shake, 18)
        crack(f, 19 + shake, 21, stage)
        crack(f, 19 + shake, 28, max(0, stage - 1))
    else:  # opened inwards
        art(f, [r[:2] for r in DOOR], 17, 18)
    if k < 2:
        zombie(f, 40 - k * 4, k, step=1 + k % 2)
    elif k < 11:
        zombie(f, 31, k, swing=k % 2 if k < 10 else 0)
        if 2 <= k < 10 and k % 2:
            f.art(['W.W', '.W.', 'W.W'], 27, 19)
    elif k < 14:  # it catches fire and hops about
        zombie(f, 31, k, fire=True, arms_up=True, hop=2 if k % 2 else 0)
        f.art(P.EXCL, 35, 1)
        wisp(f, 34, 8, k, c='g')
    elif k < 17:
        zombie(f, 31 + (k - 13) * 3, k, fire=True, flip=True, step=1 + k % 2)
        wisp(f, 30 + (k - 13) * 3, 10, k, c='g')
        P.speedlines(f, 30 + (k - 13) * 3, 18, k, n=2, length=3, side='l')
    if k < 18:
        brace = 2 <= k < 12
        clawd(f, x=3 if brace else 1, view='q2r', ra='reach' if brace else 'side', la='reach' if brace else 'side',
              eyes='squint' if brace and k % 2 else 'focus' if brace else 'big' if k < 2 else 'normal',
              legdx=(-1, -1, 0, 0) if brace else (0, 0, 0, 0))
        if brace:
            f.art(P.SWEAT, 2, BY - 1 + (k % 2))
        if k == 17:
            f.art(['K.K.K'], 6, 12)
        return
    clawd(f, x=10, view='q2r', eyes='happy', ra='high' if k % 2 else 'side')
    f.art(P.SWEAT, 8, BY - 2)


# --------------------------------------------------------------------------- the spiky fish
FISH = ['.UY.', 'UkUY', 'UUUU', '.YY.']
FISH_MID = ['.k.k.', 'kUUUk', 'UkUkU', 'UUUUU', 'kUYUk', '.k.k.']
FISH_BIG = ['..k.k.k..', '.kUUUUUk.', 'kUUUUUUUk', '.UkUUUkU.', 'kUUUUUUUk', '.UUYYYUU.', 'kUYYYYYUk', '.kUUUUUk.', '..k.k.k..']


def water(f, k, x0=24):
    f.rect(x0, GY + 2, 40 - x0, 10, 'B')
    f.rect(x0, GY + 5, 40 - x0, 7, 'b')
    for x in range(x0, 40, 4):
        f.put(x + (k % 2), GY + 2, 'S')


def pufferfish(f, t, n):
    """Fishing by the water. The float bobs... and dips! It yanks up a little yellow
    fish, which dangles in front of its face, puffs itself up into a spiky ball and
    pricks it on the nose. Clawd turns green, wobbling, little green swirls rising,
    while the fish deflates and plops back in."""
    k = t % n
    floor(f, xs=range(0, 24, S))
    water(f, k)
    y0 = GY - 15
    green = 1 if 10 <= k < 15 else max(0, 1 - (k - 14) * 0.25) if k >= 15 else 0
    kw = dict(body=mix('O', 'E', green), shade=mix('o', 'e', green)) if green else {}
    yank = 5 <= k < 10
    eyes = 'focus' if k < 5 else 'big' if k < 10 else 'x' if k == 10 else 'squint' if k < 16 else 'line'
    info = clawd(f, x=2 + (1 if green and k % 2 else 0), y=y0 + (2 if k >= 16 else 0), h=12 - (2 if k >= 16 else 0), view='q2r',
                 ra='up' if yank else 'mid', eyes=eyes, **kw)
    hx, hy = int(info['rh'][0]), int(info['rh'][1])
    tip = (hx + 9, hy - 10) if not yank else (hx + 4, hy - 13)
    f.line(hx, hy, tip[0], tip[1], 'N')
    if k < 5:  # waiting
        bob = (33, GY + 1 + (k % 2)) if k < 4 else (33, GY + 3)
        f.line(tip[0], tip[1], bob[0], bob[1], 'g')
        f.art(['R', 'W'], bob[0], bob[1] - 1)
        if k == 4:
            f.ring(33.5, GY + 2.5, 3, 'S')
            f.art(P.EXCL, 14, 11)
        return
    if k == 5:  # yanked out
        f.line(tip[0], tip[1], 30, 12, 'g')
        art(f, FISH, 29, 12)
        for (dx, dy) in ((-2, 4), (3, 6), (0, 8)):
            f.put(30 + dx, 12 + dy, 'S')
        return
    fx, fy = 19, 13
    if k < 11:
        f.line(tip[0], tip[1], fx + 2, fy - 1, 'g')
        a = FISH if k < 7 else FISH_MID if k == 7 else FISH_BIG
        art(f, a, fx + 2 - len(a[0]) // 2, fy)
        if k == 8:
            f.art(['W.W'], fx - 3, fy + 2)
        if k == 10:
            f.art(['.U.', 'UWU', '.U.'], fx - 2, fy + 5)
        return
    if k < 14:  # the fish drops back into the water
        art(f, FISH, 26 + (k - 11) * 3, fy + (k - 11) * 7)
        if k == 13:
            f.ring(31.5, GY + 2.5, 3, 'S')
    if green > 0.3:  # green swirls
        for i in range(3):
            p = ((k / 5) + i / 3) % 1
            f.art(['.e.', 'e.E', '.E.'], 4 + i * 6, int(BY - 2 - p * 10))


# --------------------------------------------------------------------------- wings
WINGS = ['.....LLL', '...LLpPP', '..LpPPP.', '.LpPPP..', 'LpPPP...', 'pPPP....', 'PPP.....']
ROCKET = ['.k', 'RR', 'RW', 'RR']


def winged(f, x, y, deg, eyes='happy', ra='mid'):
    """Clawd gliding on wings, tilted by deg; gives clawd()'s info."""
    L = Canvas()
    art(L, WINGS, x - 5, y - 6)
    art(L, [r.replace('p', 'P').replace('L', 'p') for r in WINGS], x - 1, y - 7)
    info = clawd(L, x=x, y=y, view='q2r', eyes=eyes, ra=ra, legs=(1, 1, 1, 1))
    f.blit(L.rotate(deg, cx=x + 8, cy=y + 6) if deg else L)
    return info


def elytra(f, t, n):
    """Glides in on a pair of wings, lights a rocket and shoots off in a trail of
    sparks, faster and faster... straight into a stone wall. Splat. It slides down the
    wall and sits up dazed, its wings in a heap."""
    k = t % n
    for y in (4, 12, 20, 28):
        block(f, 32, y, 'stone')
    if k < 4:
        winged(f, -14 + k * 5, 2 + k * 2, 15, eyes='happy')
        for i in range(2):
            f.rect(1 + i * 6 + k, 2 + i * 5, 4, 1, 'L')
        return
    if k < 8:
        x = (6, 9, 14, 18)[k - 4]
        info = winged(f, x, 10, 0 if k > 4 else 10, eyes='happy' if k < 6 else 'big', ra='mid')
        art(f, ROCKET, info['rh'][0], info['rh'][1] - 3)
        for i in range(4 + (k - 4) * 2):  # the spark trail
            f.put(x - 2 - i * 2, 18 + ((i * 7 + k) % 5) - 2, 'ZUCEP'[(i + k) % 5])
        P.speedlines(f, x - 1, 13, k, n=3, length=4 + (k - 4) * 2, side='l')
        if k == 7:
            f.art(P.EXCL, x + 4, 2)
        return
    if k == 8:  # splat
        clawd(f, x=19, y=9, w=13, h=14, eyes='x', la='up', ra='up', view='front')
        f.art(['U...U', '.W.W.', '..W..', '.W.W.', 'U...U'], 29, 6)
        bits(f, 28, 8, 'stone', 0.4, seed=2, count=4)
        return
    if k < 13:  # sliding down
        y = 9 + (k - 8) * 3
        clawd(f, x=19, y=y, w=13, h=14 - (k - 8), eyes='x' if k < 11 else 'squint', la='up', ra='up', view='front')
        return
    clawd(f, x=14, eyes='line' if k > 15 else 'squint', view='qr', y=BY + 1, h=11)
    art(f, ['..LL', '.LpP', 'LpP.', 'pP..'], 10, BY - 3)
    P.orbit(f, 22, 17, 7, 2, k, 4, ['.U.', 'UWU', '.U.'], count=3)
    art(f, ['.k', 'RR', 'RW'], 6, GROUND - 3)
    wisp(f, 7, GROUND - 4, k, count=1, c='g')


# --------------------------------------------------------------------------- the cat
CAT = ['.......Y.Y', '.......YYY', 'Y......YkY', 'Y.YYYYYYYY', 'YYnYnYnYY.', '.YYYYYYYY.', '.Y.Y..Y.Y.']
CAT_HISS = ['..Y.Y..Y.Y', '.YYYYY.YYY', 'Y.YnYnYYkY', 'Y.YYYYYYkk', '.YY....YY.', '.Y......Y.']
CAT_SIT = ['Y...Y..', 'YY.YY..', 'YYYYY..', 'YkYkY..', 'YYrYY.Y', '.YYY..Y', 'YnYnY.Y', 'YYYYYYY']


def cat_creeper(f, t, n):
    """The green walker creeps up, hissing. Clawd panics... then whips out a cat and
    holds it up. The cat hisses back, fur on end; the walker jumps a foot in the air
    and runs. The cat climbs up onto Clawd's head and purrs."""
    k = t % n
    if k < 8:
        cx = 40 - min(k, 5) * 3
        creeper(f, cx + (3 if k >= 7 else 0), step=0 if k >= 5 else 1 + k % 2)
        if k < 6:
            f.text('S' * (1 + k % 3), 26, 6, 'e')
        if k >= 6:
            f.art(P.EXCL, cx + 5, 3 - (2 if k == 7 else 0))
    elif k < 12:
        creeper(f, 28 + (k - 7) * 5, step=1 + k % 2)
        P.speedlines(f, 27 + (k - 7) * 5, 22, k, n=2, length=4, side='l')
        f.art(P.SWEAT, 34 + (k - 8) * 5, 13)
    if k < 2:
        clawd(f, x=2, view='q2r', eyes='happy')
        f.art(P.NOTE, 4, 10 - k)
        return
    if k < 5:
        clawd(f, x=2 - (k - 2), view='q2r', eyes='big', la='up', ra='up', y=BY - (1 if k % 2 else 0))
        f.art(P.EXCL, 10, 11)
        f.art(P.SWEAT, 18, 18 + (k % 2))
        return
    if k < 10:  # the cat, held out
        info = clawd(f, x=2, view='q2r', ra='reach', eyes='focus' if k < 8 else 'happy')
        hx, hy = int(info['rh'][0]), int(info['rh'][1])
        if k in (6, 7):
            art(f, CAT_HISS, hx - 3, hy - 5)
            f.art(['.W', 'W.', '.W'], hx + 8, hy - 6)
        else:
            art(f, CAT, hx - 4, hy - 5)
        return
    # the cat on its head
    clawd(f, x=10, eyes='happy', ra='up' if k in (13, 14, 15) else 'side', y=BY - (1 if k == 11 else 0))
    if k == 10:
        art(f, CAT, 16, BY - 9)
        return
    art(f, CAT_SIT, 15, BY - 8)
    if k >= 12:
        f.art(P.HEART, 26, 10 - (k % 4))


# --------------------------------------------------------------------------- the big-nosed trader
EMERALD = ['.E.', 'E5E', 'EEe', '.e.']
STICK = ['...N', '..N.', '.N..', 'N...']


def villager(f, x, k, shake=0, nod=0):
    """The big-nosed trader facing you, arms folded in its robe. Feet on the ground."""
    top = GROUND - 25
    f.rect(x, top + 9, 9, 16, 'N')
    f.rect(x + 8, top + 9, 1, 16, 'n')
    f.rect(x - 1, top + 12, 11, 3, 'n')
    f.rect(x + 3, top + 13, 3, 1, C('j'))
    hx, hy = x + shake, top + nod
    f.rect(hx, hy, 9, 9, C('j'))
    f.rect(hx + 1, hy + 3, 7, 1, 'n')
    f.put(hx + 2, hy + 4, 'E')
    f.put(hx + 6, hy + 4, 'E')
    f.put(hx + 1, hy + 4, 'W')
    f.put(hx + 7, hy + 4, 'W')
    f.rect(hx + 3, hy + 5, 3, 5, C('3'))
    f.rect(hx + 3, hy + 9, 3, 1, 'N')


def villager_stick(f, t, n):
    """Holds out an emerald. "Hmm," says the trader, and shakes its head. Two emeralds:
    "Hmm." A whole stack: "Hm!" It nods, green sparkles, and hands over... a stick.
    Clawd stares at the stick."""
    k = t % n
    vx = 27
    shake = (-1, 1, -1, 0)[k % 4] if k in (2, 3, 4, 6, 7) else 0
    nod = 1 if k in (10, 15, 17) else 0
    villager(f, vx, k, shake=shake, nod=nod)
    gems = 1 if k < 5 else 2 if k < 8 else 5 if k < 12 else 0
    has_stick = k >= 13
    eyes = 'happy' if k < 2 else 'focus' if k < 8 else 'squint' if k < 10 else 'happy' if k < 13 else 'big' if k < 15 else 'line'
    info = clawd(f, x=2, view='q2r', ra='reach' if gems else 'mid' if has_stick else 'side', eyes=eyes,
                 y=BY + (1 if k >= 19 else 0), h=12 - (1 if k >= 19 else 0))
    hx, hy = int(info['rh'][0]), int(info['rh'][1])
    for i in range(gems):
        art(f, EMERALD, hx + (i % 2) * 2, hy - 4 - i * 2)
    if k in (2, 3, 6, 7):
        P.speech(f, 16, 2, 16, 9, c='W', tail='right', text='HMM', tc='k')
        f.box(16, 2, 16, 9, 'g')
    if k in (9, 10):
        P.speech(f, 18, 2, 14, 9, c='W', tail='right', text='HM!', tc='k')
        f.box(18, 2, 14, 9, 'g')
    if k == 8:
        f.art(P.SWEAT, 14, 16)
    if k == 12:  # the hand-over
        art(f, STICK, 22, 18)
    if 10 <= k < 13 or k >= 16:
        for i in range(3):
            p = ((k / 4) + i / 3) % 1
            f.put(vx + 1 + i * 3, int(GROUND - 26 - p * 8), 'E')
    if has_stick:
        art(f, STICK, hx - 1, hy - 4)
    if k >= 15:
        f.art(['K.K.K'], 6, 11)


# --------------------------------------------------------------------------- gravel
def mound(f, k, h, eyes=True):
    """A heap of gravel h high over where Clawd stands."""
    r = rng(3)
    for y in range(GROUND - h, GROUND):
        half = 6 + (y - (GROUND - h)) * 8 // max(1, h)
        for x in range(20 - half, 20 + half):
            f.put(x, y, C(TEX['gravel'][(y + r.randint(0, 1)) % 8][x % 8]))
    f.rect(14, GROUND - h, 12, 1, 'G')
    if eyes:
        f.rect(15, GROUND - h + 6, 10, 3, 'k')
        if k % 3:
            f.rect(16, GROUND - h + 7, 2, 1, 'W')
            f.rect(22, GROUND - h + 7, 2, 1, 'W')


def gravel(f, t, n):
    """Mining upward, it knocks out the block over its head: down comes a block of
    gravel onto its hat, and another, and the lot collapses into a heap with only its
    eyes and hard-hat lamp showing. The heap shudders, bursts, and out it comes,
    spluttering, shaking pebbles off."""
    k = t % n
    hole = k >= 8
    for x in range(0, 40, S):
        if hole and x == 16:
            f.rect(16, 0, 8, 6, C('h'))
            continue
        block(f, x, -2, 'stone')
    if not hole:
        crack(f, 16, -2, min(4, k // 2))
    if k < 8:  # chipping at the ceiling
        up = k % 2 == 0
        info = hatted(f, x=12, ra='up' if up else 'high', eyes='focus' if up else 'squint', lookv=-1, lit=True)
        tool(f, PICK, info['rh'], 0, flip=True)
        if up:
            impact(f, 19, 6, k)
        return
    if k == 8:
        hatted(f, x=12, eyes='normal', lookv=-1, lit=True)
        bits(f, 16, -2, 'stone', 0.5, seed=5)
        return
    if k == 9:
        hatted(f, x=12, eyes='big', lookv=-1, lit=True)
        block(f, 16, 0, 'gravel')
        f.art(P.EXCL, 30, 10)
        return
    if k < 12:  # onto its hat, then another
        squash = k - 9
        hatted(f, x=12 - squash, w=16 + 2 * squash, y=BY + 2 * squash, h=12 - 2 * squash, eyes='squint', lit=True)
        block(f, 16, BY - 13 + 2 * squash, 'gravel')
        if k == 11:
            block(f, 16, BY - 21 + 2 * squash, 'gravel')
        return
    if k < 17:  # buried
        h = 18 if k > 12 else 15
        mound(f, k, h)
        art(f, LAMP, 18, GROUND - h - 3)
        if 13 <= k < 16 and k % 2:
            for (px, py) in ((7, 32), (31, 31), (10, 26)):
                f.put(px + (k % 3), py, 'g')
        return
    if k == 17:  # bursts out
        bits(f, 12, 24, 'gravel', 0.5, seed=6, count=8)
        bits(f, 20, 24, 'gravel', 0.5, seed=7, count=8)
    mound(f, k, 4, eyes=False)
    hatted(f, x=12 + (k % 2 if k > 17 else 0), y=BY - (3 if k == 17 else 0), eyes='squint' if k < 19 else 'line', lit=True,
           legs=(1, 1, 1, 1) if k == 17 else (0, 0, 0, 0))
    for (px, py) in ((15, 26), (22, 24), (25, 29), (17, 30)):
        f.put(px, py, 'g')
    if k >= 18:
        f.art(P.PUFF_S, 30, 22 - (k % 2))


add('blk_dig_down', '往脚下挖掉进坑', 'Dug straight down', dig_down, n=20,
    dur=beats(20, 120, {0: 220, 10: 420, 12: 140, 13: 260, 15: 320, 17: 300, 19: 500}))
add('blk_creeper_chase', '被苦力怕追', 'Chased by a creeper', creeper_chase, n=16, dur=100)
add('blk_creeper_boom', '苦力怕在身后嘶嘶……砰', 'Sss... boom', creeper_boom, n=22,
    dur=beats(22, 130, {6: 160, 7: 260, 9: 240, 11: 300, 12: 90, 13: 120, 15: 260, 17: 300, 19: 320, 21: 500}))
add('blk_golem_cos', 'cos 铁傀儡送小红花', 'Iron golem costume', golem_cos, n=18, dur=beats(18, 160, {2: 240, 12: 260, 15: 300, 17: 400}))
add('blk_tall_stare', '和末影人对视', 'Eyes met the tall one', tall_stare, n=20, dur=beats(20, 150, {3: 260, 5: 300, 7: 200, 13: 260, 15: 260, 19: 400}))
add('blk_nether_portal', '进下界传送门屁股着火', 'Through the purple portal', nether_portal, n=22,
    dur=beats(22, 140, {2: 220, 6: 260, 8: 300, 13: 260, 14: 300, 15: 120, 19: 260, 21: 500}))
add('blk_bed_boom', '在下界睡觉床炸了', 'Bedtime in the hot place', bed_boom, n=20,
    dur=beats(20, 150, {2: 260, 5: 300, 7: 400, 8: 90, 9: 110, 11: 200, 13: 300, 16: 300, 19: 500}))
add('blk_ghast_tennis', '一拳把火球打回去', 'Return to sender', ghast_tennis, n=22,
    dur=beats(22, 130, {2: 300, 3: 260, 6: 200, 7: 260, 10: 300, 13: 200, 17: 260, 21: 500}))
add('blk_skeleton_shield', '举盾挡箭插成刺猬', 'Shield up', skeleton_shield, n=22,
    dur=beats(22, 130, {1: 260, 2: 160, 12: 260, 14: 300, 16: 300, 21: 400}))
add('blk_wolf_tame', '喂三根骨头驯服狼', 'Taming a wolf', wolf_tame, n=22,
    dur=beats(22, 150, {4: 260, 5: 300, 7: 260, 8: 300, 10: 260, 11: 400, 17: 300, 21: 400}))
add('blk_jeb_sheep', '给羊取名 jeb_ 变彩虹', 'jeb_', jeb_sheep, n=20, dur=beats(20, 150, {3: 260, 5: 260, 6: 300, 14: 400, 19: 300}))
add('blk_zombie_door', '僵尸敲门撑到天亮', 'Something at the door', zombie_door, n=22,
    dur=beats(22, 140, {1: 260, 9: 200, 10: 300, 11: 300, 15: 200, 17: 300, 21: 400}))
add('blk_pufferfish', '钓到河豚被扎中毒', 'Caught a pufferfish', pufferfish, n=20,
    dur=beats(20, 150, {3: 260, 4: 300, 5: 160, 7: 200, 9: 260, 10: 400, 13: 260, 19: 500}))
add('blk_elytra', '鞘翅冲刺撞墙', 'Wings and a rocket', elytra, n=20, dur=beats(20, 120, {3: 160, 4: 260, 7: 160, 8: 500, 12: 260, 19: 500}))
add('blk_cat_creeper', '掏出猫吓跑苦力怕', 'Creepers hate cats', cat_creeper, n=20,
    dur=beats(20, 140, {1: 260, 4: 200, 5: 260, 6: 260, 7: 300, 10: 260, 19: 400}))
add('blk_villager_stick', '村民收了绿宝石只给根木棍', 'A fair trade', villager_stick, n=22,
    dur=beats(22, 150, {1: 260, 3: 300, 7: 300, 8: 260, 10: 300, 12: 260, 13: 400, 18: 400, 21: 500}))
add('blk_gravel', '挖头顶被沙砾埋了', 'Gravel', gravel, n=20, dur=beats(20, 120, {8: 200, 9: 300, 11: 260, 13: 400, 16: 300, 17: 160, 19: 400}))
