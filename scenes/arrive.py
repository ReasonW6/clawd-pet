"""Arriving: played once as the pet starts up. Each begins with nothing (or only its prop)
on the screen and ends with Clawd standing in the ordinary front pose, every prop gone, so
that its idle life picks up from there without a jump."""
from engine import Canvas, GROUND, BX, BY, add, clawd, beats, rng
import props as P
from _common import nightcap, land_dust
from _stage import (box, hole, lid, portal, balloons, curtains, moon, sleeping_bag, spring, skateboard,
                    bubble, mound, clods, door, chute, clip_below, big_plane, stars)


def wave_end(f, k, k0):
    """The last beats of an arrival: a wave, then the plain pose."""
    j = k - k0
    clawd(f, eyes='happy' if j < 3 else 'normal', ra='wave' if j in (0, 2) else 'up' if j == 1 else 'side')


def squash(f, eyes='closed'):
    clawd(f, x=BX - 1, y=BY + 2, w=18, h=10, eyes=eyes, leg_h=2)


# --------------------------------------------------------------------------- by parachute
def in_parachute(f, t, n):
    k = t % n
    if k == 0:
        return
    if k <= 7:
        y = -14 + (k - 1) * 5
        sw = (0, 1, 0, -1)[k % 4]
        info = clawd(f, x=BX + 1 + sw, y=y, w=14, h=13, leg_h=4, la='up', ra='up', eyes='happy', legs=(1, 0, 0, 1))
        lx, ly, w = chute(f, 20 + sw, y - 12, 1)
        for (ax, bx) in ((lx, info['x'] - 1), (lx + w - 1, info['x'] + info['w'])):
            f.line(ax, ly, bx, y - 3, 'k')
        return
    if k == 8:
        squash(f, 'happy')
        chute(f, 20, BY - 10, 0.8)
        land_dust(f, BX - 3, BX + 18, 0.3)
        return
    if k == 9:
        chute(f, 11, BY + 3, 0.45)
        clawd(f, eyes='happy', la='high', ra='high')
        return
    if k <= 11:
        for i in range(12):
            f.put(1 + i, GROUND - 1 - (k == 10 and i in (3, 4, 5, 6, 7)), 'R' if i % 3 else 'U')
        clawd(f, eyes='happy')
        return
    wave_end(f, k, 12)


# --------------------------------------------------------------------------- out of a box
def in_box(f, t, n):
    k = t % n
    bx, by = 11, GROUND - 11
    if k <= 4:
        hop = 1 if k in (2, 4) else 0
        box(f, bx, by - hop)
        if k == 4:
            f.art(P.EXCL, bx + 20, by - 6)
        return
    if k <= 6:  # bursting out of the top, arms up
        L = Canvas()
        clawd(L, y=by - 9 + (k - 5) * -1, la='up', ra='up', eyes='big' if k == 5 else 'happy')
        f.blit(clip_below(L, by))
        box(f, bx, by, flaps=1)
        if k == 6:
            P.sparkles(f, 0, 4, [(6, 14), (34, 12), (30, 4)])
        return
    if k == 7:  # out and over the front
        box(f, bx, by, flaps=1)
        clawd(f, x=BX + 1, y=BY - 5, w=14, h=13, leg_h=3, la='up', ra='up', eyes='happy', legs=(1, 1, 1, 1))
        return
    if k == 8:
        box(f, bx, by, flaps=1)
        squash(f, 'happy')
        return
    if k <= 11:  # the box behind it folds flat and is gone
        h = (11, 5, 2)[k - 9]
        if k < 11:
            box(f, bx, GROUND - h, h=h, flaps=1 if k == 9 else 0, tape=False)
        else:
            f.art(P.PUFF, 2, GROUND - 5)
            f.art(P.PUFF, 33, GROUND - 6)
        clawd(f, eyes='normal' if k < 11 else 'blink')
        return
    wave_end(f, k, 12)


