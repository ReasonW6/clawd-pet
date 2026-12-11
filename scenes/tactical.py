"""Tactical shooter moments: planting, a last-second defuse and a ninja one, rushing B,
boosts, bots, campers, a molotov, a 360, footsteps that turn out to be the chicken,
sprays, a flashbang that comes back, and the chicken itself.

Only the ideas are borrowed from team shooters: everything is drawn here in Clawd's own
flat pixel style. The only blaster is a toy (blue, orange tip) and it only ever pops a
balloon; nobody gets hit.

Shared look: a black headset with grey ear pads and a little red light; numbers on the
bomb's screen use the engine's 3x5 font.
"""
import math

from engine import Canvas, GROUND, BY, add, clawd, mini, beats, rng, text_w
import props as P

# Extra shades for props, by art character (the palette letters keep their meaning).
X = {
    '1': '#a7a397',  # concrete
    '2': '#6c6962',  # concrete, deep
    '7': '#b9844f',  # crate wood
    'c': '#5a6e4a',  # olive (the smoke grenade)
    'h': '#2b282b',  # near black
    'i': '#e3e1da',  # metal, light
    'q': '#f9f1dd',  # paper
}


def art(f, a, x, y, flip=False):
    f.art(a, int(x), int(y), flip=flip, cmap=X)


def C(c):
    """A colour by art character: a palette letter or one of X."""
    return X.get(c, c)


def lerp(a, b, p):
    return a + (b - a) * p


def walk_legs(s):
    return (1, 0, 1, 0) if s else (0, 1, 0, 1)


def sparkle(f, x, y, k):
    s = k % 4
    if s == 0:
        f.put(x, y, 'W')
    elif s == 1:
        f.art(['.U.', 'UWU', '.U.'], x - 1, y - 1)
    elif s == 2:
        f.art(['..U..', '..W..', 'UWWWU', '..W..', '..U..'], x - 2, y - 2)


# --------------------------------------------------------------------------- headset
def headset(f, info, lift=0, mic=True, mic_up=False):
    """The gaming headset: black band, grey pads with a red light, and a mic boom down
    beside its cheek (or swung up out of the way)."""
    x, y, w = int(info['x']), int(info['y']) - lift, int(info['w'])
    view = info.get('view', 'front')
    if view != 'front':  # turned: the band over the top, the near pad on the side of its head
        L = Canvas()
        L.rect(x + 2, y - 2, w - 5, 1, 'k')
        L.put(x + 1, y - 1, 'k')
        L.put(x + w - 3, y - 1, 'k')
        L.rect(x, y + 1, 4, 5, 'g')
        L.put(x + 1, y + 2, 'R')
        if mic:
            L.line(x + 3, y + 5, x + 7, y + 9, 'k')
            L.rect(x + 7, y + 9, 2, 2, 'g')
        f.blit(L.flipx().shift(2 * x + w - 40, 0) if view.endswith('l') else L)
        return
    P.headphones(f, info, c='k', pad='g', lift=lift)
    f.put(x - 1, y + 1, 'R')
    f.put(x + w, y + 1, 'R')
    if not mic:
        return
    if mic_up:
        f.line(x + w + 1, y + 3, x + w + 3, y - 3, 'k')
        f.rect(x + w + 3, y - 4, 2, 2, 'g')
    else:
        f.line(x + w + 1, y + 4, x + w - 1, y + 9, 'k')
        f.rect(x + w - 3, y + 9, 2, 2, 'g')


def gamer(f, **kw):
    """Clawd with its headset on; takes clawd()'s arguments plus mic_up."""
    mic_up = kw.pop('mic_up', False)
    info = clawd(f, **kw)
    headset(f, info, mic_up=mic_up)
    return info


# --------------------------------------------------------------------------- props
BOMB = ['hhhhhhhhhhhh', 'hkkkkkkkkkkh', 'hk........kh', 'hk........kh', 'hkkkkkkkkkkh', 'hgGgGgGgGgkh', 'hGgGgGgGgGkh', 'hhhhhhhhhhhh']
FLASHCAN = ['.k.', 'iGi', 'iii', 'GiG', 'iii']
CHICK = ['..R....', '.RWW...', '.WKWU..', 'WWWWUU.', 'WWWWW..', 'GWWWW..', '.GGG...', '.Y.Y...']


# --------------------------------------------------------------------------- the bomb
def bomb(f, x, y, display='', light='R', wires=True, cut=False):
    """The bomb box: a dark case, a little screen, a keypad and three wires."""
    art(f, BOMB, x, y)
    if display:
        f.text(display, x + 3, y + 2, 'R' if light == 'R' else 'E')
    f.rect(x + 10, y - 1, 1, 1, light)
    if wires:
        for i, c in enumerate('RBU'):
            yy = y + 5 + i
            if cut and c == 'B':
                f.put(x - 2, yy, c)
                f.put(x - 4, yy + 1, c)
                continue
            f.rect(x - 4, yy, 4, 1, c)


