"""More of Claude Code's moments, so a state it meets often is not always the same one."""
from engine import GROUND, BX, BY, add, clawd, beats
import props as P
from _stage import door, plane


def perm_knock(f, t, n):
    """Knocks on the door, knock knock, then turns to us: may I? And back to the door."""
    k = t % n
    door(f, 29, 0.0, w=10, h=24)
    if k == 11:  # turning back to the door before knocking again
        clawd(f, x=8, view='q2r', eyes='normal')
        return
    if k < 8:
        rap = k % 2 == 0
        clawd(f, x=8, view='q2r', ra='reach' if rap else 'high', eyes='normal')
        if rap and k % 4 == 0:
            for (x, y) in ((27, 20), (26, 23), (27, 26)):
                f.put(x, y, 'K')
        if k in (0, 4):
            f.text('KNOCK', 1, 4, 'G')
        return
    clawd(f, x=8, view='qr', la='front', ra='front', eyes='big', look=-1, y=BY - (k % 2))
    f.art(P.QMARK, 13, BY - 8)


def ask_hand(f, t, n):
    """Puts a hand up high, on tiptoe, waving it to be picked."""
    k = t % n
    tip = k % 4 in (1, 2)
    info = clawd(f, y=BY - (1 if tip else 0), leg_h=4 if tip else 3, ra='up', la='side', eyes='big', look=1 if k % 8 < 4 else 0)
    hx, hy = info['rh']
    f.art(P.QMARK, 30, 6 - (k % 2))
    if tip:
        f.put(int(hx) + 3, int(hy) - 1, 'L')
        f.put(int(hx) - 3, int(hy), 'L')


def wait_watch(f, t, n):
    """Checks the watch on its wrist, taps a foot, checks again, looks at us."""
    k = t % n
    look_at = k % 12 in (2, 3, 4, 8, 9)
    tap = k % 2 == 1
    clawd(f, la='front' if look_at else 'side', eyes='focus' if look_at else 'normal', lookv=1 if look_at else 0,
          look=-1 if k % 12 in (6, 7) else 0, legs=(0, 0, 0, 1) if tap else (0, 0, 0, 0))
    wx, wy = (BX + 6, BY + 6) if look_at else (BX - 4, BY + 6)
    f.rect(wx, wy, 3, 3, 'k')
    f.put(wx + 1, wy + 1, 'W')
    if k % 12 in (10, 11):
        f.art(P.SWEAT, 30, BY)
    if tap:
        f.put(26, GROUND - 1, 'L')


def compact_suitcase(f, t, n):
    """Clothes everywhere out of the case: it sits on the lid, bounces, and clicks it shut."""
    k = t % n
    shut = k >= 9
    gap = 0 if shut else (3, 2, 3, 1, 2, 1, 2, 1, 1)[k]
    x, y = 8, GROUND - 7
    f.rect(x, y, 24, 7, 'N')
    f.rect(x, y + 3, 24, 1, 'n')
    f.rect(x + 10, y - 1, 4, 1, 'k')
    if not shut:
        f.rect(x + 1, y - gap, 22, gap, 'w')
        for (dx, c) in ((2, 'R'), (8, 'B'), (15, 'E'), (20, 'P')):
            f.rect(x + dx, y - gap - 1 + (dx % 2), 3, 2, c)
    f.rect(x, y - gap - 2, 24, 2, 'N')
    if not shut:
        bounce = k % 2
        clawd(f, x=12, y=y - gap - 2 - 15 + bounce, h=12 - bounce, leg_h=3, eyes='squint' if bounce else 'focus', la='high', ra='high')
        return
    f.rect(x + 3, y - 1, 2, 1, 'Y')
    f.rect(x + 19, y - 1, 2, 1, 'Y')
    clawd(f, x=12, y=y - 2 - 15, eyes='happy', ra='up' if k % 2 else 'side')
    if k == 9:
        f.text('CLICK', 9, 3, 'G')


WALKIE = ['.k..', '.k..', 'kkkk', 'kGGk', 'kkkk', 'kRkk', 'kkkk']


