"""Shared bits for the pet's own scenes: the held-up pose, a few props of its own home.

Files starting with an underscore are helpers, not a theme: render-scenes.py skips them
and puts this folder on the path, so a scene file can `from _common import ...`.
"""
from engine import Canvas, GROUND, BX, BY, clawd
import props as P

# Held up by the mouse, Clawd is pulled a little long by its own weight: the body two columns
# narrower and a row taller, five rows higher, legs two rows longer, arms hanging straight down
# past its belly. The feet end two rows above where they stand.
HOLD_X, HOLD_Y, HOLD_W, HOLD_H = BX + 1, BY - 5, 14, 13
HOLD_LEGS = 5


def limp_arms(f, x, y, w, left=True, right=True, dl=0, dr=0, c='O', length=7):
    """Arms hanging down the sides: a shoulder stub, then the arm hanging a column clear of
    the body down to the top of the legs. `dl`/`dr` swing an arm a column right (+) or
    left (-)."""
    if left:
        f.rect(x - 3, y + 4, 3, 3, c)
        f.rect(x - 4 + dl, y + 7, 3, length, c)
    if right:
        f.rect(x + w, y + 4, 3, 3, c)
        f.rect(x + w + 1 + dr, y + 7, 3, length, c)


def hang(f, swing=0, dy=0, dx=0, leg_h=HOLD_LEGS, la='limp', ra='limp', legdx=None, lift=0, h=HOLD_H, **kw):
    """Clawd held up by the scruff. `swing` (-1, 0, 1) swings it like a pendulum from the
    top of its head: the body a column that way, the legs and the ends of limp arms one
    more. `lift` raises it further. la/ra take clawd()'s arm poses, or 'limp'.
    Gives clawd()'s info."""
    x, y = HOLD_X + dx + swing, HOLD_Y + dy - lift
    if legdx is None:
        legdx = (swing,) * 4
    L = Canvas()
    info = clawd(L, x=x, y=y + HOLD_H - h, w=HOLD_W, h=h, leg_h=leg_h, legdx=legdx,
                 la='none' if la == 'limp' else la, ra='none' if ra == 'limp' else ra, **kw)
    limp_arms(L, x, y + HOLD_H - h, HOLD_W, la == 'limp', ra == 'limp', swing, swing)
    if la == 'limp':
        info['lh'] = (x - 3 + swing, y + 13)
    if ra == 'limp':
        info['rh'] = (x + HOLD_W + 2 + swing, y + 13)
    f.blit(L)
    return info


def swing_of(t, period=8):
    """A slow pendulum: 0, 1, 0, -1 over `period` frames."""
    return (0, 1, 0, -1)[(t % period) * 4 // period]


# A floppy nightcap: blue with pale stripes, the tip and its pompom flopped over to one side.
NIGHTCAP = [
    '.........WW.',
    '........WWWW',
    '......bSbWW.',
    '....SbSbS...',
    '..bSbSbSbS..',
    '.SbSbSbSbSb.',
    'WWWWWWWWWWWWWW',
]


def nightcap(f, info):
    x, y = info['x'], info['y']
    f.art(NIGHTCAP, x + 1, y - len(NIGHTCAP) + 1)


# A laptop seen from behind its lid, a small glowing mark on the back.
LID = ['gggggggggggg', 'gGGGGGGGGGGg', 'gGGGGGGGGGGg', 'gGGGGBBGGGGg', 'gGGGGBBGGGGg', 'gGGGGGGGGGGg', 'gGGGGGGGGGGg', 'kkkkkkkkkkkk']


# The few Chinese characters the scenes write, drawn by hand on the 12x12 grid of
# clawd-400's P.cjk. That one renders them from SimSun at C:/Windows/Fonts, so it only works
# on Windows; these render the same anywhere.
HANZI = {
    '永': ['.....#......', '......#.....', '..#####.....', '......#..#..', '.####.#.#...', '....#.##....',
          '...#..##....', '..#...#.#...', '.#....#..#..', '#.....#...#.', '......#....#', '....###.....'],
    '休': ['...#...#....', '..#....#....', '..#.#######.', '.##....#....', '#.#...###...', '..#..#.#.#..',
          '..#..#.#.#..', '..#.#..#..#.', '..#....#...#', '..#....#....', '..#....#....', '..#....#....'],
    '息': ['.....#......', '..########..', '..#......#..', '..########..', '..#......#..', '..########..',
          '..#......#..', '..########..', '.....#......', '.#.#..#..#..', '#..#.....##.', '...######...'],
}


def hanzi(f, s, x, y, c='K'):
    """Writes `s` (characters from HANZI), each character 12 columns wide and filling the
    12 rows from y down."""
    for i, ch in enumerate(s):
        for j, row in enumerate(HANZI[ch]):
            for k, p in enumerate(row):
                if p == '#':
                    f.put(x + 12 * i + k, y + j, c)


def board(f, x, y, text, c='T', edge='N', tc='K'):
    """A 14-row sign board with `text` (from HANZI) inside its edge, like P.sign(...,
    stick=False)."""
    w = 12 * len(text) + 4
    f.rect(x, y, w, 14, c)
    f.box(x, y, w, 14, edge)
    hanzi(f, text, x + 2, y + 1, tc)


def land_dust(f, x0, x1, p):
    P.dust(f, x0, GROUND, p)
    P.dust(f, x1, GROUND, p, flip=True)


# ---------------------------------------------------------------------- furniture
def table(f, x, w, top=29, c='N', edge='n'):
    """A low table standing on the floor, its top at row `top`."""
    f.rect(x, top, w, 2, c)
    f.rect(x, top + 1, w, 1, edge)
    f.rect(x + 1, top + 2, 2, GROUND - top - 2, edge)
    f.rect(x + w - 3, top + 2, 2, GROUND - top - 2, edge)


def window(f, x, y, w=14, h=12, sky='S', frame='G'):
    """A window on the wall: frame, sky, a cross bar."""
    f.rect(x, y, w, h, frame)
    f.rect(x + 1, y + 1, w - 2, h - 2, sky)
    f.rect(x + w // 2, y + 1, 1, h - 2, frame)
    f.rect(x + 1, y + h // 2, w - 2, 1, frame)


def bed(f):
    """The bed it sleeps in (as life_bed_sleep): headboard and pillow behind, the blanket
    pulled up over it. Draw Clawd between bed() and blanket()."""
    f.rrect(5, 14, 30, 22, 'N')
    f.rect(6, 15, 28, 1, 'n')
    f.rect(5, 18, 30, 1, 'n')
    f.rrect(9, 20, 22, 6, 'W')
    f.rect(9, 25, 22, 1, 'G')
    f.put(9, 21, 'G')
    f.put(30, 21, 'G')


def blanket(f, top=27, k=0):
    f.rect(6, top, 28, 35 - top, 'B')
    f.rect(6, top, 28, 1, 'W')
    f.rect(6, top + 1, 28, 1, 'G')
    for (sx, sy) in ((9, 3), (16, 5), (23, 3), (30, 5), (12, 7), (27, 7)):
        if top + sy < 35:
            f.art(['.S.', 'SWS', '.S.'] if (sx + k // 4) % 2 else ['S'], sx - 1, top + sy - 1)
    f.rect(5, 35, 2, 1, 'n')
    f.rect(33, 35, 2, 1, 'n')
