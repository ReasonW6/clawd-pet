"""Small moments of its own: moods, little pleasures, the odd mishap."""
from engine import Canvas, GROUND, BX, BY, add, clawd, beats
import props as P


def welcome_back(f, t, n):
    """You're back! It runs in from the side, skids to a stop, waves with both arms, hops."""
    k = t % n
    if k < 5:
        x = -14 + k * 6
        step = k % 2
        clawd(f, x=x, view='q2r', eyes='happy', la='side', ra='side', legs=(1, 0, 1, 0) if step else (0, 1, 0, 1), y=BY - step)
        P.speedlines(f, max(0, x - 6), BY + 3, k, n=3, length=5)
        return
    if k == 5:
        clawd(f, x=BX, view='qr', eyes='big', la='side', ra='side')
        P.dust(f, BX - 3, GROUND, 0.4, flip=True)
        return
    hop = k % 2 == 0
    clawd(f, y=BY - (2 if hop else 0), la='up' if hop else 'wave', ra='wave' if hop else 'up', eyes='happy',
          legs=(1, 1, 1, 1) if hop else (0, 0, 0, 0))
    if k in (6, 7, 8):
        f.art(P.HEART, 30, 8 - (k - 6))
        f.art(P.HEART, 6, 10 - (k - 6))


def cloud_watch(f, t, n):
    """Sits back in the grass watching a cloud drift over; it turns into a heart."""
    k = t % n
    for x in range(0, 40, 3):
        f.put(x, GROUND - 1, 'E')
        f.put(x + 1, GROUND - 2, 'e' if x % 2 else 'E')
    cx = 2 + k * 2
    clawd(f, x=BX - 4, y=BY + 2, h=11, leg_h=2, view='qr', tilt=1, la='low', ra='low',
          eyes='closed' if k % 12 == 11 else 'normal', lookv=-1, look=1 if cx > 16 else 0)
    if k < 10:
        P.cloud(f, cx, 4, w=12)
    else:
        f.art(P.HEART_BIG, cx + 2, 3, cmap={'Z': 'w'})
        f.art(['W'], cx + 3, 4)
    if k >= 12:
        f.art(P.HEART, 30, 22)


def hum_stroll(f, t, n):
    """Strolls along humming to itself, a little bounce in each step."""
    k = t % n
    step = k % 2
    clawd(f, view='q2r', eyes='closed' if k % 8 < 4 else 'happy', la='side' if step else 'low', ra='low' if step else 'side',
          legs=(1, 0, 1, 0) if step else (0, 1, 0, 1), y=BY - step)
    P.notes(f, {'head': (28, BY - 1)}, t, n, c='P', count=2, spread=6)
    for i in range(3):
        x = 38 - ((k * 3 + i * 14) % 42)
        f.put(x, GROUND, 'G')


