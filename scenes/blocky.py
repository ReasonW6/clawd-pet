"""A blocky world of its own: mining, crafting, building and farming with cubes.

Only the idea is borrowed from block-building games: the blocks, tools and items are drawn
here in Clawd's own flat pixel style, with no creatures, textures or interface taken from
any game. Clawd wears a miner's hard hat for the digging ones.

Shared look: blocks are 8x8 faces lit from the top left (a light top edge and left
column, a dark bottom edge and right column) with a few specks of texture; tools are drawn
on the diagonal so that turning them by quarter turns keeps their edges crisp.
"""
import math

from engine import Canvas, GROUND, BX, BY, add, clawd, mini, beats, rng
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
    '6': '#d9a66c',  # plank, light
    '7': '#b9844f',  # plank
    '8': '#3f8fae',  # gem, dark
    '9': '#c4862e',  # gold, dark
    '0': '#4a77b4',  # water, deep
    'i': '#e3e1da',  # iron, light
    'j': '#ff8c2a',  # lava, hot
    'q': '#f9f1dd',  # paper
    'h': '#2b282b',  # rock in the dark
    'c': '#4f9a3e',  # the green walker, mid
    'v': '#1c1a20',  # the tall one, black
    'x': '#e58c98',  # pig pink, shade
    'z': '#c96a2c',  # pumpkin, shade
}


def art(f, a, x, y, flip=False):
    f.art(a, int(x), int(y), flip=flip, cmap=X)


def C(c):
    """A colour by art character: a palette letter or one of X."""
    return X.get(c, c)


def lerp(a, b, p):
    return a + (b - a) * p


def ease(p):
    p = max(0.0, min(1.0, p))
    return p * p * (3 - 2 * p)


# --------------------------------------------------------------------------- blocks
S = 8  # a block's side
TEX = {
    'stone': ['GGGGGGG1', 'G111g111', 'G1111112', 'G1g11g12', 'G11111g2', 'Gg111112', 'G11g1112', '1g222222'],
    'dark': ['1gggggg2', 'g2ggg2g2', 'gggggg22', 'gg2gg2g2', 'ggggg222', 'g2gggg22', 'ggg2gg22', 'g2222222'],
    'dirt': ['333333N3', '3NNnNNNn', '3NNNNnNn', '3nNNNNNn', '3NNNnNNn', '3NnNNNNn', '3NNNNnNn', 'Nnnnnn4n'],
    'grass': ['55555E55', '5EEE5EEe', 'EeEEeEee', 'NeNnNeNn', '3NNNNnNn', '3NnNNNNn', '3NNNnNNn', 'Nnnnnn4n'],
    'log': ['NnN4NnNn', 'Nn3NnN4n', '3nNNn3Nn', 'NnN4NnNn', 'N4NnN3Nn', 'NnNNn4Nn', '3nN4NnNn', 'Nn4NnNnn'],
    'plank': ['66666667', '6777777N', 'nnnnnnnn', '7777N777', '777N7777', 'nnnnnnnn', '6777777N', '7NNNNNNN'],
    'leaf': ['55E5E5Ee', '5EeEEaEe', 'EEE5EEea', 'EaEEe5Ee', '5EEeEEae', 'EEaEE5Ee', 'E5EEeEaa', 'eeaeeaaa'],
    'gem': ['GGGGGGG1', 'G1CS11g1', 'G1C8111g', 'G11g1SC2', 'G1111C82', 'GSC1g112', 'G88111g2', '1g222222'],
    'gold': ['GGGGGGG1', 'G1UY1112', 'G1Y9g112', 'G1111UY2', 'G1g1Y912', 'GUY11112', 'G99g1g12', '1g222222'],
    'lava': ['UjFjUFFj', 'jFFRFjUF', 'FjUFFRFj', 'RFFjUFjF', 'FUjFFjFR', 'jFRFjUFj', 'FjFUFFRF', 'RFjFRFjR'],
    'sand': ['yyyyyyyT', 'yTTTTyTY', 'yTyTTTTY', 'yTTTYTTY', 'yTTyTTyY', 'yYTTTTTY', 'yTTTyTTY', 'TYYYYYYY'],
    'water': ['SSSSSSSB', 'SBBBBSBB', 'BBSBBBB0', 'BBBBBBB0', 'BB0BSBB0', 'BBBBBBB0', 'SBBB0BB0', 'B0000000'],
    'farm': ['nnnnnnnn', '4n4n4n4n', '3NNnNNNn', '3NNNNnNn', '3nNNNNNn', '3NNNnNNn', '3NnNNNNn', 'Nnnnnn4n'],
    'farmwet': ['44444444', '4n4n4n4n', 'NnnnnnN4', 'NnnNnnn4', 'nnnnnNn4', 'NnnnnnN4', 'NnNnnnn4', 'n4444444'],
    'table': ['6n66n667', '7nnnnnnN', '6n66n667', '7nnnnnnN', '7NN7NNNN', '7g1n7NnN', '7g1n7NnN', 'nnnnnnnn'],
}


def block(f, x, y, kind):
    art(f, TEX[kind], x, y)


def dim(f, x, y, kind, deep=False):
    """The block in the dark: its own texture shades down (further down when `deep`)."""
    if deep:
        art(f, [''.join('k' if c in 'G1' else 'h' if c in 'g2' else 'b' if c in 'SC8' else 'n' if c in 'UY9' else c
                        for c in row) for row in TEX[kind]], x, y)
        return
    down = {'G': '1', '1': 'g', 'g': '2', '2': 'k', 'W': 'G', 'S': 'C', 'C': '8', '8': 'b', 'U': 'Y', 'Y': '9', '9': 'n',
            '3': 'N', 'N': 'n', 'n': '4', '4': 'k', '5': 'E', 'E': 'e', 'e': 'a', 'a': 'k', '6': '7', '7': 'N'}
    art(f, [''.join(down.get(c, c) for c in row) for row in TEX[kind]], x, y)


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


def mini_block(f, x, y, kind, s=4):
    """A dropped block, shrunk to s x s (corners and middle of its texture)."""
    tex = TEX[kind]
    picks = [round(i * (S - 1) / (s - 1)) for i in range(s)]
    for j, ty in enumerate(picks):
        for i, tx in enumerate(picks):
            f.put(x + i, y + j, C(tex[ty][tx]))


def bits(f, x, y, kind, p, seed=1, count=6):
    """Chips flying off a block that just broke, p from 0 to 1, falling as they go."""
    r = rng(seed)
    cols = [C(c) for c in ''.join(TEX[kind]) if c not in '24n']
    for i in range(count):
        vx, vy = r.uniform(-7, 7), r.uniform(-9, -4)
        px, py = x + 4 + vx * p, y + 4 + vy * p + 14 * p * p
        f.rect(int(px), int(py), 2 if i % 3 == 0 else 1, 2 if i % 3 == 0 else 1, cols[(i * 5) % len(cols)])


def bob_drop(f, x, y, kind, t, s=4):
    """A dropped block hovering over the ground and slowly bobbing, with its shadow."""
    up = (0, 1, 1, 1, 0, 0)[t % 6]
    f.rect(x, GROUND - 1, s, 1, C('2'))
    mini_block(f, x, y - up, kind, s)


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
SWORD = [
    '.........WS',
    '........WSC',
    '.......WSC8',
    '......WSC8.',
    '.....WSC8..',
    '..g.WSC8...',
    '..ggSC8....',
    '...gg8.....',
    '..7Ngg.....',
    '.7N..g.....',
    'nN.........',
]
HOE = [
    '....SCCC...',
    '...SC888C..',
    '......7N88.',
    '.....7N....',
    '....7N.....',
    '...7N......',
    '..7N.......',
    '.7N........',
    '7N.........',
    'n..........',
]
TORCH = ['.U.', 'UjU', 'jFj', '.F.', '.7.', '.N.', '.N.', '.n.']
GEM = ['..WC...', '.WSCC..', 'WSSCC8.', 'SCCC88.', '.C888..', '..88...']
INGOT = ['.UUUUU.', 'UYYYYY9', 'Y99999n']
BREAD = ['..677776..', '.67767767.', '6776776776', '7N7N7N7N7N', 'NNNNNNNNNn']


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


def swoosh(f, cx, cy, r, a0, a1, c='W', c2='S'):
    """A swing's motion arc around (cx, cy), from angle a0 to a1 (degrees, 0 = right,
    90 = down), bright at the leading end."""
    steps = max(2, int(abs(a1 - a0) / 8))
    for i in range(steps + 1):
        a = math.radians(lerp(a0, a1, i / steps))
        x, y = cx + math.cos(a) * r, cy + math.sin(a) * r
        f.put(x, y, c if i > steps * 0.6 else c2)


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


def glow(f, cx, cy, r, c='U', t=0):
    """A ring of light flecks around (cx, cy), twinkling with t."""
    for i in range(8):
        a = math.radians(i * 45 + (t % 2) * 22)
        f.put(cx + math.cos(a) * r, cy + math.sin(a) * r, c)


def sparkle(f, x, y, k):
    """One twinkle: a dot, a small cross, a big cross, a dot."""
    s = k % 4
    if s == 0:
        f.put(x, y, 'W')
    elif s == 1:
        f.art(['.U.', 'UWU', '.U.'], x - 1, y - 1)
    elif s == 2:
        f.art(['..U..', '..W..', 'UWWWU', '..W..', '..U..'], x - 2, y - 2)


