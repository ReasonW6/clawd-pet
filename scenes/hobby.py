"""Hobbies of its own: the steps that turn a single animation into a little story (cast,
wait, catch; paint, step back and admire) and some new pastimes."""
import math

from engine import Canvas, GROUND, BX, BY, add, clawd, beats, rng
import props as P
from _common import table

# --------------------------------------------------------------------------- fishing
WATER_X = 25


def pond(f, t):
    f.rect(WATER_X, GROUND - 2, 40 - WATER_X, 3, 'B')
    f.rect(WATER_X, GROUND - 2, 40 - WATER_X, 1, 'S')
    for x in range(WATER_X + 1, 40, 4):
        if (x + t) % 3 == 0:
            f.put(x, GROUND - 2, 'W')


def rod(f, hand, tip):
    f.line(int(hand[0]), int(hand[1]), tip[0], tip[1], 'n')


def fisher(f, k, eyes='normal', ra='high', **kw):
    return clawd(f, x=6, view='q2r', ra=ra, eyes=eyes, **kw)


def fish_cast(f, t, n):
    """Winds the rod back over its shoulder, casts, and the float plops into the pond."""
    k = t % n
    pond(f, k)
    if k < 3:  # winding back
        info = fisher(f, k, ra='up', eyes='focus')
        rod(f, info['rh'], (int(info['rh'][0]) - 6, 6))
        return
    if k < 5:  # the cast
        info = fisher(f, k, ra='reach', eyes='focus')
        tip = (32, 12)
        rod(f, info['rh'], tip)
        p = (k - 2) / 3
        f.line(tip[0], tip[1], int(tip[0] + 4 * p), int(tip[1] + 20 * p), 'L')
        return
    info = fisher(f, k, ra='reach', eyes='happy' if k in (6, 7) else 'normal')
    tip = (32, 13)
    rod(f, info['rh'], tip)
    f.line(tip[0], tip[1], 35, GROUND - 3, 'L')
    f.rect(35, GROUND - 3 - (1 if k == 5 else 0), 1, 1, 'R')
    if k == 5:
        f.put(33, GROUND - 3, 'W')
        f.put(37, GROUND - 3, 'W')


FISH = ['..YY....', '.YYYY.Y.', 'YKYYYYY.', '.YYYY.Y.', '..YY....']


def fish_catch(f, t, n):
    """The float bobs, it heaves, and out comes a fine big fish, held up high."""
    k = t % n
    pond(f, k)
    if k < 4:
        info = fisher(f, k, ra='reach', eyes='big' if k >= 2 else 'normal')
        tip = (32, 13 + (k % 2))
        rod(f, info['rh'], tip)
        f.line(tip[0], tip[1], 35, GROUND - 3, 'L')
        f.put(35, GROUND - 2 if k % 2 else GROUND - 3, 'R')
        if k >= 2:
            f.art(P.EXCL, 14, BY - 8)
        return
    if k < 7:  # heave!
        info = clawd(f, x=5, view='q2r', ra='high', eyes='squint', tilt=1)
        tip = (28, 6)
        rod(f, info['rh'], tip)
        y = GROUND - 3 - (k - 3) * 6
        f.line(tip[0], tip[1], 33, y, 'L')
        f.art(FISH, 30, y, flip=True)
        if k == 4:
            for x in (31, 36):
                f.put(x, GROUND - 4, 'S')
        return
    info = clawd(f, x=10, la='up', ra='up', eyes='happy')
    f.art(['..YY..', '.YYYY.', 'YYKYYY', 'YYYYYY', '.YYYY.', 'YY..YY'], 17, BY - 8)
    P.sparkles(f, k, 4, [(12, 10), (28, 12), (30, 4)])


BOOT = ['.nnnn..', '.nnnn..', '.nnnn..', '.nnnnnn', 'nnnnnnn', 'kkkkkkk']


