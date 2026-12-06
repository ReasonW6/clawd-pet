"""More chores about the house."""
from engine import Canvas, GROUND, BX, BY, add, clawd, beats
import props as P


SHIRT = ['BB..BB', 'BBBBBB', '.BBBB.', '.BBBB.']


def fold_laundry(f, t, n):
    """Folds a shirt from the pile: sleeves in, in half, onto the neat stack."""
    k = t % n
    f.art(['.rr.EE.', 'rrBBEEE', 'BBBBUUE'], 2, GROUND - 3)
    stack = 1 + (k // 6) % 3
    for i in range(stack):
        f.rect(29, GROUND - 2 - i * 2, 7, 2, 'BEU'[i % 3])
        f.rect(29, GROUND - 2 - i * 2, 7, 1, 'W')
    info = clawd(f, x=12, la='mid', ra='mid', eyes='focus', lookv=1)
    s = k % 6
    if s < 2:
        f.art(SHIRT, 17, BY + 6)
    elif s < 4:
        f.art(['BBBBBB', '.BBBB.', '.BBBB.'], 17, BY + 7)
    elif s < 5:
        f.rect(17, BY + 8, 6, 2, 'B')
    else:
        clawd(f, x=12, view='qr', ra='reach', eyes='happy')


def make_bed(f, t, n):
    """Makes its bed: shakes the blanket out over it, smooths it flat, plumps the pillow."""
    k = t % n
    f.rect(17, GROUND - 6, 19, 4, 'W')
    f.rect(17, GROUND - 6, 19, 1, 'G')
    f.rect(17, GROUND - 3, 19, 1, 'G')
    f.rect(16, GROUND - 6, 1, 4, 'G')
    f.rect(16, GROUND - 2, 23, 2, 'N')
    f.rect(36, GROUND - 13, 3, 13, 'N')
    plump = k >= 10 and k % 2 == 0
    f.rrect(28 - plump, GROUND - 10 - plump, 8 + plump, 4 + plump, 'G')
    f.rrect(29 - plump, GROUND - 9 - plump, 6 + plump, 2 + plump, 'W')
    if k < 6:
        wave = (0, -2, 0, 2)[k % 4]
        info = clawd(f, x=3, view='q2r', la='reach', ra='reach', eyes='focus', lookv=1)
        hx, hy = int(info['rh'][0]), int(info['rh'][1])
        for i in range(21):
            dy = (wave * (1 if (i // 5) % 2 else -1)) // 2 if i > 2 else 0
            f.rect(hx + i, hy - 1 + dy, 1, 3, 'B')
        f.rect(hx + 5, hy + (wave // 2), 1, 1, 'W')
        f.rect(hx + 14, hy - (wave // 2), 1, 1, 'W')
        return
    f.rect(17, GROUND - 7, 19, 2, 'B')
    f.rect(17, GROUND - 7, 19, 1, 'b' if k < 10 else 'B')
    if k < 10:
        if k % 2:
            f.rect(20 + (k - 6) * 4, GROUND - 8, 2, 1, 'B')
        clawd(f, x=3 + (k - 6), view='q2r', ra='reach', la='low', eyes='focus', lookv=1)
        return
    clawd(f, x=6, view='q2r' if k < 13 else 'front', ra='high' if k < 13 else 'side', eyes='happy')
    if k == 13:
        P.sparkles(f, k, 3, [(26, 18), (33, 15)])


def mop(f, t, n):
    """Mops the floor back and forth, the wet patch shining behind."""
    k = t % n
    sweep = (0, 1, 2, 1, 0, -1, -2, -1)[k % 8]
    f.rect(4, GROUND, 32, 1, 'S')
    for x in (7, 15, 27):
        if (x + k) % 4 == 0:
            f.put(x, GROUND - 1, 'W')
    info = clawd(f, x=BX + sweep // 2, view='qr' if sweep >= 0 else 'ql', ra='low', la='low', eyes='normal')
    mx = 20 + sweep * 3
    f.line(mx, GROUND - 1, int(info['rh'][0]), int(info['rh'][1]), 'n')
    f.rect(mx - 3, GROUND - 2, 7, 2, 'w')
    f.rect(mx - 3, GROUND - 1, 7, 1, 'G')


def sock_match(f, t, n):
    """Pairs up socks from the pile, two by two... and one is left over. Where is the other?"""
    k = t % n
    pairs = min(3, k // 3)
    for i in range(3 - pairs):
        f.art(['RR.', 'RR.', 'RRR'] if i % 2 else ['BB.', 'BB.', 'BBB'], 4 + i * 4, GROUND - 3)
    for i in range(pairs):
        c = 'RBE'[i]
        f.art(['CC.CC.', 'CC.CC.', 'CCCCCC'], 27, GROUND - 3 - i * 3, cmap={'C': c})
    f.art(['UU.', 'UU.', 'UUU'], 4, GROUND - 7)
    if k < 10:
        clawd(f, x=12, la='mid', ra='mid', eyes='focus', lookv=1, view=('ql', 'front', 'qr')[k % 3])
    else:
        info = clawd(f, x=12, la='high', eyes='normal', look=(-1, 1)[k % 2])
        f.art(['UU.', 'UU.', 'UUU'], int(info['lh'][0]) - 2, int(info['lh'][1]) - 3)
        f.art(P.QMARK, 26, BY - 9)


def change_bulb(f, t, n):
    """Up on a stool, screws a new bulb into the lamp; on it comes."""
    k = t % n
    f.rect(13, GROUND - 4, 14, 2, 'N')
    f.rect(14, GROUND - 2, 2, 2, 'n')
    f.rect(24, GROUND - 2, 2, 2, 'n')
    f.rect(19, 0, 2, 5, 'k')
    lit = k >= 10
    f.art(['.UUU.' if lit else '.www.', 'UUUUU' if lit else 'wwwww', '.UUU.' if lit else '.www.'], 18, 6)
    f.rect(18, 5, 4, 1, 'g')
    clawd(f, y=BY - 4, leg_h=3, la='up', ra='up' if k % 2 else 'wave', eyes='focus' if not lit else 'happy', lookv=-1)
    if lit:
        for (x, y) in ((14, 6), (25, 6), (15, 10), (24, 10)):
            if (k + x) % 2:
                f.put(x, y, 'U')


def fix_leak(f, t, n):
    """A dripping pipe: a few turns of the wrench, and the drip stops. A wipe of the brow."""
    k = t % n
    f.rect(26, 4, 3, 24, 'g')
    f.rect(25, 18, 5, 3, 'G')
    fixed = k >= 10
    if not fixed:
        y = 21 + (k % 4) * 3
        f.art(P.DROP, 26, min(y, GROUND - 4))
        f.rect(25, GROUND - 1, 6, 1, 'S')
    info = clawd(f, x=6, view='q2r', ra='high' if k % 2 else 'reach', eyes='focus' if not fixed else 'happy')
    if not fixed:
        f.art(['kk.', 'k..', 'kkk'], 22, 18 + (k % 2))
    if fixed:
        f.art(P.SWEAT, 6, BY + 1)


def groceries(f, t, n):
    """Walks home with a bag of shopping, a leek sticking out the top."""
    k = t % n
    s = k % 2
    info = clawd(f, y=BY + s, view='q2r', la='low', ra='low', legs=(1, 0, 1, 0) if s else (0, 1, 0, 1), eyes='happy' if k % 8 < 2 else 'normal')
    x, y = 24, BY + 6 + s
    f.rect(x, y, 7, 7, 'T')
    f.rect(x, y, 7, 1, 'N')
    f.rect(x + 1, y - 5, 1, 5, 'E')
    f.rect(x + 1, y - 6, 1, 1, 'e')
    f.rect(x + 4, y - 2, 2, 2, 'F')
    if k % 4 == 0:
        P.dust(f, 10, GROUND, 0.2)


def recycle(f, t, n):
    """Sorts the rubbish into the right bins: paper, plastic, glass. Toss, toss, toss."""
    k = t % n
    for i, c in enumerate('BEU'):
        f.rect(22 + i * 6, GROUND - 7, 5, 7, c)
        f.rect(22 + i * 6, GROUND - 7, 5, 1, 'W')
    s = k % 6
    bin_ = (k // 6) % 3
    item = (['WWW', 'WGW'], ['.C.', 'CCC', 'CCC'], ['.E.', '.E.', 'EEE'])[bin_]
    info = clawd(f, x=2, view='q2r', ra='high' if s < 2 else 'reach', eyes='focus' if s < 4 else 'happy')
    if s < 2:
        f.art(item, int(info['rh'][0]) - 1, int(info['rh'][1]) - 4)
    elif s < 4:
        x = int(info['rh'][0]) + (s - 1) * ((22 + bin_ * 6 - int(info['rh'][0])) // 3)
        f.art(item, x, BY - 2 + (s - 2) * 4)
    else:
        f.put(24 + bin_ * 6, GROUND - 9, 'U')


add('chr_fold_laundry', '叠衣服', 'Folding laundry', fold_laundry, n=18, dur=160)
add('chr_make_bed', '铺床', 'Making the bed', make_bed, n=14, dur=beats(14, 160, {10: 260, 13: 300}))
add('chr_mop', '拖地', 'Mopping the floor', mop, n=16, dur=130)
add('chr_sock_match', '配袜子', 'Pairing socks', sock_match, n=14, dur=beats(14, 160, {10: 300, 11: 300, 12: 300, 13: 300}))
add('chr_change_bulb', '换灯泡', 'Changing a bulb', change_bulb, n=14, dur=beats(14, 160, {10: 300}))
add('chr_fix_leak', '修水管', 'Fixing a leak', fix_leak, n=14, dur=beats(14, 150, {10: 300, 13: 300}))
add('chr_groceries', '拎着菜回家', 'Home with the shopping', groceries, n=8, dur=150)
add('chr_recycle', '垃圾分类', 'Sorting the recycling', recycle, n=18, dur=150)
