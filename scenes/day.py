"""The ends of its day: getting ready for bed, sleeping, naps, and waking up."""
from engine import GROUND, BX, BY, add, clawd, beats
import props as P
from _common import bed, blanket, nightcap, window, table


def bed_nightcap(f, t, n):
    """Pulls the nightcap on, a big yawn, and climbs in under the blanket."""
    k = t % n
    bed(f)
    if k < 4:
        info = clawd(f, x=BX, y=BY - 2, leg_h=0, la='up', ra='up', eyes='normal')
        f.art(['....WW', '..BBB.', '.BBBB.', 'BBBBBB'], 15, 6 + k * 3)
        blanket(f, top=31, k=k)
        return
    if k < 8:
        yawn = k in (5, 6)
        info = clawd(f, x=BX, y=BY - 2, leg_h=0, la='up' if yawn else 'side', ra='up' if yawn else 'side',
                     eyes='squint' if yawn else 'blink')
        nightcap(f, info)
        blanket(f, top=31, k=k)
        return
    info = clawd(f, x=BX, y=BY - 2 + min(k - 8, 2), leg_h=0, eyes='closed', la='none', ra='none')
    nightcap(f, info)
    blanket(f, top=27, k=k)
    if k >= 10:
        P.zzz(f, info, t, n)


def bed_story(f, t, n):
    """Reads a bedtime story under the lamp; the head nods, the book slips, lights out."""
    k = t % n
    lamp = k < 10
    if not lamp:
        f.rect(0, 0, 40, 40, 'k')
    bed(f)
    f.rect(35, 10, 3, 1, 'g')
    f.art(['.YYY.', 'YYYYY'] if lamp else ['.ggg.', 'ggggg'], 33, 8)
    f.rect(35, 11, 1, 4, 'g')
    nod = k in (5, 7, 8, 9)
    info = clawd(f, x=BX, y=BY - 2 + (1 if nod else 0), leg_h=0, la='mid' if k < 9 else 'none', ra='mid' if k < 9 else 'none',
                 eyes='closed' if nod or not lamp else 'focus', lookv=1)
    if k < 9:
        f.art(['RRRRRRRR', 'RWWWWWWR', 'RWkWWkWR', 'RWWWWWWR'], 16, BY + 5 + (1 if nod else 0))
    blanket(f, top=27, k=k)
    if k == 9:
        f.art(['RRRRRRRR', 'RRRRRRRR'], 16, 27)
    if not lamp:
        P.zzz(f, info, t, n, c='w')


def bed_warm_milk(f, t, n):
    """A mug of warm milk before bed, blowing on it, sipping, a contented sigh."""
    k = t % n
    window(f, 25, 4, sky='b')
    P.moon(f, 30, 6)
    sip = k % 8 in (3, 4, 5)
    info = clawd(f, x=6, la='mid', ra='mid', eyes='closed' if sip else 'blink', lookv=1, view='qr')
    hx, hy = info['rh']
    x, y = int(hx) - 3, int(hy) - 3 - (2 if sip else 0)
    f.rect(x, y, 5, 5, 'W')
    f.rect(x, y, 5, 1, 'w')
    f.rect(x + 5, y + 1, 1, 3, 'W')
    if not sip:
        for i in range(2):
            sy = y - 2 - ((k + i * 2) % 4)
            f.put(x + 1 + i * 2, sy, 'L')
    if k % 8 == 7:
        f.art(['.LL', 'LLL'], 26, BY + 1)


def wake_sunbeam(f, t, n):
    """A sunbeam reaches its face: it squints, rolls over, gives in and sits up."""
    k = t % n
    bed(f)
    beam = min(k, 5)
    for i in range(beam + 1):
        f.line(36 - i, 0, 24 - i * 2, 22, 'U' if i % 2 else 'y')
    if k < 6:
        clawd(f, x=BX, y=BY + 1, leg_h=0, la='none', ra='none', eyes='closed' if k < 3 else 'squint')
        blanket(f, top=27, k=k)
        return
    if k < 9:
        clawd(f, x=BX - 2, y=BY + 1, leg_h=0, view='ql', la='none', ra='none', eyes='squint')
        blanket(f, top=27, k=k)
        return
    clawd(f, x=BX, y=BY - 3, leg_h=0, la='up' if k < 11 else 'side', ra='up' if k < 11 else 'side', eyes='blink' if k < 11 else 'normal')
    blanket(f, top=29, k=k)
    if k >= 11:
        P.sparkles(f, k, 4, [(32, 6), (8, 10)])


