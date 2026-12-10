"""Tactical shooter nights: buying gear, planting and defusing, smokes and flashes,
clutches, aces and opening cases, with its headset on.

Only the ideas are borrowed from team shooters: everything is drawn here in Clawd's own
flat pixel style. The blaster is a toy (blue, orange tip) and only ever fires at paper
targets and balloons; nobody gets hit.

Shared look: a black headset with grey ear pads and a little red light; numbers and
words on boards and screens use the engine's 3x5 font.
"""
import math

from engine import Canvas, GROUND, BX, BY, add, clawd, mini, beats, rng, text_w
import props as P

# Extra shades for props, by art character (the palette letters keep their meaning).
X = {
    '1': '#a7a397',  # concrete, mid
    '2': '#6c6962',  # concrete, deep
    'a': '#2c3a2e',  # olive, dark
    'c': '#5a6e4a',  # olive
    'h': '#2b282b',  # near black
    'i': '#e3e1da',  # metal, light
    'j': '#ff8c2a',  # orange, hot
    'q': '#f9f1dd',  # paper
    's': '#8a8580',  # smoke, deep
}


def art(f, a, x, y, flip=False):
    f.art(a, int(x), int(y), flip=flip, cmap=X)


def C(c):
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
BLASTER = ['.bBBBBBBjj', 'bBWBBBBBB.', '.nnbB.....', '.nn.......']
BLASTER_S = ['bBBBjj', 'nnb...', 'n.....']  # the cheap little one
SCOPE_BLASTER = ['...kkkk....', '..kSkkk....', '.bBBBBBBBjj', 'bBWBBBBBBB.', '.nnbB......', '.nn........']
BOMB = ['hhhhhhhhhhhh', 'hkkkkkkkkkkh', 'hk........kh', 'hk........kh', 'hkkkkkkkkkkh', 'hgGgGgGgGgkh', 'hGgGgGgGgGkh', 'hhhhhhhhhhhh']
CAN = ['.k.', 'cac', 'ccc', 'cac', 'ccc']
FLASHCAN = ['.k.', 'iGi', 'iii', 'GiG', 'iii']
WALLET = ['nnnnnnn', 'nNNNNNn', 'nNNUNNn', 'nnnnnnn']
BOTTLE = ['.b.', 'SSS', 'SBS', 'SBS', 'SSS']
KNIFE = ['.......iW', '......iWg', '.....iWg.', '....iWg..', '...gWg...', '..nng....', '.nN......', 'nN.......', 'n........']
CHICK = ['..R....', '.RWW...', '.WKWU..', 'WWWWUU.', 'WWWWW..', 'GWWWW..', '.GGG...', '.Y.Y...']


def blaster(f, hand, a=None, flip=False):
    """A toy blaster held by its grip at `hand`, pointing the way it faces."""
    a = BLASTER if a is None else a
    rows = P.parse(a)
    gx = 2 if not flip else len(rows[0]) - 3
    art(f, rows, int(hand[0]) - gx, int(hand[1]) - 1, flip=flip)


def muzzle(f, x, y, k):
    f.art(['.U.', 'UWU', '.U.'] if k % 2 else ['U.U', '.W.', 'U.U'], x - 1, y - 1)


def target(f, cx, cy, r=3):
    f.disc(cx, cy, r, 'W')
    f.ring(cx, cy, r, 'R')
    f.disc(cx, cy, 1.2, 'R')


def pop(f, cx, cy, k):
    for i in range(6):
        a = math.radians(i * 60 + k * 15)
        f.put(cx + math.cos(a) * 4, cy + math.sin(a) * 4, 'URZW'[i % 4])


def board(f, x, y, text, c='h', tc='W', w=None):
    """A small dark board with words on it, as on a scoreboard."""
    w = w or text_w(text) + 4
    f.rrect(x, y, w, 9, C(c))
    f.text(text, x + 2, y + 2, tc)
    return w


def smoke(f, cx, cy, r, seed=4, c=('w', 'L', 's')):
    """A smoke cloud of overlapping puffs, roughly `r` across from (cx, cy)."""
    rr = rng(seed)
    for i in range(int(6 + r)):
        a = rr.uniform(0, 2 * math.pi)
        d = rr.uniform(0, r * 0.8)
        pr = rr.uniform(2.5, 4.5) * min(1, r / 6 + 0.3)
        f.disc(cx + math.cos(a) * d, cy + math.sin(a) * d * 0.7, pr, C(c[i % 3]))


def desk(f, x0=17):
    """A desk to its right: the top, a leg, a mouse mat."""
    f.rect(x0, 29, 40 - x0, 2, 'N')
    f.rect(x0, 30, 40 - x0, 1, 'n')
    f.rect(x0 + 2, 31, 2, 5, 'n')
    f.rect(36, 31, 2, 5, 'n')
    f.rect(x0, 28, 7, 1, 'k')


