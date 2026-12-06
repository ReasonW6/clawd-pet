"""Leaving: played once as the pet quits. Each starts from the ordinary front pose and ends
on an empty frame, held a moment: pet.js quits at the end of it, before the GIF comes
round again."""
from engine import Canvas, GROUND, BX, BY, add, clawd, beats, rng
import props as P
from _common import nightcap
from _stage import (box, hole, lid, portal, balloons, curtains, moon, sleeping_bag, spring, skateboard,
                    bubble, mound, clods, shutter, jetpack, clip_below, big_plane, stars)

GONE = 500  # the empty frame at the end


def bye(f, k, k0, text='BYE'):
    """A wave goodbye with a word in a bubble."""
    info = clawd(f, eyes='happy', ra='wave' if (k - k0) % 2 == 0 else 'up')
    P.say(f, info, text)


# --------------------------------------------------------------------------- waves and walks off
def out_wave_walk(f, t, n):
    k = t % n
    if k == 0:
        clawd(f)
    elif k <= 4:
        bye(f, k, 1)
    elif k <= 6:
        clawd(f, view=('qr', 'q2r')[k - 5], eyes='normal')
    elif k <= 14:
        s = k % 2
        clawd(f, x=BX + (k - 6) * 3, y=BY + s, view='q2r', legs=(1, 0, 1, 0) if s else (0, 1, 0, 1))


# --------------------------------------------------------------------------- into a box
def out_box(f, t, n):
    k = t % n
    bx, by = 11, GROUND - 11
    if k == 0:
        clawd(f)
        return
    if k == 1:  # a box, out of nowhere
        clawd(f, eyes='big')
        box(f, bx, by, flaps=1)
        f.art(P.PUFF, 4, by - 4)
        return
    if k == 2:  # hops in
        box(f, bx, by, flaps=1)
        clawd(f, x=BX + 1, y=BY - 7, w=14, h=13, leg_h=3, la='up', ra='up', eyes='happy', legs=(1, 1, 1, 1))
        return
    if k <= 5:  # down inside it, a last wave, then ducks
        L = Canvas()
        y = (by - 8, by - 4, by - 2)[k - 3]
        clawd(L, y=y, eyes='happy', ra='wave' if k == 4 else 'up' if k == 3 else 'side', la='up' if k == 3 else 'side')
        f.blit(clip_below(L, by))
        box(f, bx, by, flaps=1)
        return
    if k <= 7:
        box(f, bx, by, flaps=0.4 if k == 6 else 0)
        return
    if k == 8:
        box(f, bx, by - 1)
        return
    if k <= 11:  # and off it slides
        box(f, bx + (k - 8) * 8, by)


# --------------------------------------------------------------------------- down a manhole
def out_manhole(f, t, n):
    k = t % n
    cx = 20
    if k == 0:
        clawd(f)
        return
    if k == 1:
        clawd(f, eyes='normal', lookv=1)
        hole(f, cx, 18)
        lid(f, cx, GROUND - 2)
        return
    if k == 2:  # lifts the lid off and stands it aside
        lid(f, 33, GROUND - 8, edge=True)
        hole(f, cx, 18)
        clawd(f, view='qr', ra='reach', eyes='normal')
        return
    if k == 3:
        lid(f, 33, GROUND - 8, edge=True)
        hole(f, cx, 18)
        bye(f, k, 3)
        return
    if k == 4:
        lid(f, 33, GROUND - 8, edge=True)
        hole(f, cx, 18)
        clawd(f, x=BX + 1, y=BY - 5, w=14, h=13, leg_h=3, la='up', ra='up', eyes='happy', legs=(1, 1, 1, 1))
        return
    if k <= 6:  # down it goes
        lid(f, 33, GROUND - 8, edge=True)
        hole(f, cx, 18)
        L = Canvas()
        clawd(L, y=(GROUND - 8, GROUND - 4)[k - 5], la='up', ra='up', eyes='happy')
        f.blit(clip_below(L, GROUND))
        return
    if k == 7:  # an arm pulls the lid back over
        hole(f, cx, 18)
        lid(f, 26, GROUND - 6, edge=True)
        f.rect(22, GROUND - 4, 3, 4, 'O')
        return
    if k == 8:
        hole(f, cx, 18)
        lid(f, cx, GROUND - 2)
        return
    if k == 9:
        hole(f, cx, 8)


