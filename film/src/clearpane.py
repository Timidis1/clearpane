# The loop at the top of my readme: the logo, then the screens of Windows that have a new look.
#   python film/src/clearpane.py out.webp            all of it
#   python film/src/clearpane.py out.png 1.5 4.2 …   single moments, one below the other
import ctypes, subprocess, sys

sys.path.insert(0, 'film/src')
from stage import *

ctypes.windll.kernel32.SetPriorityClass(ctypes.windll.kernel32.GetCurrentProcess(), 0x4000)
ROOT = os.path.dirname(HERE)
EXE = os.path.abspath(os.environ.get('CLEARPANE', 'target/release/clearpane.exe'))
STEP, FPS = 3.4, 25
TOP, TALL = 60, 960  # what is left of 1920 x 1080
CY, Z = 948, 1.35  # the middle of the bar, and how large it is
WHITE = (0.975, 0.972, 1.0)
VOLUME = [f'pill-volume:0.{n}' for n in range(30, 73, 3)]
SCENES = [('violet', '#8b7bff'), ('blue', '#8b7bff'), ('coral', '#ff7d5c'), ('mint', '#2fd0b0')]
VIEWS = ['bar', 'pill-music', 'pill-toast', 'pill-code', *VOLUME]
MORE = {'blue': ['menu-desktop', 'menu-view', 'menu-sort'], 'coral': ['desk-tasks', 'desk-themes'], 'mint': ['player-lyrics', 'widget-sports', 'discord-panel']}
J = {}
ART = f'{ROOT}/art'
if not os.path.exists(ART + '/notes.png'):
    os.makedirs(ART, exist_ok=True)
    subprocess.run([sys.executable, 'film/src/art.py'], check=True)
for n, accent in SCENES:
    d = f'{ROOT}/layers/clearpane-{n}'
    if not os.path.exists(d + '/layers.json'):
        os.makedirs(d, exist_ok=True)
        subprocess.run([EXE, '--render', 'layers', d, f'accent={accent}', 'scale=3', *[f'{k}={ART}/{f}.png' for k, f in (('cover', 'cover'), ('face', 'face'), ('icon', 'notes'))], *VIEWS, *MORE.get(n, [])], check=True)
    J[n] = json.load(open(d + '/layers.json', encoding='utf8'))
    J[n]['palette']['top'][3], J[n]['palette']['bottom'][3] = 0.50, 0.62


def layer(s, m, th, name, alpha=1.0, src=None, at=(0, 0), z=1.0, soft=0.0, clip=None):
    v = J[th][name]
    w, h = v['at'][2:]
    s.pic(m, f'{ROOT}/layers/clearpane-{th}/{v["file"]}', (*at, w * z, h * z), alpha, bias=-0.35 + soft, clip=clip or (0, 0, 0, 0), clipr=20.0)
    return v


def up(t, t0, x, y, w, h, z=1.0, rise=46, sp=(15, 0.78), frm=(0.5, 1.0)):
    """How a window arrives: a little smaller, from below. The rest is in its own pixels."""
    k, _ = spring(*sp, 0, 0, 1, t - t0)
    return FLAT @ T(x, y + rise * (1 - k)) @ S(z) @ around(w * frm[0], h * frm[1], S(lerp(0.90, 1, k))), ramp(t, t0, t0 + 0.16)


def panel(s, t, t0, th, name, x, y, z=1.0, sweep=True, **k):
    v = J[th][name]
    w, h = v['at'][2:]
    m, a = up(t, t0, x, y, w, h, z, **k)
    if a > 0:
        u = (t - t0 - 0.1) / 1.1
        s.glass(m, [(0, 0, w, h)], [v['radius'] or 28], J[th]['palette'], alpha=a, lens=14, sweep=lerp(-300, w + h * 0.5, u) if sweep else -1e5)
        layer(s, m, th, name, a)
    return m, a


def pointer(s, x, y, press=0.0, alpha=1.0):
    if 'pointer' not in s.tx:
        q, P = 16, [(0, 0), (0, 17.2), (4.2, 13.4), (7.0, 19.9), (10.0, 18.6), (7.3, 12.3), (12.6, 12.0)]
        im = Image.new('L', (30 * q, 30 * q))
        ImageDraw.Draw(im).polygon([((a + 4) * q, (c + 4) * q) for a, c in P], fill=255)
        rim = im.filter(ImageFilter.MaxFilter(19)).filter(ImageFilter.GaussianBlur(3))
        dark = im.filter(ImageFilter.GaussianBlur(q * 1.4)).point(lambda v: v * 0.45)
        out = Image.merge('RGBA', [im, im, im, Image.fromarray(np.maximum(np.asarray(rim), np.asarray(dark)))])
        s.load('pointer', out.resize((240, 240), Image.LANCZOS))
    k = 1.9 * (1 - 0.14 * press)
    s.pic(FLAT, 'pointer', (x - 4 * k, y - 4 * k, 30 * k, 30 * k), alpha)