# --------------------------------------------------------------------------- up out of a manhole
def in_manhole(f, t, n):
    k = t % n
    cx = 20
    if k == 0:
        hole(f, cx, 8)
        return
    if k <= 3:
        hole(f, cx, 18)
        L = Canvas()
        if k == 3:
            clawd(L, y=GROUND - 3, eyes='normal')
            f.blit(clip_below(L, GROUND))
        lid(f, cx, GROUND - 2 - (0, 0, 1, 3)[k])
        return
    if k <= 6:  # the lid slid aside; it looks round
        hole(f, cx, 18)
        lid(f, 6, GROUND - 8, edge=True)
        L = Canvas()
        clawd(L, y=GROUND - 6, look=(0, -1, 1)[k - 4], eyes='normal')
        f.blit(clip_below(L, GROUND))
        return
    if k == 7:  # climbing out
        hole(f, cx, 18)
        lid(f, 6, GROUND - 8, edge=True)
        L = Canvas()
        clawd(L, y=GROUND - 11, la='low', ra='low', eyes='squint')
        f.blit(clip_below(L, GROUND))
        return
    if k == 8:
        hole(f, cx, 18)
        lid(f, 6, GROUND - 8, edge=True)
        clawd(f, x=BX + 1, y=BY - 5, w=14, h=13, leg_h=3, la='up', ra='up', eyes='happy', legs=(1, 1, 1, 1))
        return
    if k == 9:
        hole(f, cx, 18)
        lid(f, 6, GROUND - 8, edge=True)
        squash(f, 'happy')
        return
    if k <= 11:  # puts the lid back
        hole(f, cx, 18)
        if k == 10:
            lid(f, 10, GROUND - 6, edge=True)
        else:
            lid(f, cx, GROUND - 2)
        clawd(f, view='ql' if k == 10 else 'front', la='reach' if k == 10 else 'side', eyes='normal')
        return
    if k == 12:
        hole(f, cx, 8)
        clawd(f, eyes='normal', lookv=1)
        return
    wave_end(f, k, 13)