def ground(f, kind='grass', x0=0, x1=40, y=GROUND, skip=()):
    """A row of blocks for it to stand on; only their top half shows below its feet."""
    for i, x in enumerate(range(x0, x1, S)):
        if i not in skip:
            block(f, x, y, kind)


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


# --------------------------------------------------------------------------- getting ready
def gear_up(f, t, n):
    """The hard hat drops onto its head, it clicks the lamp on, pulls the pickaxe out
    from behind its back, has a practice swing and holds it up, ready."""
    k = t % n
    if k < 2:  # the hat coming down
        info = hatted(f, hat_dy=-(14 if k == 0 else 7), eyes='normal', lookv=-1)
        if k == 1:
            f.put(17, 4, 'W')
            f.put(22, 6, 'W')
        return
    if k == 2:  # bonk
        info = hatted(f, x=BX - 1, w=18, y=BY + 2, h=10, eyes='squint')
        P.dust(f, BX - 2, GROUND, 0.4)
        P.dust(f, BX + 18, GROUND, 0.4, flip=True)
        return
    if k == 3:
        info = hatted(f, eyes='blink')
        return
    if k < 6:  # lamp on
        info = hatted(f, lit=k == 5, ra='up', eyes='normal' if k == 4 else 'happy')
        if k == 5:
            for (x, y) in ((20, 10), (24, 11), (16, 11), (20, 7)):
                f.put(x, y, 'U')
        return
    if k == 6:  # turning to reach behind
        info = hatted(f, view='qr', la='low', eyes='normal')
        return
    if k == 7:  # the pickaxe comes out from behind
        info = hatted(f, x=BX - 2, view='q2r', ra='low', eyes='focus')
        tool(f, PICK, info['rh'], 2)
        return
    if k < 10:  # up it comes
        info = miner(f, BX - 2, ra='up' if k == 8 else 'high', turn=-1 if k == 8 else 0, eyes='normal')
        if k == 9:
            sparkle(f, 33, 15, 1)
        return
    if k < 14:  # a practice swing
        phase = (0, 1, 2, 3)[k - 10]
        info = miner(f, BX - 6, phase)
        if phase == 1:
            swoosh(f, info['rh'][0], info['rh'][1], 10, -110, -20)
        if phase == 2:
            swoosh(f, info['rh'][0], info['rh'][1], 10, -40, 40, c='S', c2='L')
        return
    # ready: pickaxe held high, a little hop
    up = k in (15, 16)
    info = hatted(f, lit=True, y=BY - (2 if up else 0), ra='up', eyes='happy', legs=(1, 1, 1, 1) if up else (0, 0, 0, 0))
    tool(f, PICK, info['rh'], 0)
    sparkle(f, 36, 10 - (2 if up else 0), k)
    sparkle(f, 6, 14, k + 2)


