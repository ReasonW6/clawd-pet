"""More music to make: instruments it hadn't played yet, and the bits around playing."""
from engine import Canvas, GROUND, BX, BY, add, clawd, beats
import props as P


def record_player(f, t, n):
    """Puts a record on and sways to it, eyes shut, the disc going round."""
    k = t % n
    f.rect(25, GROUND - 6, 14, 6, 'N')
    f.rect(25, GROUND - 6, 14, 1, 'n')
    f.rect(26, GROUND - 8, 11, 2, 'k')
    f.rect(30, GROUND - 8, 2, 1, 'R' if k % 2 else 'Z')
    f.line(37, GROUND - 10, 34, GROUND - 8, 'G')
    sway = (0, 1, 0, -1)[k // 2 % 4]
    info = clawd(f, x=6 + sway, eyes='closed', view='qr' if sway >= 0 else 'front', y=BY + (k % 2), h=12 - (k % 2))
    P.notes(f, {'head': (30, GROUND - 8)}, t, n, c='V', count=2, spread=4)


def tambourine(f, t, n):
    """Shakes a tambourine high over its head, hopping from foot to foot."""
    k = t % n
    up = k % 2 == 0
    info = clawd(f, y=BY - (1 if up else 0), ra='up' if up else 'high', eyes='happy', legs=(1, 0, 0, 0) if k % 4 < 2 else (0, 0, 0, 1))
    hx, hy = info['rh']
    x, y = int(hx) - 3, int(hy) - 6
    f.ring(x + 3, y + 3, 3, 'Y')
    for (dx, dy) in ((0, 3), (6, 3), (3, 0)):
        f.put(x + dx, y + dy, 'G' if (k + dx) % 2 else 'W')
    if up:
        for (dx, dy) in ((-3, -1), (8, 0), (2, -4)):
            f.put(x + dx, y + dy, 'U')


def xylophone(f, t, n):
    """Taps out a tune on the xylophone, a mallet in each hand."""
    k = t % n
    cols = 'RFUEBP'
    for i, c in enumerate(cols):
        f.rect(8 + i * 4, GROUND - 6 + i // 2, 3, 6 - i // 2, c)
    f.rect(7, GROUND - 1, 24, 1, 'n')
    hit = (k * 5) % 6
    info = clawd(f, y=BY - 2, la='low' if k % 2 else 'side', ra='side' if k % 2 else 'low', eyes='happy' if k % 4 < 2 else 'normal', lookv=1)
    f.line(int(info['lh'][0]), int(info['lh'][1]), 9 + hit * 4 if k % 2 else 10, GROUND - 7, 'n')
    f.line(int(info['rh'][0]), int(info['rh'][1]), 29 if k % 2 else 9 + hit * 4, GROUND - 7, 'n')
    P.notes(f, info, t, n, c='K', count=2)


def maracas(f, t, n):
    """Shakes a maraca in each hand, stepping side to side."""
    k = t % n
    step = (0, 1, 0, -1)[k // 2 % 4]
    up = k % 2
    info = clawd(f, x=BX + step, la='high' if up else 'side', ra='side' if up else 'high', eyes='happy')
    for hx, hy, hi in ((info['lh'][0] - 2, info['lh'][1] - 4, up), (info['rh'][0] - 1, info['rh'][1] - 4, not up)):
        f.art(['.RR.', 'RRRR', 'RUUR', '.RR.', '.n..', '.n..'], int(hx), int(hy) - (1 if hi else 0))
        if hi:
            f.put(int(hx) - 1, int(hy) - 2, 'U')
            f.put(int(hx) + 4, int(hy) - 3, 'U')


def trumpet(f, t, n):
    """Plays the trumpet, the bell towards the sky, notes blaring out."""
    k = t % n
    blow = k % 4 < 2
    info = clawd(f, view='sr', tilt=1, ra='reach', eyes='closed' if blow else 'normal', y=BY - (1 if blow else 0))
    ex, ey = max(info['eyes'])
    x, y = int(ex) + 1, int(ey) + 2
    f.rect(x, y, 6, 1, 'Y')
    f.art(['..Y', '.YY', 'YYY', '.YY', '..Y'], x + 6, y - 2)
    f.rect(x + 2, y - 1, 1, 1, 'Y')
    f.rect(x + 4, y - 1, 1, 1, 'Y')
    if blow:
        for i, (dx, dy) in enumerate(((11, -6), (13, -1), (10, -10))):
            if (k + i) % 2 == 0:
                f.art(P.NOTE, x + dx - 3, y + dy)


GUITAR_A = ['..........nnn', '.........nn..', '........N....', '.......N.....', '......N......', '..NNNN.......',
            '.NNNNNN......', 'NNNkkNNN.....', 'NNNkkNNN.....', '.NNNNNN......', '..NNNN.......']


def tune_guitar(f, t, n):
    """Tunes the guitar: a pluck, an ear to it, a twist of a peg; again; then a happy strum."""
    k = t % n
    info = clawd(f, view='q2r', eyes='focus' if k < 10 else 'happy', ra='low' if k % 5 == 0 else 'side',
                 la='high' if 2 <= k % 5 <= 3 else 'side', tilt=1 if k % 5 in (1, 2) else 0)
    f.art(GUITAR_A, BX + 5, BY + 3)
    if k % 5 == 1 and k < 10:
        f.art(['K.K'] if k < 5 else P.QMARK, 32, BY - 6)
    if k % 5 in (2, 3) and k < 10:
        f.put(BX + 16 + (k % 2), BY + 2, 'U')
    if k >= 10:
        P.notes(f, info, t, n, c='Y', count=2)


def triangle(f, t, n):
    """Holds the triangle ready and waits, and waits, for its moment... ding! Proud."""
    k = t % n
    ding = k == 9
    info = clawd(f, la='high', ra='high' if not ding else 'side', eyes='focus' if k < 9 else 'happy', look=(0, 0, -1, -1, 0, 1, 1, 0, 0)[k] if k < 9 else 0)
    hx, hy = info['lh']
    x, y = int(hx) - 2, int(hy) + 2
    f.art(['...Y...', '..Y.Y..', '.Y...Y.', 'Y.....Y', 'YYYYYYY'], x, y)
    f.line(x + 3, y - 1, int(hx), int(hy), 'k')
    bx, by = int(info['rh'][0]), int(info['rh'][1])
    f.line(bx, by, x + 6 if ding else bx - 3, y + 3 if ding else by - 3, 'G')
    if ding:
        for (dx, dy) in ((-3, 0), (6, -1), (2, -4), (7, 4)):
            f.put(x + dx, y + dy, 'U')
        f.text('DING', 22, 6, 'Y')
    if k > 9:
        P.sparkles(f, k, 4, [(29, 14), (9, 10)])


def accordion(f, t, n):
    """Squeezes and stretches an accordion, swaying with the tune."""
    k = t % n
    open_ = (2, 4, 6, 4)[k // 2 % 4]
    info = clawd(f, eyes='closed' if k % 4 < 2 else 'happy', la='side', ra='side', y=BY + (k % 2), h=12 - (k % 2))
    x0 = 20 - open_ // 2 - 3
    f.rect(x0 - 2, BY + 4, 3, 7, 'R')
    f.rect(x0 + 1 + open_ + 3, BY + 4, 3, 7, 'R')
    for i in range(open_ + 3):
        f.rect(x0 + 1 + i, BY + 5, 1, 5, 'W' if i % 2 else 'k')
    P.notes(f, info, t, n, c='R', count=2)


add('mus_record_player', '放黑胶唱片', 'Putting a record on', record_player, n=16, dur=160)
add('mus_tambourine', '摇铃鼓', 'Tambourine', tambourine, n=8, dur=120)
add('mus_xylophone', '敲木琴', 'Xylophone', xylophone, n=8, dur=150)
add('mus_maracas', '摇沙锤', 'Maracas', maracas, n=8, dur=120)
add('mus_trumpet', '吹小号', 'Trumpet', trumpet, n=8, dur=150)
add('mus_tune_guitar', '给吉他调音', 'Tuning the guitar', tune_guitar, n=16, dur=beats(16, 170, {1: 300, 6: 300}))
add('mus_triangle', '等着敲一下三角铁', 'Waiting for the triangle', triangle, n=12, dur=beats(12, 220, {8: 300, 9: 400, 11: 300}))
add('mus_accordion', '拉手风琴', 'Accordion', accordion, n=8, dur=150)