# ---- the bar
ORDER = ['cpu', 'status', 'pill', 'apps']
WIDE, TALLER = Track(200), Track(46)
STATE = [(0, 'pill-music'), (STEP, 'pill-code'), (2 * STEP, 'pill-toast'), (3 * STEP, 'pill-music')]
L = STEP * len(SCENES)
STATE = [(a + q * L, n) for q in range(3) for a, n in STATE]
for a, n in STATE:
    w, h = J['violet'][n]['at'][2:]
    WIDE.to(a, w)
    TALLER.to(a, h)


def islands(t):
    pw, ph = WIDE(t), TALLER(t)
    ws = [pw if n == 'pill' else J['violet']['bar/' + n]['at'][2] for n in ORDER]
    x, r = -(sum(ws) + 8 * (len(ws) - 1)) / 2, {}
    for n, w in zip(ORDER, ws):
        r[n] = (x, 23 - ph, w, ph) if n == 'pill' else (x, -20, w, 40)
        x += w + 8
    return r


def loud(t, i):
    p = 2 * math.pi * t / L
    return clamp(0.5 + 0.26 * math.sin(p * (13 + 2 * i) + i * 1.9) + 0.2 * math.sin(p * (24 - 3 * i) + i))


def bar(s, t, u, th):
    m, r = FLAT @ T(960, CY) @ S(Z), islands(t)
    s.glass(m, [r[n] for n in ORDER], [min(24, r[n][3] / 2) for n in ORDER], J[th]['palette'], lens=15, sweep=lerp(-900, 900, clamp(u / 1.3)), clear=0.05)
    for n in ORDER:
        x, y, w, h = r[n]
        if n != 'pill':
            v = layer(s, m, th, 'bar/' + n, at=(x, y))
            for p in v['sprites'] if n in ('apps', 'status') else []:
                a, b, c, d = p['at']
                s.pic(m, f'{ROOT}/layers/clearpane-{th}/{p["file"]}', (x + a, y + b, c, d))
            continue
        for i, (t0, view) in enumerate(STATE):
            t1 = STATE[i + 1][0] if i + 1 < len(STATE) else 1e9
            if not t0 <= t <= t1 + 0.12:
                continue
            a, o = ramp(t, t0 + 0.05, t0 + 0.24), 1 - ramp(t, t1, t1 + 0.09)
            v = J[th][view]
            vw, vh = v['at'][2:]
            q = m @ T(x + w / 2, y + h / 2) @ S(lerp(0.9, 1, a) * lerp(1.05, 1, o))
            layer(s, q, th, view, a * o, at=(-vw / 2, -vh / 2), soft=2 * (1 - a), clip=(-w / 2, -h / 2, w, h))
            if v['wave']:
                a_, b_, c_, d_ = v['wave']['at']
                for k in range(5):
                    g = max(3.2, d_ * loud(t, k))
                    s.line(q, (-vw / 2 + a_ + (k + 0.5) * c_ / 5 - 1.6, -vh / 2 + b_ + (d_ - g) / 2, 3.2, g), 1.6, 0, (0, 0, 0, 0), fill=(*v['wave']['colour'][:3], a * o))


# ---- the scenes
def logo(s, t, u, th):
    f, q, gap = 124, 158, 40
    w = font(f, 600).getlength('Smooth Clearpane')
    x = 960 - (q + gap + w) / 2
    s.shade(FLAT, 960, 450, 980, 260, 0.45)
    k = 1 + 0.05 * pulse(u, 0.05, 0.06, 0.2)
    s.pic(FLAT @ around(x + q / 2, 420, S(k)), 'docs/images/icon.png', (x, 420 - q / 2, q, q))
    s.say(FLAT, 'Smooth Clearpane', x + q + gap, 420 + 43, f, WHITE, shadow=0.3)
    s.say(FLAT, 'Windows 11, in glass', 960, 610, 46, (0.86, 0.84, 0.95), weight=450, shadow=0.3, anchor='m')


def explorer(s, t, u, th):
    if 'explorer' not in s.tx:
        # The window is a real one, cut out of the picture further down in the readme.
        im = Image.open('docs/images/files.jpg').crop((151, 151, 1330, 799)).convert('RGBA')
        big = Image.new('L', (im.width * 4, im.height * 4))
        ImageDraw.Draw(big).rounded_rectangle((0, 0, big.width - 1, big.height - 1), 22 * 4, fill=255)
        im.putalpha(big.resize(im.size, Image.LANCZOS))
        s.load('explorer', im)
    m, a = up(u, 0.16, 72, 178, 1179, 648, 0.98)
    if a > 0:
        s.glass(m, [(1, 1, 1177, 646)], [21], J[th]['palette'], alpha=a, lens=0)
        s.pic(m, 'explorer', (0, 0, 1179, 648), a)
    z, x, y = 1.12, 1290, 330
    px = Track(1500).tween(0.35, 0.45, x).tween(1.0, 0.35, x + 120).tween(1.95, 0.3, x + 126)
    py = Track(780).tween(0.35, 0.45, y).tween(1.0, 0.35, y + 26 * z).tween(1.95, 0.3, y + 60 * z)
    o = dict(z=z, sweep=False, rise=0, sp=(24, 0.8), frm=(0, 0))
    m, a = up(u, 0.86, x, y, 206, 347, z, 0, (24, 0.8), (0, 0))
    if a > 0:
        v = J[th]['menu-desktop']['at']
        s.glass(m, [(0, 0, v[2], v[3])], [16], J[th]['palette'], alpha=a, lens=12)
        for t0, t1, row in ((1.32, 2.2, 24), (2.2, 9, 58)):
            k = ramp(u, t0 - 0.05, t0 + 0.06) * (1 - ramp(u, t1 - 0.05, t1 + 0.06))
            s.line(m, (7, row - 17, v[2] - 14, 34), 10, 0, (0, 0, 0, 0), fill=(1, 1, 1, 0.16 * k))
        layer(s, m, th, 'menu-desktop', a)
        sx = x + (v[2] + 4) * z
        if u < 2.28:
            panel(s, u, 1.42, th, 'menu-view', sx, y, **o)
        panel(s, u, 2.28, th, 'menu-sort', sx, y + 34 * z, **o)
    pointer(s, px(u), py(u), pulse(u, 0.82, 0.05, 0.12), ramp(u, 0.3, 0.45))