def squad_walkie(f, t, n):
    """Radios the subagents out in the field; tiny ones out there wave back."""
    k = t % n
    talk = k % 8 < 4
    info = clawd(f, x=4, view='qr', ra='high', eyes='focus' if talk else 'normal', look=1)
    hx, hy = info['rh']
    f.art(WALKIE, int(hx) - 1, int(hy) - 6)
    if talk:
        P.speech(f, 22, 3, 12, 7, c='B', tail='left', text='...' if k % 2 else 'OK?')
    for i, mx in enumerate((26, 33)):
        hop = (k + i * 2) % 4 == 0
        f.rect(mx, GROUND - 5 - hop, 5, 4, 'O')
        f.put(mx + 1, GROUND - 4 - hop, 'K')
        f.put(mx + 3, GROUND - 4 - hop, 'K')
        f.rect(mx, GROUND - 1, 1, 1, 'O')
        f.rect(mx + 4, GROUND - 1, 1, 1, 'O')
        if not talk and (k + i) % 2:
            f.put(mx + 5, GROUND - 7 - hop, 'O')


def think_pace(f, t, n):
    """Paces up and down with a hand at its chin, thinking it over."""
    k = t % n
    path = (0, 2, 4, 6, 8, 8, 6, 4, 2, 0, 0, 0)
    x = 6 + path[k]
    right = k < 5
    turn = k in (5, 10, 11)
    step = k % 2
    clawd(f, x=x, view='front' if turn else ('q2r' if right else 'q2l'), la='chin' if turn else 'side',
          ra='side', eyes='focus' if not turn else 'normal', lookv=-1 if turn else 0,
          legs=(1, 0, 1, 0) if step and not turn else (0, 0, 0, 0))
    if turn:
        P.dots_bubble(f, {'head': (x + 8, BY), 'x': x, 'y': BY, 'w': 16}, k)


def quota_jar(f, t, n):
    """The coin jar is nearly empty: it tips it up and shakes; one coin falls out. Uh oh."""
    k = t % n
    if k < 4:
        clawd(f, la='mid', ra='mid', eyes='normal', lookv=1)
        f.rrect(16, BY + 3, 8, 9, 'S')
        f.rect(17, BY + 2, 6, 1, 'G')
        f.art(['.UUU.', 'UYUYU', '.UUU.'], 18, BY + 9)
        return
    shake = k % 2
    clawd(f, la='up', ra='up', eyes='worried', y=BY + shake, h=12 - shake, lookv=-1)
    f.rrect(15 + shake, 10, 10, 8, 'S')
    f.rect(25 + shake, 11, 1, 6, 'G')
    if k >= 7:
        cx = 27 + min(k - 7, 2) * 2
        cy = min(GROUND - 3, 12 + (k - 7) * 6)
        f.art(['.UUU.', 'UYUYU', '.UUU.'], cx, cy)
    if k >= 10:
        f.art(P.SWEAT, 8, BY - 2)


def api_unplug(f, t, n):
    """Pop: the plug falls out of the wall, all goes dark; it plugs it back in, phew."""
    k = t % n
    f.rect(34, 20, 5, 7, 'w')
    f.rect(35, 22, 1, 2, 'k')
    f.rect(37, 22, 1, 2, 'k')
    out = 2 <= k < 9
    if out:
        f.line(26, GROUND - 1, 31, GROUND - 1, 'k')
        f.rect(31, GROUND - 3, 3, 2, 'g')
        if k == 2:
            P.sparkles(f, 0, 1, [(33, 21)], glyphs=(P.SPARK,))
    else:
        f.line(26, GROUND - 1, 31, GROUND - 1, 'k')
        f.line(31, GROUND - 1, 33, 24, 'k')
        f.rect(33, 22, 2, 3, 'g')
    if k < 2:
        clawd(f, x=6, la='mid', ra='mid', eyes='focus', lookv=1)
        f.rect(10, BY + 7, 12, 4, 'g')
        f.rect(11, BY + 8, 10, 2, 'B')
    elif k < 5:
        clawd(f, x=6, la='up', ra='up', eyes='big', look=1)
        f.rect(10, BY + 7, 12, 4, 'g')
        f.rect(11, BY + 8, 10, 2, 'k')
        if k == 2:
            f.art(P.EXCL, 20, 6)
    elif k < 9:
        clawd(f, x=12 + min(k - 5, 2) * 2, view='q2r', ra='reach' if k >= 7 else 'side', eyes='focus', legs=(1, 0, 1, 0) if k % 2 else (0, 0, 0, 0))
    else:
        clawd(f, x=12, view='qr' if k < 11 else 'front', eyes='happy', ra='side')
        if k >= 11:
            f.art(P.SWEAT, 10, BY + 1)