def sneeze(f, t, n):
    """Ah... aah... AAH... CHOO! Blown back a step; sniffs; okay."""
    k = t % n
    if k < 6:
        lean = min(k, 4) // 2
        clawd(f, x=BX + lean, eyes='squint' if k >= 3 else 'worried', tilt=1, view='qr', y=BY - (k // 2), h=12 + (k // 2))
        if k >= 2:
            f.text('A' * min(3, k - 1), 26, 6, 'G')
        return
    if k == 6:
        clawd(f, x=BX - 4, eyes='squint', la='face', ra='side', view='qr')
        f.text('CHOO', 16, 4, 'K')
        for (x, y) in ((32, 18), (34, 22), (31, 25), (35, 15)):
            f.put(x, y, 'S')
        return
    clawd(f, x=BX - 4 + min(k - 7, 2) * 2, eyes='blink' if k < 10 else 'normal', view='qr' if k < 10 else 'front')
    if k in (8, 9):
        f.text('SNF', 26, 8, 'L')


def bubble_gum(f, t, n):
    """Blows a bubble of gum, bigger, bigger... pop, all over its face. Peels it off."""
    k = t % n
    if k < 7:
        r = min(k, 6)
        info = clawd(f, view='q2r', eyes='focus' if r < 5 else 'big')
        ex, ey = max(info['eyes'])
        if r:
            f.disc(int(ex) + 3 + r // 2, int(ey) + 3, max(1, r), 'r')
            f.put(int(ex) + 3 + r // 2 - max(0, r - 2), int(ey) + 1, 'W')
        return
    if k < 10:
        info = clawd(f, view='front', eyes='none' if k == 7 else 'x', la='up' if k > 7 else 'side', ra='up' if k > 7 else 'side')
        f.rect(BX + 1, BY + 1, 14, 5, 'r')
        if k == 7:
            f.text('POP', 25, 5, 'r')
        return
    clawd(f, view='front', eyes='closed' if k < 12 else 'happy', ra='high')
    if k < 12:
        f.rect(BX + 16, BY + 2, 4, 3, 'r')


def puddle_jump(f, t, n):
    """Boots on after the rain: a run-up, a big jump, SPLASH. Again!"""
    k = t % n
    f.rrect(8, GROUND - 1, 24, 2, 'S')
    f.rect(10, GROUND - 1, 4, 1, 'C')
    boots = lambda x, y: (f.rect(x + 1, y + 12, 4, 3, 'E'), f.rect(x + 11, y + 12, 4, 3, 'E'))
    if k < 3:
        clawd(f, x=BX, y=BY + (1 if k == 2 else 0), h=12 - (1 if k == 2 else 0), eyes='focus', la='low', ra='low')
        boots(BX, BY)
        return
    if k < 6:
        y = BY - (4, 7, 4)[k - 3]
        clawd(f, x=BX, y=y, eyes='happy', la='up', ra='up', legs=(1, 1, 1, 1))
        boots(BX, y - 1)
        return
    clawd(f, x=BX, eyes='happy' if k > 7 else 'squint', la='up' if k < 9 else 'side', ra='up' if k < 9 else 'side')
    boots(BX, BY)
    if k < 9:
        p = (k - 6)
        for (dx, dy) in ((-4, -2), (-7, -5), (4, -3), (7, -6), (-2, -8), (3, -9)):
            f.art(P.DROP, 18 + dx * (p + 1) // 2, GROUND - 4 + dy + p * 2, cmap={'B': 'S'})


def leaf_catch(f, t, n):
    """A leaf comes zigzagging down: it shuffles under it, misses, shuffles, catches it."""
    k = t % n
    lx = (24, 18, 26, 20, 28, 22, 26, 24, 22, 22, 22, 22)[k]
    ly = min(4 + k * 2, 17)
    under = (BX, BX - 2, BX + 4, BX, BX + 6, BX + 2, BX + 4, BX + 4, BX + 2, BX + 2, BX + 2, BX + 2)[k]
    caught = k >= 7
    info = clawd(f, x=under, eyes='happy' if caught else 'focus', lookv=-1, look=1 if lx > under + 10 else (-1 if lx < under + 4 else 0),
                 la='up' if caught else 'mid', ra='up' if caught else 'mid', legs=(1, 0, 0, 0) if k % 2 else (0, 0, 0, 1))
    if caught:
        f.art(['.FF', 'FFY', 'FY.'], under + 6, BY - 7)
        if k >= 9:
            P.sparkles(f, k, 4, [(under - 4, 14), (under + 18, 12)])
    else:
        f.art(['.FF', 'FFY', 'FY.'] if k % 2 else ['FF.', 'YFF', '.YF'], lx, ly)


MIRROR = ['.ggg.', 'gSWSg', 'gSSSg', 'gSSSg', '.ggg.', '..N..', '..N..']


def mirror_check(f, t, n):
    """Looks itself over in a hand mirror: this side, that side, a wink. Looking good."""
    k = t % n
    view = ('front', 'qr', 'qr', 'front', 'ql', 'ql', 'front', 'front', 'front', 'front')[k]
    info = clawd(f, x=6, view=view, ra='mid', eyes=('focus', 'focus', 'normal', 'focus', 'focus', 'normal', 'normal', 'happy', 'happy', 'happy')[k],
                 eyes_r='closed' if k == 6 else None, la='side')
    hx, hy = info['rh']
    f.art(MIRROR, int(hx) - 1, int(hy) - 6)
    if k >= 7:
        P.sparkles(f, k, 3, [(30, 12), (4, 14)])


def snail_friend(f, t, n):
    """Crouches to watch a snail making its way past, and waves it goodbye."""
    k = t % n
    sx = 34 - k
    f.art(['.NNN..', 'NnNnN.', 'NNnNN.', 'OOOOOOO'], sx, GROUND - 4, cmap={'O': 'T'})
    f.put(sx + 6, GROUND - 6, 'k')
    f.put(sx + 6, GROUND - 5, 'T')
    if k < 12:
        clawd(f, x=4, y=BY + 2, h=11, leg_h=2, view='qr', la='low', ra='low', eyes='focus', lookv=1, look=1)
    else:
        clawd(f, x=4, view='qr', ra='wave' if k % 2 else 'up', eyes='happy')


def paper_boat(f, t, n):
    """Folds a paper boat, sets it on the puddle and watches it sail off."""
    k = t % n
    f.rrect(16, GROUND - 1, 24, 2, 'S')
    if k < 4:
        info = clawd(f, x=2, la='mid', ra='mid', eyes='focus', lookv=1)
        f.rect(7, BY + 6, 7, 4 - k // 2, 'W')
        return
    bx = 18 + max(0, k - 6) * 2
    bob = k % 2
    f.art(['...G...', '..GWG..', 'GWWWWWG', '.GGGGG.'], bx, GROUND - 4 - bob)
    clawd(f, x=2, view='qr', ra='reach' if k < 6 else ('wave' if k >= 10 and k % 2 else 'side'), eyes='happy' if k >= 8 else 'normal', look=1)


add('emo_welcome_back', '你回来啦', 'You\'re back', welcome_back, n=12, dur=beats(12, 120, {5: 300, 11: 300}))
add('emo_cloud_watch', '躺着看云', 'Watching the clouds', cloud_watch, n=16, dur=300)
add('emo_hum_stroll', '哼着歌散步', 'Humming along', hum_stroll, n=16, dur=170)
add('emo_achoo', '阿嚏！', 'Achoo', sneeze, n=12, dur=beats(12, 200, {4: 300, 5: 400, 6: 500}))
add('emo_bubble_gum', '吹泡泡糖', 'Bubble gum', bubble_gum, n=13, dur=beats(13, 200, {6: 400, 7: 300, 12: 300}))
add('emo_puddle_jump', '踩水坑', 'Jumping in puddles', puddle_jump, n=11, dur=beats(11, 150, {2: 300, 6: 260}))
add('emo_leaf_catch', '接住一片落叶', 'Catching a leaf', leaf_catch, n=12, dur=beats(12, 200, {7: 300, 11: 400}))
add('emo_mirror_check', '照照镜子', 'A look in the mirror', mirror_check, n=10, dur=beats(10, 260, {6: 400, 9: 400}))
add('emo_snail_friend', '看蜗牛慢慢爬', 'Watching a snail', snail_friend, n=16, dur=260)
add('emo_paper_boat', '放纸船', 'A paper boat', paper_boat, n=14, dur=beats(14, 200, {3: 300, 5: 300}))