def windows(s, t, u, th):
    z = 0.985
    panel(s, u, 0.14, th, 'desk-tasks', 74, 150, z)
    panel(s, u, 0.26, th, 'desk-themes', 74 + 900 * z + 32, 150, z)


def music(s, t, u, th):
    r = islands(t)['pill']
    c = 960 + (r[0] + r[2] / 2) * Z
    low = 896
    for t0, n, z, x in ((0.34, 'widget-sports', 1.32, c - 214 - 40 - 400 * 1.32), (0.44, 'discord-panel', 1.32, c + 214 + 40)):
        panel(s, u, t0, th, n, x, low - J[th][n]['at'][3] * z, z)
    m, a = panel(s, u, 0.12, th, 'player-lyrics', c - 136 * 1.52, low - 436 * 1.52, 1.52, rise=90, sp=(15, 0.7))
    for (t0, line), end in zip(SONG, [t0 for t0, _ in SONG[1:]] + [99]):
        k = ramp(u, t0, t0 + 0.3)
        s.say(m, line, 136, 232 - 12 * k, 17, WHITE, a * k * (1 - ramp(u, end - 0.02, end + 0.2)), blur=2 * (1 - k), anchor='m', shadow=0.4)


SONG = [(0.5, 'We left the city lights'), (1.7, 'and the sky began to move')]
DRAW = dict(violet=logo, blue=explorer, coral=windows, mint=music)


def draw(s, t, i):
    th, u = SCENES[i][0], t - math.floor(t / STEP) * STEP
    if math.floor(t / STEP) % len(SCENES) != i:
        u += STEP  # it is on its way out
    acc = tuple(J[th]['palette']['accent'][:3])
    now = t % STEP
    s.wall(
        FLAT,
        (0, 0, 1920, 1080),
        th,
        [3.4, 6.0, 9.4, 14.0][i] + 0.8 * math.sin(2 * math.pi * t / L + i),
        dim=0.74,
        org=(-160, 0, 1300, 0),
        rip=[(960, CY, 1500 * now, 0.8 * math.exp(-now * 2.2))] if now < 1.4 else [],
        ripc=acc,
    )
    s.light(FLAT, 960, CY, 420, acc, 0.2 + 0.3 * pulse(now, 0.02, 0.02, 0.3), 1.8)
    s.frost(26)
    DRAW[th](s, t, u, th)
    bar(s, t, now, th)


def both(s, t):
    i, u, d = int(t / STEP) % len(SCENES), t % STEP, 0.85
    if u >= d:
        s.begin(s.A)
        draw(s, t, i)
        return s.A
    s.begin(s.A)
    draw(s, t, (i - 1) % len(SCENES))
    s.begin(s.B)
    draw(s, t, i)
    v = u / d
    s.wipe(s.A, s.B, s.C, 960, CY, 2300 * (1 - (1 - v) ** 2.4), (1 - v) ** 0.7, J[SCENES[i][0]]['palette']['accent'][:3], 0.8 * (1 - v) ** 1.2)
    return s.C


def frame(s, t, sub=8):
    for i in range(sub):
        s.expose(both(s, L + t + (i + 0.5) / sub * 0.5 / FPS), sub, i == 0)
    im = s.develop(1, bloom=0.34, vig=0.22, nv12=False, grain=0.0)
    return Image.fromarray(im[TOP : TOP + TALL]).resize((1280, TALL * 2 // 3), Image.LANCZOS)


if __name__ == '__main__':
    s, out = Stage(1920, 1080), sys.argv[1]
    if len(sys.argv) > 2:
        ims = [frame(s, float(t), 4) for t in sys.argv[2:]]
        sheet = Image.new('RGB', (1280, 646 * len(ims) - 6))
        for i, im in enumerate(ims):
            sheet.paste(im, (0, 646 * i))
        sheet.save(out)
    else:
        ims = [frame(s, n / FPS) for n in range(round(L * FPS))]
        ims[0].save(out, save_all=True, append_images=ims[1:], duration=1000 // FPS, loop=0, quality=72, method=4, minimize_size=False)
