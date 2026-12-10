"""Tactical shooter moments: a last-second defuse, a flashbang, opening a case and the
chicken.

Only the ideas are borrowed from team shooters: everything is drawn here in Clawd's own
flat pixel style, and no gun appears in any of them.

Shared look: a black headset with grey ear pads and a little red light; numbers on the
bomb's screen use the engine's 3x5 font.
"""
import math

from engine import Canvas, GROUND, BY, add, clawd, beats
import props as P

# Extra shades for props, by art character (the palette letters keep their meaning).
X = {
    '2': '#6c6962',  # concrete, deep
    'h': '#2b282b',  # near black
    'i': '#e3e1da',  # metal, light
    'q': '#f9f1dd',  # paper
}


def art(f, a, x, y, flip=False):
    f.art(a, int(x), int(y), flip=flip, cmap=X)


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


# --------------------------------------------------------------------------- grenades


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


# --------------------------------------------------------------------------- the case and the chicken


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

add('tac_defuse', '最后一秒拆包', 'A last-second defuse', defuse, n=20, dur=beats(20, 160, {11: 300, 12: 400, 13: 300, 15: 300, 19: 400}))
add('tac_flash', '被闪光弹闪到', 'Flashed', flashbang, n=16, dur=beats(16, 130, {4: 260, 5: 300, 6: 260, 7: 300, 15: 400}))
add('tac_case', '开箱出金', 'Opening a case', case_open, n=18, dur=beats(18, 120, {2: 200, 9: 160, 10: 200, 11: 260, 12: 400, 13: 200, 17: 300}))
add('tac_chicken', '小鸡落在头上', 'The chicken', chicken, n=16, dur=beats(16, 150, {5: 260, 9: 160, 10: 260, 15: 400}))