def fish_boot(f, t, n):
    """A tug, a big heave... and up comes an old boot, dripping. A long look at it."""
    k = t % n
    pond(f, k)
    if k < 3:
        info = clawd(f, x=5, view='q2r', ra='high', eyes='squint', tilt=1)
        rod(f, info['rh'], (28, 6))
        f.line(28, 6, 33, GROUND - 3 - k * 6, 'L')
        f.art(BOOT, 30, GROUND - 4 - k * 6)
        return
    info = clawd(f, x=8, ra='high', eyes='line' if k < 10 else 'blink' if k == 10 else 'line')
    hx, hy = info['rh']
    f.line(int(hx), int(hy), int(hx) + 4, int(hy) - 6, 'n')
    f.line(int(hx) + 4, int(hy) - 6, int(hx) + 6, int(hy) - 1, 'L')
    f.art(BOOT, int(hx) + 3, int(hy))
    if k % 3 == 0:
        f.put(int(hx) + 5, int(hy) + 7 + (k % 2), 'B')
    if k >= 6:
        f.art(P.SWEAT, info['x'] - 3, info['y'] + 1)


# --------------------------------------------------------------------------- painting
def easel(f, x=24, art=True):
    f.line(x + 2, 16, x - 1, GROUND - 1, 'n')
    f.line(x + 9, 16, x + 12, GROUND - 1, 'n')
    f.rect(x, 14, 12, 12, 'W')
    f.box(x, 14, 12, 12, 'G')
    if art:
        f.rect(x + 1, 20, 10, 5, 'E')
        f.disc(x + 8, 17, 1.6, 'U')
        f.rect(x + 2, 18, 3, 2, 'B')
        f.put(x + 3, 17, 'B')
    f.rect(x - 1, 26, 14, 1, 'n')


def paint_admire(f, t, n):
    """Steps back from the finished canvas, squares it up between its hands, tilts its
    head this way and that, and nods. Lovely."""
    k = t % n
    easel(f)
    if k < 4:  # backing off
        clawd(f, x=8 - k, view='q2r', eyes='normal', legs=(1, 0, 1, 0) if k % 2 else (0, 1, 0, 1))
        return
    if k < 8:  # a frame between its hands
        clawd(f, x=4, view='q2r', la='high', ra='high', eyes='focus', tilt=1)
        return
    if k < 12:  # head this way, that way
        clawd(f, x=4, view='q2r' if k % 4 < 2 else 'qr', tilt=1 if k % 4 < 2 else 0, eyes='normal')
        return
    clawd(f, x=4, view='qr', y=BY + (1 if k % 2 else 0), h=12 - (1 if k % 2 else 0), eyes='happy')
    P.sparkles(f, k, 4, [(36, 12), (22, 15)])


# --------------------------------------------------------------------------- origami
CRANE = [['W...W', 'WW.WW', '.WWW.', '..W..'], ['.....', 'WWWWW', '.WWW.', '..W..'], ['..W..', '.WWW.', 'WWWWW', '.....']]


def crane_fly(f, t, n):
    """Its folded crane flaps its paper wings and flies a loop round its head, then
    settles back on its hand."""
    k = t % n
    info = clawd(f, ra='high' if k in (0, 1, 14, 15) else 'side', eyes='happy' if 4 <= k <= 11 else 'normal',
                 lookv=-1 if 3 <= k <= 12 else 0, look=1 if 4 <= k <= 7 else -1 if 8 <= k <= 11 else 0)
    if k in (0, 1, 14, 15):
        x, y = int(info['rh'][0]) - 1, int(info['rh'][1]) - 4
    else:
        a = (k - 2) / 12 * 2 * math.pi
        x, y = int(20 + 13 * math.sin(a)) - 2, int(10 - 5 * math.cos(a))
    L = Canvas()
    L.art(CRANE[k % 3] if 2 <= k <= 13 else CRANE[0], x, y)
    f.blit(L.outline('G'))


# --------------------------------------------------------------------------- jigsaw
def puzzle(f, missing=True):
    f.rect(6, GROUND - 4, 28, 4, 'w')
    cols = 'PBEUZC'
    for i in range(7):
        f.rect(7 + i * 4, GROUND - 3, 3, 2, cols[i % 6])
    if missing:
        f.rect(19, GROUND - 3, 3, 2, 'k')