def monitor(f, x=25, y=12, w=14, h=12):
    """A monitor on the desk; gives the screen's box."""
    f.rect(x, y, w, h, 'k')
    f.rect(x + 1, y + 1, w - 2, h - 2, 'b')
    f.rect(x + w // 2 - 1, y + h, 2, 29 - y - h, 'g')
    f.rect(x + w // 2 - 3, 28, 6, 1, 'g')
    return x + 1, y + 1, w - 2, h - 2


def cross(f, cx, cy, c='E', gap=1, arm=2, dot=False):
    """A crosshair centred on (cx, cy)."""
    for d in range(gap + 1, gap + 1 + arm):
        f.put(cx + d, cy, c)
        f.put(cx - d, cy, c)
        f.put(cx, cy + d, c)
        f.put(cx, cy - d, c)
    if dot:
        f.put(cx, cy, c)


# --------------------------------------------------------------------------- headset on
def headset_on(f, t, n):
    """Puts the headset on, flips the mic down, taps it, cracks its knuckles and looks
    ahead, all business."""
    k = t % n
    if k < 3:
        info = clawd(f, eyes='normal' if k < 2 else 'squint', lookv=-1 if k < 2 else 0,
                     y=BY + (1 if k == 2 else 0), h=12 - (1 if k == 2 else 0))
        headset(f, info, lift=(9, 4, 0)[k], mic_up=True)
        return
    if k < 5:
        info = clawd(f, ra='high', eyes='normal')
        headset(f, info, mic_up=k == 3)
        return
    if k < 8:  # tap tap
        info = clawd(f, ra='mid', eyes='focus' if k != 6 else 'blink')
        headset(f, info)
        if k % 2:
            for i in range(2):
                f.ring(32, 30, 3 + i * 2, 'L')
        return
    if k < 12:  # cracking knuckles
        info = clawd(f, la='front' if k % 2 else 'high', ra='high' if k % 2 else 'front', eyes='closed' if k % 2 else 'focus')
        headset(f, info)
        f.art(['.U.', 'U.U'], 6 if k % 2 else 31, 20)
        return
    info = clawd(f, eyes='focus', y=BY + (1 if k == 13 else 0), h=12 - (1 if k == 13 else 0))
    headset(f, info)
    sparkle(f, 34, 12, k)


# --------------------------------------------------------------------------- buying
SHOP = [('vest', 2), ('helm', 1), ('blast', 3)]


def buy(f, t, n):
    """Start of the round: coins fly out of its wallet, and a helmet, a vest and a blaster
    drop onto it one by one. Fully kitted, a thumbs-up."""
    k = t % n
    money = ['$3200', '$3200', '$2200', '$2200', '$1400', '$1400', '$200'][min(6, k // 2)]
    f.text(money, 2, 2, 'E')
    helm = k >= 4
    vest = k >= 8
    gun = k >= 12
    pose = dict(eyes='happy' if k >= 14 else 'focus', la='mid' if not gun else 'side', ra='mid' if not gun else 'up' if k >= 14 else 'side')
    info = clawd(f, y=BY + (1 if k in (4, 8, 12) else 0), h=12 - (1 if k in (4, 8, 12) else 0), **pose)
    x, y, w = int(info['x']), int(info['y']), int(info['w'])
    if k < 12 and k % 4 < 2:  # a coin flying off
        p = (k % 4) / 2
        f.art(['.U.', 'UYU', '.U.'], int(lerp(22, 30, p)), int(lerp(28, 8, p)))
    if k % 4 == 3 and k < 12:  # the next thing dropping in
        what = ('helm', 'vest', 'gun')[k // 4]
        art(f, ['.cccc.', 'cccccc'] if what == 'helm' else ['bVVb', 'bbbb'] if what == 'vest' else BLASTER_S, 18, 6)
    if vest:
        f.rect(x + 1, y + 8, w - 2, 4, 'b')
        f.rect(x + 3, y + 8, 2, 4, 'V')
        f.rect(x + w - 5, y + 8, 2, 4, 'V')
    if helm:
        art(f, ['....cccccccc....', '..cccccccccccc..', '.cccccccccccccc.', 'aaaaaaaaaaaaaaaa'], x, y - 4)
    if gun:
        blaster(f, (x + w + 3, y + 7))
    if k >= 14:
        f.art(['.U', 'UU', 'UU'], x - 2, y - 2)
        sparkle(f, 34, 8, k)


def eco(f, t, n):
    """Broke: it shakes its wallet and two coins drop out. A long look, a sigh... and it
    buys the cheapest little blaster there is, determined anyway."""
    k = t % n
    f.text('$350', 2, 2, 'E' if k < 10 else 'R')
    if k < 6:
        info = clawd(f, x=BX + (1 if k % 2 else -1) * (k < 4), ra='high', eyes='focus')
        art(f, WALLET if k % 2 else ['nnnnnnn', 'nNNNNNn', 'nnnnnnn', '.nnnnn.'], int(info['rh'][0]), int(info['rh'][1]) - 3)
        for i, (x0, d) in enumerate(((30, 2), (33, 3))):
            if k >= d:
                yy = min(33, 26 + (k - d) * 4)
                f.art(['UYU', 'YUY'], x0, yy)
        return
    f.art(['UYU', 'YUY'], 30, 33)
    f.art(['UYU', 'YUY'], 33, 33)
    if k < 10:
        clawd(f, eyes='line' if k < 8 else 'closed', lookv=1, y=BY + (1 if k >= 8 else 0), h=12 - (1 if k >= 8 else 0))
        if k >= 8:
            f.art(P.PUFF_S, 28, 24)
        else:
            for i in range(k - 5):
                f.put(26 + i * 3, 14, 'K')
        return
    info = clawd(f, ra='up', eyes='focus', y=BY - (1 if k == 11 else 0))
    hx, hy = int(info['rh'][0]), int(info['rh'][1])
    art(f, BLASTER_S, hx - 2, hy - 3)
    if k >= 12:
        f.art(P.SWEAT, 8, 20)


# --------------------------------------------------------------------------- crosshair
def crosshair(f, t, n):
    """Tries crosshair after crosshair, big in front of it: a plain cross, a dot, a ring,
    a T. Not quite... then a small green cross with a dot, and that's the one."""
    k = t % n
    cx, cy = 28, 12
    style = k // 3
    if style == 0:
        cross(f, cx, cy, 'E', gap=2, arm=4)
    elif style == 1:
        f.rect(cx - 1, cy - 1, 3, 3, 'C')
    elif style == 2:
        f.ring(cx + .5, cy + .5, 5, 'W', t=1)
        f.ring(cx + .5, cy + .5, 6, 'k', t=1)
    elif style == 3:
        for d in range(2, 6):
            f.put(cx + d, cy, 'U')
            f.put(cx - d, cy, 'U')
            f.put(cx, cy + d, 'U')
    else:
        cross(f, cx, cy, 'E', gap=1, arm=3, dot=True)
        f.box(cx - 6, cy - 6, 13, 13, 'k')
    happy = style >= 4
    info = gamer(f, x=2, view='q2r', tilt=1, eyes='happy' if happy else ('squint' if k % 3 == 2 else 'focus'),
                 ra='up' if not happy and k % 3 == 1 else 'side')
    if happy:
        sparkle(f, 36, 4, k)
    elif k % 3 == 2:
        f.art(P.QMARK, 14, 8)


# --------------------------------------------------------------------------- aim training
TARGETS = [(30, 12), (34, 26), (25, 18), (36, 6), (28, 28), (33, 17)]


def aim_train(f, t, n):
    """Target practice: paper targets pop up all over and it picks them off one by one,
    the score ticking up. Then it blows the smoke off the barrel."""
    k = t % n
    hits = min(6, k // 2)
    f.text(str(hits), 2, 2, 'U')
    if k < 12:
        tx, ty = TARGETS[k // 2]
        if k % 2 == 0:
            target(f, tx, ty, 2)
        else:
            pop(f, tx, ty, k)
        recoil = k % 2
        info = gamer(f, x=1 - recoil, view='q2r', ra='mid', eyes='focus' if not recoil else 'squint')
        hx, hy = int(info['rh'][0]), int(info['rh'][1])
        blaster(f, (hx, hy))
        if recoil:
            muzzle(f, hx + 9, hy - 1, k)
            f.line(hx + 10, hy - 1, tx, ty, 'y')
        return
    info = gamer(f, x=1, view='q2r', ra='high', eyes='happy' if k >= 14 else 'closed')
    hx, hy = int(info['rh'][0]), int(info['rh'][1])
    blaster(f, (hx, hy))
    P.rising(f, P.PUFF_S, k, 4, hx + 9, hy - 3, count=2, height=6, sway=1, seed=1)
    if k >= 14:
        sparkle(f, 36, 6, k)


# --------------------------------------------------------------------------- flick
def flick(f, t, n):
    """At its desk: an enemy dot shows at the edge of the screen and it flicks the mouse
    across, snap, hit. Then the other way. Smug."""
    k = t % n
    desk(f)
    sx, sy, sw, sh = monitor(f)
    cx, cy = sx + sw // 2, sy + sh // 2
    side = 1 if k < 8 else -1
    phase = k % 8
    mx = 18
    if phase < 3:  # waiting, then a dot shows
        if phase >= 1:
            f.rect(cx + side * 4, cy, 1, 2, 'R')
    elif phase == 3:  # flick: the view swings, the mouse slides
        mx += side * 3
        f.rect(sx, cy + 2, sw, 1, 'L')
        f.rect(cx, cy, 1, 2, 'R')
    elif phase < 6:
        if phase == 4:
            f.art(['U.U', '.W.', 'U.U'], cx - 1, cy - 1)
    cross(f, cx, cy, 'E', gap=0, arm=1)
    f.rect(mx, 27, 3, 2, 'W')
    f.put(mx + 1, 27, 'g')
    if phase == 3:
        f.rect(mx - side * 4, 27, 3, 1, 'L')
    info = gamer(f, x=-1, view='q2r', ra='mid', eyes='squint' if phase == 3 else 'focus' if phase < 5 else 'happy')
    if phase == 5:
        f.art(P.EXCL, 12, 8)
    elif phase > 5:
        sparkle(f, 14, 8, k)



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


def plant(f, t, n):
    """Carries the bomb in, crouches, sets it down and taps in the code, star by star;
    the light starts blinking, beep, beep, and it scarpers."""
    k = t % n
    bx, by = 24, 28
    if k < 4:
        info = gamer(f, x=-8 + k * 4, view='q2r', ra='mid', eyes='focus', legs=walk_legs(k % 2))
        art(f, BOMB, int(info['rh'][0]) - 1, int(info['rh'][1]) - 4)
        return
    stars = '*' * max(0, min(4, k - 5))
    armed = k >= 10
    bomb(f, bx, by, display=stars if not armed else '', light='R' if not armed or k % 2 else 'k', wires=False)
    if armed and k % 2:
        for r in (3, 5):
            f.ring(bx + 10.5, by - 0.5, r, 'R')
    if k < 10:
        gamer(f, x=6, y=BY + 2, h=10, view='q2r', ra='reach' if k % 2 else 'mid', eyes='focus')
        return
    if k < 12:
        gamer(f, x=6, view='q2r', eyes='big')
        f.art(P.EXCL, 14, 9)
        return
    x = 6 - (k - 11) * 7
    gamer(f, x=x, view='q2l', eyes='big', legs=walk_legs(k % 2), la='high', ra='high')
    P.speedlines(f, x + 18, 22, k, n=3, length=5, side='r')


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


# --------------------------------------------------------------------------- grenades
def smoke_throw(f, t, n):
    """Pulls the pin and lobs a smoke; it lands, hisses and billows out until it has
    swallowed everything, Clawd included. A cough in the fog, then it fans it away."""
    k = t % n
    if k < 2:
        info = gamer(f, x=2, view='q2r', ra='high', eyes='focus')
        art(f, CAN, int(info['rh'][0]) - 1, int(info['rh'][1]) - 5)
        if k == 1:
            f.ring(int(info['rh'][0]) + 4, int(info['rh'][1]) - 7, 1.5, 'G')
        return
    if k < 5:  # the throw
        info = gamer(f, x=2, view='q2r', ra='up' if k == 2 else 'reach', eyes='focus')
        p = (k - 2) / 3
        art(f, CAN, int(lerp(20, 32, p)), int(26 - math.sin(p * math.pi) * 14))
        return
    art(f, CAN, 32, 31)
    r = min(16, (k - 4) * 2.5)
    info = gamer(f, x=2, view='q2r', eyes='big' if k < 9 else 'squint' if k < 13 else 'line',
                 la='up' if k >= 13 and k % 2 else 'side', ra='high' if k >= 13 else 'side')
    smoke(f, 33 - min(10, (k - 4) * 1.4), 28, r if k < 13 else 16 - (k - 12) * 3, seed=4)
    if 9 <= k < 13 and k % 2:
        f.art(P.PUFF_S, 4, 16)
        f.text('KHH', 2, 8, 'g')


def flashbang(f, t, n):
    """A grenade clatters in. It looks at it... flash! Everything goes white. It
    staggers about with its eyes covered, seeing stars, until the world comes back."""
    k = t % n
    if k < 6:
        p = min(1, k / 3)
        x, y = lerp(38, 28, p), 30 - math.sin(p * math.pi) * 12 if k < 3 else 31 - (1 if k == 4 else 0)
        art(f, FLASHCAN, int(x), int(y))
        clawd(f, x=6, view='q2r', eyes='normal' if k < 3 else 'big', lookv=1 if k >= 3 else 0)
        if k >= 4:
            f.art(P.EXCL, 14, 9)
        return
    if k < 8:  # the flash
        f.rect(0, 0, 40, 40, 'W')
        L = Canvas()
        clawd(L, x=6, view='q2r', eyes='x')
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
        clawd(f, x=10 + wob, la='face', ra='face', y=BY + (k % 2), h=12 - (k % 2))
        P.orbit(f, 18 + wob, 17, 8, 2, k, 4, ['.U.', 'UWU', '.U.'], count=3)
        return
    clawd(f, x=10, eyes='blink' if k == 14 else 'line')
    f.art(P.QMARK, 28, 10)


# --------------------------------------------------------------------------- corners
WALL = ['GGGGGGGGGG', 'G11111111g', 'G1g11g111g', 'G11111g11g', 'G1111111g2', 'Gg11g1111g', 'G1111111g2', 'G11g11111g']


def concrete(f, x, y, w, h):
    for yy in range(y, y + h, 8):
        for xx in range(x, x + w, 10):
            L = Canvas()
            art(L, WALL, xx, yy)
            f.blit(L)


def peek(f, t, n):
    """Pressed behind a wall, it edges out for a peek, ducks back, peeks again, spots
    something and jiggles in and out of cover, quick as anything."""
    k = t % n
    pos = [0, 3, 6, 9, 12, 17, 12, 17, 17, 12, 11, 16, 11, 16, 12, 12][k]
    eyes = 'focus' if k < 8 else 'big' if k < 10 else 'focus'
    gamer(f, x=pos, view='q2r', eyes='happy' if k >= 14 else eyes, look=1 if pos > 14 else 0)
    if k == 8:
        f.art(P.EXCL, 34, 12)
        f.rect(38, 24, 2, 2, 'R')
    concrete(f, 18, 8, 10, 28)
    if k in (9, 10):
        f.art(P.SWEAT, 12, 18)


def crouch_walk(f, t, n):
    """Sneaks across the screen crouched low on tiptoe, not a sound."""
    k = t % n
    x = -20 + k * 2.5
    s = (k // 2) % 2
    gamer(f, x=int(x), y=BY + 3, h=9, leg_h=3, view='q2r', eyes='focus', legs=walk_legs(s), la='low', ra='low')
    if k % 4 == 0:
        f.put(int(x) - 2, GROUND - 1, 'L')


def scope(f, t, n):
    """Raises the long blaster and the view closes into the round scope: a balloon far
    off drifts in the crosshair, the view sways with its breath, holds still... pop!"""
    k = t % n
    if k < 3 or k >= 14:
        info = gamer(f, x=2, view='q2r', ra='mid', eyes='focus' if k < 3 else 'happy')
        blaster(f, info['rh'], a=SCOPE_BLASTER)
        if k >= 15:
            sparkle(f, 34, 10, k)
        return
    sway = 0 if k >= 10 else (0, 1, 1, 0, -1, -1)[k % 6]
    cx, cy = 20 + sway, 19 + (1 if k % 4 == 1 and k < 10 else 0)
    bx, by = 24 - (k - 3) * 0.4, 16
    if k < 12:
        f.disc(bx, by, 2.5, 'Z')
        f.put(int(bx) - 1, int(by) - 2, 'W')
        f.line(int(bx), int(by) + 2, int(bx) + 1, int(by) + 6, 'k')
    elif k == 12:
        pop(f, int(bx), int(by), k)
        f.art(['U.U', '.W.', 'U.U'], int(bx) - 1, int(by) - 1)
    f.ring(cx, cy, 15, 'k', t=3)
    f.ring(cx, cy, 12, C('h'), t=1)
    f.rect(cx - 12, cy, 24, 1, 'k')
    f.rect(cx, cy - 12, 1, 24, 'k')
    f.put(cx + 9, cy - 9, 'W')
    if k == 10 or k == 11:
        for i in range(3):
            f.put(cx - 2 + i * 2, cy + 16, 'K')


def knife(f, t, n):
    """Takes out a little folding knife and shows off: it spins round its hand, flips
    up into the air and is caught, the blade glinting."""
    k = t % n
    turns = (0, 1, 2, 3, 0, 1, 2, 3, 0, 0, 0, 0, 1, 0)[k]
    info = gamer(f, ra='high' if k < 8 or k >= 11 else 'up', eyes='happy' if k >= 11 else 'focus')
    hx, hy = int(info['rh'][0]), int(info['rh'][1])
    L = Canvas(60, 60)
    rows = P.parse(KNIFE)
    L.art(rows, 20, 20 - len(rows) + 1, cmap=X)
    if 8 <= k < 11:  # up in the air
        L = L.rot90((k - 8) * 1, cx=24.5, cy=16.5)
        f.blit(L, hx - 20, hy - 20 - (8, 12, 6)[k - 8])
    else:
        L = L.rot90(turns, cx=20.5, cy=20.5)
        f.blit(L, hx - 20, hy - 20)
    if k in (4, 11, 13):
        sparkle(f, hx + 6, hy - 8, k)


def spray(f, t, n):
    """Shakes a spray can, rattle rattle, and paints a little picture of itself on the
    wall with a heart beside it. Steps back to admire it."""
    k = t % n
    concrete(f, 18, 6, 22, 30)
    # the picture: Clawd's face, then a heart, painted from the left
    pic = Canvas()
    pic.rect(22, 14, 9, 7, 'O')
    pic.rect(20, 16, 2, 2, 'O')
    pic.rect(31, 16, 2, 2, 'O')
    pic.rect(23, 21, 1, 2, 'O')
    pic.rect(25, 21, 1, 2, 'O')
    pic.rect(28, 21, 1, 2, 'O')
    pic.rect(30, 21, 1, 2, 'O')
    pic.rect(24, 16, 1, 2, 'K')
    pic.rect(29, 16, 1, 2, 'K')
    pic.art(['ZZ.ZZ', 'ZZZZZ', '.ZZZ.', '..Z..'], 34, 13)
    shown = 0 if k < 4 else 40 if k >= 12 else 20 + (k - 4) * 2
    for y in range(40):
        pic.px[y][shown:] = [None] * (40 - shown)
    f.blit(pic)
    if k < 4:
        info = clawd(f, x=1, view='q2r', ra='high' if k % 2 else 'mid', eyes='focus')
        art(f, ['.k.', 'RRR', 'RWR', 'RRR', 'RRR'], int(info['rh'][0]) - 1, int(info['rh'][1]) - 5)
        f.art(['.K', 'K.'] if k % 2 else ['K.', '.K'], int(info['rh'][0]) + 3, int(info['rh'][1]) - 6)
        return
    if k < 12:
        info = clawd(f, x=1, view='q2r', ra='reach', eyes='focus', tilt=1 if k < 8 else 0)
        hx, hy = int(info['rh'][0]), int(info['rh'][1])
        art(f, ['.k.', 'RRR', 'RWR', 'RRR'], hx - 1, hy - 4)
        for i in range(4):
            f.put(min(39, shown + (i % 2)), 14 + ((k + i * 3) % 9), 'r')
        return
    info = clawd(f, x=-1, view='q2r', eyes='happy', y=BY - (1 if k % 2 else 0))
    sparkle(f, 36, 10, k)


# --------------------------------------------------------------------------- calls and moves
MINIMAP = ['hhhhhhhhhhh', 'h2222h2222h', 'h2hh2h2hh2h', 'h2hh222hh2h', 'h22222h222h', 'hhh2hhh2hhh', 'h22222222hh', 'h2hhh2hh2hh',
           'h2222h2222h', 'hhhhhhhhhhh']


def callout(f, t, n):
    """Calls it in over the mic, pointing things out on the little map: one at B! two
    in mid!"""
    k = t % n
    art(f, MINIMAP, 27, 20)
    f.put(29, 22 + (k % 2), 'B')
    f.put(33, 26, 'B')
    if k % 2 == 0:
        f.put(35, 22, 'R')
        if k >= 8:
            f.put(30, 26, 'R')
    say = 'B!' if k < 8 else 'MID 2'
    info = gamer(f, x=2, view='q2r', ra='reach' if k % 4 < 2 else 'mid', eyes='focus' if k % 4 else 'big')
    if k % 8 < 6:
        P.speech(f, 6, 2, text_w(say) + 6, 9, c='W', tail='left', text=say, tc='k')
        f.box(6, 2, text_w(say) + 6, 9, 'g')


def bhop(f, t, n):
    """Bunny-hops across the screen, hop after hop, never quite touching down."""
    k = t % n
    x = -18 + k * 3.6
    dy = (0, -5, -7, -5)[k % 4]
    gamer(f, x=int(x), y=BY + dy, view='q2r', eyes='happy' if dy < -4 else 'focus', legs=(1, 1, 1, 1) if dy else (0, 0, 0, 0),
          la='high', ra='high', h=12 if dy else 11)
    P.speedlines(f, int(x) - 1, 22 + dy, k, n=3, length=4, side='l')
    if dy == 0:
        P.dust(f, int(x) + 4, GROUND, 0.3)


def rush_b(f, t, n):
    """With two little teammates in tow it charges past a sign that says B, at full
    tilt, no stopping."""
    k = t % n
    f.rect(31, 18, 1, 18, 'n')
    f.rrect(27, 10, 10, 9, 'U')
    f.text('B', 28, 12, 'k')
    f.art(['K..', 'KK.', 'KKK', 'KK.', 'K..'], 33, 12)
    x = -20 + k * 4
    for i, dx in enumerate((-14, -24)):
        mini(f, x + dx, 28 - (k + i) % 2, eyes='normal', legs=walk_legs((k + i) % 2), la='up' if (k + i) % 2 else 'high')
    gamer(f, x=x, y=BY - (k % 2), view='q2r', eyes='big', legs=walk_legs(k % 2), la='up', ra='high')
    P.speedlines(f, x - 1, 22, k, n=3, length=5, side='l')


# --------------------------------------------------------------------------- big moments
def clutch(f, t, n):
    """Last one standing, one against three: sweating buckets, eyes darting, heart
    pounding. 1V2... 1V1... and it wins it, and goes weak at the knees."""
    k = t % n
    score = '1V3' if k < 6 else '1V2' if k < 10 else '1V1' if k < 14 else 'WIN'
    board(f, 13, 3, score, tc='E' if score == 'WIN' else 'W')
    if k < 14:
        shake = (k % 2) * (1 if k >= 10 else 0)
        info = gamer(f, x=BX + shake, eyes='focus', look=(-1, 1)[k % 2])
        for i, (x, y) in enumerate(((8, 18), (29, 19), (6, 24))):
            if (k + i) % 3:
                f.art(P.SWEAT, x, y + (k + i) % 3)
        if k % 2:
            f.art(P.HEART, 28, 26 - (k % 4))
        return
    info = gamer(f, x=BX - 1, w=18, y=BY + 2, h=10, eyes='happy' if k > 14 else 'closed', la='up' if k >= 16 else 'side',
                 ra='up' if k >= 16 else 'side')
    sparkle(f, 6, 14, k)
    sparkle(f, 34, 16, k + 2)


def ace(f, t, n):
    """Five stars light up over its head, one after another, as it can't believe its
    eyes. ACE! It leaps about in a rain of confetti."""
    k = t % n
    lit = min(5, (k + 1) // 2)
    for i in range(5):
        x = 4 + i * 7
        if i < lit:
            f.art(P.STAR5, x, 3)
            if i == lit - 1 and k < 10:
                sparkle(f, x + 2, 2, k)
        else:
            f.art(['..g..', '.g.g.', 'g...g', '.g.g.', 'g...g'], x, 3)
    if k < 10:
        gamer(f, eyes='normal' if lit < 3 else 'big', tilt=0, lookv=-1, y=BY + (1 if lit == 5 else 0))
        return
    f.text_c('ACE', 20, 9, 'R')
    up = k % 2 == 1
    gamer(f, y=BY - (2 if up else 0), la='up', ra='up', eyes='happy', legs=(1, 1, 1, 1) if up else (0, 0, 0, 0))
    P.confetti(f, k, 6, count=14)


MEDAL = ['.RBBR.', '.RBBR.', '..YY..', '.UUUU.', 'UUYUUU', 'UYUUYU', 'UUUUUU', '.UYYU.']


def mvp(f, t, n):
    """In a spotlight, a gold medal comes down and settles on its chest. MVP! It puffs
    itself up, terribly pleased."""
    k = t % n
    f.rect(17, 9, 6, 2, 'k')
    for y in range(11, GROUND):
        half = 3 + y * 9 // GROUND
        for x in range(20 - half, 20 + half):
            if (x + y) % 3 == 0:
                f.put(x, y, 'y')
    f.rect(8, GROUND - 1, 24, 1, 'y')
    proud = k >= 7
    info = gamer(f, eyes='happy' if proud else 'big', la='high' if proud else 'side', ra='high' if proud else 'side',
                 y=BY - (1 if proud and k % 2 else 0), h=12 + (1 if proud and k % 2 else 0))
    my = min(29, 2 + k * 4) if k < 7 else 29 - (1 if proud and k % 2 else 0)
    art(f, MEDAL, 17, my)
    if proud:
        f.text_c('MVP', 20, 4, 'R')
        sparkle(f, 6, 12, k)
        sparkle(f, 34, 12, k + 2)
        f.art(P.NOTE, 30, 6 - (k % 2))


CASE = ['gggggggggggggg', 'gUiiiiiiiiiiUg', 'gi2222222222ig', 'gi22222YY222ig', 'gi2222222222ig', 'gUiiiiiiiiiiUg', 'gggggggggggggg']
STRIP = 'BBbBPBBZbBPBRBBPU'


def case_open(f, t, n):
    """Turns a key in a case and the lid springs open: a strip of colours rolls past the
    marker, slower and slower... blue, blue, purple... gold! It holds up a golden
    trophy, beside itself."""
    k = t % n
    cx, cy = 13, 29
    art(f, CASE, cx, cy)
    if k < 3:
        P.item(f, (cx + 9, cy + 1 + (k % 2)), 'key')
        clawd(f, x=-4, view='q2r', ra='reach', eyes='focus')
        return
    if k < 13:  # the roll
        speeds = [5, 5, 4, 4, 3, 3, 2, 2, 1, 1]
        pos = sum(speeds[:k - 3])
        f.rect(2, 4, 36, 8, 'k')
        for i in range(-1, 8):
            idx = (i + pos // 5) % len(STRIP)
            x = 3 + i * 5 - pos % 5
            if 2 <= x < 36:
                f.rect(x, 5, 4, 6, STRIP[idx])
        f.rect(19, 3, 1, 10, 'W')
        f.art(['WWW', '.W.'], 18, 1)
        clawd(f, x=8, eyes='big' if k < 10 else 'focus', lookv=-1, la='high', ra='high', y=BY + (1 if k % 2 else 0), h=12 - (1 if k % 2 else 0))
        return
    if k == 13:
        f.rect(2, 4, 36, 8, 'U')
        clawd(f, x=8, eyes='big', lookv=-1)
        return
    up = k % 2 == 0
    info = clawd(f, x=8, y=BY - (3 if up else 0), ra='up', eyes='happy', legs=(1, 1, 1, 1) if up else (0, 0, 0, 0))
    P.item(f, (info['rh'][0] - 2, info['rh'][1] - 7), 'trophy')
    for i, (x, y) in enumerate(((6, 8), (34, 6), (30, 18))):
        sparkle(f, x, y, k + i)


def gg(f, t, n):
    """Holds up a sign that says GG, swaying it from side to side. Good game!"""
    k = t % n
    sway = (0, 1, 1, 0, -1, -1)[k % 6]
    info = gamer(f, la='up', ra='up', eyes='happy' if k % 6 < 4 else 'closed')
    x = 13 + sway
    f.rect(x + 6, 11, 1, 8, 'n')
    f.rrect(x, 2, 14, 10, C('q'))
    f.box(x, 2, 14, 10, 'N')
    f.text('GG', x + 3, 5, 'R')
    if k % 6 == 2:
        f.art(P.HEART, 32, 14)


def round_lost(f, t, n):
    """Loses the round: it stares at the board, slumps, and flops flat on its face under
    a little rain cloud. Then it pulls itself up, fist raised: next one."""
    k = t % n
    board(f, 11, 2, 'LOSE', tc='R')
    if k < 4:
        gamer(f, eyes='big', lookv=-1)
        return
    if k < 7:
        d = k - 3
        gamer(f, y=BY + d, h=12 - d, eyes='sad', la='low', ra='low')
        return
    if k < 12:  # face down
        clawd(f, x=10, y=BY + 5, h=8, leg_h=0, la='out', ra='out', eyes='closed')
        P.cloud(f, 13, 12, c='L', w=14)
        P.rain(f, k, 4, 14, 26, 18, 24, c='B', count=4)
        return
    if k < 14:
        gamer(f, y=BY + 2, h=10, eyes='line')
        return
    gamer(f, ra='up', eyes='focus', y=BY - (1 if k == 15 else 0))
    f.art(['.UU', 'UUU'], 28, 14)


def timeout(f, t, n):
    """Timeout: slides the headset off, has a long drink of water, stretches, and puts it
    back on, ready to go again."""
    k = t % n
    playing = k >= 14
    f.rrect(16, 2, 8, 9, C('h'))
    if playing:
        f.art(['E..', 'EE.', 'EEE', 'EE.', 'E..'], 19, 4)
    else:
        f.rect(18, 4, 1, 5, 'W')
        f.rect(21, 4, 1, 5, 'W')
    if k < 2:
        info = clawd(f, ra='up', eyes='closed')
        P.headphones(f, info, c='k', pad='g', lift=3 + k * 3)
        return
    if k < 8:  # a drink
        info = clawd(f, ra='high', eyes='closed' if k % 2 else 'happy')
        art(f, BOTTLE, int(info['rh'][0]) - 1, int(info['rh'][1]) - 6 + (k % 2))
        if k % 2:
            f.put(int(info['rh'][0]) + 1, int(info['rh'][1]) - 8, 'S')
        return
    if k < 11:  # stretch
        clawd(f, la='up', ra='up', eyes='closed', y=BY - (1 if k == 9 else 0), h=12 + (1 if k == 9 else 0))
        return
    if k < 14:
        info = clawd(f, eyes='normal')
        headset(f, info, lift=max(0, 6 - (k - 11) * 3))
        return
    gamer(f, eyes='focus')


def drop_gear(f, t, n):
    """A teammate with nothing in its hands looks over sadly. Clawd tosses it its own
    blaster; the little one catches it and hops for joy."""
    k = t % n
    mx = 29
    has = k >= 8
    if k < 4:
        info = gamer(f, x=2, view='q2r', ra='mid', eyes='normal' if k < 2 else 'big')
        blaster(f, info['rh'])
        mini(f, mx, 28, eyes='normal', la='low', ra='low', look=-1)
        if k >= 2:
            f.art(P.QMARK, mx + 2, 18)
        return
    if k < 8:  # the toss
        gamer(f, x=2, view='q2r', ra='reach' if k == 4 else 'high', eyes='happy')
        p = (k - 4) / 4
        bx, by = lerp(22, mx, p), 26 - math.sin(p * math.pi) * 10
        art(f, BLASTER_S, int(bx), int(by))
        mini(f, mx, 28, eyes='big', la='up', ra='up')
        return
    up = k in (9, 11, 13)
    gamer(f, x=2, view='q2r', eyes='happy', ra='high' if k % 2 else 'side')
    mini(f, mx, 28 - (3 if up else 0), eyes='happy', la='up', ra='high', legs=(1, 1, 1, 1) if up else (0, 0, 0, 0))
    art(f, BLASTER_S, mx + 8, 24 - (3 if up else 0))
    if k >= 10:
        f.art(P.HEART, mx + 2, 17 - (k % 3))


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

add('tac_headset', '戴上耳机准备开黑', 'Headset on', headset_on, n=16, dur=beats(16, 140, {2: 220, 4: 200, 7: 200, 15: 300}))
add('tac_buy', '开局买装备', 'Buying gear', buy, n=18, dur=beats(18, 140, {4: 200, 8: 200, 12: 200, 15: 300, 17: 300}))
add('tac_eco', '经济局只剩几个硬币', 'An eco round', eco, n=16, dur=beats(16, 160, {5: 220, 7: 300, 9: 360, 11: 260, 15: 300}))
add('tac_crosshair', '调准星', 'Tuning the crosshair', crosshair, n=16, dur=beats(16, 160, {2: 260, 5: 260, 8: 260, 11: 260, 15: 400}))
add('tac_aim_train', '打靶练枪', 'Aim training', aim_train, n=18, dur=beats(18, 110, {12: 200, 17: 300}))
add('tac_flick', '甩枪', 'Flick shot', flick, n=16, dur=beats(16, 130, {2: 200, 3: 70, 4: 200, 10: 200, 11: 70, 12: 200}))
add('tac_plant', '下包', 'Planting the bomb', plant, n=16, dur=beats(16, 140, {3: 200, 9: 200, 10: 260, 11: 260}))
add('tac_defuse', '最后一秒拆包', 'A last-second defuse', defuse, n=20, dur=beats(20, 160, {11: 300, 12: 400, 13: 300, 15: 300, 19: 400}))
add('tac_smoke', '扔烟雾弹被呛到', 'Smoke out', smoke_throw, n=16, dur=beats(16, 140, {1: 200, 4: 160, 10: 220, 15: 300}))
add('tac_flash', '被闪光弹闪到', 'Flashed', flashbang, n=16, dur=beats(16, 130, {4: 260, 5: 300, 6: 260, 7: 300, 15: 400}))
add('tac_peek', '拐角探头', 'Peeking round the corner', peek, n=16, dur=beats(16, 130, {4: 200, 5: 160, 8: 300, 15: 300}))
add('tac_crouch', '蹲着悄悄走', 'Crouch-walking', crouch_walk, n=24, dur=140)
add('tac_scope', '开镜屏住呼吸', 'Down the scope', scope, n=18, dur=beats(18, 140, {2: 200, 10: 300, 11: 400, 12: 160, 13: 260, 17: 300}))
add('tac_knife', '转小刀', 'Twirling the knife', knife, n=14, dur=beats(14, 110, {7: 160, 9: 160, 11: 260, 13: 300}))
add('tac_spray', '墙上喷涂鸦', 'Spraying a tag', spray, n=16, dur=beats(16, 150, {3: 200, 12: 300, 15: 400}))
add('tac_callout', '对着小地图报点', 'Making callouts', callout, n=16, dur=170)
add('tac_bhop', '连跳', 'Bunny-hopping', bhop, n=16, dur=100)
add('tac_rush_b', '冲 B 不要停', 'Rush B', rush_b, n=16, dur=110)
add('tac_clutch', '残局一打三', 'A one-versus-three clutch', clutch, n=18, dur=beats(18, 150, {5: 260, 9: 260, 13: 300, 14: 300, 17: 400}))
add('tac_ace', '五杀 ACE', 'An ace', ace, n=16, dur=beats(16, 150, {1: 200, 3: 200, 5: 200, 7: 200, 9: 300, 10: 260}))
add('tac_mvp', '拿到 MVP', 'MVP', mvp, n=16, dur=beats(16, 150, {6: 260, 7: 260, 15: 300}))
add('tac_case', '开箱出金', 'Opening a case', case_open, n=18, dur=beats(18, 120, {2: 200, 9: 160, 10: 200, 11: 260, 12: 400, 13: 200, 17: 300}))
add('tac_gg', '举牌 GG', 'GG', gg, n=12, dur=160)
add('tac_round_lost', '输了一局趴地上', 'Lost the round', round_lost, n=16, dur=beats(16, 170, {3: 260, 6: 260, 11: 300, 13: 260, 15: 400}))
add('tac_timeout', '暂停喝口水', 'Timeout', timeout, n=16, dur=beats(16, 170, {1: 200, 7: 260, 9: 260, 13: 200, 15: 300}))
add('tac_drop', '给队友扔装备', 'Dropping a teammate gear', drop_gear, n=16, dur=beats(16, 140, {3: 260, 8: 200, 15: 300}))
add('tac_chicken', '小鸡落在头上', 'The chicken', chicken, n=16, dur=beats(16, 150, {5: 260, 9: 160, 10: 260, 15: 400}))
