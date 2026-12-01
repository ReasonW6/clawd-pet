"""Edge peek: the pet hides behind a side of the screen and leans out round its edge.

Drawn for the right edge (`_r`: the crab is past the right side of the screen and peeks
in to the left); the `_l` versions are their mirror images. The screen edge cuts the
sprite at a column pet.js knows (PEEK_CUT): 22 tucked in, 26 hovered. Behind it the crab
leans its body out at a slant, face turned to the screen, so that its head and both eyes
show and the rest stays behind the edge; a claw grips the edge above its head and
another below. Hovered, it leans out a little further and waves the top claw.

The body is a 16x12 block tilted a clean 1:3 (one column every three rows), so its
outline steps evenly; the eyes stay upright, as pixel eyes do. Its column at the edge is
in shade, where it turns away behind the screen.
"""
import math

from engine import Canvas, add

Z = ['KKK', '..K', '.K.', 'KKK']
TUCKED, HOVER = 22, 26  # where the screen's edge cuts the sprite (PEEK_CUT in pet.js)


def mirrored(fn):
    """The left edge's version. Letters drawn by `fn` through `marks` still read right."""
    def left(f, t, n):
        L = Canvas(f.w, f.h)
        marks = []
        fn(L, t, n, marks)
        f.blit(L.flipx())
        for glyph, x, y, c in marks:
            f.art(glyph, f.w - x - len(glyph[0]), y, cmap={'K': c})
    return left


def right(fn):
    def draw(f, t, n):
        marks = []
        fn(f, t, n, marks)
        for glyph, x, y, c in marks:
            f.art(glyph, x, y, cmap={'K': c})
    return draw


def tilted(x, y, slope):
    """The 16x12 body leaning left, turned 1:`slope` about its top-left corner (x, y),
    its back three columns in shade; what sticks out a pixel from the steps trimmed.
    Also gives where a point of the upright body (u across, v down) went."""
    a = math.atan(1 / slope)
    ca, sa = math.cos(a), math.sin(a)
    L = Canvas()
    for py in range(L.h):
        for px in range(L.w):
            dx, dy = px + .5 - x, py + .5 - y
            u, v = dx * ca - dy * sa, dx * sa + dy * ca
            if 0 <= u < 16 and 0 <= v < 12:
                L.put(px, py, 'O' if u < 13 else 'o')
    for _ in range(3):
        stray = []
        for py in range(L.h):
            for px in range(L.w):
                if L.px[py][px] is None:
                    continue
                l, r, u, d = (L.get(px + ax, py + ay) is not None for ax, ay in ((-1, 0), (1, 0), (0, -1), (0, 1)))
                if l + r + u + d < 2 or not (u or d) or not (l or r):
                    stray.append((px, py))
        if not stray:
            break
        for px, py in stray:
            L.px[py][px] = None
    return L, lambda u, v: (x + u * ca + v * sa, y - u * sa + v * ca)


def eye(f, x, y, kind):
    """One eye, (x, y) the top-left of where an open one goes."""
    if kind == 'open':
        f.rect(x, y, 2, 2, 'K')
    elif kind == 'blink':
        f.rect(x, y + 1, 2, 1, 'K')
    elif kind == 'closed':
        f.rect(x, y + 1, 3, 1, 'K')
    elif kind == 'happy':
        f.art(['.K.', 'K.K'], x, y)


def claw(f, edge, y):
    """A claw gripping the edge, its tip in shade where it hooks round."""
    f.rect(edge - 3, y, 3, 3, 'O')
    f.rect(edge - 1, y, 1, 3, 'o')


def waving(f, edge, y, k):
    """The top claw let go of the edge and waved, as Clawd waves: the arm comes up out
    from behind the edge, its top now straight up, now tipped out."""
    if k % 2:
        f.rect(edge - 3, y - 3, 3, 6, 'O')
    else:
        f.rect(edge - 3, y, 3, 3, 'O')
        f.rect(edge - 4, y - 4, 3, 4, 'O')
    f.rect(edge - 1, y, 1, 3, 'o')


def lean(f, edge, out=13, y=21, slope=3, eyes='open', look=0, tap=0, wave=None):
    """The crab behind `edge`, the front corner of its head `out` columns past it at row
    `y`. `tap` lifts the top claw off the edge; `wave` (a frame count) waves it instead.
    Gives the top row the body crosses the edge at."""
    body, at = tilted(edge - out, y, slope)
    for yy in range(body.h):
        if body.get(edge - 1, yy) is not None:
            body.put(edge - 1, yy, 'o')
    f.blit(body)
    for u in (2, 9):
        ex, ey = at(u + 1, 3)
        eye(f, round(ex - 1) + look, round(ey - 1), eyes)
    rows = [yy for yy in range(body.h) if body.get(edge - 1, yy) is not None]
    hi, lo = min(rows), max(rows)
    if wave is None:
        claw(f, edge, hi - 4 - tap)
    else:
        waving(f, edge, hi - 4, wave)
    claw(f, edge, lo + 2)
    return hi


def peek(f, t, n, marks):
    """Tucked in: looks in along the screen, now and then leaning out a touch further,
    glancing at you, tapping the edge."""
    k = t % n
    lean(f, TUCKED, out=14 if 2 <= k <= 4 else 13, y=21 + (1 if k in (13, 14) else 0),
         look=1 if 8 <= k <= 11 else 0, eyes='blink' if k in (6, 15) else 'open', tap=1 if k == 12 else 0)


def peek_hi(f, t, n, marks):
    """Hovered: leans out a little further, happy, and waves the top claw."""
    k = t % n
    lean(f, HOVER, out=15, y=21 - (1 if k % 4 < 2 else 0), eyes='happy', wave=k)


def peek_sleep(f, t, n, marks):
    """Asleep at the edge: the head droops further over, eyes shut, a Z or two drifting
    up and in."""
    k = t % n
    hi = lean(f, TUCKED, out=14, y=22 + (1 if 4 <= k <= 9 else 0), slope=2.5, eyes='closed')
    for i in range(2):
        p = ((k / n) + i / 2) % 1
        if p < 0.85:
            marks.append((Z, TUCKED - 13 - int(p * 6), hi - 4 - int(p * 9), 'B'))


add('peek_r', '躲在右边偷看', 'Peeking from the right', right(peek), n=16, dur=[200] * 16)
add('peek_l', '躲在左边偷看', 'Peeking from the left', mirrored(peek), n=16, dur=[200] * 16)
add('peek_hi_r', '从右边探出来打招呼', 'Waving from the right', right(peek_hi), n=8, dur=[150] * 8)
add('peek_hi_l', '从左边探出来打招呼', 'Waving from the left', mirrored(peek_hi), n=8, dur=[150] * 8)
add('peek_sleep_r', '在右边睡着了', 'Asleep at the right', right(peek_sleep), n=12, dur=[260] * 12)
add('peek_sleep_l', '在左边睡着了', 'Asleep at the left', mirrored(peek_sleep), n=12, dur=[260] * 12)