# --------------------------------------------------------------------------- up and away on balloons
def out_balloon(f, t, n):
    k = t % n
    if k == 0:
        clawd(f)
        return
    if k <= 3:
        info = clawd(f, ra='up', eyes='happy', legs=(0, 0, 0, 0) if k < 3 else (1, 0, 0, 1))
        balloons(f, info['rh'], t=k)
        if k == 1:
            f.art(P.PUFF_S, 30, 4)
        return
    if k <= 10:
        y = BY - (k - 3) * 5
        info = clawd(f, y=y, ra='up', la='wave' if k % 2 else 'side', eyes='happy', legs=(1, 0, 0, 1) if k % 2 else (0, 1, 1, 0))
        balloons(f, info['rh'], t=k)


# --------------------------------------------------------------------------- jetpack: 3, 2, 1...
def out_rocket(f, t, n):
    k = t % n
    if k == 0:
        clawd(f)
        return
    if k <= 4:  # strapped on, the countdown
        clawd(f, eyes='angry' if k > 1 else 'normal')
        jetpack(f, BX, BY + 3)
        if k == 1:
            f.art(P.PUFF_S, 6, BY)
        else:
            f.text(str(5 - k), 30, BY - 9, 'R')
        return
    if k == 5:  # ignition: a crouch, sparks
        clawd(f, y=BY + 1, h=11, eyes='closed')
        jetpack(f, BX, BY + 4, flame=2)
        return
    if k <= 8:
        y = (BY - 3, BY - 13, BY - 27)[k - 6]
        clawd(f, y=y, la='up', ra='up', eyes='happy', legs=(1, 1, 1, 1))
        jetpack(f, BX, y + 3, flame=4)
    for i, x in enumerate((9, 15, 24, 30)):
        if 6 <= k <= 11:
            r = 2 - (k - 6) // 3
            if r > 0 and (k + i) % 4 != 3:
                f.art(P.PUFF if r == 2 else P.PUFF_S, x, GROUND - 3 - (k - 6) // 2)


# --------------------------------------------------------------------------- into a portal
def out_portal(f, t, n):
    k = t % n
    cx, cy = 20, GROUND - 12
    size = (0, 0.4, 0.8, 1, 1, 1, 1, 0.6, 0.3, 0, 0)[min(k, 10)]
    if k == 0:
        clawd(f)
        return
    portal(f, cx, cy, size, t)
    if k <= 2:
        clawd(f, eyes='big' if k == 1 else 'normal', look=0)
    elif k == 3:
        bye(f, k, 3)
    elif k == 4:
        clawd(f, view='back')
    elif k == 5:  # half through
        L = Canvas()
        clawd(L, view='back', y=BY + 1, h=11)
        for y in range(L.h):
            for x in range(L.w):
                if L.px[y][x] is not None and ((x - cx) / 7) ** 2 + ((y - cy) / 11) ** 2 > 0.8:
                    L.px[y][x] = None
        f.blit(L)
    elif k == 9:
        P.sparkles(f, 0, 4, [(15, 20), (25, 22), (20, 14)])


# --------------------------------------------------------------------------- shutters down
def out_shutter(f, t, n):
    k = t % n
    if k == 0:
        clawd(f)
        return
    down = (0, 0, 8, 16, 24, 32, 36, 36, 28, 18, 8, 0)[min(k, 11)]
    if k <= 6:
        if k == 1:
            bye(f, k, 1)
        else:
            clawd(f, eyes='happy', ra='up')
    shutter(f, down, sign='休息' if 5 <= k <= 9 else None)


# --------------------------------------------------------------------------- folds a plane and flies off
def out_paper_plane(f, t, n):
    k = t % n
    if k == 0:
        clawd(f)
        return
    if k <= 3:  # a sheet of paper, folded and folded again
        clawd(f, la='mid', ra='mid', eyes='normal', lookv=1)
        art = (['WWWWWW', 'WWWWWW', 'WWWWWW', 'GGGGGG'], ['WWWWWW', '.WWWW.', '..GG..'], ['WWWWWWW', '..WWW..'])[k - 1]
        f.art(art, 17, BY + 4)
        return
    if k == 4:  # it grows into a plane to ride
        clawd(f, eyes='big')
        big_plane(f, 8, GROUND - 7, flip=True)
        f.art(P.PUFF_S, 33, GROUND - 9)
        return
    if k == 5:  # hops on
        big_plane(f, 8, GROUND - 7, flip=True)
        clawd(f, x=BX + 2, y=BY - 2, h=10, leg_h=0, eyes='happy', la='up', ra='side')
        return
    if k <= 11:
        x, y = 8 - (k - 5) * 7, GROUND - 7 - (k - 5) * 4
        clawd(f, x=x + 6, y=y - 9, h=10, leg_h=0, eyes='happy', la='wave' if k % 2 else 'up', ra='side')
        big_plane(f, x, y, flip=True)


# --------------------------------------------------------------------------- the curtain comes down
def out_curtain(f, t, n):
    k = t % n
    if k == 0:
        clawd(f)
        return
    if k <= 2:
        clawd(f, y=BY + 1, h=11, top=True, eyes='closed', la='low', ra='low')
        return
    if k <= 7:
        clawd(f, la='up', ra='up', eyes='happy')
        curtains(f, (0, 0.25, 0.5, 0.75, 1)[k - 3])
        return
    if k <= 11:  # closed, then the whole curtain goes up into the flies
        L = Canvas()
        curtains(L, 1)
        f.blit(L.shift(0, -(0, 12, 24, 40)[k - 8]))


# --------------------------------------------------------------------------- into sparkles
def out_dissolve(f, t, n):
    k = t % n
    if k == 0:
        clawd(f)
        return
    if k <= 3:
        bye(f, k, 1)
        return
    if k <= 9:  # the pixels go one by one, rising off as sparks
        L = Canvas()
        clawd(L, eyes='closed')
        r = rng(4)
        pix = [(x, y) for y in range(L.h) for x in range(L.w) if L.px[y][x] is not None]
        r.shuffle(pix)
        keep = max(0, int(len(pix) * (1 - (k - 3) / 5)))
        for (x, y) in pix[keep:]:
            L.px[y][x] = None
        f.blit(L)
        for i, (x, y) in enumerate(pix[keep:][:48:4]):
            rise = (k - 3) * 3 + i % 5
            if y - rise > 0:
                f.put(x + (i % 3) - 1, y - rise, 'U' if (i + k) % 3 else 'y')


# --------------------------------------------------------------------------- into a sleeping bag (night)
def out_sleep_bag(f, t, n):
    k = t % n
    bx, by = 10, GROUND - 16
    if k == 0:
        clawd(f)
        return
    if k <= 2:  # a yawn, a nightcap
        info = clawd(f, eyes='closed', y=BY + (1 if k == 1 else 0), h=12 - (1 if k == 1 else 0), top=k == 1)
        if k == 2:
            nightcap(f, info)
        return
    if k == 3:  # steps into the bag
        sleeping_bag(f, bx, GROUND - 5, w=20, h=5, zip_=0)
        info = clawd(f, eyes='normal')
        nightcap(f, info)
        return
    if k <= 10:  # pulled up to the chin and zipped; Zs; and it rolls off
        L = Canvas()
        info = clawd(L, y=by + 2, eyes='happy' if k == 4 else 'closed', la='none', ra='none')
        nightcap(L, info)
        sleeping_bag(L, bx, by + 6, w=20, h=10, zip_=0.4 if k == 4 else 1)
        if k >= 6:
            L.art(['KK', '.K', 'KK'], 31, by - 2 - (k % 3), cmap={'K': 'B'})
        f.blit(L.shift(max(0, k - 7) * 9, 0))


# --------------------------------------------------------------------------- carried off by its umbrella
def out_umbrella(f, t, n):
    k = t % n
    if k == 0:
        clawd(f)
        return
    if k <= 2:
        info = clawd(f, ra='up', eyes='normal')
        if k == 1:
            f.rect(int(info['rh'][0]), info['rh'][1] - 9, 1, 9, 'k')
            f.rect(int(info['rh'][0]) - 1, info['rh'][1] - 10, 3, 3, 'R')
        else:
            P.hold(f, info, 'umbrella', dx=1, dy=-3)
        return
    if k <= 10:  # a gust, and it is lifted away up and to the right
        dx, dy = (k - 3) * 4, (k - 3) * 5
        info = clawd(f, x=BX + dx, y=BY - dy, ra='up', eyes='big' if k == 3 else 'happy', legs=(1, 0, 0, 1))
        P.hold(f, info, 'umbrella', dx=1, dy=-3)
        if k <= 5:
            for y in (BY + 2, BY + 7, BY + 12):
                f.rect(2 + (k - 3) * 2, y, 5, 1, 'L')


# --------------------------------------------------------------------------- dug down into the ground
def out_dig(f, t, n):
    k = t % n
    cx = 20
    if k == 0:
        clawd(f)
        return
    if k <= 2:  # digging in, earth flying
        clawd(f, eyes='angry', la='low' if k == 1 else 'side', ra='side' if k == 1 else 'low')
        clods(f, cx, k / 3)
        mound(f, cx, k, w=24)
        return
    if k <= 7:  # down and down
        L = Canvas()
        y = (BY + 3, BY + 7, BY + 11, GROUND - 4, GROUND)[k - 3]
        clawd(L, y=y, eyes='angry' if k < 6 else 'happy', la='up' if k == 6 else 'low', ra='up' if k == 6 else 'low')
        f.blit(clip_below(L, GROUND - 2))
        mound(f, cx, 3, w=24)
        clods(f, cx, ((k - 3) % 3) / 3 + 0.1)
        return
    if k <= 9:
        mound(f, cx, (2, 1)[k - 8], w=24)


# --------------------------------------------------------------------------- floats off in a bubble
def out_bubble(f, t, n):
    k = t % n
    if k == 0:
        clawd(f)
        return
    if k <= 3:  # blows a bubble, bigger and bigger
        clawd(f, view='qr', tilt=1, eyes='closed', ra='high')
        r = (2, 5, 9)[k - 1]
        bubble(f, 26 + r // 2, BY + 2 - r // 2, r)
        return
    if k <= 11:
        cy = GROUND - 13 - max(0, k - 5) * 7
        sw = (0, 1, 0, -1)[k % 4]
        clawd(f, x=BX + sw, y=cy - 5, h=10, leg_h=0, la='short', ra='short', top=True, eyes='happy')
        bubble(f, 20 + sw, cy, 13)


# --------------------------------------------------------------------------- off on a skateboard
def out_skate(f, t, n):
    k = t % n
    if k == 0:
        clawd(f)
        return
    if k == 1:  # the board rolls up to its feet
        clawd(f, eyes='normal', lookv=1)
        skateboard(f, 28, GROUND - 1)
        return
    if k <= 3:
        clawd(f, y=BY - 2, view='q2l', leg_h=3, eyes='happy', la='wave' if k == 2 else 'high')
        skateboard(f, BX + 1, GROUND - 1)
        return
    if k <= 8:
        x = BX - (k - 3) * 7
        clawd(f, x=x, y=BY - 2, view='q2l', leg_h=3, eyes='happy', la='high')
        skateboard(f, x + 1, GROUND - 1)
        if k < 8:
            P.speedlines(f, x + 24, BY + 2, k, n=3, length=5, side='r')


# --------------------------------------------------------------------------- boing, gone
def out_spring(f, t, n):
    k = t % n
    if k == 0:
        clawd(f)
        return
    if k == 1:  # up on a spring
        spring(f, 20, GROUND - 4)
        clawd(f, y=BY - 4, leg_h=3, eyes='big')
        return
    if k == 2:  # pressed down...
        spring(f, 20, GROUND - 2)
        clawd(f, x=BX - 1, y=BY - 1, w=18, h=10, leg_h=3, eyes='closed')
        return
    if k <= 5:  # ...and up and away
        spring(f, 20, GROUND - (9, 6, 3)[k - 3])
        if k < 5:
            y = (BY - 14, -14)[k - 3]
            clawd(f, x=BX + 1, y=y, w=14, h=14, leg_h=3, la='up', ra='up', eyes='happy', legs=(1, 1, 1, 1))
        return


# --------------------------------------------------------------------------- off with the moon (night)
def out_moon(f, t, n):
    k = t % n
    if k == 0:
        clawd(f)
        return
    if k <= 9:
        stars(f, k)
    if k <= 3:
        moon(f, 13, -18 + k * 6 - 2)
        clawd(f, lookv=-1, eyes='normal' if k < 3 else 'happy')
        return
    if k == 4:  # grabs on
        moon(f, 13, BY - 18)
        clawd(f, la='up', ra='up', eyes='happy')
        return
    if k <= 9:
        y = BY - (k - 4) * 6
        moon(f, 13, y - 18)
        clawd(f, y=y, la='up', ra='up', eyes='happy', legs=(1, 0, 0, 1), leg_h=4)


# --------------------------------------------------------------------------- now you see it...
def big_hat(f, x, y, crown=15):
    """A magician's top hat big enough to hide it, arms and all: the crown's left side at
    x, the brim two columns wider each way, its row y."""
    f.rect(x, y - crown, 24, crown, 'k')
    f.rect(x, y - 4, 24, 2, 'R')
    f.rect(x - 2, y - 1, 28, 2, 'k')
    f.rect(x + 1, y - crown, 1, crown - 4, 'g')


def out_hat_magic(f, t, n):
    k = t % n
    if k == 0:
        clawd(f)
        return
    if k <= 2:  # the hat comes down over it
        clawd(f, eyes='big' if k == 1 else 'happy')
        big_hat(f, 8, (8, 24)[k - 1] + 12)
        return
    if k <= 4:  # a wand taps the hat
        big_hat(f, 8, GROUND)
        f.line(32, 10 - (k - 3), 27, 16, 'k')
        f.put(32, 9 - (k - 3), 'W')
        if k == 4:
            P.sparkles(f, 0, 4, [(30, 6), (34, 10), (26, 4)])
        return
    if k <= 7:  # up comes the hat: nothing under it
        big_hat(f, 8, GROUND - (6, 18, 30)[k - 5])
        if k == 5:
            P.sparkles(f, 0, 4, [(14, 32), (26, 33), (20, 29)])
        return
    if k == 8:
        f.art(P.PUFF, 18, 2)


add('out_wave_walk', '挥手走远', 'Waving and walking off', out_wave_walk, n=16, dur=beats(16, 120, {0: 150, 1: 220, 2: 220, 3: 220, 4: 220, 5: 120, 15: GONE}))
add('out_box', '钻进纸箱溜走', 'Off in a box', out_box, n=13, dur=beats(13, 140, {0: 150, 1: 220, 4: 260, 7: 200, 8: 200, 12: GONE}))
add('out_manhole', '跳进井盖', 'Down a manhole', out_manhole, n=11, dur=beats(11, 150, {0: 150, 1: 200, 3: 300, 7: 200, 8: 200, 10: GONE}))
add('out_balloon', '抓着气球飘走', 'Up and away on balloons', out_balloon, n=12, dur=beats(12, 160, {0: 150, 1: 220, 3: 220, 11: GONE}))
add('out_rocket', '背上火箭飞走', 'Blasting off', out_rocket, n=13, dur=beats(13, 130, {0: 150, 1: 220, 2: 300, 3: 300, 4: 300, 5: 220, 12: GONE}))
add('out_portal', '跳进传送门', 'Through a portal', out_portal, n=11, dur=beats(11, 140, {0: 150, 3: 300, 4: 200, 5: 200, 10: GONE}))
add('out_shutter', '拉下卷帘门', 'Shutters down', out_shutter, n=12, dur=beats(12, 140, {0: 150, 1: 300, 6: 260, 7: 400, 11: GONE}))
add('out_paper_plane', '折纸飞机飞走', 'Off on a paper plane', out_paper_plane, n=12, dur=beats(12, 140, {0: 150, 1: 220, 2: 220, 3: 220, 4: 260, 5: 200, 11: GONE}))
add('out_curtain', '谢幕', 'Curtain call', out_curtain, n=12, dur=beats(12, 160, {0: 150, 1: 300, 2: 300, 3: 260, 7: 360, 11: GONE}))
add('out_dissolve', '化成星光消散', 'Fading into sparkles', out_dissolve, n=11, dur=beats(11, 140, {0: 150, 1: 220, 2: 220, 3: 220, 10: GONE}))
add('out_sleep_bag', '钻进睡袋', 'Into the sleeping bag', out_sleep_bag, n=12, dur=beats(12, 200, {0: 150, 1: 360, 2: 260, 5: 300, 6: 300, 11: GONE}))
add('out_umbrella', '撑伞乘风飞走', 'Blown away by umbrella', out_umbrella, n=11, dur=beats(11, 140, {0: 150, 1: 200, 2: 300, 3: 200, 10: GONE}))
add('out_dig', '钻进土里', 'Digging down', out_dig, n=11, dur=beats(11, 140, {0: 150, 6: 260, 10: GONE}))
add('out_bubble', '钻进泡泡飘走', 'Floating off in a bubble', out_bubble, n=12, dur=beats(12, 150, {0: 150, 3: 220, 4: 260, 11: GONE}))
add('out_skate', '踩滑板溜走', 'Off on a skateboard', out_skate, n=9, dur=beats(9, 100, {0: 150, 1: 220, 2: 260, 3: 200, 8: GONE}))
add('out_spring', '弹簧弹飞', 'Boing! and gone', out_spring, n=7, dur=beats(7, 110, {0: 150, 1: 220, 2: 260, 6: GONE}))
add('out_moon', '挂着月亮飞走', 'Off with the moon', out_moon, n=11, dur=beats(11, 170, {0: 150, 4: 300, 10: GONE}))
add('out_hat_magic', '魔术帽变没了', 'Vanished under a hat', out_hat_magic, n=10, dur=beats(10, 150, {0: 150, 2: 260, 4: 260, 5: 260, 9: GONE}))