# --------------------------------------------------------------------------- mining
def wall(f, kinds, x=28, y=20, cols=2):
    """Blocks stacked in a wall from (x, y), left to right then down; None leaves a gap."""
    for i, kind in enumerate(kinds):
        if kind:
            block(f, x + (i % cols) * S, y + (i // cols) * S, kind)


def mine_stone(f, t, n):
    """Chips away at a stone block: four swings, the cracks spreading, then it gives and
    pops out as a little block that floats over the ground, bobbing."""
    k = t % n
    broken = k >= 16
    wall(f, ['stone', 'stone', None if broken else 'stone', 'dirt'])
    if not broken:
        crack(f, 28, 28, min(4, (k + 2) // 4))
    if k < 16:
        info = miner(f, 3, k % 4)
        if k % 4 == 2:
            impact(f, 31, 30, k)
            bits(f, 28, 26, 'stone', 0.15, seed=k, count=3)
        if k % 4 == 1:
            swoosh(f, info['rh'][0], info['rh'][1], 10, -100, -10)
        return
    if k < 18:
        miner(f, 3, ra='high', turn=0, eyes='big' if k == 16 else 'normal')
        bits(f, 28, 28, 'stone', (k - 15) / 3, seed=4)
        return
    miner(f, 3, ra='high', turn=0, eyes='happy', y=BY - (1 if k == 19 else 0))
    bob_drop(f, 30, 31, 'stone', k)


def ore_find(f, t, n):
    """Three swings at a speckled block, it breaks and out comes a gem. It drops the
    pickaxe, snatches the gem up and holds it high, sparkling."""
    k = t % n
    broken = k >= 12
    wall(f, ['stone', 'gold', None if broken else 'gem', 'stone'])
    if not broken:
        crack(f, 28, 28, min(4, (k + 2) // 3))
        info = miner(f, 3, k % 4)
        if k % 4 == 2:
            impact(f, 31, 30, k)
        return
    if k < 15:
        info = miner(f, 3, ra='high', turn=0, eyes='big')
        bits(f, 28, 28, 'gem', min(1, (k - 11) / 3), seed=2)
        y = 29 - (1 if k % 2 else 0)
        art(f, GEM, 29, y)
        sparkle(f, 36, 27, k)
        if k >= 13:
            f.art(P.EXCL, 18, 10)
        return
    if k < 17:  # over it goes, grabbing
        info = hatted(f, x=7 + (k - 15) * 3, view='q2r', ra='reach', eyes='focus', legs=walk_legs(k % 2))
        art(f, GEM, int(info['rh'][0]), 26 if k == 16 else 29)
        return
    up = k in (18, 20)
    info = hatted(f, lit=True, x=BX + 1, y=BY - (2 if up else 0), la='up', ra='up', eyes='happy', legs=(1, 1, 1, 1) if up else (0, 0, 0, 0))
    art(f, GEM, 17, 9 - (2 if up else 0))
    for i, (x, y) in enumerate(((14, 7), (27, 9), (20, 4), (8, 16), (32, 16))):
        sparkle(f, x, y - (2 if up else 0), k + i)
    tool(f, PICK, (25, 35), 0)


# --------------------------------------------------------------------------- torch
CAVE = [['stone', 'stone', 'gold'], ['stone', 'stone', 'stone'], ['dark', 'gem', 'stone']]


def torch(f, t, n):
    """In a dark cave, only its hard-hat lamp lit, it looks about, sets a torch on the
    wall and the light spreads over the rock, showing up a gem."""
    k = t % n
    tx, ty = 27, 21  # where the torch goes
    r = -1 if k < 9 else min(30, (k - 8) * 5)
    beam = (20, 17) if k < 4 and k % 4 < 2 else (22, 21) if k < 9 else None
    for j, row in enumerate(CAVE):
        for i, kind in enumerate(row):
            x, y = 16 + i * S, 12 + j * S
            d = math.hypot(x + 4 - tx, y + 4 - ty)
            if d <= r:
                block(f, x, y, kind)
            elif d <= r + 7 or (beam and math.hypot(x + 4 - beam[0], y + 4 - beam[1]) < 6):
                dim(f, x, y, kind)
            else:
                dim(f, x, y, kind, deep=True)
    if k >= 9:
        art(f, TORCH if k % 2 else ['.j.', 'UjF', 'jFj', '.F.', '.7.', '.N.', '.N.', '.n.'], tx - 1, ty - 4)
        glow(f, tx, ty - 3, 4, 'y' if k % 2 else 'U', k)
    if k < 4:  # looking about
        info = hatted(f, lit=True, x=2, view='q2r' if k % 4 < 2 else 'qr', eyes='focus', look=1 if k % 2 else 0)
        f.put(int(info['head'][0]) + 9, 15, 'y')
        f.put(int(info['head'][0]) + 11, 15, 'y')
        return
    if k < 7:  # out comes a torch
        info = hatted(f, lit=True, x=2, view='q2r', ra='high', eyes='normal' if k < 6 else 'happy')
        art(f, TORCH if k % 2 else ['.j.', 'UjF', 'jFj', '.F.', '.7.', '.N.', '.N.', '.n.'], info['rh'][0] - 1, info['rh'][1] - 6)
        return
    if k < 9:  # onto the wall
        info = hatted(f, lit=True, x=4, view='q2r', ra='reach', eyes='focus')
        art(f, TORCH, tx - 1, ty - 4 + (1 if k == 7 else 0))
        return
    if k < 15:
        info = hatted(f, lit=True, x=3, view='q2r', eyes='big' if k < 12 else 'normal', tilt=1 if k < 12 else 0)
        return
    up = k in (16, 18)
    info = hatted(f, lit=True, x=3, y=BY - (2 if up else 0), view='q2r', la='up', ra='up', eyes='happy', legs=(1, 1, 1, 1) if up else (0, 0, 0, 0))
    sparkle(f, 26, 30, k)
    sparkle(f, 35, 14, k + 2)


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


# --------------------------------------------------------------------------- lava
LAVA_FRONT = {9: 26, 10: 24, 11: 22, 12: 21, 13: 20}


def lava(f, t, n):
    """Breaks into the rock and there is lava behind it. It leaps back as the lava
    spills out towards its feet, slaps a block down in its way, and wipes its brow."""
    k = t % n
    broken = k >= 8
    wall(f, ['stone', 'stone', 'lava' if broken else 'stone', 'stone'])
    if not broken:
        crack(f, 28, 28, min(4, (k + 2) // 2))
    if broken:  # the spill along the ground, stopped by the block once it is down
        front = LAVA_FRONT.get(k, 20 if k < 14 else 28)
        if k >= 14:
            front = 28
        for x in range(front, 28):
            f.put(x, GROUND - 1, C('jFUF'[(x + k) % 4]))
            if (x + k) % 3:
                f.put(x, GROUND - 2, C('Fj'[(x + k) % 2]))
        if k % 2 and k < 14:
            f.put(front + 2, GROUND - 4, 'F')
        for i in range(3):  # heat shimmer
            if (k + i) % 3 == 0:
                f.put(29 + i * 3, 26 - (k % 4), 'F')
    if k < 8:
        info = miner(f, 3, k % 4)
        if k % 4 == 2:
            impact(f, 31, 30, k)
        return
    if k == 8:
        miner(f, 3, ra='high', turn=0, eyes='big')
        f.art(P.EXCL, 20, 9)
        return
    if k < 12:  # leaping back
        jump = {9: (1, -4), 10: (-1, -6), 11: (-2, -2)}[k]
        info = hatted(f, hat_dy=-2 if k == 10 else 0, x=jump[0], y=BY + jump[1], view='q2r', la='up', ra='up', eyes='big', legs=(1, 1, 1, 1))
        tool(f, PICK, (info['rh'][0], info['rh'][1]), -1)
        f.art(P.SWEAT, info['x'] - 4, info['y'] + 1)
        return
    if k < 14:  # quick, a block in the way
        info = hatted(f, x=-1, view='q2r', ra='reach', eyes='focus')
        mini_block(f, int(info['rh'][0]) + 1, 27, 'stone', 4)
        return
    block(f, 20, 28, 'stone')
    if k < 18:  # phew
        info = hatted(f, x=-1, y=BY + (1 if k % 2 else 0), h=12 - (1 if k % 2 else 0), view='qr', eyes='closed')
        f.art(P.SWEAT, 16, 20 + (k - 14) * 2)
        if k >= 16:
            f.art(P.PUFF_S, 18, 27)
        return
    info = hatted(f, x=-1, view='q2r', eyes='happy' if k % 2 else 'normal', ra='high')



# --------------------------------------------------------------------------- the floating tree
def tree(f, logs=(28, 20, 12), x=28):
    for y in logs:
        block(f, x, y, 'log')
    for (lx, ly) in ((20, 4), (28, 4), (36, 4), (20, 12), (36, 12), (24, -4), (32, -4)):
        block(f, lx, ly, 'leaf')


def punch_tree(f, t, n):
    """No tools yet: it punches the tree, a log pops out... and the rest of the tree
    stays put, hanging in the air. It stares up at it, shrugs, and hugs its log."""
    k = t % n
    gone = k >= 8
    tree(f, logs=(20, 12) if gone else (28, 20, 12))
    if not gone:
        crack(f, 28, 28, min(4, (k + 1) // 2))
    if k < 8:
        hit = k % 2 == 1
        clawd(f, x=7 if hit else 6, view='q2r', ra='reach' if hit else 'side', eyes='squint' if hit else 'focus')
        if hit:
            impact(f, 29, 30, k, c='N')
            if k % 4 == 1:
                art(f, ['.E', 'Ee'], 21 + k, 12 + k)
        return
    if k < 10:
        clawd(f, x=6, view='q2r', eyes='happy')
        bits(f, 28, 28, 'log', (k - 7) / 3, seed=3)
        bob_drop(f, 30, 31, 'log', k, s=5)
        return
    if k < 14:  # ...the tree is still up there
        clawd(f, x=6, view='q2r', tilt=1, eyes='big' if k < 12 else 'line', lookv=-1)
        bob_drop(f, 30, 31, 'log', k, s=5)
        if k < 12:
            f.art(P.QMARK, 14, 9)
        else:
            for i in range(min(3, k - 11)):
                f.put(12 + i * 3, 12, 'K')
        return
    if k < 16:  # a shrug
        clawd(f, x=6, view='front' if k == 14 else 'q2r', la='high', ra='high', eyes='line')
        bob_drop(f, 30, 31, 'log', k, s=5)
        return
    # a log is a log: picked up and hugged
    info = clawd(f, x=8, la='front', ra='front', eyes='happy', y=BY + (1 if k % 2 else 0), h=12 - (1 if k % 2 else 0))
    mini_block(f, 16, 30, 'log', 5)
    art(f, ['.E', 'Ee'], 22 + (k - 16), 14 + (k - 16) * 3)
    if k % 2 == 0:
        f.art(P.HEART, 25, 15)


# --------------------------------------------------------------------------- crafting
GRID = (21, 3)  # the crafting grid's top-left


def grid(f, filled, glow_=False):
    """The 3x3 crafting grid floating over the table: a wooden frame, nine slots, the
    planks and sticks put in so far (`filled` of the five)."""
    x0, y0 = GRID
    f.rect(x0, y0, 17, 17, C('7'))
    f.box(x0, y0, 17, 17, 'n')
    for j in range(3):
        for i in range(3):
            f.rect(x0 + 1 + i * 5, y0 + 1 + j * 5, 5, 5, 'n')
            f.rect(x0 + 2 + i * 5, y0 + 2 + j * 5, 4, 4, 'U' if glow_ else 'T')
    put = [(0, 0, 'plank'), (1, 0, 'plank'), (2, 0, 'plank'), (1, 1, 'stick'), (1, 2, 'stick')]
    for (i, j, what) in put[:filled]:
        x, y = x0 + 2 + i * 5, y0 + 2 + j * 5
        if what == 'plank':
            mini_block(f, x, y, 'plank')
        else:
            f.rect(x + 1, y, 2, 4, 'N')
            f.rect(x + 2, y, 1, 4, 'n')


def craft(f, t, n):
    """Taps the crafting table, a grid opens over it, and it lays in three planks and
    two sticks. The grid glows, the pieces vanish, and a new pickaxe floats up."""
    k = t % n
    block(f, 26, 28, 'table')
    if k < 2:
        clawd(f, x=7, view='q2r', ra='reach' if k == 1 else 'side', eyes='normal')
        if k == 1:
            sparkle(f, 30, 24, 1)
        return
    if k < 12:
        filled = min(5, (k - 1) // 2)
        grid(f, filled, glow_=k in (11,))
        clawd(f, x=6, view='q2r', ra='up' if k % 2 else 'high', tilt=1, eyes='focus' if k < 11 else 'big')
        return
    if k < 14:  # poof
        P.orbit(f, 29, 11, 6, 6, k, 4, ['W'], count=6)
        f.art(P.PUFF, 27, 9)
        clawd(f, x=6, view='q2r', tilt=1, eyes='big')
        if k == 13:
            tool(f, PICK, (25, 19), 0)
        return
    if k < 16:  # grabbing it
        bob = 1 if k == 15 else 0
        tool(f, PICK, (25, 21 - bob), 0)
        sparkle(f, 34, 10, k)
        clawd(f, x=6, view='q2r', ra='reach' if k == 15 else 'side', eyes='happy')
        return
    up = k in (17, 19)
    info = clawd(f, x=8, y=BY - (2 if up else 0), ra='up', eyes='happy', legs=(1, 1, 1, 1) if up else (0, 0, 0, 0))
    tool(f, PICK, info['rh'], 0)
    sparkle(f, 35, 8 - (2 if up else 0), k)
    sparkle(f, 6, 12, k + 1)


# --------------------------------------------------------------------------- furnace
FURNACE = ['G1111112', '12222222', '1g1g1g12', '1kkkkkg2', '1k...kg2', '1kkkkkg2', '1g1g1g12', '22222222']
FLAMES = (['..j..', '.jUj.', 'jFUFj'], ['.j...', '.jj..', 'jFUFj'], ['...j.', '..jj.', 'jFUFj'])


def furnace(f, x, y, fire=0, t=0):
    """A stone furnace; `fire` 0 (cold), 1 (low), 2 (roaring)."""
    art(f, FURNACE, x, y)
    f.rect(x + 2, y + 4, 4, 1, 'k')
    if fire:
        fl = FLAMES[t % 3]
        art(f, fl[-fire:] if fire == 1 else fl, x + 2 - 1 + 1, y + 5 - (len(fl) - 1) if fire == 2 else y + 5)


def smelt(f, t, n):
    """Puts ore in the furnace and lights it. It waits, tapping its foot, as the fire
    roars and the bar fills; then out pops a shiny ingot, which it holds up."""
    k = t % n
    fx, fy = 27, 28
    fire = 0 if k < 3 or k >= 13 else 1 if k < 5 else 2
    if k >= 3 and k < 13:  # the bar over it
        f.rect(fx - 1, fy - 7, 11, 4, 'k')
        f.rect(fx, fy - 6, 9, 2, C('2'))
        f.rect(fx, fy - 6, (k - 2) * 9 // 10, 2, 'F' if k < 12 else 'E')
        P.rising(f, P.PUFF_S, k, 6, fx + 6, fy - 9, count=2, height=10, sway=1, seed=2)
    big = Canvas()
    FB = ['G111111112', '1222222222', '1g1g1g1g12', '1kkkkkkkg2', '1khhhhhhg2', '1khhhhhhg2', '1kkkkkkkg2', '1g1g1g1g12', '2222222222']
    art(big, FB, fx - 1, fy - 1)
    f.blit(big)
    if fire:
        fl = FLAMES[k % 3]
        for j, row in enumerate(fl[3 - (fire + 1):]):
            art(f, [row], fx + 1, fy + 5 - (fire - 1) + j - 1)
        f.put(fx + 2, fy + 6, 'U')
    if k < 3:  # the ore goes in
        info = clawd(f, x=5, view='q2r', ra='reach' if k >= 1 else 'mid', eyes='focus')
        if k < 2:
            mini_block(f, int(info['rh'][0]), int(info['rh'][1]) - 2, 'gold')
        return
    if k < 13:  # waiting
        tap = k % 2
        clawd(f, x=4, view='q2r', eyes='blink' if k == 8 else 'normal', legs=(0, 0, 0, tap), look=0)
        if k in (6, 7, 10, 11):
            f.art(P.NOTE, 9 + (k % 2), 10 - (k % 2))
        return
    if k < 15:  # ding: out it comes
        clawd(f, x=4, view='q2r', eyes='big', tilt=1)
        art(f, INGOT, fx + 1 - (k - 13) * 4, fy - 2 - (k - 13) * 4)
        f.art(['.U.', 'UWU', '.U.'], fx + 4, fy - 6)
        return
    up = k in (16, 18)
    info = clawd(f, x=6, y=BY - (2 if up else 0), view='q2r', ra='up', eyes='happy', legs=(1, 1, 1, 1) if up else (0, 0, 0, 0))
    hx, hy = int(info['rh'][0]), int(info['rh'][1])
    art(f, INGOT, hx - 3, hy - 3)
    f.put(hx - 2 + (k % 4), hy - 3, 'W')
    sparkle(f, hx + 5, hy - 5, k)


# --------------------------------------------------------------------------- building a hut
HUT = [(16, 28, 'plank'), (32, 28, 'plank'), (16, 20, 'plank'), (32, 20, 'plank'), (24, 20, 'glass'),
       (16, 12, 'plank'), (24, 12, 'plank'), (32, 12, 'plank'), (16, 4, 'log'), (24, 4, 'log'), (32, 4, 'log')]
TEX['glass'] = ['iiiiiiii', 'iSSSSWSi', 'iSSSWSSi', 'iSSWSSSi', 'iSSSSSSi', 'iSSSSSWi', 'iSSSSWSi', 'iiiiiiii']


def hut(f, built, door=False, open_=False, face=None):
    for (x, y, kind) in HUT[:built]:
        block(f, x, y, kind)
    if face is not None:  # someone at the window
        f.rect(25, 21, 6, 6, 'O')
        f.rect(25, 21, 6, 1, 'o')
        f.rect(26, 23, 1, 2 if face != 'blink' else 1, 'K')
        f.rect(29, 23, 1, 2 if face != 'blink' else 1, 'K')
        f.put(30, 22, 'W')
    if door:
        f.rect(24, 28, 8, 8, 'n' if open_ else C('7'))
        if not open_:
            f.box(24, 28, 8, 8, 'n')
            f.rect(27, 28, 1, 8, 'n')
            f.put(29, 32, 'Y')


def build_hut(f, t, n):
    """Puts up a little hut block by block: walls, a glass window, a log roof, a door.
    Then it walks in, and its face turns up at the window."""
    k = t % n
    built = min(len(HUT), k + 1)
    if k < 11:
        hut(f, built)
        x, y, _ = HUT[k]
        f.art(P.PUFF_S, x + 3, y - 1)
        clawd(f, x=-2, view='q2r', ra='reach' if k % 2 == 0 else 'high', eyes='focus', tilt=1 if y < 20 else 0)
        return
    if k < 14:
        hut(f, built, door=k >= 12)
        clawd(f, x=-2, view='q2r', la='up' if k == 13 else 'side', ra='up' if k == 13 else 'reach', eyes='happy')
        if k == 12:
            sparkle(f, 27, 30, 1)
        return
    if k < 17:  # walks over and in
        x = 1 + (k - 14) * 5
        clawd(f, x=x, view='q2r', eyes='normal', legs=walk_legs(k % 2))
        hut(f, built, door=True, open_=k == 16)
        return
    hut(f, built, door=True, face='blink' if k == 19 else 'eyes')
    f.put(27, 19, 'U')
    if k >= 18:
        f.art(P.HEART, 34, 16 - (k - 18))


# --------------------------------------------------------------------------- pillar
def pillar(f, t, n):
    """Jumps and slips a block under itself, twice, standing taller each time; up top it
    peers down, goes a bit wobbly, then plants a flag."""
    k = t % n
    layers = 0 if k < 2 else 1 if k < 6 else 2
    for i in range(layers):
        block(f, 12, 28 - i * S, 'dirt' if i == 0 else 'grass')
        block(f, 20, 28 - i * S, 'dirt' if i == 0 else 'grass')
    base = BY - S * (0 if k < 3 else 1 if k < 7 else 2)
    cyc = k if k < 4 else k - 4
    if k < 8:
        step = cyc % 4
        if step == 0:
            clawd(f, x=11, w=18, y=base + 2, h=10, eyes='closed')
        elif step == 1:
            clawd(f, y=base - 9, legs=(1, 1, 1, 1), la='high', ra='high', eyes='focus')
            P.speedlines(f, 14, base + 6, k, n=2, length=3, side='l')
        elif step == 2:
            clawd(f, y=base - 7 + (S if k == 2 or k == 6 else 0) - S, legs=(1, 1, 1, 1), eyes='normal', lookv=1)
            f.art(P.PUFF_S, 9, 28 - (layers - 1) * S)
            f.art(P.PUFF_S, 29, 28 - (layers - 1) * S)
        else:
            clawd(f, x=11, w=18, y=base + 1, h=11, eyes='happy')
        return
    if k < 12:  # peering down from the top
        wob = (0, 1, 0, -1)[k % 4]
        clawd(f, x=12 + wob, y=base, eyes='big', lookv=1, la='high' if wob else 'side', ra='high' if wob else 'side')
        if k >= 10:
            f.art(P.SWEAT, 30, base + 1)
        return
    info = clawd(f, y=base - (1 if k % 2 else 0), ra='high', eyes='happy')
    hx, hy = int(info['rh'][0]) - 1, int(info['rh'][1])
    f.rect(hx, hy - 7, 1, 9, 'n')
    flag = ['ZZZZ', 'ZZZr', 'ZZZ.'] if k % 2 else ['ZZZr', 'ZZZZ', 'ZZ..']
    f.art(flag, hx + 1, hy - 7)
    sparkle(f, 6, 8, k)


# --------------------------------------------------------------------------- skipping the night
BED = ['WWWRRRRRRRRRRRRR', 'WWWRZRRRRZRRRRRR', 'WWWMMMMMMMMMMMMM', '6777777777777777', 'NN............NN']


def bed_skip(f, t, n):
    """Night falls: it sets down a bed, climbs in, the moon goes over and the sun comes
    straight up. It hops out, stretches, fresh as a daisy."""
    k = t % n
    if k < 13:  # night sky: the moon going over
        if k < 10:
            P.moon(f, 3 + k, 3 + max(0, k - 6) * 2)
            for (sx, sy) in ((20, 4), (14, 12), (30, 2), (36, 12)):
                if (sx + k) % 3:
                    f.put(sx, sy, 'U')
        else:
            P.sun(f, 6 + (k - 10) * 2, 14 - (k - 10) * 3, k)
    else:
        P.sun(f, 12, 6, k)
    if k >= 2:
        art(f, BED, 14, 31)
    if k < 2:  # carries it in
        info = clawd(f, x=1, view='q2r', ra='reach', eyes='normal')
        art(f, ['WRRR', 'MMMM'], int(info['rh'][0]), int(info['rh'][1]) - 2)
        return
    if k < 4:  # climbing in
        clawd(f, x=6 + (k - 2) * 5, y=BY - 3, view='q2r', legs=(1, 1, 1, 1), eyes='happy')
        if k == 2:
            f.art(P.PUFF_S, 22, 29)
        return
    if k < 13:  # asleep
        L = Canvas()
        clawd(L, x=17, y=22, h=8, leg_h=0, la='none', ra='none', eyes='closed')
        f.blit(L)
        f.rect(17, 28, 14, 3, 'R')
        f.rect(17, 28, 14, 1, 'Z')
        P.zzz(f, {'head': (22, 21)}, k, 8)
        return
    if k == 13:  # up!
        clawd(f, x=16, y=BY - 6, legs=(1, 1, 1, 1), eyes='big', la='up', ra='up')
        return
    if k < 17:  # a big stretch
        clawd(f, x=16, y=BY - 2 - (1 if k == 15 else 0), h=12 + (1 if k == 15 else 0), la='up', ra='up', eyes='closed')
        return
    clawd(f, x=16, y=BY - 3, eyes='happy', ra='wave' if k % 2 else 'up')


# --------------------------------------------------------------------------- farming
def wheat(f, x, stage):
    """A wheat plant growing from the soil at (x, GROUND), stage 0-4."""
    arts = [['E'], ['e', 'E'], ['.E', 'Ee', 'e.'], ['E.E', 'eEe', '.e.', '.e.'], ['Y.Y', 'yYy', 'YyY', '.e.', 'eEe', '.e.']]
    a = arts[stage]
    art(f, a, x, GROUND - len(a))


def farm(f, t, n):
    """Tills three blocks with its hoe, scatters seeds, and the wheat comes up, green
    then gold. It gathers an armful and holds it up."""
    k = t % n
    tilled = min(3, (k + 1) // 2) if k < 6 else 3
    for i in range(3):
        block(f, 16 + i * S, GROUND, 'farmwet' if i < tilled and k >= 9 else 'farm' if i < tilled else 'grass')
    if 6 <= k < 9:  # the seeds falling
        for i in range(5):
            x = 18 + i * 4 + (k % 2)
            y = 24 + (k - 6) * 4 + (i % 2) * 2
            if y < GROUND:
                f.put(x, y, 'y')
    stage = 0 if k < 9 else min(4, (k - 8) // 1 if k < 13 else 4)
    if k >= 9 and k < 15:
        for i in range(6):
            wheat(f, 17 + i * 4, stage)
    if k >= 15:  # stubble left
        for i in range(6):
            f.put(18 + i * 4, GROUND - 1, 'e')
    if k < 6:
        hit = k % 2 == 1
        info = clawd(f, x=1 + tilled * 2, view='q2r', ra='mid' if hit else 'up', eyes='squint' if hit else 'focus')
        tool(f, HOE, info['rh'], 1 if hit else -1)
        if hit:
            impact(f, 19 + (tilled - 1) * S, GROUND - 1, k, c='N')
        return
    if k < 9:
        clawd(f, x=6, view='q2r', ra='high' if k % 2 else 'reach', eyes='happy')
        return
    if k < 15:
        clawd(f, x=2, view='q2r', eyes='big' if k == 12 else 'normal', y=BY - (1 if k == 13 else 0))
        if k >= 12:
            sparkle(f, 20 + (k % 3) * 6, 26, k)
        return
    up = k in (16, 18)
    info = clawd(f, x=8, y=BY - (2 if up else 0), la='up', ra='up', eyes='happy', legs=(1, 1, 1, 1) if up else (0, 0, 0, 0))
    cx = int(info['head'][0])
    for i in range(5):
        f.rect(cx - 5 + i * 2, 10 - (2 if up else 0), 1, 7, 'e')
        f.rect(cx - 5 + i * 2, 8 - (2 if up else 0), 1, 3, 'Y')
        f.put(cx - 5 + i * 2, 7 - (2 if up else 0) + (i % 2), 'y')
    f.rect(cx - 5, 14 - (2 if up else 0), 9, 1, 'R')


# --------------------------------------------------------------------------- bread
def bread(f, t, n):
    """Holds up a loaf and munches it, bite by bite, crumbs flying; then pats its tummy
    with hearts floating up."""
    k = t % n
    if k < 10:
        chomp = k % 2 == 1
        info = clawd(f, x=6 + chomp, view='q2r', ra='mid', eyes='closed' if chomp else 'happy',
                     y=BY + (1 if chomp else 0), h=12 - (1 if chomp else 0))
        hx, hy = int(info['rh'][0]), int(info['rh'][1])
        loaf = Canvas()
        art(loaf, BREAD, hx - 1, hy - 3)
        eaten = min(9, (k + 1) // 2 * 2)
        for i in range(eaten):  # bitten down from the far end, a jagged edge
            loaf.erase(hx + 8 - i, hy - 3, 1, 5 if i < eaten - 1 else 2 + (i % 2) * 2)
        f.blit(loaf)
        if chomp:
            for (x, y) in ((hx + 8 - eaten, hy + 3 + (k % 3)), (hx + 10 - eaten, hy + 5), (hx + 6 - eaten, hy + 7)):
                f.put(x, y, C('7'))
        return
    clawd(f, ra='front', la='side', eyes='happy', y=BY + (1 if k % 2 else 0), h=12 - (1 if k % 2 else 0))
    P.rising(f, P.HEART, k - 10, 4, 28, 18, count=2, height=10, sway=1, seed=4)


# --------------------------------------------------------------------------- inventory
MESSY = ['grass', 'gem', 'log', 'stone', 'gem', 'grass', 'stone', 'log']
ORDER = ['grass', 'stone', 'log', 'gem']


def _sorting():
    """The bag's slots after each swap of a selection sort, with the two slots swapped."""
    slots, states = MESSY[:], [(MESSY[:], None)]
    for i in range(len(slots)):
        j = min(range(i, len(slots)), key=lambda m: (ORDER.index(slots[m]), m))
        if j != i:
            slots[i], slots[j] = slots[j], slots[i]
            states.append((slots[:], (i, j)))
    return states


SORTING = _sorting()


def bag(f, slots, held=(), pick=None):
    """Its bag, two rows of four slots, floating above it."""
    x0, y0 = 7, 2
    f.rect(x0, y0, 27, 15, C('1'))
    f.rect(x0, y0, 27, 1, 'G')
    f.rect(x0, y0 + 14, 27, 1, C('2'))
    for idx, kind in enumerate(slots):
        x, y = x0 + 1 + (idx % 4) * 6 + (idx % 4 > 1), y0 + 1 + (idx // 4) * 7
        f.rect(x, y, 6, 6, C('2'))
        f.rect(x + 1, y + 1, 5, 5, 'g')
        if idx in held:
            f.box(x, y, 7, 7, 'U')
        if kind:
            mini_block(f, x + 1, y + 1 - (1 if idx in held else 0), kind, 5)


def inventory(f, t, n):
    """Sorts out its bag: picks up the strays one by one and swaps them over until every
    kind sits with its own. Done; a tick and a nod."""
    k = t % n
    step = min(len(SORTING) - 1, k // 2)
    slots, swap = SORTING[step]
    if k % 2 == 0 and step + 1 < len(SORTING):
        slots, swap = SORTING[step][0], SORTING[step + 1][1]
        bag(f, slots, held=swap or ())
    else:
        bag(f, slots)
    done = step == len(SORTING) - 1
    clawd(f, x=12, lookv=-1, eyes='happy' if done else 'focus', la='up' if k % 2 else 'high', ra='high' if k % 2 else 'up')
    if done:
        P.check(f, 33, 17)


# --------------------------------------------------------------------------- sword practice
DUMMY = ['..yYYy..', '.yYYYYy.', 'yY9YY9Yy', 'YYRRRRYY', 'YRRWWRRY', 'YRRWWRRY', 'YYRRRRYY', 'y9YYYY9y', '.yYYYYy.', '...NN...',
         '...NN...', '...NN...', '...NN...', '..nNNn..']


def sword(f, t, n):
    """Practises with its sword on a straw dummy: two slashes, a big spinning one that
    leaves the dummy rocking and sprouting straw, then a bow with the blade held high."""
    k = t % n
    hit = k in (3, 7, 11, 12)
    L = Canvas()
    art(L, DUMMY, 28, 22)
    if hit or k in (4, 8, 13):
        L = L.shear(0.12 if k % 2 else -0.08, pivot=36)
    f.blit(L)
    if k >= 12:
        for (x, y) in ((27, 24), (36, 26), (35, 22)):
            f.put(x, y, 'y')
    if k < 2:
        info = clawd(f, x=6, view='q2r', ra='high', eyes='focus')
        tool(f, SWORD, info['rh'], 0)
        return
    if k < 11:
        phase = (k - 2) % 4
        ra, turn = SWING[phase]
        info = clawd(f, x=6 + (1 if phase == 2 else 0), view='q2r', ra=ra, eyes='squint' if phase == 2 else 'focus')
        tool(f, SWORD, info['rh'], turn)
        if phase == 1:
            swoosh(f, info['rh'][0], info['rh'][1], 11, -100, -10)
        if phase == 2:
            swoosh(f, info['rh'][0], info['rh'][1], 11, -30, 60, c='W', c2='S')
            f.art(['.U.', 'UWU', '.U.'], 30, 29)
        return
    if k < 13:  # the spin
        view = ('back', 'sl')[k - 11]
        info = clawd(f, x=7, view=view, eyes='focus')
        if k == 11:
            tool(f, SWORD, (24, 27), 1)
        else:
            tool(f, SWORD, (8, 27), 2)
        swoosh(f, 15, 27, 14, 200 if k == 11 else 20, 340 if k == 11 else 160, c='S', c2='L')
        return
    info = clawd(f, x=9, y=BY + (1 if k == 14 else 0), h=12 - (1 if k == 14 else 0), ra='up', eyes='happy' if k > 14 else 'closed')
    tool(f, SWORD, info['rh'], 0)
    sparkle(f, int(info['rh'][0]) + 9, int(info['rh'][1]) - 10, k)
    P.orbit(f, 32, 20, 4, 1, k, 4, ['U'], count=2)


# --------------------------------------------------------------------------- enchanting
LECTERN = ['NNNNNNNN', '.7777776', '...NN...', '...NN...', '...NN...', '...NN...', '..nNNn..', '.nnnnnn.']
RUNES = (['P.P', '.P.', 'PPP'], ['PP.', '.PP', 'P..'], ['.P.', 'PPP', '.P.'], ['P.P', 'PPP', 'P..'])


def shimmer(f, a, hand, turn, k):
    """A tool with an enchanted (lilac) glint running along it as k goes on."""
    L = Canvas()
    tool(L, a, hand, turn)
    for y in range(L.h):
        for x in range(L.w):
            if L.px[y][x] is not None and (x + y - k * 2) % 7 in (0, 1):
                L.px[y][x] = (206, 186, 238)
    f.blit(L)


def enchant(f, t, n):
    """Brings the pickaxe to a lectern; the book opens and glowing runes stream out of
    it into the tool, which flares purple and keeps a glint running along it."""
    k = t % n
    art(f, LECTERN, 31, 28)
    book_y = 25 - (1 if 3 <= k < 12 and k % 2 else 0)
    if k < 3:
        art(f, ['.PPPPPP.', 'PbbbbbbP'], 31, book_y + 1)
    else:
        art(f, ['qqqT.qqq', 'qTqqTqTq', 'PPPPPPPP'] if k % 2 else ['qTqq.qqq', 'qqTqqTqq', 'PPPPPPPP'], 31, book_y)
        if k < 12:
            glow(f, 35, book_y + 1, 6, 'p', k)
    hold = (19, 26)
    if k < 3:
        info = clawd(f, x=-2 + k * 2, view='q2r', ra='high', eyes='normal', legs=walk_legs(k % 2))
        tool(f, PICK, info['rh'], 0)
        return
    if k < 12:
        info = clawd(f, x=3, view='q2r', ra='high', eyes='big' if k < 6 else 'focus')
        tool(f, PICK, info['rh'], 0)
        for i in range(3):  # runes along a curve from the book to the pickaxe head
            p = ((k - 3) / 3 + i / 3) % 1
            x = lerp(34, 29, p)
            y = lerp(book_y - 2, 15, p) - math.sin(p * math.pi) * 5
            art(f, RUNES[(i + k) % 4], int(x), int(y), )
        return
    if k == 12:  # flare
        info = clawd(f, x=3, view='q2r', ra='high', eyes='squint')
        tool(f, PICK, info['rh'], 0)
        f.ring(30, 17, 7, 'p')
        f.ring(30, 17, 4, 'P')
        return
    up = k in (14, 16)
    info = clawd(f, x=6, y=BY - (1 if up else 0), ra='up', eyes='happy')
    shimmer(f, PICK, info['rh'], 0, k)
    sparkle(f, int(info['rh'][0]) + 11, int(info['rh'][1]) - 9, k)
    for i in range(3):
        f.put(int(info['rh'][0]) + 2 + i * 4, int(info['rh'][1]) - 12 + ((k + i) % 3), 'p')


# --------------------------------------------------------------------------- redstone
LAMP_OFF = ['nNNNNNNn', 'NgnggngN', 'NngnnggN', 'NgnggngN', 'NgggnngN', 'NnggngnN', 'NgngggnN', 'nNNNNNNn']
LAMP_ON = ['9YYYYYY9', 'YUWUUWUY', 'YWUWWUUY', 'YUUUWUWY', 'YUWUUWUY', 'YWUUWUUY', 'YUWUUUWY', '9YYYYYY9']


def redstone(f, t, n):
    """Flips a lever; a line of red dust lights up bit by bit along the ground, and the
    lamp at the end of it comes on. Light!"""
    k = t % n
    on = k >= 3
    block(f, 14, 28, 'stone')
    # the lever on top
    f.rect(17, 27, 2, 1, C('2'))
    if on:
        f.line(18, 26, 21, 23, 'N')
        f.rect(21, 22, 2, 2, 'R' if k > 3 else 'Z')
    else:
        f.line(17, 26, 14, 23, 'N')
        f.rect(13, 22, 2, 2, 'g')
    lit = 0 if k < 4 else min(8, (k - 3) * 2)
    for i, x in enumerate(range(22, 30)):
        c = ('Z' if (x + k) % 3 == 0 else 'R') if i < lit else 'M'
        f.put(x, GROUND - 1, c)
        if i % 2 == 0:
            f.put(x, GROUND - 2, c if i < lit else 'M')
    lamp = k >= 8
    art(f, LAMP_ON if lamp else LAMP_OFF, 30, 28)
    if lamp:
        for i in range(8):
            a = math.radians(-180 + i * 26)
            r = 7 + (k % 2)
            f.put(34 + math.cos(a) * r, 31 + math.sin(a) * r, 'U' if i % 2 else 'y')
    if k < 3:
        info = clawd(f, x=-2, view='q2r', ra='reach' if k >= 1 else 'side', eyes='focus')
        return
    if k < 8:
        clawd(f, x=-2, view='q2r', ra='reach' if k == 3 else 'side', eyes='normal', lookv=1, look=1)
        if k == 3:
            sparkle(f, 22, 21, 2)
        return
    up = k in (10, 12, 14)
    clawd(f, x=-1, y=BY - (2 if up else 0), view='q2r', la='up', ra='up', eyes='big' if k == 8 else 'happy', legs=(1, 1, 1, 1) if up else (0, 0, 0, 0))


# --------------------------------------------------------------------------- boat
HULL = ['n7777777777777777777777n', '.n777777777777777777777n', '..nNNNNNNNNNNNNNNNNNNn..', '...nnnnnnnnnnnnnnnnnn...']


def boat(f, t, n):
    """Rows a little wooden boat across a lake, the oar dipping and splashing, the
    water rolling past."""
    k = t % n
    bob = (0, 0, 1, 1)[(k // 2) % 4]
    f.rect(0, 31, 40, 9, 'B')
    f.rect(0, 35, 40, 5, C('0'))
    for x in range(-4, 44, 8):  # wave crests going by
        xx = x - (k * 2) % 8
        f.rect(xx, 31, 3, 1, 'S')
        f.put(xx + 5, 34, 'S')
    art(f, ['..ww....', '.wwwww..', 'wwwwwwww'], 30 - (k % 16), 4)
    info = clawd(f, x=10, y=BY - 6 + bob, view='q2r', ra=('high', 'mid', 'side', 'mid')[(k // 2) % 4], eyes='happy' if k % 8 < 4 else 'normal')
    art(f, HULL, 6, 27 + bob)
    hx, hy = info['rh']
    tip = [(hx + 6, 35), (hx + 3, 36), (hx - 2, 35), (hx + 1, 33)][(k // 2) % 4]
    f.line(hx, hy, tip[0], tip[1], 'N')
    f.rect(int(tip[0]) - 1, int(tip[1]) - 1, 2, 2, C('7'))
    if (k // 2) % 4 == 1:
        f.put(tip[0] + 2, 30, 'W')
        f.put(tip[0] - 2, 29, 'S')


# --------------------------------------------------------------------------- juggling
def juggle(f, t, n):
    """Juggles three little blocks round and round over its head."""
    k = t % n
    for i, kind in enumerate(('grass', 'stone', 'gem')):
        a = 2 * math.pi * (k / n + i / 3)
        x = 20 + math.cos(a) * 10
        y = 11 - abs(math.sin(a)) * 7 + (4 if math.sin(a) > 0 else 0)
        mini_block(f, int(x) - 2, int(y), kind, 5)
    up = k % 2
    clawd(f, eyes='focus' if k % 6 else 'happy', la='up' if up else 'high', ra='high' if up else 'up', lookv=-1)


# --------------------------------------------------------------------------- experience
def xp(f, t, n):
    """Little glowing orbs drift in from all round and pop into it, one after another,
    until it levels up in a ring of light."""
    k = t % n
    r = rng(5)
    starts = [(r.randint(0, 39), r.choice((2, 8, 14))) for _ in range(8)]
    for i, (sx, sy) in enumerate(starts):
        born = i * 1.2
        p = (k - born) / 4
        if 0 <= p < 1:
            x = lerp(sx, 20, ease(p))
            y = lerp(sy, 26, ease(p)) - math.sin(p * math.pi) * 4
            art(f, ['.U.', 'UEU', '.U.'] if (k + i) % 2 else ['EE', 'EU'], int(x), int(y))
        elif 1 <= p < 1.3:
            f.put(20 + (i % 3) - 1, 27, 'U')
    if k < 12:
        clawd(f, eyes='happy' if k % 3 == 0 else 'normal', y=BY + (1 if k % 4 == 1 else 0), h=12 - (1 if k % 4 == 1 else 0))
        return
    up = k in (13, 15)
    info = clawd(f, y=BY - (3 if up else 0), la='up', ra='up', eyes='happy', legs=(1, 1, 1, 1) if up else (0, 0, 0, 0))
    rr = 6 + (k - 12) * 4
    f.ring(20, 27, rr, 'U')
    f.text_c('+1', 20, 7 - (k - 12), 'E')


# --------------------------------------------------------------------------- planting a tree
def sapling(f, t, n):
    """Plants a sapling in a grass block, sprinkles it with bone-white powder, waits...
    and with a puff it shoots up into a whole tree."""
    k = t % n
    block(f, 26, 28, 'grass')
    if k >= 10:  # the tree
        for y in (20, 12):
            block(f, 26, y, 'log')
        for (lx, ly) in ((18, 4), (26, 4), (34, 4), (18, 12), (34, 12), (22, -4), (30, -4)):
            block(f, lx, ly, 'leaf')
        if k < 12:
            for (px, py) in ((16, 8), (30, 0), (38, 14), (24, 16)):
                f.art(P.PUFF, px - 2, py - 2)
    elif k >= 1:  # the sapling, swaying
        sway = (k // 2) % 2
        art(f, ['.E.E', 'EeE.', '.eE.', '..n.', '..n.'] if sway else ['E.E.', '.EeE', '.Ee.', '.n..', '.n..'], 28, 23)
    if k < 2:
        clawd(f, x=5, view='q2r', ra='reach', eyes='focus')
        return
    if k < 6:
        info = clawd(f, x=5, view='q2r', ra='high', eyes='happy')
        for i in range(4):
            f.put(26 + i * 2 + (k % 2), 16 + ((k * 3 + i * 5) % 7), 'W')
        return
    if k < 10:
        clawd(f, x=5, view='q2r', eyes='normal' if k < 8 else 'big', legs=(0, 0, 0, k % 2))
        sparkle(f, 30, 20, k)
        return
    clawd(f, x=4, view='q2r', tilt=1, eyes='big' if k < 13 else 'happy', lookv=-1, la='up' if k >= 14 else 'side', ra='up' if k >= 14 else 'side')
    if k >= 13:
        f.art(P.HEART, 14 + (k % 2), 12 - (k - 13))


# --------------------------------------------------------------------------- map
MAP = ['qqqqqTqqqqqq', 'qBBqqTqqEEqq', 'qqBBqTqEEEEq', 'qqqBBTqqEEqq', 'TTTTBTTTTTTT', 'qNqNqBqqqqRq', 'qqqqqTBqqRqR', 'qEEqqTqNqqRq', 'qqqqqTqqNqqq']


def map_read(f, t, n):
    """Studies a map, turns it round, and round again, puzzled; then it clicks, and it
    strides off the way the map says."""
    k = t % n
    if k < 10:
        turn = 0 if k < 4 else 1 if k < 7 else 0
        L = Canvas()
        art(L, MAP, 14, 27)
        if turn:
            L = L.rot90(1, cx=20.5, cy=31.5)
        info = clawd(f, eyes='focus' if k < 6 else 'big' if k >= 8 else 'normal', lookv=1, la='mid', ra='mid',
                     look=(0, -1, 1, 0)[k % 4] if k < 4 else 0)
        f.blit(L)
        if 4 <= k < 8:
            f.art(P.QMARK, 28, 9)
        if k >= 8:
            f.art(P.EXCL, 29, 9)
        return
    x = -2 + (k - 10) * 4
    info = clawd(f, x=x, view='q2r', ra='out', eyes='focus', legs=walk_legs(k % 2), y=BY + (k % 2))
    art(f, ['qqqq', 'qRqq', 'qqTq'], int(info['lh'][0]) + 2, 27 + (k % 2))
    P.speedlines(f, x + 2, 24, k, n=2, length=4, side='l')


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


# --------------------------------------------------------------------------- sunset
def sunset(f, t, n):
    """Sits on a grass block watching a square sun go down, clouds drifting by."""
    k = t % n
    f.rect(28, 10, 10, 10, 'F')
    f.rect(29, 11, 8, 8, 'Y')
    f.rect(30, 12, 6, 6, 'U' if k % 4 < 2 else 'y')
    for i, y in enumerate((22, 25)):
        f.rect(24 + (k + i) % 2, y, 16, 1, C('j') if i == 0 else 'F')
    for (cx, cy, w) in ((40 - (k * 2) % 56, 6, 10), (60 - (k * 2) % 56, 15, 7)):
        f.rect(cx, cy, w, 2, 'w')
        f.rect(cx + 2, cy - 1, w - 4, 1, 'w')
    block(f, 4, 28, 'grass')
    block(f, 12, 28, 'grass')
    sway = (k // 4) % 2
    clawd(f, x=4 + sway, y=BY - 8, view='qr', eyes='closed' if k % 8 < 5 else 'happy', leg_h=3)
    if k % 8 == 6:
        f.art(P.HEART, 22, 6)


# --------------------------------------------------------------------------- minecart
CART = ['2222222222222222222', '21GGGGGGGGGGGGGG1g2', '2g1111111111111112', '2g1g1111111111g112', '2g1111111111111112',
        '22222222222222222222'[:19], '.kkk.........kkk..', '.kWk.........kWk..', '.kkk.........kkk..']


def minecart(f, t, n):
    """Rides a minecart along the rails, all the way across, arms up, wheee."""
    k = t % n
    f.rect(0, GROUND - 2, 40, 1, C('1'))
    f.rect(0, GROUND - 2, 40, 1, 'G')
    for x in range(-2, 42, 5):
        f.rect(x, GROUND - 1, 3, 1, 'N')
    f.rect(0, GROUND - 3, 40, 1, C('2'))
    x = -24 + k * 4
    info = clawd(f, x=x + 2, y=BY - 6, la='up', ra='up', eyes='happy' if k % 4 < 2 else 'big', legs=(1, 1, 1, 1))
    cart = Canvas()
    art(cart, CART, x, GROUND - 12)
    if k % 2:
        cart.put(x + 2, GROUND - 5, 'k')
        cart.put(x + 14, GROUND - 5, 'k')
    f.blit(cart)
    P.speedlines(f, x - 1, 17, k, n=4, length=5, side='l')


# --------------------------------------------------------------------------- creatures
# Drawn here in Clawd's own flat style: a green walker that hisses, a tall dark wanderer,
# a big-nosed trader, a pig, a golem of snow. Each is a function drawing it with its feet
# on the ground at x.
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


# --------------------------------------------------------------------------- trading
TRADER = ['..nnnnnnnn..', '..nTTTTTTn..', '..TTTTTTTT..', '..TnnTTnnT..', '..TeTTTTeT..', '..TTT33TTT..', '..TTT33TTT..',
          '..TTT33TTT..', '...TT33TT...', '.NNNNNNNNNN.', 'NNNnnnnnnNNN', 'NNnTTnnTTnNN', 'NNnnnnnnnnNN', 'NNNNNNNNNNNN',
          '.NNNNNNNNNN.', '.NNNNnNNNNN.', '.NNNNnNNNNN.', '.NNNNnNNNNN.', '.nnnn.nnnn..']


def trader(f, x, nod=0):
    L = Canvas()
    art(L, TRADER, x, GROUND - len(TRADER))
    if nod:
        head = Canvas()
        for y in range(GROUND - len(TRADER), GROUND - len(TRADER) + 9):
            head.px[y] = L.px[y][:]
            L.px[y] = [None] * L.w
        L.blit(head, 0, nod)
    f.blit(L)


EMERALD = ['.EE.', 'E5EE', 'EEEc', '.cc.']


def trade(f, t, n):
    """Trades with a big-nosed fellow in a brown robe: it offers its wheat, he hums and
    thinks it over, nods, and hands over a green gem. Both very pleased."""
    k = t % n
    trader(f, 27, nod=1 if k in (8, 10) else 0)
    if k < 4:
        info = clawd(f, x=3, view='q2r', ra='reach', eyes='normal')
        for i in range(3):
            f.rect(int(info['rh'][0]) + i, int(info['rh'][1]) - 5, 1, 5, 'Y')
        return
    if k < 8:  # hmm...
        clawd(f, x=3, view='q2r', eyes='normal' if k % 3 else 'blink')
        P.speech(f, 22, 3, 15, 8, c='w', tail='right', text='HMM', tc='n')
        for i in range(3):
            f.rect(25 + i, 13, 1, 5, 'Y')
        return
    if k < 12:  # a nod, and the gem comes over
        clawd(f, x=3, view='q2r', eyes='big' if k < 10 else 'happy', ra='reach' if k >= 10 else 'side')
        gx = lerp(26, 20, min(1, (k - 8) / 2))
        art(f, EMERALD, int(gx), 24 - (2 if k == 9 else 0))
        return
    up = k in (13, 15)
    info = clawd(f, x=5, y=BY - (2 if up else 0), view='q2r', ra='up', eyes='happy', legs=(1, 1, 1, 1) if up else (0, 0, 0, 0))
    art(f, EMERALD, int(info['rh'][0]) - 2, int(info['rh'][1]) - 5)
    sparkle(f, int(info['rh'][0]) + 4, int(info['rh'][1]) - 6, k)
    if k >= 14:
        f.art(P.NOTE, 32, 4 - (k % 2))


# --------------------------------------------------------------------------- pig ride
PIG = ['....xrrrrrrrrrrr', '...xrrrrrrrrrrrr', '.rrrrrrrrrrrrrrr', 'rZZrrrkrrrrrrrrr', 'rZZrrrrrrrrrrrrr', 'xrrrrrrrrrrrrrrx',
       '.xxxxxxxxxxxxxx.']


def pig_ride(f, t, n):
    """Rides a pig, steering it with a carrot dangled from a stick. The pig trots after
    the carrot, the ground rolling by."""
    k = t % n
    bob = k % 2
    for x in range(-2, 44, 7):  # grass tufts going by
        xx = x - (k * 3) % 7
        f.put(xx, GROUND - 1, 'E')
        f.put(xx + 1, GROUND - 2, 'e')
    L = Canvas()
    art(L, PIG, 12, 26 + bob, flip=True)
    legs = [(13, 0), (16, 1), (24, 0), (27, 1)]
    for (lx, ph) in legs:
        h = 3 if (ph + k) % 2 else 2
        L.rect(lx, 33 + bob, 2, h, C('x'))
    info = clawd(f, x=10, y=BY - 9 + bob, view='q2r', ra='high', eyes='happy' if k % 4 < 2 else 'normal', leg_h=2)
    f.blit(L)
    hx, hy = int(info['rh'][0]), int(info['rh'][1])
    f.line(hx, hy, hx + 9, hy - 6, 'N')
    sway = (0, 1, 0, -1)[k % 4]
    f.line(hx + 9, hy - 6, hx + 10 + sway, hy + 2, 'L')
    P.item(f, (hx + 9 + sway, hy + 6), 'carrot', flip=True)


# --------------------------------------------------------------------------- snow golem
SNOW = ['WWWWWWWw', 'WWwWWWWw', 'WWWWSWWw', 'WSWWWWWw', 'WWWWWwWw', 'WWwWWWWw', 'WWWWWWSw', 'wwwwwwww']
SNOWBALL = ['.SS.', 'SWWS', 'SWwS', '.SS.']
PUMPKIN = ['zFFzFFzF', 'FFUFFUFz', 'FUUFFUUz', 'FFFFFFFz', 'FUFUFUFz', 'FFUUUFFz', 'zFFzFFzz', 'zzzzzzzz']


def snow_golem(f, t, n):
    """Stacks two snow blocks, sets a carved pumpkin on top and the snow golem wakes. A
    snowball fight: it gets one on the nose, laughs, and throws one back."""
    k = t % n
    gx = 28
    stack = min(3, k // 2) if k < 6 else 3
    if stack >= 1:
        art(f, SNOW, gx, 28)
    if stack >= 2:
        art(f, SNOW, gx, 20)
    if stack >= 3:
        art(f, PUMPKIN, gx, 12)
        if k >= 7:  # alive: stick arms, glowing face
            f.line(gx - 1, 23, gx - 5, 19 if k % 4 < 2 else 21, 'n')
            f.line(gx + 8, 23, gx + 11, 20, 'n')
    if k < 6:
        clawd(f, x=6, view='q2r', ra='reach' if k % 2 else 'high', eyes='focus')
        if k % 2:
            f.art(P.PUFF_S, gx + 3, 28 - stack * 8 + 6)
        return
    if k < 8:
        clawd(f, x=6, view='q2r', eyes='big')
        if k == 7:
            sparkle(f, gx + 3, 13, 1)
        return
    if k < 11:  # incoming
        p = (k - 7) / 3
        bx, by = lerp(gx - 4, 20, p), 18 - math.sin(p * math.pi) * 8
        art(f, SNOWBALL, int(bx), int(by))
        clawd(f, x=6, view='q2r', eyes='big' if k < 10 else 'squint')
        return
    if k < 13:  # splat, a laugh
        info = clawd(f, x=6, view='q2r', eyes='happy', y=BY + (k % 2), h=12 - (k % 2))
        f.art(['S.S.S', '.WWWS', 'SWWW.', '.S.S.'], 19, 22)
        return
    if k < 16:  # and one back
        info = clawd(f, x=6, view='q2r', ra='up' if k == 13 else 'reach', eyes='focus')
        p = (k - 13) / 3
        bx, by = lerp(20, gx, p), 18 - math.sin(p * math.pi) * 8
        art(f, SNOWBALL, int(bx), int(by))
        return
    clawd(f, x=6, view='q2r', eyes='happy', la='up', ra='up', y=BY - (1 if k % 2 else 0))
    f.art(['SWS', 'WWS', 'S..'], gx + 2, 18)
    P.falling(f, P.SNOW, k, 4, count=4, seed=6)

add('blk_gear_up', '戴上矿工帽掏出镐', 'Hard hat on, pickaxe out', gear_up, n=18,
    dur=beats(18, 140, {0: 200, 2: 280, 3: 200, 5: 300, 7: 180, 9: 260, 11: 200, 14: 220}))
add('blk_mine_stone', '敲石头', 'Mining stone', mine_stone, n=20, dur=beats(20, 110, {2: 160, 6: 160, 10: 160, 14: 160, 16: 200, 18: 220, 19: 220}))
add('blk_ore_find', '挖到宝石', 'Struck a gem', ore_find, n=22, dur=beats(22, 120, {12: 220, 13: 260, 14: 260, 17: 220, 19: 220, 21: 300}))
add('blk_torch', '插火把照亮洞穴', 'A torch in the cave', torch, n=20, dur=beats(20, 150, {0: 220, 3: 220, 8: 260, 15: 220}))
add('blk_dig_down', '往脚下挖掉进坑', 'Dug straight down', dig_down, n=20,
    dur=beats(20, 120, {0: 220, 10: 420, 12: 140, 13: 260, 15: 320, 17: 300, 19: 500}))
add('blk_lava', '挖出岩浆吓一跳', 'Lava behind the rock', lava, n=22, dur=beats(22, 120, {8: 360, 10: 160, 13: 200, 15: 300, 17: 300, 21: 300}))
add('blk_punch_tree', '徒手撸树，树飘在半空', 'Punching a tree', punch_tree, n=20, dur=beats(20, 120, {8: 220, 10: 320, 12: 360, 14: 260}))
add('blk_craft', '工作台合成新镐子', 'Crafting a pickaxe', craft, n=20, dur=beats(20, 150, {1: 200, 11: 260, 12: 200, 13: 260, 17: 220, 19: 300}))
add('blk_smelt', '熔炉烧出金锭', 'Smelting an ingot', smelt, n=20, dur=beats(20, 150, {2: 200, 13: 260, 14: 200, 16: 220, 18: 220}))
add('blk_build_hut', '一块块盖小屋', 'Building a hut', build_hut, n=22, dur=beats(22, 140, {10: 200, 12: 260, 13: 300, 16: 260, 17: 300, 21: 400}))
add('blk_pillar', '跳起来垫方块', 'Pillaring up', pillar, n=18, dur=beats(18, 130, {0: 180, 2: 160, 4: 180, 6: 160, 9: 260, 11: 300, 13: 260}))
add('blk_bed_skip', '放床跳过夜晚', 'Sleeping through the night', bed_skip, n=20, dur=beats(20, 160, {2: 200, 6: 260, 10: 200, 13: 220, 15: 300, 19: 300}))
add('blk_farm', '锄地种麦子', 'Farming wheat', farm, n=20, dur=beats(20, 150, {5: 200, 12: 220, 14: 300, 16: 220, 18: 220}))
add('blk_bread', '啃方块面包', 'Munching bread', bread, n=14, dur=beats(14, 160, {9: 220, 13: 300}))
add('blk_inventory', '整理背包', 'Sorting the bag', inventory, n=16, dur=beats(16, 170, {15: 400}))
add('blk_sword', '对着草人练剑', 'Sword practice', sword, n=18, dur=beats(18, 120, {1: 200, 4: 180, 8: 180, 11: 120, 13: 220, 17: 300}))
add('blk_enchant', '给镐子附魔', 'Enchanting the pickaxe', enchant, n=18, dur=beats(18, 140, {3: 220, 12: 260, 13: 200, 17: 260}))
add('blk_redstone', '拉杆点亮红石灯', 'Lever, dust, lamp', redstone, n=18, dur=beats(18, 130, {2: 200, 3: 240, 8: 260, 17: 260}))
add('blk_boat', '划小船', 'Rowing a boat', boat, n=16, dur=150)
add('blk_juggle', '抛接方块', 'Juggling blocks', juggle, n=12, dur=120)
add('blk_xp', '收集经验球升级', 'Levelling up', xp, n=16, dur=beats(16, 130, {12: 200, 15: 300}))
add('blk_sapling', '种树苗长成大树', 'A sapling shoots up', sapling, n=18, dur=beats(18, 150, {1: 200, 9: 260, 10: 200, 12: 300, 17: 300}))
add('blk_map', '看地图找路', 'Reading the map', map_read, n=16, dur=beats(16, 160, {3: 220, 4: 200, 7: 260, 8: 220, 9: 260}))
add('blk_water_bucket', '落地前倒水桶', 'The water bucket trick', water_bucket, n=18, dur=beats(18, 110, {5: 90, 6: 220, 7: 200, 12: 260, 17: 400}))
add('blk_sunset', '坐在草方块上看日落', 'Watching the square sun set', sunset, n=16, dur=220)
add('blk_minecart', '坐矿车', 'Minecart ride', minecart, n=16, dur=110)
add('blk_creeper_chase', '被苦力怕追', 'Chased by a creeper', creeper_chase, n=16, dur=100)
add('blk_creeper_boom', '苦力怕在身后嘶嘶……砰', 'Sss... boom', creeper_boom, n=22,
    dur=beats(22, 130, {6: 160, 7: 260, 9: 240, 11: 300, 12: 90, 13: 120, 15: 260, 17: 300, 19: 320, 21: 500}))
add('blk_golem_cos', 'cos 铁傀儡送小红花', 'Iron golem costume', golem_cos, n=18, dur=beats(18, 160, {2: 240, 12: 260, 15: 300, 17: 400}))
add('blk_tall_stare', '和末影人对视', 'Eyes met the tall one', tall_stare, n=20, dur=beats(20, 150, {3: 260, 5: 300, 7: 200, 13: 260, 15: 260, 19: 400}))
add('blk_trade', '和村民换宝石', 'Trading with a villager', trade, n=16, dur=beats(16, 170, {3: 260, 7: 260, 9: 220, 11: 260, 15: 300}))
add('blk_pig_ride', '骑猪追胡萝卜', 'Riding a pig', pig_ride, n=12, dur=140)
add('blk_snow_golem', '堆雪傀儡打雪仗', 'Snow golem snowball fight', snow_golem, n=18, dur=beats(18, 140, {6: 220, 7: 260, 10: 220, 12: 220, 17: 300}))
