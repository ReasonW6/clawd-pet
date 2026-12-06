"""Picked up and carried about by the mouse: the moment it leaves the ground, the loops it
plays while held, and the landings when it is put down. pet.js picks them by what the pet
was doing and how it feels (anims.js, DRAG).

Each held loop is a pose of its own: hanging limp by the scruff (`hang`), curled into a
ball, upside down, spread out like a skydiver, swimming, stiff as a board, swinging from
one arm, floating cross-legged, flapping, wriggling... Every landing ends standing in the
ordinary front pose, so whatever comes next follows on without a jump.
"""
from engine import Canvas, GROUND, BX, BY, add, clawd, beats
import props as P
from _common import HOLD_X, HOLD_Y, HOLD_W, HOLD_H, hang, swing_of, nightcap, LID, land_dust
from _stage import chute

SWEAT = P.SWEAT
STAR = ['.U.', 'UUU', '.U.']
# Sitting cross-legged in mid-air: the body's top row, and its folded legs under it.
SIT_Y = BY - 3


def cross_legs(f, x, y, w=16):
    """Legs folded under the body: one long block, the crossing in shade, feet poking out."""
    f.rect(x - 2, y, w + 4, 2, 'O')
    f.rect(x + w // 2 - 1, y + 1, 2, 1, 'o')


# --------------------------------------------------------------------------- held: hanging by the scruff
# The pose of the classic "picked up": kept for the plain case and for the few that are
# about what it holds (a sign, an umbrella) or how limp it is.
def dangle(f, t, n):
    """Limbs hanging limp, eyes darting left and right, now and then down at the floor."""
    k = t % n
    look = (0, 0, -1, -1, -1, 0, 1, 1, 1, 0, 0, 0, -1, 0, 1, 0)[k]
    lookv = 1 if k in (10, 11) else 0
    eyes = 'blink' if k in (4, 13) else 'normal'
    legs = (0, 1, 0, 0) if k in (6, 7) else (0, 0, 1, 0) if k in (14, 15) else (0, 0, 0, 0)
    hang(f, swing=swing_of(t, 16), eyes=eyes, look=look, lookv=lookv, legs=legs)


def limp_down(f, t, n):
    """Feeling low and letting itself be carried: head hung, a little rain cloud above."""
    info = hang(f, swing=swing_of(t, 16), eyes='sad', top=True, dy=1, h=HOLD_H - 1, lookv=1)
    cx, top = info['head']
    P.cloud(f, int(cx) - 5, top - 9, c='G', w=10)
    P.rain(f, t, n, int(cx) - 4, int(cx) + 4, top - 5, top - 1, c='B', count=3)


def sign_carried(f, t, n):
    """Something waits for an answer: holds a sign up over its head, looking hopeful."""
    k = t % n
    bob = 1 if k % 6 >= 3 else 0
    info = hang(f, la='up', ra='up', eyes='worried' if k != 9 else 'blink', dy=bob)
    x, y = info['x'] - 1, info['y'] - 11 + bob
    f.rect(x, y, 16, 8, 'T')
    f.box(x, y, 16, 8, 'N')
    f.text_c('OK?', x + 8, y + 2, 'K')


def umbrella_carried(f, t, n):
    """Floating along under an umbrella, legs together, eyes shut, happy as anything."""
    k = t % n
    lift = (0, 0, 1, 1, 2, 2, 2, 1, 1, 0, 0, 0)[k]
    info = hang(f, lift=lift, ra='up', eyes='closed', legs=(1, 0, 0, 1), legdx=(1, 1, -1, -1))
    P.hold(f, info, 'umbrella', dx=1, dy=-3)


def dizzy_carried(f, t, n):
    """Shaken about: swung hard side to side, eyes spun to crosses, stars circling."""
    k = t % n
    swing = (1, 1, 0, -1, -1, 0)[k % 6]
    info = hang(f, swing=swing, eyes='x', look=(-swing if k % 3 == 0 else 0))
    P.orbit(f, info['head'][0], info['y'] - 3, 8, 2, t, 6, STAR, count=3)


def flail(f, t, n):
    """Whoa whoa whoa: arms windmilling, legs pedalling, sweat flying."""
    k = t % n
    arms = (('up', 'out'), ('out', 'up'), ('wave', 'high'), ('high', 'wave'))[k % 4]
    legs = ((2, 0, 2, 0), (0, 2, 0, 2))[k % 2]
    info = hang(f, la=arms[0], ra=arms[1], eyes='big', legs=legs, dx=(0, 1, 0, -1)[k % 4])
    cx, top = info['head']
    for i, (dx, dy) in enumerate(((-10, 2), (10, 0), (-12, -3), (12, -4))):
        if (k + i) % 4 < 2:
            f.art(P.SWEAT, int(cx + dx), top + dy, flip=dx < 0)



add('drag_dangle', '被拎着晃悠', 'Dangling', dangle, n=16, dur=170)
add('drag_limp', '蔫蔫地挂着', 'Hanging limp and low', limp_down, n=16, dur=220)
add('drag_sign', '举牌等你确认', 'Holding up a sign', sign_carried, n=12, dur=170)
add('drag_umbrella', '撑伞飘呀飘', 'Floating with an umbrella', umbrella_carried, n=12, dur=180)
add('drag_dizzy', '被晃晕了', 'Shaken dizzy', dizzy_carried, n=12, dur=100)
add('drag_flail', '手脚乱蹬', 'Flailing', flail, n=8, dur=90)


# --------------------------------------------------------------------------- held: poses of their own
def ball_roll(f, t, n):
    """Curled up into a ball, rolling over and over in the air, the wind curling round."""
    k = t % n
    L = Canvas()
    clawd(L, x=BX + 1, y=BY - 3, w=14, h=12, leg_h=0, la='short', ra='short', top=True,
          eyes='squint' if k % 8 < 6 else 'closed')
    L.rect(BX + 3, BY + 9, 3, 1, 'O')
    L.rect(BX + 10, BY + 9, 3, 1, 'O')
    f.blit(L.rot90(k % 4, 20, 24))
    for i, (x, y, art) in enumerate(((5, 14, ['LL.', '..L']), (32, 30, ['L..', '.LL']), (31, 13, ['.LL', 'L..']), (6, 31, ['..L', 'LL.']))):
        if (k + i) % 4 < 2:
            f.art(art, x, y)


def upside_down(f, t, n):
    """Held up by the feet, upside down: arms hanging past its head, looking round at the
    world turned over, legs kicking now and then."""
    k = t % n
    L = Canvas()
    clawd(L, la='up', ra='up', look=(0, 0, 1, 1, 0, -1, -1, 0)[k % 8], eyes='blink' if k == 13 else 'big' if k < 2 else 'normal',
          legs=(0, 1, 0, 0) if k in (6, 7) else (0, 0, 1, 0) if k in (10, 11) else (0, 0, 0, 0))
    f.blit(L.rot90(2, 20, 23).shift((0, 1, 0, -1)[k // 4 % 4], 0))


def skydive(f, t, n):
    """Spread out flat like a skydiver, arms and legs wide, the air rushing up past it."""
    k = t % n
    flap = k % 2
    clawd(f, x=BX - 1, y=BY - 3 + flap, w=18, h=10, leg_h=4, legdx=(-3, -2, 2, 3), legs=(0, flap, flap, 0),
          la='high' if flap else 'mid', ra='high' if flap else 'mid', eyes='big' if k < 4 else 'happy')
    for i, x in enumerate((3, 7, 32, 36)):
        y = 39 - ((k * 3 + i * 5) % 16)
        f.rect(x, y, 1, 3, 'L')


def air_swim(f, t, n):
    """Swims through the air: a front crawl, legs kicking, bubbles of air trailing."""
    k = t % n
    s = k % 4
    ra = ('up', 'reach', 'side', 'low')[s]
    la = ('side', 'low', 'up', 'reach')[s]
    info = clawd(f, x=BX + 1, y=BY - 3 + (s in (1, 2)), view='q2r', leg_h=4, la=la, ra=ra,
                 legs=(1, 0, 1, 0) if k % 2 else (0, 1, 0, 1), eyes='happy' if k % 8 < 6 else 'closed')
    for i in range(3):
        p = ((k / n) + i / 3) % 1
        x, y = int(info['x'] - 3 - p * 8), int(info['y'] + 6 - p * 10)
        f.art(['.L.', 'L.L', '.L.'] if p > 0.3 else ['L'], x, y)


def play_dead(f, t, n):
    """Goes stiff as a board on its side and plays dead; now and then one eye opens to
    check whether it worked, and shuts again."""
    k = t % n
    peek = k in (9, 10, 11)
    L = Canvas()
    clawd(L, eyes='closed' if peek else 'x', eyes_r=('blink' if k == 9 else 'normal') if peek else None, la='side', ra='side')
    f.blit(L.rot90(1, 20, 24).shift(0, (0, 1)[k // 4 % 2]))
    if peek:
        f.art(SWEAT, 26, 9)


def monkey_swing(f, t, n):
    """Hangs by one arm and swings to and fro like a monkey, the other arm waving."""
    k = t % n
    L = Canvas()
    clawd(L, y=BY - 2, leg_h=4, ra='up', la='wave' if k % 4 < 2 else 'high', eyes='happy',
          legs=(1, 0, 0, 1), legdx=(1, 1, -1, -1))
    lean = (0, 0.08, 0.12, 0.08, 0, -0.08, -0.12, -0.08)[k % 8]
    f.blit(L.shear(lean, pivot=BY - 5))


def meditate(f, t, n):
    """Thinking it over, floating cross-legged in the air, eyes shut, the dots filling in."""
    k = t % n
    y = SIT_Y - (k // 4) % 2
    info = clawd(f, y=y, leg_h=0, la='low', ra='low', eyes='closed')
    cross_legs(f, BX, y + 12)
    P.dots_bubble(f, info, t, side='r')
    if k % 8 in (2, 3):
        f.put(BX - 4, y + 4, 'U')
        f.put(BX + 19, y + 8, 'U')


def bird_flap(f, t, n):
    """Flaps its arms like a little bird, bobbing up on every beat."""
    k = t % n
    s = k % 4
    arm = ('up', 'high', 'low', 'side')[s]
    down = s == 2
    clawd(f, y=BY - 4 - down, leg_h=3, legs=(1, 1, 1, 1), la=arm, ra=arm, eyes='angry' if k < 8 else 'happy')
    if down:
        f.rect(BX - 5, BY + 6, 3, 1, 'L')
        f.rect(BX + 18, BY + 6, 3, 1, 'L')


def wriggle(f, t, n):
    """Wants down, now: wriggles and twists from side to side, kicking, fuming."""
    k = t % n
    L = Canvas()
    info = hang(L, la='high', ra='high', eyes='angry', legs=((2, 0, 2, 0), (0, 2, 0, 2))[k % 2])
    f.blit(L.shear((0.14, 0, -0.14, 0)[k % 4], pivot=HOLD_Y))
    if k % 8 < 4:
        f.art(P.VEIN, info['x'] + info['w'] - 1, info['y'] - 4)
    else:
        f.art(SWEAT, info['x'] - 4, info['y'] + 1)


VIEWS = ['front', 'qr', 'q2r', 'sr', 'back', 'sl', 'q2l', 'ql']


def slow_spin(f, t, n):
    """Turns slowly round and round on the spot, like an ornament on a thread, bored."""
    k = t % n
    view = VIEWS[(k // 2) % 8]
    clawd(f, y=BY - 4, leg_h=5, la='low', ra='low', view=view, eyes='blink' if k == 1 else 'line')


def cover_eyes(f, t, n):
    """Too high to look: arms over its eyes, legs tucked up, trembling; it peeks out with
    one eye, sees the drop, covers up again."""
    k = t % n
    peek = k in (8, 9, 10)
    info = hang(f, dx=0 if peek else (0, 1, 0, -1)[k % 4], la='face', ra='side' if peek else 'face', eyes='big', legs=(2, 2, 2, 2))
    if peek:
        f.art(P.EXCL, info['x'] + info['w'] + 2, info['y'] - 6)
    elif k % 4 < 2:
        f.art(SWEAT, info['x'] - 4, info['y'] + 2)


def hug_hand(f, t, n):
    """Picked up for a cuddle: hugs the hand that holds it, legs wrapped round, rubbing
    against it, hearts coming off."""
    k = t % n
    rub = (0, 1, 0, -1)[k % 4] if k < 8 else 0
    info = hang(f, dx=rub, la='up', ra='up', eyes='happy' if k < 8 else 'closed', legs=(1, 0, 0, 1), legdx=(1, 1, -1, -1))
    P.rising(f, P.HEART, t, n, info['head'][0], info['y'] - 2, count=3, height=12, seed=4, jitter=9)


COOKIE = ['.NNNNNN.', 'NNnNNnNN', 'NnNNNNnN', 'NNNnNNNN', 'NNNNNnNN', '.NNNNNN.']
BITES = [[], [(5, 0), (6, 0), (6, 1), (7, 1), (7, 2)], [(3, 0), (4, 0), (4, 1), (5, 1), (6, 2), (5, 2), (7, 3)],
         [(1, 0), (2, 0), (2, 1), (3, 1), (3, 2), (4, 2), (4, 3), (5, 3), (6, 3), (6, 4), (7, 4)]]


def sit_snack(f, t, n):
    """Picked up mid-snack, it just sits cross-legged in the air and goes on munching its
    cookie, crumbs falling."""
    k = t % n
    chew = k % 2
    y = SIT_Y + chew
    clawd(f, y=y, h=12 - chew, leg_h=0, la='mid', ra='mid', eyes='closed' if chew else 'normal')
    cross_legs(f, BX, SIT_Y + 12)
    C = Canvas()
    C.art(COOKIE, BX + 4, y + 5)
    for (cx, cy) in BITES[min(3, k // 4)]:
        C.px[y + 5 + cy][BX + 4 + cx] = None
    f.blit(C)
    if chew:
        f.put(BX + 5 + (k * 3) % 6, SIT_Y + 14 + (k % 4), 'N')


GUITAR = ['..........PPP', '.........PP..', '........k....', '.......k.....', '......k......', '..kPPk.......',
          '.kPPPPP......', 'kPPkkPPP.....', 'kPPPPPPP.....', '.kPPPPP......', '..kkkk.......']


def air_guitar(f, t, n):
    """Rocks out on its guitar up in the air, kicking its legs, head banging."""
    k = t % n
    s = k % 2
    L = Canvas()
    info = clawd(L, y=BY - 4 + s, h=12 - s, leg_h=4, view='q2r', eyes='closed' if s else 'normal', ra='low' if s else 'side',
                 legs=(2, 0, 2, 0) if k % 4 < 2 else (0, 2, 0, 2))
    L.art(GUITAR, BX + 5, BY - 1 + s)
    f.blit(L.shear(0.08 if s else -0.04, BY + 13))
    P.notes(f, info, t, n, c='Y', count=3)


def pullup(f, t, n):
    """Mid-workout: does pull-ups on the hand that holds it, counting them off."""
    k = t % n
    up = (0, 1, 2, 3, 3, 3, 2, 1)[k % 8]
    bar = HOLD_Y - 4
    y = HOLD_Y + 1 - up
    clawd(f, x=BX, y=y, leg_h=4, la='none', ra='none', legs=(1, 0, 0, 1), legdx=(1, 1, -1, -1),
          eyes='closed' if up == 3 else 'angry')
    for ax in (BX - 3, BX + 16):
        f.rect(ax, bar, 3, y + 5 - bar, 'O')
    if up == 3:
        f.text(str(k // 8 + 1), BX + 21, bar - 1, 'E')
    if k % 8 >= 5:
        f.art(SWEAT, BX - 3, y + 4)


def sit_laptop(f, t, n):
    """Carried off mid-task, it sits cross-legged in the air with the laptop on its lap
    and keeps typing, eyes on the screen."""
    k = t % n
    y = SIT_Y - (k // 8) % 2
    clawd(f, y=y + k % 2, h=12 - k % 2, leg_h=0, la='low', ra='low', eyes='focus', lookv=1)
    cross_legs(f, BX, y + 12)
    f.art(LID, BX + 2, y + 5)
    f.put(BX - 1 if k % 2 else BX + 16, y + 9 + (k % 3), 'U')
    if k % 4 == 3:
        f.text('01'[k // 4 % 2], BX + 17, y + 1, 'B')


def curl_sleep(f, t, n):
    """Asleep and none the wiser: curled up small like a cat, swaying, nightcap on."""
    k = t % n
    breath = (k // 4) % 2
    sway = (0, 1, 0, -1)[k // 4 % 4]
    x, y = BX + sway, BY - 2 + breath
    info = clawd(f, x=x, y=y, h=10 - breath, leg_h=0, la='none', ra='none', top=True, eyes='closed')
    f.rect(x + 2, y + 10 - breath, 3, 1, 'O')
    f.rect(x + 11, y + 10 - breath, 3, 1, 'O')
    nightcap(f, info)
    P.zzz(f, info, t, n)


def airplane(f, t, n):
    """Arms straight out like wings, banking left and right, wind streaming past."""
    k = t % n
    bank = (0, 1, 1, 0, 0, -1, -1, 0)[k]
    L = Canvas()
    clawd(L, y=HOLD_Y + 1, leg_h=4, la='out', ra='out', eyes='happy' if k % 4 < 2 else 'normal',
          legs=(1, 0, 0, 1), legdx=(1, 0, 0, -1))
    L = L.shear(-0.08 * bank, pivot=HOLD_Y + 6)
    f.blit(L)
    side = 'l' if bank >= 0 else 'r'
    P.speedlines(f, 3 if side == 'l' else 36, 14, t, n=4, length=4, side=side)


def hero_carried(f, t, n):
    """Flying like a superhero: cape streaming out behind and to the left, a fist up,
    wind rushing by."""
    k = t % n
    x, y = HOLD_X, HOLD_Y
    for i in range(15):  # the cape, from the shoulders, streaming out to the left, rippling
        ripple = (0, 1, 1, 0)[(i // 3 + k) % 4]
        left = x - 2 - i // 2 - ripple
        right = x + 6 - i // 3
        f.rect(left, y + 2 + i, right - left, 1, 'R')
    hang(f, ra='up', la='side', eyes='angry', legs=(0, 0, 1, 1), legdx=(1, 1, 0, 0))
    P.speedlines(f, 8, 4, t, n=3, length=4, side='r')



add('drag_ball', '蜷成球打滚', 'Rolled into a ball', ball_roll, n=8, dur=90)
add('drag_upside', '倒挂着看世界', 'Upside down', upside_down, n=16, dur=170)
add('drag_skydive', '跳伞式张开手脚', 'Skydiving', skydive, n=8, dur=110)
add('drag_swim', '空中划水', 'Swimming in the air', air_swim, n=16, dur=130)
add('drag_play_dead', '僵直装死', 'Playing dead', play_dead, n=16, dur=beats(16, 200, {9: 260, 10: 320, 11: 180}))
add('drag_monkey', '单手吊着荡', 'Swinging from one arm', monkey_swing, n=8, dur=130)
add('drag_meditate', '盘腿悬空冥想', 'Floating cross-legged', meditate, n=16, dur=180)
add('drag_flap', '扑腾手臂当小鸟', 'Flapping like a bird', bird_flap, n=16, dur=90)
add('drag_wriggle', '扭来扭去想下去', 'Wriggling to get down', wriggle, n=16, dur=100)
add('drag_spin', '被拎着慢慢转圈', 'Turning slowly round', slow_spin, n=16, dur=170)
add('drag_cover_eyes', '捂着眼不敢看', 'Too high to look', cover_eyes, n=14, dur=beats(14, 120, {8: 300, 9: 300}))
add('drag_hug', '抱住鼠标蹭蹭', 'Hugging the hand', hug_hand, n=16, dur=170)
add('drag_snack', '盘腿悬空吃饼干', 'A snack in mid-air', sit_snack, n=16, dur=150)
add('drag_guitar', '空中弹吉他', 'Guitar in mid-air', air_guitar, n=16, dur=120)
add('drag_pullup', '吊着做引体向上', 'Pull-ups on your hand', pullup, n=16, dur=beats(16, 120, {3: 200, 4: 200, 11: 200, 12: 200}))
add('drag_laptop', '盘腿悬空敲电脑', 'Typing in mid-air', sit_laptop, n=16, dur=110)
add('drag_curl_sleep', '蜷成一团睡着被拎走', 'Carried off curled up asleep', curl_sleep, n=16, dur=220)
add('drag_airplane', '张开双臂当飞机', 'Flying like a plane', airplane, n=8, dur=130)
add('drag_hero', '超人飞行', 'Flying like a hero', hero_carried, n=8, dur=120)


# --------------------------------------------------------------------------- picked up (once)
def lift_pose(f, eyes='big', la='up', ra='up', **kw):
    """The moment it leaves the ground: pulled long, arms flung up."""
    return clawd(f, x=BX + 1, y=BY - 4, w=14, h=14, leg_h=4, la=la, ra=ra, eyes=eyes, legs=(1, 1, 1, 1), **kw)


def lift_startled(f, t, n):
    """Grabbed out of nowhere: jumps out of its skin, and is caught at the top of the jump,
    legs still kicking."""
    k = t % n
    if k == 0:
        clawd(f, eyes='normal')
        return
    if k == 1:  # the start: squashed down, eyes wide
        info = clawd(f, x=BX - 1, y=BY + 2, w=18, h=10, eyes='big', leg_h=2)
    elif k == 2:
        info = lift_pose(f)
    else:
        legs = ((2, 0, 2, 0), (0, 2, 0, 2))[k % 2] if k < 7 else (0, 0, 0, 0)
        info = hang(f, eyes='big' if k < 7 else 'normal', legs=legs, la='up' if k < 5 else 'limp', ra='up' if k < 5 else 'limp')
    if 1 <= k < 7:
        f.art(P.EXCL, int(info['head'][0]) + 9, info['y'] - 7)


def lift_cling(f, t, n):
    """Doesn't want to go: grips the floor with both arms as it is pulled up, stretched
    out long, until its grip gives with a pop and up it goes."""
    k = t % n
    if k == 0:
        clawd(f, eyes='normal')
        return
    if k <= 4:  # pulled: body rising, legs and arms stretched down to the floor
        up = (2, 4, 5, 6)[k - 1]
        y = BY - up
        clawd(f, y=y, leg_h=3 + up, la='none', ra='none', eyes='squint')
        for ax in (BX - 4, BX + 16):
            f.rect(ax, y + 5, 4, GROUND - y - 5, 'O')
        if k >= 3:
            f.art(SWEAT, BX + 19, y - 1)
        return
    if k == 5:  # pop!
        lift_pose(f, eyes='big')
        for (x, y) in ((BX - 6, GROUND - 2), (BX - 3, GROUND - 4), (BX + 19, GROUND - 4), (BX + 22, GROUND - 2)):
            f.rect(x, y, 2, 1, 'k')
        return
    hang(f, eyes='angry' if k > 6 else 'big', legs=((2, 0, 2, 0), (0, 2, 0, 2))[k % 2] if k < 8 else (0, 0, 0, 0))


def lift_rubber(f, t, n):
    """Feet stuck to the floor, it stretches up and up like a rubber band, then lets go
    with a twang and springs up."""
    k = t % n
    if k == 0:
        clawd(f, eyes='normal')
        return
    if k <= 3:
        w, h = (16, 14, 12)[k - 1], (14, 17, 20)[k - 1]
        clawd(f, x=20 - w // 2, y=GROUND - 3 - h, w=w, h=h, la='high', ra='high', eyes='squint')
        return
    if k == 4:  # twang: squashed small in the air
        clawd(f, x=BX - 1, y=BY - 6, w=18, h=9, leg_h=2, eyes='closed', la='out', ra='out')
        for y in (GROUND - 4, GROUND - 2):
            f.rect(BX + 2, y, 3, 1, 'L')
            f.rect(BX + 11, y, 3, 1, 'L')
        return
    if k == 5:
        lift_pose(f, eyes='big')
        return
    hang(f, eyes='happy' if k < 8 else 'normal', swing=(0, 1, -1, 0)[k % 4])


def lift_happy(f, t, n):
    """Picked up, and glad of it: a crouch, a leap into the hand, a hug."""
    k = t % n
    if k == 0:
        clawd(f, eyes='happy')
        return
    if k == 1:
        clawd(f, x=BX - 1, y=BY + 2, w=18, h=10, eyes='happy', leg_h=2)
        return
    if k == 2:
        info = lift_pose(f, eyes='happy')
    else:
        info = hang(f, eyes='happy', la='up', ra='up', legs=(1, 0, 0, 1), legdx=(1, 1, -1, -1))
    f.art(P.HEART, int(info['head'][0]) + 8, info['y'] - 4 - (k - 2))


def lift_sleepy(f, t, n):
    """Lifted in its sleep, curled up: one eye half opens, takes a look, shuts again."""
    k = t % n
    y = BY + 2 if k == 0 else BY - 2
    open_ = 3 <= k <= 5
    info = clawd(f, y=y, h=10, leg_h=0 if k else 2, la='none', ra='none', top=True,
                 eyes='closed', eyes_r='blink' if k == 3 else 'normal' if open_ else 'closed')
    if k:
        f.rect(BX + 2, y + 10, 3, 1, 'O')
        f.rect(BX + 11, y + 10, 3, 1, 'O')
    if open_:
        f.art(['K.K'] if k == 3 else P.QMARK, info['x'] + info['w'] + 2, info['y'] - 6)
    nightcap(f, info)
    if k >= 6:
        f.art(['KK', '.K', 'KK'], info['x'] + info['w'] + 1, info['y'] - 4 - (k - 6), cmap={'K': 'B'})


def lift_busy(f, t, n):
    """Picked up mid-task: the laptop comes too, nearly dropped, caught, settled on its
    lap; typing again."""
    k = t % n
    if k == 0:  # at work on the floor
        clawd(f, eyes='focus', lookv=1, la='low', ra='low')
        f.rect(BX + 1, GROUND - 2, 14, 2, 'k')
        f.rect(BX + 2, GROUND - 10, 12, 8, 'g')
        f.rect(BX + 3, GROUND - 9, 10, 6, 'G')
        return
    if k <= 3:  # up it goes; the laptop tumbles after it and is grabbed
        y = SIT_Y - (2, 3, 2)[k - 1]
        clawd(f, y=y, leg_h=3, la='up' if k == 1 else 'low', ra='up' if k == 1 else 'low', eyes='big')
        x0, y0 = ((BX + 3, GROUND - 6), (BX + 2, y + 9), (BX + 2, y + 6))[k - 1]
        f.art(LID, x0, y0)
        f.art(SWEAT, BX + 18, y + 1)
        return
    y = SIT_Y
    clawd(f, y=y + k % 2, h=12 - k % 2, leg_h=0, la='low', ra='low', eyes='focus', lookv=1)
    cross_legs(f, BX, y + 12)
    f.art(LID, BX + 2, y + 5)


add('lift_startled', '被拎起来吓一跳', 'Picked up with a start', lift_startled, n=9, dur=beats(9, 100, {0: 60, 1: 160, 2: 120, 8: 200}))
add('lift_cling', '扒着地面被硬拽起来', 'Pulled up clinging to the floor', lift_cling, n=9, dur=beats(9, 150, {0: 60, 4: 260, 5: 200, 8: 200}))
add('lift_rubber', '像橡皮筋拉长弹起', 'Stretched like a rubber band', lift_rubber, n=9, dur=beats(9, 120, {0: 60, 3: 260, 4: 120, 8: 200}))
add('lift_happy', '扑进手里好开心', 'Leaping into your hand', lift_happy, n=8, dur=beats(8, 120, {0: 60, 1: 160, 7: 220}))
add('lift_sleepy', '睡梦中被拎起', 'Picked up asleep', lift_sleepy, n=9, dur=beats(9, 160, {0: 80, 3: 260, 4: 300, 8: 260}))
add('lift_busy', '干活时被拎起来', 'Picked up mid-task', lift_busy, n=8, dur=beats(8, 120, {0: 80, 1: 160, 2: 160, 3: 200}))


# --------------------------------------------------------------------------- put down (once)
def fall(f, j, eyes='big', hang_eyes='normal', **kw):
    """The first beats of every landing: 0 still held, 1 dropping, arms up, 2 the squash."""
    if j == 0:
        return hang(f, eyes=hang_eyes, **kw)
    if j == 1:
        return clawd(f, x=BX + 1, y=BY - 1, w=14, h=13, leg_h=4, la='up', ra='up', eyes=eyes, legs=(1, 1, 1, 1))
    info = clawd(f, x=BX - 1, y=BY + 2, w=18, h=10, eyes='closed', leg_h=2)
    land_dust(f, BX - 3, BX + 18, 0.2)
    return info


def drop_land(f, t, n):
    """Set down on its feet: a bump, a look left and right to see where it is now."""
    k = t % n
    if k < 3:
        fall(f, k)
        return
    if k == 3:
        clawd(f, eyes='closed')
        land_dust(f, BX - 3, BX + 18, 0.6)
        return
    look = {5: -1, 6: -1, 8: 1, 9: 1}.get(k, 0)
    clawd(f, look=look, eyes='blink' if k == 11 else 'normal')


def drop_gymnast(f, t, n):
    """Sticks the landing like a gymnast: arms up, sparkles, a little bow."""
    k = t % n
    if k < 3:
        fall(f, k, eyes='happy')
        return
    if k == 3:
        clawd(f, x=BX + 1, y=BY - 3, w=14, h=15, la='up', ra='up', eyes='happy')
    elif k < 8:
        clawd(f, la='up', ra='up', eyes='happy')
        P.sparkles(f, k, 4, [(5, 18), (34, 16), (8, 10), (31, 9)])
    elif k < 10:
        clawd(f, y=BY + 1, h=11, top=True, eyes='closed', la='low', ra='low')
    else:
        clawd(f, eyes='happy')


def drop_splat(f, t, n):
    """Dropped flat: splat on the floor, peeled back up, head shaken clear."""
    k = t % n
    if k < 2:
        fall(f, k)
        return
    if k <= 4:
        clawd(f, x=BX - 3, y=GROUND - 6, w=22, h=6, leg_h=0, la='none', ra='none', eyes='x' if k < 4 else 'squint')
        if k == 2:
            land_dust(f, BX - 6, BX + 21, 0.5)
        return
    if k == 5:
        clawd(f, x=BX - 1, y=GROUND - 1 - 9, w=18, h=9, leg_h=1, eyes='squint')
        return
    if k < 11:
        look = (-1, 1, -1, 1, 0, 0)[k - 5]
        clawd(f, look=look, eyes='squint' if k < 9 else 'normal')
        if k < 9:
            f.rect(BX - 3, BY + 2, 2, 1, 'L')
            f.rect(BX + 17, BY + 2, 2, 1, 'L')
        return
    clawd(f, eyes='blink' if k == 12 else 'normal')


def drop_bounce(f, t, n):
    """Lands on a bounce, and another, and a little one, then a happy hop."""
    k = t % n
    if k < 3:
        fall(f, k, eyes='happy')
        return
    seq = {3: -6, 4: -7, 5: -4, 6: 'sq', 7: -3, 8: 'sq2', 9: 0, 10: 0, 11: 0}
    s = seq[k]
    if s == 'sq':
        clawd(f, x=BX - 1, y=BY + 1, w=18, h=11, eyes='happy', leg_h=2)
    elif s == 'sq2':
        clawd(f, y=BY + 1, h=11, eyes='happy', leg_h=3)
    elif s:
        clawd(f, x=BX + 1, y=BY + s - 1, w=14, h=13, legs=(1, 1, 1, 1), eyes='happy', la='up', ra='up')
    else:
        clawd(f, eyes='happy', la='up' if k == 10 else 'side', ra='up' if k == 10 else 'side')


def drop_shake_off(f, t, n):
    """Put down, it gives itself a good shake from head to feet, like a wet dog."""
    k = t % n
    if k < 3:
        fall(f, k)
        return
    if k == 3 or k >= 10:
        clawd(f, eyes='happy' if k >= 10 else 'normal')
        return
    dx = (-1, 1)[k % 2]
    clawd(f, x=BX + dx, eyes='squint', legs=(1, 0, 1, 0) if k % 2 else (0, 1, 0, 1))
    for (x, y) in ((BX - 4, BY + 1), (BX + 19, BY + 3), (BX - 3, BY + 8), (BX + 18, BY + 9)):
        f.rect(x + (dx if x > 20 else -dx), y, 2, 1, 'L')
    if k % 2:
        f.put(BX - 6, BY - 1 + k % 3, 'L')
        f.put(BX + 22, BY - 2 + k % 3, 'L')


def drop_dust_off(f, t, n):
    """Brushes itself down after the trip: pat, pat, dust puffing off, then a nod."""
    k = t % n
    if k < 3:
        fall(f, k)
        return
    if k == 3:
        clawd(f)
        return
    if k < 10:
        right = k % 2
        clawd(f, eyes='closed', look=1 if right else -1, la='side' if right else 'front', ra='front' if right else 'side', lookv=1)
        f.art(P.PUFF_S, BX + (17 if right else -3), BY + 6 - (k % 3))
        return
    clawd(f, y=BY + (1 if k == 10 else 0), h=12 - (1 if k == 10 else 0), top=k == 10, eyes='normal')


def drop_sleep_on(f, t, n):
    """Put down still asleep: let down gently, curled up as it was, and sleeps on."""
    k = t % n
    breath = 1 if (k // 3) % 2 and k >= 3 else 0
    y = (BY - 2, BY, BY + 2, BY + 2)[min(k, 3)] + breath
    info = clawd(f, y=y, h=10 - breath, leg_h=0 if k < 2 else 2, la='none', ra='none', top=True, eyes='closed')
    if k < 2:
        f.rect(BX + 2, y + 10 - breath, 3, 1, 'O')
        f.rect(BX + 11, y + 10 - breath, 3, 1, 'O')
    nightcap(f, info)
    if k >= 4:
        P.zzz(f, info, k - 4, 12)


def drop_wobble(f, t, n):
    """Still dizzy from the ride: a few wobbly steps this way and that, then a shake."""
    k = t % n
    if k < 3:
        fall(f, k, eyes='x', hang_eyes='x')
        return
    if k < 13:
        dx = (0, -1, -2, -2, -1, 0, 1, 2, 2, 1)[k - 3]
        view = 'ql' if dx < 0 else 'qr' if dx > 0 else 'front'
        info = clawd(f, x=BX + dx, view=view, eyes='x' if k < 9 else 'squint', legs=(1, 0, 1, 0) if k % 2 else (0, 1, 0, 1))
        P.orbit(f, info['head'][0], info['y'] - 3, 8, 2, k, 5, STAR, count=3)
        return
    look = (-1, 1, -1, 1, 0)[k - 13] if k < 18 else 0
    clawd(f, look=look, eyes='normal' if k >= 15 else 'squint')


def drop_hero(f, t, n):
    """A superhero landing: down on one fist, the floor cracking, then up, ready."""
    k = t % n
    if k == 0:
        hang(f, ra='up', la='side', eyes='angry')
        return
    if k == 1:
        clawd(f, x=BX + 1, y=BY - 1, w=14, h=13, leg_h=4, ra='up', la='side', eyes='angry', legs=(1, 1, 1, 1))
        return
    if k <= 4:
        clawd(f, x=BX - 1, y=GROUND - 1 - 9, w=18, h=9, leg_h=1, eyes='angry', la='down', ra='side')
        for (x, y, w) in ((BX - 7, GROUND, 4), (BX - 4, GROUND - 1, 2), (BX + 19, GROUND, 4), (BX + 19, GROUND - 1, 2)):
            f.rect(x, y if y < 40 else 39, w, 1, 'k')
        if k == 2:
            land_dust(f, BX - 5, BX + 20, 0.5)
        return
    if k == 5:
        clawd(f, y=BY + 1, h=11, eyes='angry', la='low', ra='low')
        return
    clawd(f, eyes='angry' if k < 8 else 'happy', ra='up' if k < 8 else 'side')
    if 6 <= k < 8:
        P.sparkles(f, k, 4, [(31, 14), (8, 16)])


def drop_parachute(f, t, n):
    """Let go of, it pops a parachute and drifts down the last little way, the canopy
    settling over it, and crawls out from under."""
    k = t % n
    if k == 0:
        hang(f, eyes='big')
        return
    if k <= 9:
        y = HOLD_Y - 2 + max(0, k - 3)
        sw = (0, 1, 0, -1)[k % 4] if k >= 3 else 0
        info = clawd(f, x=HOLD_X + sw, y=y, w=HOLD_W, h=HOLD_H, leg_h=4, la='up', ra='up',
                     eyes='big' if k < 4 else 'happy', legs=(1, 0, 0, 1))
        cx = int(info['head'][0]) + sw
        op = min(1.0, (k - 1) / 2)
        lx, ly, w = chute(f, cx, y - 12, op)
        if op >= 1:
            for (ax, bx) in ((lx, info['x'] - 1), (lx + w - 1, info['x'] + info['w'])):
                f.line(ax, ly, bx, y - 3, 'k')
        return
    if k == 10:  # down: the canopy, empty of air, starts to sink behind
        clawd(f, eyes='happy', la='up', ra='up')
        chute(f, 18, BY - 7, 0.7)
        return
    if k == 11:
        chute(f, 12, BY + 2, 0.45)
        clawd(f, eyes='happy', la='high', ra='high')
        return
    # the canopy lies flat on the floor to the left, then it is packed away
    for i in range(12 if k < 14 else 0):
        f.put(1 + i, GROUND - 1 - (i in (3, 4, 5, 6, 7)), 'R' if i % 3 else 'U')
        f.put(1 + i, GROUND - 1, 'R' if i % 3 else 'U')
    clawd(f, eyes='happy', ra='up' if k in (12, 13) else 'side', la='side')
    if k in (12, 13):
        P.sparkles(f, k, 4, [(31, 18), (34, 12)])


def drop_where(f, t, n):
    """Set down somewhere new: looks this way, that way, wonders where it is, shrugs."""
    k = t % n
    if k < 3:
        fall(f, k)
        return
    if k == 3:
        clawd(f)
        return
    views = {4: 'ql', 5: 'q2l', 6: 'q2l', 7: 'ql', 8: 'front', 9: 'qr', 10: 'q2r', 11: 'q2r', 12: 'qr'}
    if k in views:
        clawd(f, view=views[k], eyes='normal')
        return
    info = clawd(f, eyes='line' if k >= 14 else 'normal', la='mid' if k >= 14 else 'side', ra='mid' if k >= 14 else 'side')
    f.art(P.QMARK, int(info['head'][0]) + 8, info['y'] - 7)


def drop_huff(f, t, n):
    """Put down at last: turns its back half away with its arms folded. Hmph. Then turns
    round again and lets its arms drop."""
    k = t % n
    if k < 3:
        fall(f, k, hang_eyes='angry')
        return
    if k in (3, 12):
        clawd(f, eyes='angry', la='front', ra='front')
        return
    if k == 13:
        clawd(f)
        return
    view = 'ql' if k in (4, 11) else 'q2l'
    info = clawd(f, view=view, eyes='angry' if k != 9 else 'closed', la='front', ra='front')
    if 6 <= k <= 10:
        q = ((k - 6) % 4) / 4
        f.art(P.PUFF_S if q < 0.5 else P.PUFF, info['x'] - 4 - int(q * 3), info['y'] + 3 - int(q * 3))


def drop_hug_ground(f, t, n):
    """Back on solid ground after a scary ride: flops down and hugs the floor, sighs
    with relief, wipes its brow."""
    k = t % n
    if k < 3:
        fall(f, k, hang_eyes='worried')
        return
    if k == 3:
        clawd(f, eyes='worried')
        return
    if k < 11:
        clawd(f, x=BX - 2, y=GROUND - 7, w=20, h=7, leg_h=0, la='out', ra='out', eyes='closed')
        if 6 <= k <= 9:
            q = (k - 6) / 4
            f.art(P.PUFF_S if q < 0.5 else P.PUFF, BX + 20 + int(q * 3), GROUND - 9 - int(q * 4))
        return
    if k == 11:
        clawd(f, y=BY + 2, h=10, leg_h=3, eyes='closed')
        return
    clawd(f, eyes='closed' if k < 14 else 'happy', ra='face' if k < 14 else 'side')
    if k < 14:
        f.art(P.SWEAT, BX + 18, BY + (k - 12))


def drop_back_to_work(f, t, n):
    """Set down mid-task: down goes the laptop, open, and straight back to typing."""
    k = t % n
    if k == 0:
        clawd(f, y=SIT_Y, leg_h=0, la='low', ra='low', eyes='focus', lookv=1)
        cross_legs(f, BX, SIT_Y + 12)
        f.art(LID, BX + 2, SIT_Y + 5)
        return
    if k == 1:
        info = clawd(f, x=BX + 1, y=BY - 1, w=14, h=13, leg_h=4, eyes='focus', lookv=1, la='low', ra='low')
        f.art(LID, info['x'] + 1, info['y'] + 6)
        return
    if k == 2:
        clawd(f, x=BX - 1, y=BY + 2, w=18, h=10, eyes='closed', leg_h=2)
        f.art(LID, BX + 2, BY + 7)
        return
    # the laptop on the floor in front of it, open, lid towards us
    typing = k >= 5
    clawd(f, eyes='focus', lookv=1, la='low', ra='low', y=BY + (k % 2 if typing else 0), h=12 - (k % 2 if typing else 0))
    f.rect(BX + 1, GROUND - 2, 14, 2, 'k')
    lid_h = 3 if k == 3 else 6 if k == 4 else 8
    f.rect(BX + 2, GROUND - 2 - lid_h, 12, lid_h, 'g')
    f.rect(BX + 3, GROUND - 1 - lid_h, 10, lid_h - 2, 'G')
    if lid_h == 8:
        f.rect(BX + 7, GROUND - 7, 2, 2, 'B')
    if typing and k % 2 == 0:
        f.put(BX + 16, GROUND - 4, 'U')
    elif typing:
        f.put(BX - 1, GROUND - 5, 'U')


def drop_tumble(f, t, n):
    """Lands in a forward roll, over and over, comes up with a ta-da a few columns along,
    and shuffles back to where it was."""
    k = t % n
    if k < 2:
        fall(f, k)
        return
    if k < 8:
        L = Canvas()
        clawd(L, x=BX + (k - 2), y=BY + 3, h=10, eyes='closed', leg_h=2, la='short', ra='short')
        f.blit(L.rot90((k - 2) % 4, 20 + (k - 2), 30))
        return
    if k == 8:
        clawd(f, x=BX + 3, y=BY + 2, w=18, h=10, eyes='closed', leg_h=2)
        return
    if k < 12:
        clawd(f, x=BX + 4, eyes='happy', la='up', ra='up')
        P.sparkles(f, k, 4, [(BX + 1, BY + 2), (BX + 25, BY), (BX + 20, BY - 6)])
        return
    if k < 15:  # back to the middle, a column a step
        s = k % 2
        clawd(f, x=BX + 15 - k, y=BY - s, view='ql', legs=(0, 1, 0, 1) if s else (1, 0, 1, 0), eyes='happy')
        return
    clawd(f, eyes='happy')


def drop_unroll(f, t, n):
    """Let go of still rolled up: drops as a ball where drag_ball left it, rolls a little
    way along the floor, uncurls and pops up on its feet, then shuffles back to the middle."""
    k = t % n
    if k < 7:
        L = Canvas()
        y = (BY - 3, BY, BY + 3, BY + 2, BY + 3, BY + 3, BY + 3)[k]
        x = BX + 1 + max(0, k - 2)
        clawd(L, x=x, y=y, w=14, h=12, leg_h=0, la='short', ra='short', top=True, eyes='squint')
        L.rect(x + 2, y + 12, 3, 1, 'O')
        L.rect(x + 9, y + 12, 3, 1, 'O')
        f.blit(L.rot90(k % 4, x + 7, y + 6))
        if k == 2:
            land_dust(f, BX - 1, BX + 16, 0.3)
        return
    if k == 7:  # uncurling
        clawd(f, x=BX + 4, y=BY + 2, h=10, leg_h=2, eyes='squint', la='short', ra='short')
        return
    if k < 10:
        clawd(f, x=BX + 4, eyes='happy', la='up', ra='up')
        return
    if k < 13:  # back to the middle, a column a step
        s = k % 2
        clawd(f, x=BX + 13 - k, y=BY - s, view='ql', legs=(0, 1, 0, 1) if s else (1, 0, 1, 0), eyes='happy')
        return
    clawd(f)


def drop_flip(f, t, n):
    """Put down as it hung, upside down: lands on its head, wobbles there, topples over
    and gets back on its feet."""
    k = t % n
    if k < 5:
        L = Canvas()
        clawd(L, la='up', ra='up', eyes='big' if k < 2 else 'squint', legs=(0, 0, 0, 0))
        dy = (0, 3, 5, 5, 5)[k]
        tilt = (0, 0, 0, 1, -1)[k]
        R = L.rot90(2, 20, 23).shift(0, dy)
        if tilt:
            R = R.shear(0.12 * tilt, pivot=GROUND)
        f.blit(R)
        if k == 2:
            land_dust(f, BX - 2, BX + 17, 0.4)
        return
    if k == 5:  # over it goes, onto its side
        L = Canvas()
        clawd(L, y=BY, eyes='x', la='side', ra='side')
        f.blit(L.rot90(1, 20, 28).shift(0, 2))
        return
    if k == 6:
        clawd(f, y=BY + 2, h=10, leg_h=3, eyes='squint')
        return
    look = {7: -1, 8: 1}.get(k, 0)
    clawd(f, look=look, eyes='squint' if k < 9 else 'happy' if k == 10 else 'normal')


add('drop_land', '稳稳落地', 'Set down', drop_land, n=12, dur=beats(12, 160, {0: 80, 1: 90, 2: 160, 3: 160, 4: 200, 11: 140}))
add('drop_gymnast', '体操式落地', 'Sticking the landing', drop_gymnast, n=11, dur=beats(11, 160, {0: 80, 1: 90, 2: 120, 3: 250, 8: 260, 9: 260, 10: 300}))
add('drop_splat', '啪叽摔扁', 'Splat', drop_splat, n=13, dur=beats(13, 130, {0: 80, 1: 90, 2: 420, 3: 300, 4: 200, 5: 120, 11: 200, 12: 260}))
add('drop_bounce', '弹弹弹落地', 'Bouncy landing', drop_bounce, n=12, dur=beats(12, 100, {0: 80, 9: 160, 10: 260, 11: 260}))
add('drop_shake_off', '落地抖一抖', 'Shaking it off', drop_shake_off, n=12, dur=beats(12, 80, {0: 80, 1: 90, 2: 150, 3: 200, 10: 300, 11: 300}))
add('drop_dust_off', '拍拍身上的灰', 'Dusting itself off', drop_dust_off, n=12, dur=beats(12, 150, {0: 80, 1: 90, 3: 200, 10: 220, 11: 300}))
add('drop_sleep_on', '落地接着睡', 'Sleeping on', drop_sleep_on, n=16, dur=beats(16, 220, {0: 120, 1: 200, 2: 260}))
add('drop_wobble', '晕乎乎走两步', 'Wobbly steps', drop_wobble, n=19, dur=beats(19, 130, {0: 80, 1: 90, 2: 160, 18: 300}))
add('drop_hero', '超级英雄落地', 'Superhero landing', drop_hero, n=10, dur=beats(10, 150, {0: 80, 1: 90, 2: 420, 3: 300, 4: 200, 6: 260, 7: 260, 9: 300}))
add('drop_parachute', '降落伞飘下来', 'Parachute landing', drop_parachute, n=15, dur=beats(15, 150, {0: 80, 1: 90, 2: 90, 3: 220, 10: 200, 12: 260, 13: 260, 14: 300}))
add('drop_where', '这是哪儿', 'Where am I?', drop_where, n=17, dur=beats(17, 150, {0: 80, 1: 90, 3: 200, 6: 300, 11: 300, 13: 300, 14: 300, 15: 300, 16: 300}))
add('drop_huff', '哼地落地', 'Landing in a huff', drop_huff, n=14, dur=beats(14, 160, {0: 80, 1: 90, 3: 220, 4: 100, 11: 120, 12: 260, 13: 300}))
add('drop_hug_ground', '抱住地面', 'Hugging the ground', drop_hug_ground, n=16, dur=beats(16, 160, {0: 80, 1: 90, 3: 200, 4: 300, 11: 120, 15: 300}))
add('drop_back_to_work', '落地接着干活', 'Straight back to work', drop_back_to_work, n=13, dur=beats(13, 110, {0: 80, 1: 90, 2: 150, 3: 120, 4: 120}))
add('drop_tumble', '翻滚落地', 'Tumbling landing', drop_tumble, n=16, dur=beats(16, 110, {0: 80, 1: 90, 8: 160, 9: 260, 11: 200, 12: 140, 13: 140, 14: 140, 15: 300}))
add('drop_unroll', '滚着落地再舒展开', 'Rolling to a stop', drop_unroll, n=14, dur=beats(14, 110, {6: 160, 7: 160, 8: 260, 9: 200, 10: 140, 11: 140, 12: 140, 13: 300}))
add('drop_flip', '倒栽葱再翻过来', 'Head first, then over', drop_flip, n=12, dur=beats(12, 140, {0: 80, 1: 90, 2: 300, 3: 160, 4: 160, 5: 240, 6: 160, 10: 300}))