def wake_bed_stretch(f, t, n):
    """Wakes and stretches in bed, arms right up, a toe out from under the blanket."""
    k = t % n
    bed(f)
    big = 2 <= k < 7
    clawd(f, x=BX, y=BY - 2 - (2 if big else 0), h=12 + (2 if big else 0), leg_h=0,
          la='up' if big else 'side', ra='up' if big else 'side', eyes='squint' if big else ('closed' if k < 2 else 'blink'))
    blanket(f, top=27, k=k)
    if big:
        f.rect(33, 29, 2, 2, 'O')
    if k >= 8:
        P.sparkles(f, k, 3, [(8, 8), (31, 6)])


def nap_desk(f, t, n):
    """Dozes off at the desk, head on its arms beside the laptop, a little bubble breathing."""
    k = t % n
    breath = (0, 0, 1, 1)[k % 4]
    info = clawd(f, x=6, y=BY + 3 + breath, h=12 - breath, la='front', ra='front', eyes='closed')
    table(f, 2, 36, top=29)
    f.rect(24, 22, 11, 7, 'g')
    f.rect(25, 23, 9, 5, 'b')
    f.rect(23, 28, 13, 1, 'G')
    r = 1 + breath
    f.ring(25, BY + 2, r, 'C') if r > 1 else f.put(25, BY + 3, 'C')
    if k % 4 == 3:
        P.zzz(f, info, t, n)


HAMMOCK_TREE = ['..EE..', '.EEEE.', 'EEEEEE', '.EEEE.', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..', '..NN..']


def nap_hammock(f, t, n):
    """Naps in a hammock strung between two trees, swinging gently."""
    k = t % n
    sw = (0, 1, 1, 0, -1, -1)[k % 6]
    f.art(HAMMOCK_TREE, 0, GROUND - 24)
    f.art(HAMMOCK_TREE, 34, GROUND - 24)
    f.line(4, 18, 8 + sw, 25, 'T')
    f.line(36, 18, 32 + sw, 25, 'T')
    info = clawd(f, x=BX + sw, y=BY - 2, h=10, leg_h=0, la='none', ra='none', eyes='closed')
    for x in range(8 + sw, 33 + sw):
        dip = 3 - abs(x - 20 - sw) // 4
        f.rect(x, 27 + max(0, dip), 1, 2, 'T')
        if (x + k) % 3 == 0:
            f.put(x, 27 + max(0, dip), 'N')
    P.zzz(f, info, t, n)


def sleep_hug_pillow(f, t, n):
    """Asleep hugging a pillow, rolling over the other way now and then, on its back for a
    moment in between."""
    k = t % n
    bed(f)
    breath = (0, 0, 1, 1)[k % 4]
    if k % 8 == 7:  # rolling over
        clawd(f, y=BY + breath, h=12 - breath, leg_h=0, la='none', ra='none', eyes='closed')
        f.rrect(BX + 4, BY + 5, 8, 5, 'W')
        f.rect(BX + 4, BY + 9, 8, 1, 'G')
        blanket(f, top=28, k=k)
        return
    turned = (k // 8) % 2
    info = clawd(f, x=BX + (2 if turned else -2), y=BY + breath, h=12 - breath, leg_h=0, view='qr' if turned else 'ql',
                 la='none', ra='none', eyes='closed')
    px = 21 if not turned else 13
    f.rrect(px - (8 if not turned else 0), BY + 5, 8, 5, 'W')
    f.rect(px - (8 if not turned else 0), BY + 9, 8, 1, 'G')
    blanket(f, top=28, k=k)
    if k % 8 in (2, 3, 4, 5):
        P.zzz(f, info, t, n)


add('bed_nightcap', '戴上睡帽钻进被窝', 'Nightcap on, into bed', bed_nightcap, n=14, dur=beats(14, 180, {3: 300, 6: 400, 9: 300}))
add('bed_story', '睡前读故事', 'A bedtime story', bed_story, n=14, dur=beats(14, 260, {5: 400, 8: 400, 9: 500}))
add('bed_warm_milk', '睡前一杯热牛奶', 'Warm milk before bed', bed_warm_milk, n=16, dur=200)
add('wake_sunbeam', '被阳光晒醒', 'Woken by the sun', wake_sunbeam, n=14, dur=beats(14, 220, {5: 400, 8: 400, 9: 300}))
add('wake_bed_stretch', '在床上伸个懒腰', 'A stretch in bed', wake_bed_stretch, n=12, dur=beats(12, 200, {2: 300, 5: 400}))
add('nap_desk', '趴在桌上打盹', 'Dozing at the desk', nap_desk, n=16, dur=280)
add('nap_hammock', '吊床上午睡', 'A nap in the hammock', nap_hammock, n=12, dur=260)
add('sleep_hug_pillow', '抱着枕头睡', 'Hugging the pillow', sleep_hug_pillow, n=16, dur=320)