def jigsaw_last(f, t, n):
    """One piece missing. It looks all round, scratches its head, lifts a foot: there it
    was all along. Click. Done."""
    k = t % n
    if k < 10:
        puzzle(f)
        if k < 6:
            info = clawd(f, x=10, y=BY - 1, view=('ql', 'front', 'qr')[k // 2 % 3], eyes='normal')
            if k >= 3:
                f.art(P.QMARK, info['x'] + 17, info['y'] - 7)
            return
        if k < 8:
            info = clawd(f, x=10, y=BY - 1, legs=(0, 0, 2, 2) if k == 7 else (0, 0, 0, 0), eyes='big' if k == 7 else 'normal', lookv=1)
            if k == 7:
                f.rect(22, BY + 7, 3, 2, 'E')
            return
        info = clawd(f, x=10, y=BY - 1, ra='low', eyes='focus', lookv=1)
        f.rect(19 + (k - 8), GROUND - 3 - (1 if k == 8 else 0), 3, 2, 'E')
        return
    puzzle(f, missing=False)
    clawd(f, x=10, y=BY - 1, la='up', ra='up', eyes='happy')
    P.sparkles(f, k, 4, [(8, 30), (32, 29), (20, 28)])


# --------------------------------------------------------------------------- the finished scarf
def scarf_wear(f, t, n):
    """Wraps the scarf it knitted round its neck, gives a twirl to show it off, and
    snuggles into it."""
    k = t % n
    if k < 3:
        info = clawd(f, la='high', ra='high', eyes='normal')
        f.rect(BX - 3 + k, BY + 8, 22 - 2 * k, 2, 'R')
        return
    if k < 9:
        view = ('front', 'qr', 'sr', 'back', 'sl', 'ql')[k - 3]
        info = clawd(f, view=view, eyes='happy')
        if view != 'back':
            P.face(f, info, 'scarf')
        else:
            f.rect(info['x'] - 1, info['y'] + 8, info['w'] + 2, 2, 'R')
        return
    info = clawd(f, eyes='closed' if k % 4 < 2 else 'happy', la='front', ra='front')
    P.face(f, info, 'scarf')
    if k % 4 == 0:
        f.art(P.HEART, 30, BY - 3)


# --------------------------------------------------------------------------- writing a letter
def letter_write(f, t, n):
    """Writes a letter at its little table, line by line; folds it, slips it into an
    envelope and seals it with a heart."""
    k = t % n
    table(f, 4, 32, top=30)
    info = clawd(f, y=BY - 2, leg_h=1, h=11, ra='low', eyes='focus' if k < 10 else 'happy', lookv=1)
    if k < 10:
        f.rect(18, 27, 10, 3, 'W')
        f.box(18, 27, 10, 3, 'G')
        for i in range(min(3, k // 3)):
            f.rect(19, 28 if i == 0 else 28, 2 + i * 3, 1, 'k')
        f.line(26 - (k % 3), 23, 24 - (k % 3), 27, 'k')
        f.put(26 - (k % 3), 23, 'R')
        return
    f.rect(17, 25, 11, 5, 'W')
    f.box(17, 25, 11, 5, 'G')
    f.line(17, 25, 22, 28, 'G')
    f.line(27, 25, 22, 28, 'G')
    if k >= 12:
        f.art(P.HEART, 21, 26)


# --------------------------------------------------------------------------- a win on the console
def game_win(f, t, n):
    """Beats the last level: the screen flashes a star, it leaps up, controller held high."""
    k = t % n
    f.rect(26, 8, 13, 10, 'k')
    f.rect(27, 9, 11, 8, 'b' if k % 2 else 'V')
    f.art(P.STAR5, 30, 10)
    up = k % 4 < 2
    info = clawd(f, x=8, y=BY - (3 if up else 0), la='up' if up else 'high', ra='up' if up else 'high', eyes='happy',
                 legs=(1, 1, 1, 1) if up else (0, 0, 0, 0))
    f.art(['kkkkk', 'kRkUk', 'kkkkk'], int(info['lh'][0]) - 1, int(info['lh'][1]) - 3)
    if k % 2 == 0:
        P.sparkles(f, k, 4, [(24, 6), (38, 20)])


# --------------------------------------------------------------------------- gardening
POT = ['nnnnnnnn', 'NNNNNNNN', '.NNNNNN.', '.NNNNNN.', '..NNNN..']


def seed_plant(f, t, n):
    """Digs a little hole in the pot, drops in a seed, pats the soil down, waters it."""
    k = t % n
    f.art(POT, 26, GROUND - 5)
    f.rect(27, GROUND - 5, 6, 1, 'n')
    info = clawd(f, x=8, view='q2r', ra='reach' if k < 12 else 'high', eyes='focus' if k < 12 else 'happy', lookv=1)
    if k < 4:
        f.put(29 + k % 2, GROUND - 6, 'n')
        f.put(31 - k % 2, GROUND - 7, 'n')
    elif k < 6:
        f.put(29, GROUND - 7 + (k - 4), 'T')
    elif k < 9:
        f.rect(27, GROUND - 6 + (k % 2), 6, 1, 'n')
    elif k < 12:
        pass
    else:
        P.item(f, (int(info['rh'][0]), int(info['rh'][1]) - 2), 'wateringcan')
        for i in range(3):
            f.put(36 - i, GROUND - 7 + ((k + i) % 3), 'B')
    if k >= 13:
        f.art(P.sprout_art(1), 26, GROUND - 10)


def sprout_watch(f, t, n):
    """Sits by its pot with its chin on its hands, watching the sprout sway; a new leaf
    unfurls and it lights up."""
    k = t % n
    stage = 2 if k < 8 else 3
    f.art(POT, 26, GROUND - 5)
    sway = (0, 0, 1, 1, 0, 0, -1, -1)[k % 8]
    L = Canvas()
    L.art(P.sprout_art(stage), 26, GROUND - 5 - len(P.sprout_art(stage)))
    f.blit(L.shear(-0.08 * sway, pivot=GROUND - 5))
    clawd(f, x=6, y=BY + 1, h=11, leg_h=2, la='chin', ra='chin', view='qr', eyes='happy' if k >= 8 else 'normal', look=1)
    if k in (8, 9, 10):
        P.sparkles(f, k, 4, [(33, 20), (24, 24)])
    if k >= 12:
        f.art(P.HEART, 18, BY - 4 - (k - 12))


# --------------------------------------------------------------------------- birdwatching
BIRD = [['.BB.', 'BBBY', '.BB.'], ['B..B', '.BBY', '.BB.']]


def bird_watch(f, t, n):
    """Binoculars up, watching a little bird on a branch: it hops, it flies off and back."""
    k = t % n
    f.rect(26, 9, 14, 1, 'n')
    f.rect(36, 6, 1, 4, 'n')
    flying = 6 <= k <= 9
    bx = 30 - (k - 6) * 3 if flying else 30 + (1 if k in (2, 3) else 0)
    by = 6 - (2 if flying else 0)
    f.art(BIRD[k % 2 if flying else 0], bx, by, flip=flying)
    info = clawd(f, x=6, view='q2r', la='high', ra='high', eyes='normal', tilt=1)
    ex, ey = max(info['eyes'])
    f.rect(int(ex) - 1, int(ey) - 2, 4, 3, 'k')
    f.rect(int(ex) - 4, int(ey) - 2, 3, 3, 'k')
    f.put(int(ex) + 2, int(ey) - 1, 'C')
    if flying:
        f.art(P.EXCL, 20, 8)


# --------------------------------------------------------------------------- chess against itself
def chess_self(f, t, n):
    """Plays chess against itself: a move, a turn round to the other side, a long think,
    the reply."""
    k = t % n
    table(f, 12, 16, top=28)
    for i in range(4):
        for j in range(2):
            f.rect(13 + i * 3 + j * 0, 26 - j, 3, 1, 'k' if (i + j) % 2 else 'W')
    side = 0 if k < 8 else 1
    x = 1 if side == 0 else 23
    view = 'q2r' if side == 0 else 'q2l'
    thinking = k % 8 < 5
    info = clawd(f, x=x, view=view, la='chin' if thinking and side else 'side', ra='chin' if thinking and not side else 'reach' if k % 8 == 6 else 'side', eyes='focus')
    f.art(['.k.', 'kkk', '.k.'], 16 + (2 if k >= 7 else 0), 22)
    f.art(['.W.', 'WWW', 'WGW'], 21 - (2 if k >= 15 or k < 6 else 0), 22)
    if thinking:
        P.dots_bubble(f, info, t, side='r' if side == 0 else 'l')


# --------------------------------------------------------------------------- a twisty cube
def rubik(f, t, n):
    """Twists and twists the coloured cube, eyes narrowed; at last every side matches."""
    k = t % n
    info = clawd(f, la='mid', ra='mid', eyes='focus' if k < 12 else 'happy', lookv=1 if k < 12 else 0)
    x, y = 17, BY + 5
    r = rng(k if k < 12 else 99)
    for i in range(3):
        for j in range(3):
            c = r.choice('RBEUWF') if k < 12 else 'RRRUUUBBB'[i * 3 + j] if False else ('R' if i == 0 else 'U' if i == 1 else 'B')
            f.rect(x + j * 2, y + i * 2, 2, 2, c)
    f.box(x - 1, y - 1, 8, 8, 'k')
    if k >= 12:
        P.sparkles(f, k, 4, [(12, 18), (28, 16), (20, 12)])


# --------------------------------------------------------------------------- a tower of blocks
BLOCKS = [('R', 6), ('B', 6), ('U', 6), ('E', 6), ('P', 4)]


def block_tower(f, t, n):
    """Stacks the blocks one by one, the tower sways... and down it comes. Oh well."""
    k = t % n
    built = min(5, k // 2 + 1)
    if k < 11:
        L = Canvas()
        for i in range(built):
            c, w = BLOCKS[i]
            L.rect(28 - w // 2, GROUND - 4 * (i + 1), w, 4, c)
            L.rect(28 - w // 2, GROUND - 4 * (i + 1), w, 1, 'W')
        if k >= 10:
            L = L.shear(0.12, pivot=GROUND)
        f.blit(L)
        clawd(f, x=4, view='q2r', ra='high' if k % 2 == 0 and k < 10 else 'side', eyes='focus' if k < 10 else 'worried')
        return
    for i, (c, w) in enumerate(BLOCKS):
        f.rect(18 + i * 4, GROUND - 4 + (i % 2), 4, 4, c)
    info = clawd(f, x=2, view='q2r', eyes='big' if k < 13 else 'line')
    if k < 13:
        f.art(P.EXCL, 10, BY - 8)


# --------------------------------------------------------------------------- calligraphy
def calligraphy(f, t, n):
    """Kneels over a sheet of paper and paints a character, stroke by stroke, with a big
    brush; then sits back and admires it."""
    k = t % n
    f.rect(22, GROUND - 3, 16, 3, 'W')
    f.box(22, GROUND - 3, 16, 3, 'G')
    L = Canvas()
    P.cjk(L, '永', 24, 17)
    show = 17 + min(14, k * 2)
    for y in range(show, L.h):
        L.px[y] = [None] * L.w
    big = Canvas()
    big.rect(22, 8, 16, 14, 'W')
    big.box(22, 8, 16, 14, 'G')
    f.blit(big)
    f.blit(L.shift(0, -7))
    info = clawd(f, x=3, view='q2r', ra='reach' if k < 10 else 'side', eyes='focus' if k < 10 else 'happy', tilt=1 if k >= 10 else 0)
    if k < 10:
        hx, hy = info['rh']
        f.line(int(hx), int(hy), int(hx) + 3, int(hy) - 4, 'n')
        f.put(int(hx) + 3, int(hy) - 5, 'k')


# --------------------------------------------------------------------------- bonsai
TREE = ['..eEEe..', '.eEEEEe.', 'eEEeEEEe', '.eE..Ee.', '...nn...', '..nn....', '...n....']


def bonsai(f, t, n):
    """Clips its little bonsai with tiny shears, a leaf at a time, stepping back to look."""
    k = t % n
    f.art(['nnnnnnnnnn', '.NNNNNNNN.', '..NNNNNN..'], 24, GROUND - 3)
    f.art(TREE, 25, GROUND - 10)
    info = clawd(f, x=5, view='q2r', ra='reach' if k % 6 < 3 else 'side', eyes='focus' if k % 6 < 3 else 'normal')
    if k % 6 < 3:
        f.art(['k.k', '.k.', 'k.k'] if k % 2 else ['.k.', '.k.', 'k.k'], 22, 25)
    if k % 6 == 2:
        f.put(30, 28, 'E')
    if k % 6 >= 3:
        f.put(31 + (k % 3), GROUND - 1, 'E')


# --------------------------------------------------------------------------- watching ants
def ant_lens(f, t, n):
    """Lies on its tummy with a magnifying glass, watching a line of ants go by."""
    k = t % n
    for i in range(6):
        x = (i * 7 - k) % 44 - 2
        f.rect(x, GROUND - 1, 2, 1, 'k')
        f.put(x + 2, GROUND - 1, 'k')
        if k % 2:
            f.put(x, GROUND, 'k')
    info = clawd(f, x=10, y=BY + 5, h=8, leg_h=0, la='out', ra='reach', eyes='big' if k % 8 < 4 else 'happy', lookv=1)
    f.ring(30, GROUND - 4, 3, 'k')
    f.put(29, GROUND - 6, 'W')
    f.line(27, GROUND - 2, 25, BY + 9, 'n')


add('hob_fish_cast', '甩出鱼竿', 'Casting the line', fish_cast, n=12, dur=beats(12, 140, {2: 220, 4: 120, 5: 260}))
add('hob_fish_catch', '钓上一条大鱼', 'A big catch', fish_catch, n=14, dur=beats(14, 140, {2: 260, 3: 200, 7: 260}))
add('hob_fish_boot', '钓上来一只靴子', 'Caught an old boot', fish_boot, n=14, dur=beats(14, 150, {3: 300, 10: 120}))
add('hob_paint_admire', '退后欣赏画作', 'Admiring the painting', paint_admire, n=16, dur=beats(16, 160, {4: 260, 7: 260}))
add('hob_crane_fly', '纸鹤飞起来了', 'The paper crane flies', crane_fly, n=16, dur=140)
add('hob_jigsaw_last', '找到最后一块拼图', 'The last jigsaw piece', jigsaw_last, n=14, dur=beats(14, 170, {5: 260, 7: 360, 9: 220, 10: 260}))
add('hob_scarf_wear', '围上织好的围巾', 'Trying on the new scarf', scarf_wear, n=16, dur=beats(16, 150, {2: 220}))
add('hob_letter_write', '写信封好', 'Writing a letter', letter_write, n=16, dur=beats(16, 160, {9: 260, 12: 300, 15: 300}))
add('hob_game_win', '游戏通关', 'Winning the game', game_win, n=8, dur=120)
add('hob_seed_plant', '种下一颗种子', 'Planting a seed', seed_plant, n=16, dur=beats(16, 160, {5: 260, 15: 300}))
add('hob_sprout_watch', '守着小芽长大', 'Watching the sprout grow', sprout_watch, n=16, dur=180)
add('hob_bird_watch', '望远镜看小鸟', 'Birdwatching', bird_watch, n=12, dur=170)
add('hob_chess_self', '左右手下棋', 'Chess against itself', chess_self, n=16, dur=180)
add('hob_rubik', '拧魔方', 'Solving the cube', rubik, n=16, dur=beats(16, 130, {12: 300, 15: 300}))
add('hob_block_tower', '搭积木塔', 'Building a block tower', block_tower, n=14, dur=beats(14, 170, {10: 260, 11: 160, 12: 300, 13: 400}))
add('hob_calligraphy', '练毛笔字', 'Calligraphy', calligraphy, n=14, dur=beats(14, 160, {10: 300, 13: 400}))
add('hob_bonsai', '修剪盆栽', 'Trimming the bonsai', bonsai, n=12, dur=170)
add('hob_ant_lens', '放大镜看蚂蚁', 'Watching the ants', ant_lens, n=16, dur=150)