def defuse(f, t, n):
    """Crouched over the bomb with its pliers as the timer counts down: red wire? blue
    wire? Sweat... snip, at the very last second. The light goes green and it flops."""
    k = t % n
    bx, by = 24, 28
    count = max(1, 5 - k // 3) if k < 13 else 0
    done = k >= 13
    bomb(f, bx, by, display=str(count) if not done else 'OK', light='E' if done else 'R', cut=k >= 12)
    if not done:
        hover = (0, 1, 0, 2)[(k // 2) % 4]
        info = gamer(f, x=4, y=BY + 2, h=10, view='q2r', ra='reach' if k < 12 else 'mid', eyes='focus' if k < 9 else 'big',
                     look=1 if hover else 0)
        hx, hy = int(info['rh'][0]), int(info['rh'][1])
        art(f, ['g.g', '.g.', 'nn.'] if k != 12 else ['.g.', '.g.', 'nn.'], hx, hy - 2 + (hover - 1 if k < 12 else 2))
        f.art(P.SWEAT, 6, 18 + (k % 3))
        if k >= 9:
            f.art(P.SWEAT, 22, 19 + (k % 2))
        if k == 12:
            f.art(['U.U', '.W.', 'U.U'], bx - 4, by + 5)
        return
    if k < 16:  # phew
        gamer(f, x=3, w=18, y=BY + 3, h=9, view='q2r', eyes='closed')
        f.art(P.SWEAT, 22, 22 + (k - 13) * 2)
        f.art(P.PUFF_S, 24, 26)
        return
    info = gamer(f, x=4, view='q2r', ra='up', eyes='happy', y=BY - (1 if k % 2 else 0))
    P.check(f, 30, 16)


def chicken(f, t, n):
    """Tiptoes up to a chicken pecking about. It startles, flaps up in a flurry of
    feathers, circles once... and settles on top of Clawd's head, quite at home."""
    k = t % n
    if k < 6:
        peck = k % 2
        art(f, CHICK, 30, GROUND - 8 + peck, flip=True)
        clawd(f, x=-4 + k * 2, view='q2r', eyes='happy', legs=walk_legs(k % 2), y=BY + 1, h=11)
        if k == 5:
            f.art(P.EXCL, 33, 18)
        return
    if k < 10:  # up it goes, round once
        a = math.radians(-90 + (k - 6) * 80)
        x, y = 20 + math.cos(a) * 12, 12 + math.sin(a) * 5
        art(f, CHICK if (k % 2) else ['..R....', 'W.WW...', 'WWKWU..', '.WWWUU.', '.WWWW..', '..GGW..', '.Y.Y...'], int(x), int(y))
        clawd(f, x=8, view=('qr', 'front', 'ql', 'front')[k - 6], eyes='big', lookv=-1)
        for i in range(2):
            f.art(['W', 'G'], int(x) + 2 + i * 3, int(y) + 9 + ((k + i) % 3) * 2)
        return
    info = clawd(f, x=12, eyes='happy' if k >= 12 else 'big', lookv=-1 if k < 12 else 0)
    art(f, CHICK, 17 + (1 if k % 4 == 3 else 0), BY - 8 + (1 if k % 4 == 1 else 0))
    if k >= 12:
        f.art(P.HEART, 30, 12 - (k % 3))


# --------------------------------------------------------------------------- walls, crates and kit
WALL = ['GGGGGGGGGG', 'G11111111g', 'G1g11g111g', 'G11111g11g', 'G1111111g2', 'Gg11g1111g', 'G1111111g2', 'G11g11111g']
CRATE = ['nnnnnnnnnnnn', 'n7777777777n', 'n7n777777n7n', 'n77n7777n77n', 'n777n77n777n', 'n7777nn7777n', 'n7777nn7777n',
         'n777n77n777n', 'n77n7777n77n', 'n7n777777n7n', 'n7777777777n', 'nnnnnnnnnnnn']
SNIPER = ['....kkkk.......', 'BBBBBBBBBBBBBFF', '..BbbB.........', '..bb...........']
SMOKECAN = ['.k.', 'cGc', 'ccc', 'cGc', 'ccc']
BOTTLE = ['.U.', 'UFU', '.w.', '.S.', 'SSS', 'SSS', 'SSS']
CAN_RED = ['.k.', 'RRR', 'RWR', 'RRR', 'RRR']


def concrete(f, x, y, w, h):
    """A concrete wall filling the box x, y, w, h."""
    L = Canvas()
    for yy in range(y, y + h, 8):
        for xx in range(x, x + w, 10):
            art(L, WALL, xx, yy)
    for yy in range(y, min(40, y + h)):
        for xx in range(x, min(40, x + w)):
            c = L.px[yy][xx]
            if c is not None:
                f.px[yy][xx] = c


def hold(f, a, hand, flip=False, dy=-1):
    """An item held by its left end at the hand."""
    art(f, a, int(hand[0]) - (len(a[0]) - 3 if flip else 2), int(hand[1]) + dy, flip=flip)


def mate(f, x, y, **kw):
    """A little teammate (half-size, headset on)."""
    mini(f, x, y, **kw)
    f.rect(x + 1, y - 1, 6, 1, 'k')
    f.put(x, y + 1, 'g')
    f.put(x + 7, y + 1, 'g')


def nameplate(f, cx, y, text):
    w = text_w(text) + 4
    f.rect(cx - w // 2, y, w, 7, 'k')
    f.text(text, cx - w // 2 + 2, y + 1, 'W')


def smoke(f, cx, cy, r, seed=4):
    """A billowing cloud of smoke of radius r."""
    g = rng(seed)
    for i in range(9):
        a = g.uniform(0, 6.28)
        d = g.uniform(0, r * 0.6)
        rr = max(2, r * g.uniform(0.35, 0.6))
        x, y = cx + math.cos(a) * d, cy + math.sin(a) * d * 0.6
        f.disc(x, y, rr, 'L' if i % 3 else 'w')
        f.disc(x - rr * 0.3, y - rr * 0.3, rr * 0.5, 'W')


# --------------------------------------------------------------------------- planting: 7355608
def plant(f, t, n):
    """Runs in with the bomb, crouches and types the code, one key at a time:
    7-3-5-5-6-0-8. The light starts blinking, beep, beep; it bolts, and peeks back in
    from the edge."""
    k = t % n
    bx, by = 24, 28
    code = '7355608'
    if k < 2:
        info = gamer(f, x=-10 + k * 7, view='q2r', ra='mid', eyes='focus', legs=walk_legs(k % 2))
        art(f, BOMB, int(info['rh'][0]) - 2, int(info['rh'][1]) - 5)
        P.speedlines(f, -10 + k * 7, 23, k, n=2, length=4)
        return
    armed = k >= 10
    blink = armed and k % 2
    bomb(f, bx, by, light='R' if (not armed or blink) else 'k', wires=False)
    if blink:
        f.ring(bx + 10.5, by - 0.5, 3, 'R')
        f.ring(bx + 10.5, by - 0.5, 5, 'r')
    if k < 11:  # typing, the code shown big
        typed = code[:max(0, k - 2)]
        f.rect(3, 2, 34, 10, 'k')
        f.rect(4, 3, 32, 8, C('h'))
        f.text(typed, 6, 4, 'E' if k == 10 else 'R')
        if k < 10 and k % 2 == 0:
            f.rect(6 + len(typed) * 4, 4, 3, 5, 'r')
        f.art(['.k', 'k.'], bx + 2, by - 3)
        gamer(f, x=4, y=BY + 2, h=10, view='q2r', ra='reach' if k % 2 else 'mid', eyes='focus')
        if k % 2 and 3 <= k < 10:
            f.put(bx + 4 + (k % 3) * 2, by + 5, 'U')
        return
    if k < 13:
        gamer(f, x=4, view='q2r', eyes='big')
        f.art(P.EXCL, 13, 9)
        return
    if k < 17:
        x = 4 - (k - 12) * 7
        gamer(f, x=x, view='q2l', eyes='big', legs=walk_legs(k % 2), la='high', ra='high')
        P.speedlines(f, x + 18, 22, k, n=3, length=5, side='r')
        return
    # peeking back in from the edge
    gamer(f, x=-10 + min(2, k - 17) * 2, view='q2r', eyes='focus', look=1)
    f.art(P.SWEAT, 8, 18 + (k % 2))


# --------------------------------------------------------------------------- rush B
CHICK_SPIN = ['...R...', '..WWW..', 'GWKWWU.', '.WWWWUU', '..WWW..', '..Y.Y..']


def rush_b(f, t, n):
    """"Rush B!" The whole team stampedes past the B sign at full tilt, kicking up a
    cloud of dust, and the chicken pecking by the sign goes spinning. It comes down
    dazed... and the last straggler runs right over it."""
    k = t % n
    # the sign
    f.rect(35, 18, 1, 18, 'n')
    f.rrect(30, 9, 10, 10, 'U')
    f.box(30, 9, 10, 10, 'Y')
    f.text('B', 32, 11, 'k')
    f.art(['K.', 'KK', 'K.'], 36, 12)
    # the chicken
    if k < 5:
        art(f, CHICK, 27, GROUND - 8 + (k % 2), flip=True)
    elif k < 9:
        L = Canvas()
        art(L, CHICK_SPIN, 26, 12 - (k - 5) * 2 + (k - 5) ** 2)
        f.blit(L.rotate((k - 5) * 90, cx=29.5, cy=15))
        for i in range(3):
            f.art(['W', 'G'], 22 + i * 5 + (k % 2), 8 + i * 3 + (k - 5) * 2)
    elif k < 14:
        art(f, CHICK, 27, GROUND - 8, flip=True)
        P.orbit(f, 30, GROUND - 10, 4, 1, k, 4, ['U'], count=2)
    else:  # flattened by the straggler
        art(f, ['.R.....', 'WWWWWWU', 'GGWWWW.'], 25, GROUND - 3)
        f.art(['K.K.K'], 26, GROUND - 8)
    # the team
    if k < 9:
        lead = -18 + k * 7
        for i, dx in enumerate((-11, -20, -28)):
            mx = lead + dx
            mate(f, mx, 28 - (k + i) % 2, legs=walk_legs((k + i) % 2), la='up' if (k + i) % 2 else 'high', eyes='big' if i else 'happy')
        gamer(f, x=lead, y=BY - (k % 2), view='q2r', eyes='big', legs=walk_legs(k % 2), la='up', ra='high', mic_up=True)
        P.speedlines(f, lead - 1, 22, k, n=3, length=5)
        for i in range(3):
            P.dust(f, lead - 8 - i * 9, GROUND, ((k + i) % 3) / 3)
        if 1 <= k < 5:
            P.speech(f, 2, 1, 29, 9, c='W', tail='left', text='RUSH B!', tc='R')
            f.box(2, 1, 29, 9, 'g')
        return
    if k < 12:  # the dust settles
        for i in range(3):
            f.art(P.PUFF, 6 + i * 9 + (k % 2), GROUND - 4 - i % 2 - (k - 9))
        return
    if 12 <= k < 15:  # the straggler
        mx = -10 + (k - 12) * 15
        mate(f, mx, 28 - (k % 2), legs=walk_legs(k % 2), la='up', ra='up', eyes='big')
        P.speedlines(f, mx - 1, 29, k, n=2, length=4)
        f.art(P.SWEAT, mx + 9, 24)


# --------------------------------------------------------------------------- a boost
def boost(f, t, n):
    """A blue teammate crouches by a stack of crates; Clawd hops up onto its head and
    peeks over the top. Spots someone, ducks, the tower wobbles... and down they both
    go in a heap. The teammate gives it a look."""
    k = t % n
    for y in (24, 12):
        art(f, CRATE, 28, y)
    mate_kw = dict(body='B', shade='b')
    if k < 4:  # the teammate crouches; Clawd hops up
        gamer(f, x=11, y=BY + 2, h=10, eyes='normal', la='up' if k < 2 else 'side', **mate_kw)
        pos = ((-4, BY), (0, BY), (4, 10), (10, 2))[k]
        gamer(f, x=pos[0], y=pos[1], view='q2r', eyes='focus' if k < 2 else 'happy', legs=(1, 1, 1, 1) if k >= 2 else (0, 0, 0, 0))
        return
    if k < 11:  # up on its head
        squash = k == 4
        wob = {8: 1, 9: -1, 10: 2}.get(k, 0)
        mh = 9 if squash else 12
        gamer(f, x=12, y=GROUND - 3 - mh, h=mh, eyes='squint', **mate_kw)
        f.art(P.SWEAT, 8, 20)
        duck = k == 8
        cy = GROUND - 3 - mh - 15 + (3 if duck else 0)
        gamer(f, x=12 + wob, y=cy, h=12 - (3 if duck else 0), view='q2r', eyes='big' if k == 7 else 'squint' if duck else 'focus', look=1)
        if k == 7:
            f.art(P.EXCL, 34, 1)
            f.rect(38, 8, 2, 2, 'R')
        return
    if k < 13:  # topple
        L = Canvas()
        gamer(L, x=12, y=GROUND - 15, eyes='big', **mate_kw)
        f.blit(L.rotate((k - 10) * 35, cx=20, cy=36))
        L = Canvas()
        gamer(L, x=10, y=GROUND - 30, eyes='big', la='up', ra='up', view='q2r')
        f.blit(L.rotate(-(k - 10) * 50, cx=16, cy=36))
        return
    # in a heap, then up
    if k < 15:
        clawd(f, x=14, y=GROUND - 8, w=16, h=8, leg_h=0, eyes='x', body='B', shade='b', la='out', ra='out')
        clawd(f, x=1, y=GROUND - 9, w=16, h=9, leg_h=0, eyes='x', la='out', ra='out')
        P.orbit(f, 12, 22, 9, 2, k, 4, ['.U.', 'UWU', '.U.'], count=3)
        return
    gamer(f, x=16, eyes='angry', **mate_kw)
    gamer(f, x=0, view='q2r', eyes='happy', ra='high')
    f.art(P.SWEAT, 2, 16 + (k % 2))
    f.art(P.VEIN, 28, 14)


# --------------------------------------------------------------------------- the bot
def bot_wall(f, t, n):
    """A little teammate labelled BOT walks into a wall. Bonk. Backs up, walks into it
    again. Bonk. Clawd puts its face in its hands, goes over and turns it round... and
    the bot marches straight into Clawd instead."""
    k = t % n
    concrete(f, 31, 0, 9, 36)
    kw = dict(body='G', shade='g')
    path = {0: 15, 1: 17, 2: 19, 3: 21, 4: 19, 5: 20, 6: 21, 7: 19, 8: 20, 9: 21}
    if k < 10:
        bx = path[k]
        bonk = k in (3, 6, 9)
        mate(f, bx, 28 + (1 if bonk else 0), eyes='x' if bonk else 'normal', legs=walk_legs(k % 2) if not bonk else (0, 0, 0, 0), **kw)
        nameplate(f, bx + 4, 19 + (1 if bonk else 0), 'BOT')
        if bonk:
            f.art(['.U.', 'UWU', '.U.'], bx + 10, 25)
        gamer(f, x=-4, view='q2r', eyes='blink' if k == 4 else 'line' if k >= 7 else 'normal', ra='face' if k >= 8 else 'side')
        if k in (6, 7):
            f.art(['K.K.K'], 3, 12)
        return
    if k < 13:  # turns it round
        mate(f, 21, 28, eyes='happy', **kw)
        nameplate(f, 25, 19, 'BOT')
        gamer(f, x=-2 + (k - 10) * 2, view='q2r', ra='reach', eyes='focus')
        return
    # and off it goes, straight into Clawd
    bx = (16, 14, 12, 12, 12)[k - 13]
    hit = k >= 15
    gamer(f, x=-4, view='q2r', la='face', ra='face', eyes='line', y=BY + (1 if k == 15 else 0))
    mate(f, bx, 28, eyes='happy', legs=walk_legs(k % 2) if not hit else (0, 0, 0, 0), **kw)
    nameplate(f, bx + 4, 19, 'BOT')
    if hit:
        f.art(P.HEART, bx + 4, 14 - (k % 2))


# --------------------------------------------------------------------------- camping at A
TENT = ['.......ee.......', '......eEEe......', '.....eEEEEe.....', '....eEEeeEEe....', '...eEEekkeEEe...', '..eEEEkkkkEEEe..',
        '.eEEEkkkkkkEEEe.', 'eEEEEkkkkkkEEEEe', 'eeeeeeeeeeeeeeee']
SITE_A = ['..RRR..', '.R...R.', 'R.....R', 'RRRRRRR', 'R.....R', 'R.....R']


def camper(f, t, n):
    """Camping at A, literally: a tent pitched in the corner under the painted A, the
    long blaster leaning on it, a little fire going. It toasts a marshmallow, which
    catches fire; it blows it out and eats it anyway, very content."""
    k = t % n
    concrete(f, 22, 2, 18, 34)
    art(f, SITE_A, 30, 6)
    f.ring(33.5, 9, 6, 'R')
    if k < 2:
        art(f, ['eeee', 'eEEe', 'eeee'], 26, GROUND - 3)
        f.art(['W.W', '.W.'] if k else ['.W.'], 26, GROUND - 8)
    else:
        art(f, TENT, 22, GROUND - 9)
        L = Canvas()
        art(L, SNIPER, 22, 20)
        f.blit(L.rotate(-70, cx=29, cy=21), 9, 2)
    # the fire
    art(f, ['N.....N', '.N...N.', '..NnN..', 'nnNnNnn'], 13, GROUND - 4)
    flame(f, 14, GROUND - 2, k, big=True)
    tip = (13, 22)
    if k < 4:
        gamer(f, x=-3, y=BY + 2, h=10, view='q2r', eyes='happy')
        return
    if k < 13:
        info = gamer(f, x=-3, y=BY + 2, h=10, view='q2r', ra='reach', eyes='focus' if k < 9 else 'big' if k < 11 else 'squint')
        f.line(int(info['rh'][0]), int(info['rh'][1]), tip[0] + 2, tip[1] + 1, 'N')
        mallow = 'T' if k < 6 else 'y' if k < 7 else 'Y' if k < 8 else 'N' if k < 9 else 'k'
        f.rect(tip[0], tip[1], 3, 3, mallow)
        if 9 <= k < 11:  # on fire!
            flame(f, tip[0], tip[1], k)
            if k == 9:
                f.art(P.EXCL, 8, 10)
        if k in (11, 12):  # blown out
            f.art(['W.', '.W', 'W.'], tip[0] - 3, tip[1])
            wisp(f, tip[0] + 1, tip[1] - 1, k, c='g')
        return
    if k < 16:  # munch
        gamer(f, x=-3, y=BY + 2, h=10, view='q2r', ra='high', eyes='happy' if k % 2 else 'closed')
        if k == 13:
            f.rect(11, 22, 3, 3, 'k')
        f.put(14, 29 + (k % 2), 'k')
        return
    gamer(f, x=-3, y=BY + 3, h=9, view='q2r', eyes='closed')
    f.art(P.NOTE, 8, 12 - (k % 2))


# --------------------------------------------------------------------------- the molotov
def flames_floor(f, k, x0, x1, big=False):
    for i, x in enumerate(range(x0, x1, 4)):
        flame(f, x, GROUND, k + i, big=big and i % 2 == 0)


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


def molotov(f, t, n):
    """A burning bottle sails in and smashes: fire spreads across the floor and Clawd
    hops from foot to foot, hot, hot, hot. Then it lobs a smoke grenade into the
    flames: a big grey puff, and the fire's out. Phew, feet smoking."""
    k = t % n
    if k < 3:
        p = k / 3
        L = Canvas()
        art(L, BOTTLE, 0, 0)
        L = L.rot90(k % 4, cx=1.5, cy=3.5)
        bx, by = int(lerp(36, 22, p)), int(8 + p * 18)
        f.blit(L, bx, by)
        for i in range(1, 3):
            f.put(bx + 2 + i * 3, by - i * 2, 'F' if i == 1 else 'U')
        gamer(f, x=2, view='q2r', eyes='normal' if k < 2 else 'big', tilt=1)
        return
    if k == 3:  # smash
        flames_floor(f, k, 16, 28, big=True)
        for (dx, dy) in ((-4, -6), (3, -8), (7, -4), (-7, -2)):
            f.put(22 + dx, 32 + dy, 'S')
        gamer(f, x=2, view='q2r', eyes='big', la='up', ra='up')
        f.art(P.EXCL, 12, 10)
        return
    put_out = k >= 11
    if not put_out:
        flames_floor(f, k, 0, 38, big=True)
    hot = 4 <= k < 10
    if hot:  # hot, hot, hot
        legs = ((1, 0, 1, 0), (0, 1, 0, 1))[k % 2]
        info = gamer(f, x=6, y=BY - 2 - (k % 2) * 2, view='front', eyes='squint', legs=legs, la='up' if k % 2 else 'high', ra='high' if k % 2 else 'up')
        f.art(P.SWEAT, 4, 16 + (k % 2))
        f.art(P.SWEAT, 24, 15)
        return
    if k == 10:  # out comes a smoke grenade
        info = gamer(f, x=6, y=BY - 2, view='q2r', ra='up', eyes='focus', legs=(1, 1, 1, 1))
        art(f, SMOKECAN, info['rh'][0] - 1, info['rh'][1] - 5)
        return
    if k < 14:  # pfff
        gamer(f, x=6, y=BY - 1, view='q2r', eyes='squint')
        smoke(f, 22, 28, 6 + (k - 11) * 5, seed=k)
        return
    # all clear: a scorch mark and smoking feet
    f.rect(4, GROUND - 1, 32, 1, 'k')
    f.rect(8, GROUND - 2, 4, 1, 'k')
    f.rect(26, GROUND - 2, 5, 1, 'k')
    if k < 16:
        smoke(f, 26, 26, 10 - (k - 14) * 5, seed=3)
    gamer(f, x=6, view='q2r', eyes='happy' if k >= 16 else 'line')
    wisp(f, 8, GROUND - 1, k, c='g')
    wisp(f, 20, GROUND - 1, k + 2, c='g')


# --------------------------------------------------------------------------- the 360
def noscope(f, t, n):
    """Shades on, long blaster in hand. It crouches, leaps, spins a full turn in the
    air and fires mid-spin, without the scope: the far balloon pops. It lands, blows on
    the barrel, and a little "360" bursts over its head."""
    k = t % n
    # the balloon on its post, far right
    f.rect(37, 20, 1, 16, 'n')
    if k < 10:
        bob = (0, 1)[k % 2]
        f.line(37, 19, 35, 13 + bob, 'g')
        f.disc(35, 9 + bob, 3, 'R')
        f.put(34, 7 + bob, 'W')
    elif k < 12:
        f.art(['U.U.U', '.R.R.', 'U.W.U', '.R.R.', 'U.U.U'], 33, 7)
        f.line(37, 19, 36, 16 + (k - 10) * 2, 'g')
    if k < 4:
        info = gamer(f, x=2, view='q2r', ra='mid', eyes='normal', y=BY + (2 if k == 3 else 0), h=12 - (2 if k == 3 else 0))
        hold(f, SNIPER, info['rh'])
        if k >= 1:
            P.face(f, info, 'shades')
            if k == 1:
                sparkle(f, int(info['x']) + 12, int(info['y']) + 2, k + 1)
        return
    if k < 10:  # the spin
        views = ('q2r', 'front', 'q2l', 'back', 'q2r', 'q2r')
        view = views[k - 4]
        y = BY - (6, 9, 10, 9, 7, 4)[k - 4]
        info = gamer(f, x=4, y=y, view=view, ra='mid', eyes='normal', legs=(1, 1, 1, 1))
        if view != 'back':
            P.face(f, info, 'shades')
        if view in ('q2r', 'q2l'):
            hold(f, SNIPER, info['rh'], flip=view == 'q2l')
        for i in range(3):
            a = math.radians(k * 70 + i * 120)
            f.put(int(12 + math.cos(a) * 11), int(y + 6 + math.sin(a) * 3), 'L')
        if k == 8:  # fire
            f.art(['.U.', 'UWU', '.U.'], int(info['rh'][0]) + 13, int(info['rh'][1]) - 2)
        if k == 9:
            f.rect(30, 10, 3, 1, 'F')
        return
    # landed
    info = gamer(f, x=4, view='q2r', ra='mid', eyes='normal', y=BY + (1 if k == 10 else 0), h=12 - (1 if k == 10 else 0))
    hold(f, SNIPER, info['rh'])
    P.face(f, info, 'shades')
    if k >= 12:
        wisp(f, int(info['rh'][0]) + 13, int(info['rh'][1]) - 2, k, count=1)
        P.burst(f, 14, 7, '360', c='U', c2='R')
    if k >= 14:
        sparkle(f, int(info['x']) + 13, int(info['y']) + 2, k)


# --------------------------------------------------------------------------- footsteps
def footsteps(f, t, n):
    """Pressed against a corner, listening: tap... tap... TAP, closer and closer. It
    gets ready, counts, leaps round the corner... and it's the chicken. The chicken
    looks at it. It sags."""
    k = t % n
    concrete(f, 20, 0, 9, 36)
    if k < 2:
        gamer(f, x=-8 + k * 5, y=BY + 2, h=10, view='q2r', eyes='focus', legs=walk_legs(k % 2), la='low', ra='low')
        return
    if k < 9:  # listening
        loud = (k - 2) // 2
        gamer(f, x=4, y=BY + 1, h=11, view='q2r', eyes='focus', ra='high')
        if k % 2 == 0:
            f.text('TAP', 29, 6 + loud * 4, ('L', 'G', 'g', 'k')[min(3, loud)])
        for i in range(1 + min(2, loud)):  # the sound, from round the corner
            f.art(['.g', 'g.', 'g.', '.g'], 31 + i * 3, 25 - i)
        f.art(P.SWEAT, 4, 17 + (k % 2))
        if k == 8:
            f.art(P.EXCL, 13, 9)
        return
    if k == 9:  # round the corner!
        gamer(f, x=12, y=BY - 3, view='q2r', eyes='angry', la='up', ra='high', legs=(1, 1, 1, 1))
        P.speedlines(f, 11, 22, k, n=3, length=5)
        art(f, CHICK, 31, GROUND - 8, flip=True)
        return
    # it's a chicken
    art(f, CHICK, 31, GROUND - 8 + (1 if k % 3 == 2 else 0), flip=True)
    if k in (10, 11):
        f.art(P.QMARK, 33, 18)
    sag = min(2, k - 10)
    gamer(f, x=12, y=BY + sag, h=12 - sag, view='q2r', eyes='big' if k < 12 else 'line', la='side', ra='side')
    if k >= 12:
        f.art(['K.K.K'], 17, 12)
    if k >= 15:
        f.art(P.SWEAT, 11, 18)


# --------------------------------------------------------------------------- the spray
def spray(f, t, n):
    """Shakes a spray can, rattle rattle, and tags the wall with a portrait of itself
    and a heart, the paint running in drips. It steps back to admire it."""
    k = t % n
    concrete(f, 18, 4, 22, 32)
    pic = Canvas()
    pic.rect(22, 13, 10, 7, 'O')
    pic.rect(20, 15, 2, 2, 'O')
    pic.rect(32, 15, 2, 2, 'O')
    for lx in (23, 25, 28, 30):
        pic.rect(lx, 20, 1, 2, 'O')
    pic.rect(24, 15, 1, 2, 'K')
    pic.rect(29, 15, 1, 2, 'K')
    pic.art(['ZZ.ZZ', 'ZZZZZ', '.ZZZ.', '..Z..'], 34, 10)
    shown = 0 if k < 4 else 40 if k >= 12 else 20 + (k - 4) * 2
    for y in range(40):
        pic.px[y][shown:] = [None] * (40 - shown)
    f.blit(pic)
    if k >= 8:  # drips
        for (dx, top, c) in ((22, 20, 'O'), (27, 20, 'O'), (31, 17, 'O'), (36, 14, 'Z')):
            ln = min(6, (k - 8) // 2 + (dx % 3))
            if dx < shown:
                f.rect(dx, top, 1, ln, c)
    if k < 4:  # rattle rattle
        info = gamer(f, x=0, view='q2r', ra='high' if k % 2 else 'mid', eyes='focus')
        art(f, CAN_RED, int(info['rh'][0]) - 1, int(info['rh'][1]) - 5)
        f.art(['.K', 'K.'] if k % 2 else ['K.', '.K'], int(info['rh'][0]) + 3, int(info['rh'][1]) - 6)
        return
    if k < 12:
        info = gamer(f, x=0, view='q2r', ra='reach', eyes='focus', tilt=1 if k < 8 else 0)
        hx, hy = int(info['rh'][0]), int(info['rh'][1])
        art(f, CAN_RED[:4], hx - 1, hy - 4)
        for i in range(5):  # the mist
            f.put(hx + 2 + i * 2 + (k + i) % 2, hy - 4 + ((k + i * 3) % 5) - 2, 'r')
        return
    gamer(f, x=-2, view='q2r', eyes='happy', y=BY - (1 if k % 2 else 0))
    sparkle(f, 36, 8, k)


# --------------------------------------------------------------------------- a ninja defuse
def guard(f, x, view='q2r', eyes='normal', **kw):
    """The other side: a dark figure in a headset, white eyes."""
    return gamer(f, x=x, view=view, eyes=eyes, body='k', shade='K', eye_col='W', **kw)


def ninja(f, t, n):
    """The guard stands by the bomb facing the other way, humming. Clawd creeps up
    behind it on tiptoe, freezing mid-step when the guard twitches. It kneels and
    defuses as the timer runs down, the bar filling... OK. It tiptoes off, and the
    guard turns round to find the bomb already done."""
    k = t % n
    bx, by = 11, 28
    done = k >= 16
    bomb(f, bx, by, display='OK' if done else str(max(2, 9 - k // 2)), light='E' if done else 'R', wires=False)
    # the guard
    if k == 5:
        guard(f, 24, view='qr', look=-1)
        f.art(P.QMARK, 31, 10)
    elif k < 19:
        guard(f, 24, y=BY - (1 if k % 4 == 1 else 0))
        if k % 3 == 0:
            f.art(P.NOTE, 36, 12 - (k % 2))
    else:
        guard(f, 24, view='q2l', eyes='big')
        f.art(P.EXCL if k == 19 else P.QMARK, 29, 10)
    # Clawd
    if k < 5:
        gamer(f, x=-18 + k * 3, y=BY + 3, h=9, view='q2r', eyes='focus', legs=walk_legs(k % 2), la='low', ra='low')
        return
    if k < 7:  # frozen mid-step
        gamer(f, x=-6, y=BY + 3, h=9, view='q2r', eyes='big' if k == 5 else 'squint', legs=(0, 2, 0, 0), la='up', ra='up')
        f.art(P.SWEAT, 0, 17)
        return
    if k < 16:  # defusing
        gamer(f, x=-4, y=BY + 3, h=9, view='q2r', ra='reach' if k % 2 else 'mid', eyes='focus')
        p = min(1, (k - 7) / 8)
        f.rect(bx, by - 6, 12, 3, 'k')
        f.rect(bx + 1, by - 5, int(round(10 * p)), 1, 'E')
        f.art(P.SWEAT, 0, 19 + (k % 2))
        return
    if k < 19:  # tiptoeing off
        x = (-4, -8, -12)[k - 16]
        gamer(f, x=x, y=BY + 3, h=9, view='q2l', eyes='happy', legs=walk_legs(k % 2), la='low', ra='low')
        P.check(f, 13, 16)
        return
    gamer(f, x=-8, view='q2r', eyes='happy', ra='high' if k == 21 else 'side', y=BY - (1 if k == 21 else 0))


# --------------------------------------------------------------------------- self-flash
def self_flash(f, t, n):
    """Pulls the pin and lobs a flashbang at the wall... it bounces right back and
    lands at its feet. It looks down at it. Flash! Everything goes white; it staggers
    about with its eyes covered, seeing stars, until the world comes back."""
    k = t % n
    concrete(f, 33, 0, 7, 36)
    if k < 6:
        if k < 2:
            info = gamer(f, x=4, view='q2r', ra='high' if k == 0 else 'reach', eyes='focus')
            if k == 0:
                art(f, FLASHCAN, info['rh'][0] - 1, info['rh'][1] - 5)
            else:
                art(f, FLASHCAN, 26, 14)
            return
        pos = {2: (30, 18), 3: (26, 24), 4: (22, 31), 5: (21, 31)}[k]
        art(f, FLASHCAN, pos[0], pos[1])
        if k == 2:
            f.art(['U.U', '.W.', 'U.U'], 31, 16)
        gamer(f, x=4, view='q2r', eyes='happy' if k < 4 else 'big', lookv=1 if k >= 4 else 0)
        if k == 5:
            f.art(P.EXCL, 14, 9)
        return
    if k < 8:  # the flash
        f.rect(0, 0, 40, 40, 'W')
        L = Canvas()
        gamer(L, x=4, view='q2r', eyes='x')
        f.blit(L.silhouette('w' if k == 6 else 'L'))
        return
    fade = k - 8
    if fade < 3:
        for y in range(0, 40):
            for x in range(0, 40):
                if (x + y * 3 + fade) % (2 + fade) == 0:
                    f.put(x, y, 'W')
    wob = (0, 2, 0, -2)[k % 4]
    if k < 14:
        gamer(f, x=8 + wob, la='face', ra='face', y=BY + (k % 2), h=12 - (k % 2))
        P.orbit(f, 16 + wob, 17, 8, 2, k, 4, ['.U.', 'UWU', '.U.'], count=3)
        return
    gamer(f, x=8, eyes='blink' if k == 14 else 'line')
    f.art(P.QMARK, 26, 10)


add('tac_defuse', '最后一秒拆包', 'A last-second defuse', defuse, n=20, dur=beats(20, 160, {11: 300, 12: 400, 13: 300, 15: 300, 19: 400}))
add('tac_chicken', '小鸡落在头上', 'The chicken', chicken, n=16, dur=beats(16, 150, {5: 260, 9: 160, 10: 260, 15: 400}))
add('tac_flash', '闪光弹弹回来闪到自己', 'Flashed by its own flashbang', self_flash, n=16,
    dur=beats(16, 130, {1: 160, 4: 200, 5: 400, 6: 260, 7: 300, 15: 400}))
add('tac_plant', '输入 7355608 下包', 'Planting: 7355608', plant, n=20, dur=beats(20, 150, {2: 200, 9: 200, 10: 300, 12: 260, 16: 160, 19: 400}))
add('tac_rush_b', '冲 B 把小鸡卷飞', 'Rush B', rush_b, n=16, dur=beats(16, 110, {2: 200, 8: 160, 11: 200, 15: 400}))
add('tac_boost', '踩队友头上偷看', 'A boost', boost, n=18, dur=beats(18, 140, {3: 160, 4: 200, 6: 260, 7: 400, 10: 200, 14: 300, 17: 400}))
add('tac_bot_wall', 'BOT 一直撞墙', 'The bot', bot_wall, n=18, dur=beats(18, 140, {3: 260, 6: 260, 8: 300, 9: 260, 12: 200, 15: 300, 17: 400}))
add('tac_camper', '在 A 点搭帐篷蹲点', 'Camping at A', camper, n=18, dur=beats(18, 160, {1: 200, 2: 260, 9: 300, 12: 260, 17: 400}))
add('tac_molotov', '燃烧瓶烫脚用烟灭火', 'A molotov', molotov, n=18, dur=beats(18, 120, {3: 260, 10: 260, 11: 200, 13: 260, 17: 400}))
add('tac_noscope', '360 度不开镜', 'The 360 no-scope', noscope, n=18, dur=beats(18, 110, {1: 260, 3: 200, 8: 160, 10: 200, 12: 300, 17: 400}))
add('tac_footsteps', '听了半天脚步是只鸡', 'Footsteps', footsteps, n=18, dur=beats(18, 160, {7: 260, 8: 300, 9: 200, 10: 400, 12: 300, 17: 400}))
add('tac_spray', '墙上喷自画像', 'A spray', spray, n=16, dur=beats(16, 150, {3: 200, 12: 300, 15: 400}))
add('tac_ninja', '忍者拆包', 'A ninja defuse', ninja, n=22, dur=beats(22, 150, {4: 200, 5: 400, 6: 300, 15: 260, 16: 300, 19: 400, 21: 500}))