def clear_board(f, t, n):
    """Wipes the whiteboard clean in big sweeps, steps back: all fresh."""
    k = t % n
    f.rect(3, 4, 34, 18, 'G')
    f.rect(4, 5, 32, 16, 'W')
    wiped = min(32, k * 4)
    for (y, x0, w, c) in ((7, 6, 20, 'B'), (10, 8, 24, 'k'), (13, 6, 14, 'R'), (16, 10, 22, 'k'), (18, 6, 9, 'E')):
        if x0 + w > 4 + wiped:
            f.rect(max(x0, 4 + wiped), y, x0 + w - max(x0, 4 + wiped), 1, c)
    if k < 8:
        ex = 4 + wiped
        info = clawd(f, x=min(24, ex - 6), view='qr', ra='up', eyes='focus', lookv=-1)
        hx, hy = info['rh']
        f.rect(int(hx) - 2, int(hy) - 3, 5, 3, 'b')
        f.rect(int(hx) - 2, int(hy) - 1, 5, 1, 'w')
    else:
        clawd(f, x=BX, eyes='happy', ra='up' if k % 2 else 'side', la='side')
        if k >= 10:
            P.sparkles(f, k, 4, [(10, 9), (30, 14)])


def test_checklist(f, t, n):
    """Ticks off the list, box by box, all green, and gives a little hop."""
    k = t % n
    f.rect(22, 9, 14, 20, 'N')
    f.rect(23, 11, 12, 17, 'W')
    f.rect(26, 8, 6, 2, 'G')
    ticks = min(4, k // 2)
    for i in range(4):
        y = 13 + i * 4
        f.rect(24, y, 3, 3, 'G')
        f.rect(28, y + 1, 6, 1, 'L')
        if i < ticks:
            f.put(24, y + 1, 'E')
            f.put(25, y + 2, 'E')
            f.put(26, y, 'E')
    if k < 8:
        info = clawd(f, x=4, view='q2r', ra='reach' if k % 2 else 'mid', eyes='focus')
        f.art(P.ITEMS['pencil'][0], int(info['rh'][0]) - 1, int(info['rh'][1]) - 4)
    else:
        hop = k % 2 == 0
        clawd(f, x=4, y=BY - (2 if hop else 0), view='qr', eyes='happy', la='up', ra='up', legs=(1, 1, 1, 1) if hop else (0, 0, 0, 0))


def stamp_ok(f, t, n):
    """Thump: stamps the paper OK in green, holds it up to show. The stamp is in its right
    hand, the paper at that end of the desk."""
    k = t % n

    def stamp(gx, gy):  # the handle in its hand at (gx, gy), the rubber below
        f.rect(gx - 1, gy - 2, 2, 3, 'n')
        f.rect(gx - 3, gy + 1, 6, 2, 'N')
        f.rect(gx - 3, gy + 3, 6, 1, 'E')

    if k < 6:
        up = k in (0, 1, 2)
        clawd(f, ra='up' if up else 'mid', eyes='focus', look=1, lookv=1)
        if up:
            stamp(30, 18)
        else:
            stamp(32, 22)
    else:
        clawd(f, la='up', ra='up', eyes='happy')
        f.rect(10, 9, 20, 9, 'W')
        f.rect(10, 9, 20, 1, 'G')
        f.text('OK', 17, 11, 'E')
    f.rect(4, 27, 32, 2, 'N')
    f.rect(4, 28, 32, 1, 'n')
    f.rect(6, 29, 2, 7, 'n')
    f.rect(32, 29, 2, 7, 'n')
    if k < 6:
        f.rect(28, 26, 8, 1, 'W')
        if k >= 4:
            f.rect(29, 26, 6, 1, 'E')
    if k == 3:
        for (x, y) in ((27, 24), (36, 24)):
            f.put(x, y, 'L')


TOOLBOX = ['..kkkkkk..', '..k....k..', 'RRRRRRRRRR', 'RRRRRRRRRR', 'RRRRYYRRRR', 'RRRRRRRRRR', 'RRRRRRRRRR']


def denied_pack(f, t, n):
    """Not this time, then: puts the wrench back in the box, closes it with a sigh."""
    k = t % n
    f.art(TOOLBOX, 26, GROUND - 7)
    if k < 6:
        info = clawd(f, x=6, view='q2r', ra='reach' if k >= 3 else 'high', eyes='sad', lookv=1)
        if k < 5:
            P.hold(f, info, 'wrench', dy=-1 if k < 3 else 2)
        return
    clawd(f, x=6, view='front', la='side', ra='side', eyes='sad' if k < 10 else 'closed', y=BY + (1 if k >= 10 else 0), h=12 - (1 if k >= 10 else 0))
    if k >= 10:
        f.art(['.LL', 'LLL'], 2, BY + 2)


def plan_go(f, t, n):
    """Plan approved: on goes the hard hat, a fist in the air, off to work."""
    k = t % n
    if k < 4:
        info = clawd(f, la='up', ra='up', eyes='focus')
        f.art(['..UUUUUU..', '.UUUUUUUU.', 'UUUUUUUUUU', 'YYYYYYYYYY'], 15, 2 + k * 3)
        return
    info = clawd(f, ra='up' if k % 4 < 2 else 'high', eyes='angry' if k < 8 else 'happy', y=BY - (1 if k % 4 == 0 else 0))
    P.hat(f, info, 'hardhat')
    if k % 4 == 0:
        f.text('GO', 30, 4, 'E')


def form_fill(f, t, n):
    """Fills in the form on a clipboard, line by line, and signs with a flourish."""
    k = t % n
    clawd(f, x=4, la='mid', ra='mid', eyes='focus', lookv=1, view='qr')
    f.rect(16, BY + 1, 12, 13, 'N')
    f.rect(17, BY + 2, 10, 11, 'W')
    f.rect(20, BY, 4, 2, 'G')
    lines = min(4, k // 3)
    for i in range(lines):
        f.rect(18, BY + 4 + i * 2, 7 if i < 3 else 4, 1, 'k' if i < 3 else 'B')
    px = 18 + (k % 3) * 2
    f.art(P.ITEMS['pencil'][0], px + 1, BY + 2 + min(lines, 3) * 2)
    if k >= 12:
        P.sparkles(f, k, 3, [(31, 14)])


def answer_catch(f, t, n):
    """A paper plane comes in with the answer: catches it, unfolds it, ding!"""
    k = t % n
    if k < 4:
        px, py = 30 - k * 6, 4 + k * 3
        plane(f, px, py, flip=True)
        clawd(f, eyes='big', look=1, lookv=-1, ra='high' if k >= 2 else 'side')
        return
    if k < 7:
        clawd(f, la='mid', ra='mid', eyes='focus', lookv=1)
        f.rect(15, BY + 4, 10 if k > 4 else 6, 6, 'W')
        f.rect(16, BY + 6, 6, 1, 'k')
        return
    clawd(f, eyes='happy', ra='up', la='mid', y=BY - (1 if k % 2 else 0))
    f.rect(6, BY + 2, 8, 6, 'W')
    f.rect(7, BY + 4, 5, 1, 'k')
    if k in (7, 8):
        f.art(P.SPARK_BIG, 30, 2)


add('cc_perm_knock', '敲门问能不能', 'Knocking to ask', perm_knock, n=12, dur=beats(12, 180, {8: 320, 10: 320}))
add('cc_ask_hand', '举手提问', 'Hand up', ask_hand, n=8, dur=170)
add('cc_wait_watch', '看表等着', 'Checking the watch', wait_watch, n=12, dur=200)
add('cc_compact_suitcase', '坐上行李箱压紧', 'Sitting on the suitcase', compact_suitcase, n=12, dur=beats(12, 160, {9: 320, 11: 300}))
add('cc_squad_walkie', '对讲机呼叫子代理', 'Radioing the subagents', squad_walkie, n=16, dur=170)
add('cc_think_pace', '托腮踱步', 'Pacing, thinking', think_pace, n=12, dur=beats(12, 170, {5: 360, 10: 300, 11: 300}))
add('cc_quota_jar', '倒倒存钱罐', 'Shaking the coin jar', quota_jar, n=12, dur=beats(12, 160, {3: 320, 11: 360}))
add('cc_api_unplug', '插头掉了', 'The plug came out', api_unplug, n=13, dur=beats(13, 160, {2: 360, 4: 300, 12: 360}))
add('cc_clear_board', '擦干净白板', 'Wiping the whiteboard', clear_board, n=12, dur=beats(12, 160, {8: 260, 11: 300}))
add('cc_test_checklist', '一项项打勾', 'Ticking the checklist', test_checklist, n=12, dur=beats(12, 170, {7: 300}))
add('cc_stamp_ok', '盖章：OK', 'Stamped OK', stamp_ok, n=10, dur=beats(10, 170, {3: 120, 4: 300, 9: 400}))
add('cc_denied_pack', '把工具收回箱子', 'Tools back in the box', denied_pack, n=12, dur=beats(12, 190, {5: 300, 11: 400}))
add('cc_plan_go', '戴上安全帽开工', 'Hard hat on, go', plan_go, n=12, dur=beats(12, 160, {3: 260, 11: 300}))
add('cc_form_fill', '填表', 'Filling in the form', form_fill, n=14, dur=beats(14, 170, {13: 400}))
add('cc_answer_catch', '接住答案纸飞机', 'Catching the answer', answer_catch, n=11, dur=beats(11, 150, {6: 300, 7: 260, 10: 400}))