# --------------------------------------------------------------------------- hatching
def egg(f, cx, top, h=18, w=14, cracked=0, top_off=False):
    """A big cream egg with pale spots, standing on the floor."""
    for i in range(h):
        y = top + i
        if top_off and i < 6:
            continue
        frac = (i + 0.5) / h
        rw = int(w * (1 - (2 * frac - 1.15) ** 2) ** 0.5) if (2 * frac - 1.15) ** 2 < 1 else 2
        rw = max(2, rw)
        f.rect(cx - rw // 2, y, rw, 1, 'T')
    for (dx, dy) in ((-3, 5), (2, 9), (-4, 12), (3, 14)):
        if not (top_off and dy < 6):
            f.put(cx + dx, top + dy, 'y')
    if cracked:
        for j in range(cracked * 4):
            f.put(cx - 6 + j, top + 6 + (j % 2), 'n')


def in_egg(f, t, n):
    k = t % n
    cx, top = 20, GROUND - 18
    if k <= 4:
        wob = (0, -1, 1, 0, 1)[k]
        L = Canvas()
        egg(L, cx, top, cracked=(0, 0, 1, 2, 3)[k])
        f.blit(L.shift(wob, 0))
        return
    if k == 5:  # the top pops off; eyes in the shell
        L = Canvas()
        clawd(L, y=top + 2, eyes='big')
        f.blit(clip_below(L, top + 6))
        egg(f, cx, top, top_off=True)
        f.art(['.TTTT.', 'TTyTTT', 'TTTTTT'], cx - 3, top - 7)
        return
    if k <= 8:  # climbs up and out, shell cap on its head
        y = (top + 1, top - 1, BY - 6)[k - 6]
        L = Canvas()
        info = clawd(L, y=y, eyes='happy', la='up' if k == 7 else 'side', ra='up' if k == 7 else 'side')
        if k < 8:
            f.blit(clip_below(L, top + 6))
        egg(f, cx, top, top_off=True)
        if k == 8:
            f.blit(L)
        f.art(['.TTTT.', 'TTyTTT', 'TTTTTT'], int(info['head'][0]) - 3, y - 3)
        return
    if k == 9:  # landed in front; the shell behind breaks up
        squash(f, 'happy')
        f.art(['.TTTT.', 'TTyTTT', 'TTTTTT'], cx - 3, BY - 1)
        for (x, y) in ((4, GROUND - 3), (33, GROUND - 4), (7, GROUND - 6), (31, GROUND - 2)):
            f.rect(x, y, 2, 2, 'T')
        return
    if k <= 11:  # shakes the cap off its head
        info = clawd(f, eyes='squint' if k == 10 else 'normal', look=(-1, 1)[k - 10])
        f.art(['.TTTT.', 'TTyTTT', 'TTTTTT'], cx - 3 + (6 if k == 11 else 0), BY - 3 + (5 if k == 11 else 0))
        return
    if k == 12:
        clawd(f, eyes='happy')
        f.art(P.PUFF_S, 30, GROUND - 3)
        return
    wave_end(f, k, 13)


# --------------------------------------------------------------------------- beamed down
def beamed(f, k, j0, j1):
    """The light from above, from frame j0 to j1."""
    w = (1, 6, 14, 14, 14, 14, 14, 14, 14, 8, 2)[min(10, max(0, k - j0))]
    if j0 <= k <= j1:
        f.rect(20 - w // 2, 0, w, GROUND, 'S')
        f.rect(20 - max(1, w // 4), 0, max(1, w // 2), GROUND, 'C')


def in_beam(f, t, n):
    k = t % n
    if k == 0:
        return
    beamed(f, k, 1, 10)
    if 4 <= k <= 10:
        L = Canvas()
        clawd(L, eyes='closed' if k < 9 else 'big')
        reveal = (BY + 3, BY + 7, BY + 11, GROUND, GROUND, GROUND, GROUND)[k - 4]
        f.blit(clip_below(L, reveal))
        if reveal < GROUND:
            f.rect(BX - 2, reveal, 20, 1, 'C')
    if k == 11:
        clawd(f, eyes='blink')
        P.sparkles(f, 0, 4, [(17, 4), (24, 10), (15, 16)])
        return
    if k >= 12:
        wave_end(f, k, 12)


# --------------------------------------------------------------------------- through a door
def in_door(f, t, n):
    k = t % n
    dx = 14
    if k == 0:
        f.box(dx - 1, GROUND - 23, 13, 23, 'G')
        return
    if k <= 5:
        door(f, dx, (0, 0, 0.3, 0.7, 1)[k - 1])
        if k >= 4:
            f.rect(dx + 3 + (1 if k == 5 else 0), GROUND - 16, 2, 2, 'K')
            f.rect(dx + 7 + (1 if k == 5 else 0), GROUND - 16, 2, 2, 'K')
        return
    if k <= 7:  # steps out of the doorway, towards us
        door(f, dx, 1)
        clawd(f, y=BY + (1 if k == 6 else 0), eyes='happy', legs=(1, 0, 1, 0) if k == 6 else (0, 0, 0, 0))
        return
    if k <= 9:  # turns and shuts it
        door(f, dx, 0.5 if k == 8 else 0)
        clawd(f, view='qr' if k == 8 else 'front', ra='reach' if k == 8 else 'side', eyes='normal')
        return
    if k == 10:  # the door is gone in a puff
        f.art(P.PUFF, 14, GROUND - 22)
        f.art(P.PUFF, 22, GROUND - 26)
        clawd(f, eyes='big')
        return
    wave_end(f, k, 11)


# --------------------------------------------------------------------------- floating down on balloons
def in_balloon(f, t, n):
    k = t % n
    if k == 0:
        return
    if k <= 7:
        y = -12 + (k - 1) * 5 if k < 7 else BY - 2
        info = clawd(f, y=y, ra='up', eyes='happy', legs=(1, 0, 0, 1) if k % 2 else (0, 1, 1, 0))
        balloons(f, info['rh'], t=k)
        return
    if k == 8:
        info = clawd(f, ra='up', eyes='happy')
        balloons(f, info['rh'], t=k)
        return
    if k <= 11:  # lets go: up they go; it watches them go
        info = clawd(f, lookv=-1, eyes='normal', ra='wave' if k % 2 else 'up')
        balloons(f, (info['rh'][0], info['rh'][1]), t=k, rise=(k - 8) * 9)
        return
    wave_end(f, k, 12)


# --------------------------------------------------------------------------- on a skateboard
def in_skate(f, t, n):
    k = t % n
    if k == 0:
        return
    if k <= 5:
        x = -16 + (k - 1) * 6
        clawd(f, x=x, y=BY - 2, view='q2r', leg_h=3, eyes='happy', la='high', ra='side')
        skateboard(f, x + 1, GROUND - 1)
        P.speedlines(f, x - 1, BY + 2, k, n=3, length=5, side='l')
        return
    if k == 6:  # brakes: leans back, board scraping
        clawd(f, x=BX - 1, y=BY - 2, view='q2r', leg_h=3, eyes='squint', la='high', ra='high')
        skateboard(f, BX, GROUND - 1)
        f.rect(BX - 3, GROUND, 3, 1, 'L')
        return
    if k == 7:  # kicks the board up
        clawd(f, y=BY - 3, view='qr', eyes='happy')
        skateboard(f, BX + 15, GROUND - 6)
        return
    if k == 8:  # catches it and tosses it off behind
        info = clawd(f, eyes='happy', ra='up')
        f.rect(int(info['rh'][0]) + 1, BY - 8, 1, 12, 'n')
        return
    if k == 9:
        clawd(f, eyes='normal', ra='side')
        f.rect(33, 4, 5, 1, 'n')
        return
    wave_end(f, k, 10)


# --------------------------------------------------------------------------- through a portal
def in_portal(f, t, n):
    k = t % n
    cx, cy = 20, GROUND - 12
    size = (0.2, 0.5, 0.8, 1, 1, 1, 1, 0.6, 0.3, 0)[min(k, 9)]
    portal(f, cx, cy, size, t)
    if k == 4:  # stepping out: only what is through the opening shows
        L = Canvas()
        clawd(L, eyes='big', legs=(1, 0, 1, 0))
        for y in range(L.h):
            for x in range(L.w):
                if L.px[y][x] is not None and ((x - cx) / 7) ** 2 + ((y - cy) / 11) ** 2 > 1:
                    L.px[y][x] = None
        f.blit(L)
    elif 5 <= k <= 8:
        clawd(f, eyes='big' if k == 5 else 'normal', look=(0, 0, -1, 1)[k - 5])
    elif k == 9:
        clawd(f, eyes='normal')
        P.sparkles(f, 0, 4, [(13, 18), (27, 20), (20, 12)])
    elif k >= 10:
        wave_end(f, k, 10)


# --------------------------------------------------------------------------- on stage
def in_curtain(f, t, n):
    k = t % n
    if k <= 1:
        curtains(f, 1)
        return
    if k <= 5:
        clawd(f, la='up', ra='up', eyes='happy')
        curtains(f, (0.75, 0.5, 0.25, 0)[k - 2])
        return
    if k <= 7:  # a bow
        clawd(f, y=BY + 1, h=11, top=True, eyes='closed', la='low', ra='low')
        curtains(f, 0)
        return
    if k == 8:
        clawd(f, la='up', ra='up', eyes='happy')
        f.rect(0, 0, 40, 1, 'm')
        P.sparkles(f, 0, 4, [(6, 16), (33, 14), (20, 6)])
        return
    wave_end(f, k, 9)


# --------------------------------------------------------------------------- dug up out of the ground
def in_dig(f, t, n):
    k = t % n
    cx = 20
    if k <= 2:
        mound(f, cx, k + 1)
        clods(f, cx, k / 3 + 0.2)
        return
    if k <= 6:  # head through, a look round, a shake, climbing out
        y = (GROUND - 3, GROUND - 6, GROUND - 6, GROUND - 10)[k - 3]
        L = Canvas()
        clawd(L, y=y, eyes='squint' if k == 5 else 'normal', look=(0, 0, 0, 0)[k - 3], la='low' if k == 6 else 'side', ra='low' if k == 6 else 'side')
        f.blit(clip_below(L, GROUND - 2))
        mound(f, cx, 4, w=22)
        if k == 5:
            clods(f, cx, 0.5)
        return
    if k == 7:
        mound(f, cx, 4, w=22)
        clawd(f, x=BX + 1, y=BY - 5, w=14, h=13, leg_h=3, la='up', ra='up', eyes='happy', legs=(1, 1, 1, 1))
        return
    if k == 8:
        mound(f, cx, 3, w=22)
        squash(f, 'happy')
        return
    if k == 9:  # shakes the earth off
        clawd(f, x=BX + (k % 2), eyes='squint')
        clods(f, cx, 0.35)
        return
    if k <= 11:
        mound(f, cx, (2, 1)[k - 10], w=22)
        clawd(f, eyes='normal', lookv=1)
        return
    wave_end(f, k, 12)


# --------------------------------------------------------------------------- inside a soap bubble
def in_bubble(f, t, n):
    k = t % n
    if k == 0:
        return
    if k <= 8:
        cy = -8 + (k - 1) * 4 if k < 8 else GROUND - 13
        sw = (0, 1, 0, -1)[k % 4]
        clawd(f, x=BX + sw, y=cy - 5, h=10, leg_h=0, la='short', ra='short', top=True, eyes='happy')
        bubble(f, 20 + sw, cy, 13)
        return
    if k == 9:  # pop
        clawd(f, y=BY - 1, eyes='big', la='up', ra='up', leg_h=3)
        for (x, y) in ((6, 16), (34, 18), (8, 32), (32, 31), (20, 9), (12, 10), (28, 10)):
            f.put(x, y, 'L')
        return
    if k == 10:
        squash(f, 'happy')
        return
    wave_end(f, k, 11)


# --------------------------------------------------------------------------- loading...
def in_loading(f, t, n):
    k = t % n
    bx, by, bw = 8, 6, 24
    if k <= 7:
        f.box(bx, by, bw, 5, 'g')
        fill = (0, 0, 0.2, 0.45, 0.6, 0.85, 1, 1)[k]
        f.rect(bx + 1, by + 1, int((bw - 2) * fill), 3, 'E')
        if k == 7:
            f.text_c('OK', 20, by + 7, 'E')
        if k == 0:
            f.rect(bx, by, bw, 5, None)
        return
    L = Canvas()
    clawd(L, eyes='normal')
    if k <= 11:  # it comes together a block at a time
        r = rng(9)
        blocks = [(x, y) for y in range(BY - 3, GROUND + 1, 4) for x in range(BX - 4, BX + 21, 4)]
        r.shuffle(blocks)
        show = blocks[:int(len(blocks) * (k - 7) / 4)]
        for y in range(L.h):
            for x in range(L.w):
                if L.px[y][x] is not None and not any(bx0 <= x < bx0 + 4 and by0 <= y < by0 + 4 for (bx0, by0) in show):
                    L.px[y][x] = None
        f.box(bx, by, bw, 5, 'g')
        f.rect(bx + 1, by + 1, bw - 2, 3, 'E')
        f.blit(L)
        return
    if k == 12:
        clawd(f, eyes='blink')
        return
    wave_end(f, k, 13)


# --------------------------------------------------------------------------- on a paper plane
def in_paper_plane(f, t, n):
    k = t % n
    if k == 0:
        return
    if k <= 5:  # gliding in from the right, coming down
        x, y = 40 - (k - 1) * 6, 4 + (k - 1) * 3
        clawd(f, x=x + 4, y=y - 7, h=10, leg_h=0, eyes='happy', la='up' if k % 2 else 'high', ra='side')
        big_plane(f, x, y + 3)
        return
    if k == 6:  # hops off
        clawd(f, x=BX + 1, y=BY - 4, w=14, h=13, leg_h=3, la='up', ra='up', eyes='happy', legs=(1, 1, 1, 1))
        big_plane(f, -2, 22)
        return
    if k == 7:
        squash(f, 'happy')
        big_plane(f, -14, 16)
        return
    if k <= 9:  # waves it off
        clawd(f, view='ql', la='wave' if k == 8 else 'up', eyes='happy')
        if k == 8:
            big_plane(f, -22, 10)
        return
    wave_end(f, k, 10)


# --------------------------------------------------------------------------- out of a sleeping bag (morning)
def in_wake_bag(f, t, n):
    k = t % n
    bx, by = 10, GROUND - 16
    if k <= 5:  # the bag lies there; something stirs inside
        wig = (0, 0, 1, 0, -1, 0)[k]
        L = Canvas()
        info = clawd(L, y=by + 2, eyes='closed' if k < 3 else 'blink' if k == 3 else 'normal', la='none', ra='none')
        if k < 3:
            nightcap(L, info)
        sleeping_bag(L, bx, by + 6, w=20, h=10, zip_=1 if k < 5 else 0.4)
        f.blit(L.shift(wig, 0))
        if k < 3:
            f.art(['KK', '.K', 'KK'], 31, by - 2 - k, cmap={'K': 'B'})
        return
    if k <= 7:  # out it pops into a big stretch, the bag round its feet
        sleeping_bag(f, bx, GROUND - 5, w=20, h=5, zip_=0)
        clawd(f, x=BX + 1, y=BY - 4 - (k - 6), w=14, h=15, la='up', ra='up', eyes='closed', leg_h=2)
        return
    if k == 8:
        sleeping_bag(f, bx, GROUND - 5, w=20, h=5, zip_=0)
        clawd(f, eyes='happy')
        return
    if k <= 10:  # rolls the bag up and tosses it off
        if k == 9:
            f.rect(28, GROUND - 4, 6, 4, 'B')
            f.rect(29, GROUND - 3, 4, 2, 'V')
        else:
            f.rect(35, 4, 4, 3, 'B')
        clawd(f, eyes='normal', view='qr' if k == 9 else 'front', la='reach' if k == 9 else 'side')
        return
    wave_end(f, k, 11)


# --------------------------------------------------------------------------- hanging from the moon (night)
def in_moon(f, t, n):
    k = t % n
    if k <= 10:
        stars(f, k)
    if k <= 6:  # comes down hanging from the tip of the moon
        y = -14 + k * 5
        moon(f, 13, y - 16)
        clawd(f, y=y, la='up', ra='up', eyes='happy' if k > 1 else 'closed', legs=(1, 0, 0, 1), leg_h=4)
        return
    if k == 7:  # feet down, lets go
        moon(f, 13, BY - 18)
        clawd(f, la='up', ra='up', eyes='happy')
        return
    if k <= 10:  # the moon goes back up
        moon(f, 13, BY - 18 - (k - 7) * 8)
        clawd(f, lookv=-1, eyes='normal', ra='wave' if k % 2 else 'up')
        return
    wave_end(f, k, 11)


# --------------------------------------------------------------------------- boing, up from below
def in_spring(f, t, n):
    k = t % n
    if k == 0:
        spring(f, 20, GROUND - 2, GROUND + 3)
        return
    if k <= 4:
        y = (32, 16, 7, 6)[k - 1]
        if k <= 2:
            spring(f, 20, GROUND - 8 + k * 2, GROUND + 3)
        clawd(f, x=BX + 1, y=y, w=14, h=14, leg_h=3, la='up', ra='up', eyes='happy', legs=(1, 1, 1, 1))
        return
    if k == 5:
        clawd(f, y=BY - 6, eyes='big', legs=(1, 1, 1, 1))
        return
    if k == 6:
        squash(f, 'happy')
        land_dust(f, BX - 3, BX + 18, 0.4)
        return
    wave_end(f, k, 7)


# --------------------------------------------------------------------------- a peek round the side, then hello
def in_peek_hi(f, t, n):
    k = t % n
    if k == 0:
        return
    if k <= 5:  # leans in from the right edge, looks about, spots you
        x = (37, 33, 33, 33, 33)[k - 1]
        info = clawd(f, x=x, view='q2l', eyes='big' if k == 5 else 'normal', look=(0, 0, -1, 1, 0)[k - 1])
        if k == 5:
            f.art(P.EXCL, 34, info['y'] - 7)
        return
    if k <= 7:  # hops in
        clawd(f, x=(26, 17)[k - 6], y=BY - (4 if k == 6 else 0), view='q2l', eyes='happy', legs=(1, 1, 1, 1) if k == 6 else (0, 0, 0, 0))
        return
    if k == 8:
        clawd(f, view='ql', eyes='happy')
        return
    if k <= 11:
        info = clawd(f, eyes='happy', ra='wave' if k % 2 else 'up')
        P.say(f, info, 'HI')
        return
    clawd(f, eyes='blink' if k == 12 else 'normal')


add('in_parachute', '跳伞降落登场', 'Arriving by parachute', in_parachute, n=16, dur=beats(16, 140, {0: 200, 8: 220, 9: 160, 11: 220}))
add('in_box', '从纸箱里蹦出来', 'Out of a box', in_box, n=16, dur=beats(16, 140, {0: 300, 1: 200, 3: 200, 4: 260, 5: 160, 6: 360, 8: 160, 11: 200}))
add('in_manhole', '从井盖里钻出来', 'Up out of a manhole', in_manhole, n=17, dur=beats(17, 150, {0: 120, 1: 250, 3: 260, 4: 200, 5: 260, 6: 260, 9: 160, 12: 200}))
add('in_egg', '破壳而出', 'Hatching', in_egg, n=17, dur=beats(17, 140, {0: 300, 1: 160, 2: 160, 3: 260, 4: 200, 5: 360, 7: 200, 9: 200, 11: 200}))
add('in_beam', '光柱传送下来', 'Beamed down', in_beam, n=16, dur=beats(16, 110, {0: 200, 3: 160, 9: 160, 11: 260}))
add('in_door', '推门进来', 'Through a door', in_door, n=15, dur=beats(15, 150, {0: 200, 1: 250, 2: 260, 5: 260, 7: 200, 9: 200, 10: 260}))
add('in_balloon', '抓着气球飘下来', 'Floating down on balloons', in_balloon, n=16, dur=beats(16, 150, {0: 200, 8: 260, 11: 200}))
add('in_skate', '踩着滑板溜进来', 'Rolling in on a skateboard', in_skate, n=14, dur=beats(14, 100, {0: 200, 6: 200, 7: 160, 8: 260, 9: 160}))
add('in_portal', '穿过传送门', 'Through a portal', in_portal, n=14, dur=beats(14, 130, {3: 200, 4: 200, 5: 260, 9: 200}))
add('in_curtain', '拉开幕布登场', 'Curtain up', in_curtain, n=13, dur=beats(13, 150, {0: 300, 1: 300, 5: 200, 6: 360, 7: 200, 8: 300}))
add('in_dig', '从土里钻出来', 'Digging up out of the ground', in_dig, n=16, dur=beats(16, 140, {3: 200, 4: 260, 5: 200, 8: 160}))
add('in_bubble', '坐着泡泡落下来', 'Down in a bubble', in_bubble, n=15, dur=beats(15, 150, {0: 200, 8: 260, 9: 200, 10: 160}))
add('in_loading', '加载完成登场', 'Loading complete', in_loading, n=17, dur=beats(17, 130, {0: 200, 1: 200, 7: 360, 11: 200, 12: 200}))
add('in_paper_plane', '坐纸飞机飞来', 'Arriving on a paper plane', in_paper_plane, n=14, dur=beats(14, 130, {0: 200, 6: 160, 7: 160, 8: 200, 9: 200}))
add('in_wake_bag', '钻出睡袋', 'Out of the sleeping bag', in_wake_bag, n=15, dur=beats(15, 180, {0: 300, 3: 260, 5: 200, 6: 200, 7: 360, 8: 200}))
add('in_moon', '挂着月亮降下来', 'Down from the moon', in_moon, n=15, dur=beats(15, 160, {0: 200, 7: 300, 10: 200}))
add('in_spring', '弹簧弹上来', 'Boing! up from below', in_spring, n=11, dur=beats(11, 110, {0: 200, 3: 160, 4: 160, 6: 200}))
add('in_peek_hi', '探头进来打招呼', 'A peek, then hello', in_peek_hi, n=14, dur=beats(14, 150, {0: 200, 1: 200, 3: 260, 4: 260, 5: 300, 8: 160, 13: 260}))
