#!/usr/bin/env python3
"""What Free Solo leaves in sight on the whole mountain, read from the disc:
nothing is run, and no track has to be ridden.

    tools/free_solo_survey.py GAME.iso OUT_DIR      (or a BAM.BIG)

Writes to OUT_DIR, which must stay private (names and pictures of the game):
    report.html  by track: the scenery no family takes, nearest to the race
                 line first, and the patches that may be painted, with their
                 pictures
    kinds.tsv    every kind of instance: track section, family, how many,
                 the nearest one's distance to a race or AI line, its id
    marks.tsv    every shining or unrepeated picture of the terrain
    grounds.tsv, grounds.html
                 the repeated pictures without shine: what an erased mark may
                 borrow, to tell snow from wood, road or rock

The families are read from crates/ssx3/src/mods/free_solo_scenery.rs. What is
solid is not on the disc (the scripts decide): the game keeps it in sight for
most families. Formats: docs/mods/free-solo.md. Standard library only.
"""
import base64, collections, html, math, os, re, struct, sys, zlib

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
SCENERY = os.path.join(ROOT, 'crates/ssx3/src/mods/free_solo_scenery.rs')
NO_SHINE = 0xffff
METRE = 100.0
NEAR = 60          # metres: further from any line is "far"


def u16(d, o): return struct.unpack_from('<H', d, o)[0]
def u32(d, o): return struct.unpack_from('<I', d, o)[0]
def floats(d, o, n): return struct.unpack_from('<%df' % n, d, o)


# --- The files. ---

def disc_file(f, path):
    """(offset, size) of a file of an ISO 9660 image."""
    f.seek(16 * 2048)
    root = f.read(2048)[156:190]
    sector, size = u32(root, 2), u32(root, 10)
    for part in path.upper().split('/'):
        f.seek(sector * 2048)
        d = f.read(size)
        o = 0
        while o < len(d):
            n = d[o]
            if n == 0:
                o = (o // 2048 + 1) * 2048
                continue
            name = d[o + 33:o + 33 + d[o + 32]].split(b';')[0].decode('latin1')
            if name.upper() == part:
                sector, size = u32(d, o + 2), u32(d, o + 10)
                break
            o += n
        else:
            sys.exit('%s: not on the disc' % path)
    return sector * 2048, size


def members(f, base):
    """Name -> (offset, size) of a plain BIGF archive."""
    f.seek(base)
    head = f.read(0x10000)
    if head[:4] != b'BIGF':
        sys.exit('not a BIGF archive')
    out, o = {}, 16
    for _ in range(struct.unpack_from('>I', head, 8)[0]):
        at, size = struct.unpack_from('>II', head, o)
        end = head.index(0, o + 8)
        name = head[o + 8:end].decode('latin1').lower().replace('\\', '/')
        out[name.rsplit('/', 1)[-1]] = (base + at, size)
        o = end + 1
    return out


def unpack(s):
    """RefPack."""
    if s[1] != 0xfb:
        raise ValueError('not RefPack')
    wide = 4 if s[0] & 0x80 else 3
    i = 2 + wide * (2 if s[0] & 1 else 1)
    out = bytearray()
    while True:
        a = s[i]
        if a < 0x80:
            b = s[i + 1]; i += 2
            lit, n, back = a & 3, ((a >> 2) & 7) + 3, ((a & 0x60) << 3) + b + 1
        elif a < 0xc0:
            b, c = s[i + 1], s[i + 2]; i += 3
            lit, n, back = b >> 6, (a & 0x3f) + 4, ((b & 0x3f) << 8) + c + 1
        elif a < 0xe0:
            b, c, d = s[i + 1], s[i + 2], s[i + 3]; i += 4
            lit, n = a & 3, ((a & 0x0c) << 6) + d + 5
            back = ((a & 0x10) << 12) + (b << 8) + c + 1
        else:
            i += 1
            lit = a & 3 if a >= 0xfc else ((a & 0x1f) + 1) * 4
            out += s[i:i + lit]
            i += lit
            if a >= 0xfc:
                return bytes(out)
            continue
        if lit:
            out += s[i:i + lit]
            i += lit
        p = len(out) - back
        if back >= n:
            out += out[p:p + n]
        else:
            piece = bytes(out[p:])
            out += (piece * (n // back + 1))[:n]


def records(f, base, size):
    """(kind, id, data) of every resource of the world stream: blocks with a
    tag and a size, the last of a group tagged CEND; unpacked, each group is a
    run of resources behind 8-byte headers."""
    o, run, shown = 0, bytearray(), -1
    while o + 8 <= size:
        f.seek(base + o)
        head = f.read(8)
        n = u32(head, 4)
        if not head.startswith(b'C') or n < 8 or o + n > size:
            o += 4      # padding up to the next group
            continue
        run += unpack(f.read(n - 8))
        o += n
        if 20 * o // size != shown:
            shown = 20 * o // size
            print('reading the mountain: %d%%' % (5 * shown), file=sys.stderr)
        if head[:4] != b'CEND':
            continue
        p = 0
        while p + 8 <= len(run):
            word, rid = struct.unpack_from('<II', run, p)
            n = word >> 8
            if p + 8 + n > len(run):
                print('a resource is cut (kind %d)' % (word & 255), file=sys.stderr)
                break
            yield word & 255, rid, bytes(run[p + 8:p + 8 + n])
            p += 8 + n
        run = bytearray()


def instance_names(psm, phm):
    """Id -> name: section 1 of both files."""
    o = p = 12
    for _ in range(u32(psm, 8)):
        w, n = u32(psm, o), u32(psm, o + 4)
        if w & 255 == 1:
            names = psm[o + 8:o + 8 + (w >> 8)].split(b'\0')
            return {u32(phm, p + 16 + 16 * i): names[i].decode('latin1') for i in range(n)}
        o += 8 + (w >> 8)
        p += 8 + (u32(phm, p) >> 8)
    sys.exit('no instance names')


# --- The families, as the game's module has them. ---

def families():
    with open(SCENERY, encoding='utf-8') as f:
        src = f.read()
    words = lambda s: re.findall(r'"([^"]+)"', re.sub(r'//.*', '', s))
    kept = words(re.search(r'const KEPT:.*?&\[(?=\n)(.*?)\n\];', src, re.S)[1])
    found = re.findall(r'label: "([^"]+)",.*?names: &\[(.*?)\]', src, re.S)
    if not kept or len(found) < 8:
        sys.exit('cannot read the families in free_solo_scenery.rs')
    # At the start of the kind, or of one of its words.
    rule = lambda ps: re.compile('(?:^|_)(?:%s)$' % '|'.join(
        re.escape(p).replace(r'\*', '.*') for p in ps))
    kept, rules = rule(kept), [(label, rule(words(names))) for label, names in found]

    def family(kind):
        if kept.search(kind):
            return 'kept'
        return next((label for label, r in rules if r.search(kind)), '')
    return family


TRACK = re.compile(r'[a-e][a-z]{2}[1-9]$')


def kind_of(name):
    """As `kind` in free_solo_scenery.rs."""
    name = name.lower()
    words = name.split('_')
    while words and (not words[0].strip('0123456789') or TRACK.match(words[0])
                     or words[0] in ('mdl', 'top', 'ip', 'obj', 'a', 'b', 'c', 'd', 'e')):
        words.pop(0)
    words = [w for w in words if not TRACK.match(w)]
    while len(words) > 1 and not words[-1].strip('0123456789'):
        words.pop()
    return '_'.join(words).rstrip('0123456789') or name


# --- The lines. ---

def path_points(d):
    """Points every few metres along the AI and race lines of a path file."""
    o = 4
    for _table in range(2):
        count = u32(d, o); o += 4
        for _ in range(count):
            fields = u32(d, o); o += 4
            for _ in range(fields):
                o += 8 + u32(d, o + 4)
            nodes, events = u32(d, o), u32(d, o + 4)
            at = list(floats(d, o + 8, 3))
            o += 8 + 36
            for _ in range(nodes):
                x, y, z, far = floats(d, o, 4); o += 16
                steps = max(1, int(far / 500))
                for s in range(steps):
                    k = far * s / steps
                    yield at[0] + x * k, at[1] + y * k, at[2] + z * k
                at = [at[0] + x * far, at[1] + y * far, at[2] + z * far]
            yield tuple(at)
            o += 16 * events


class Lines:
    CELL = NEAR * METRE

    def __init__(self):
        self.cells = collections.defaultdict(list)

    def add(self, p):
        self.cells[tuple(int(v // self.CELL) for v in p)].append(p)

    def metres(self, p):
        x, y, z = (int(v // self.CELL) for v in p)
        near = (math.dist(p, q)
                for a in (x - 1, x, x + 1) for b in (y - 1, y, y + 1) for c in (z - 1, z, z + 1)
                for q in self.cells.get((a, b, c), ()))
        far = min(near, default=math.inf) / METRE
        return far if far < NEAR else math.inf


# --- The pictures (as crates/ssx3-gfx/src/tex.rs reads them). ---

BLOCK32 = [[0, 1, 4, 5, 16, 17, 20, 21], [2, 3, 6, 7, 18, 19, 22, 23],
           [8, 9, 12, 13, 24, 25, 28, 29], [10, 11, 14, 15, 26, 27, 30, 31]]
BLOCK16 = [[0, 2, 8, 10], [1, 3, 9, 11], [4, 6, 12, 14], [5, 7, 13, 15],
           [16, 18, 24, 26], [17, 19, 25, 27], [20, 22, 28, 30], [21, 23, 29, 31]]
WORD = [[[0, 1, 4, 5, 8, 9, 12, 13], [2, 3, 6, 7, 10, 11, 14, 15]],
        [[8, 9, 12, 13, 0, 1, 4, 5], [10, 11, 14, 15, 2, 3, 6, 7]]]


def at32(x, y, pages):
    """Which word of memory a 32-bit pixel is."""
    page = y // 32 * pages + x // 64
    x, y = x % 64, y % 32
    return page * 2048 + BLOCK32[y // 8][x // 8] * 64 + (y & 7) // 2 * 16 + WORD[0][y & 1][x & 7]


def at8(x, y, pages):
    """Which byte an 8-bit pixel is."""
    page = y // 64 * pages + x // 128
    x, y = x % 128, y % 64
    wx, wy = x % 16, y % 4
    table = (wy >> 1) ^ (y // 4 & 1)
    word = BLOCK32[y // 16][x // 16] * 64 + y % 16 // 4 * 16 + WORD[table][wy & 1][wx & 7]
    return page * 8192 + word * 4 + ((wx & 8) >> 2) + (wy >> 1)


def at4(x, y, pages):
    """Which half byte a 4-bit pixel is."""
    page = y // 128 * pages + x // 128
    x, y = x % 128, y % 128
    wx, wy = x % 32, y % 4
    column = y % 16 // 4
    table = (wy >> 1) ^ (column & 1)
    word = BLOCK16[y // 16][x // 32] * 64 + column * 16 + WORD[table][wy & 1][wx & 7]
    return page * 16384 + word * 8 + ((wx & 0x18) + ((wy & 2) << 1)) // 4


def picture(d):
    """(width, height, RGB bytes) of a shape."""
    fmt, w, h, flags = d[0], u16(d, 4), u16(d, 6), u32(d, 12)
    body = lambda o: o + (u32(d, o + 16) if u32(d, o + 12) & 0x1000 else 16)
    px = d[body(0):]
    if fmt == 5:
        return w, h, b''.join(px[4 * i:4 * i + 3] for i in range(w * h))
    if fmt not in (1, 2):
        raise ValueError('shape format %d' % fmt)
    pal = d[body(u32(d, 0) >> 8):]
    colours = 16 if fmt == 1 else 256
    # 256-colour palettes swap entries 8-15 and 16-23 of each 32.
    swap = lambda k: k if fmt == 1 else k & 0xe7 | (k & 8) << 1 | (k & 16) >> 1
    lut = [pal[4 * swap(k):4 * swap(k) + 3] for k in range(colours)]
    if not flags & 0x2000:
        if fmt == 2:
            return w, h, b''.join(lut[i] for i in px[:w * h])
        return w, h, b''.join(lut[px[i // 2] >> 4 * (i & 1) & 15] for i in range(w * h))
    # Stored as the 32-bit pixels that put it in the GS's memory.
    if fmt == 2:
        uw, uh = w // 2, h // 2
    else:
        uw, uh = (w // 4, h // 2) if w != h else (h // 2, w // 4)
    uw, uh = max(uw, 1), max(uh, 1)
    memory = {}
    pages = (uw + 63) // 64
    for y in range(uh):
        for x in range(uw):
            memory[at32(x, y, pages)] = px[4 * (y * uw + x):4 * (y * uw + x) + 4]
    none = bytes(4)
    pages = max(1, (w + 63) // 64 // 2)
    out = bytearray()
    for y in range(h):
        for x in range(w):
            if fmt == 2:
                i = at8(x, y, pages)
                v = memory.get(i // 4, none)[i % 4]
            else:
                i = at4(x, y, pages)
                v = memory.get(i // 8, none)[i % 8 // 2] >> 4 * (i & 1) & 15
            out += lut[v]
    return w, h, bytes(out)


def png(w, h, rgb):
    chunk = lambda t, b: struct.pack('>I', len(b)) + t + b + struct.pack('>I', zlib.crc32(t + b))
    rows = b''.join(b'\0' + rgb[3 * w * y:3 * w * (y + 1)] for y in range(h))
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(rows, 9)) + chunk(b'IEND', b''))


# --- The survey. ---

def survey(f, base):
    files = members(f, base)
    def read(name):
        at, size = files[name]
        f.seek(at)
        return f.read(size)
    names = instance_names(read('bam.psm'), read('bam.phm'))
    sdb = read('bam.sdb')
    sections = [sdb[0x50 + 0x58 * i:0x60 + 0x58 * i].split(b'\0')[0].decode('latin1')
                for i in range(u32(sdb, 8))]
    lines, things, patches, shapes = Lines(), {}, {}, {}
    for kind, rid, d in records(f, *files['bam.ssb']):
        if kind == 1 and len(d) >= 0x1a6:
            us, vs = floats(d, 0x20, 8)[0::2], floats(d, 0x20, 8)[1::2]
            patches[rid] = (u16(d, 0x1a0), u16(d, 0x1a4), u32(d, 0xc),
                            max(max(us) - min(us), max(vs) - min(vs)), floats(d, 0x140, 3))
        elif kind == 3 and len(d) >= 0x60:
            things[rid] = floats(d, 0x50, 3)
        elif kind == 9:
            if shapes.setdefault(rid >> 8, d) != d:
                print('picture %d differs in section %d' % (rid >> 8, rid & 255), file=sys.stderr)
        elif kind == 14:
            try:
                for p in path_points(d):
                    lines.add(p)
            except (struct.error, OverflowError, ValueError) as e:
                print('path file %#x: %s' % (rid, e), file=sys.stderr)
    return sections, names, lines, things, patches, shapes


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    image, out = sys.argv[1:]
    os.makedirs(out, exist_ok=True)
    with open(image, 'rb') as f:
        base = 0
        if f.read(4) != b'BIGF':
            base, _ = disc_file(f, 'DATA/WORLDS/BAM.BIG')
        sections, names, lines, things, patches, shapes = survey(f, base)
    print('%d instances, %d names, %d patches, %d pictures, %d cells of lines' % (
        len(things), len(names), len(patches), len(shapes), len(lines.cells)), file=sys.stderr)
    track = lambda s: sections[s] if s < len(sections) else '?'
    metres = lambda v: 'far' if v == math.inf else '%.0f' % v

    family = families()
    kinds = {}
    for rid, at in things.items():
        key = rid & 255, kind_of(names.get(rid, '(no name)'))
        far = lines.metres(at)
        count, near, who = kinds.get(key, (0, math.inf, rid))
        kinds[key] = (count + 1,) + ((far, rid) if far < near else (near, who))
    marks, grounds = {}, {}
    for rid, (texture, shine, flags, repeats, at) in patches.items():
        far = lines.metres(at)
        if shine == NO_SHINE and repeats > 1.5:
            key = rid & 255, texture
            n, near, who = grounds.get(key, (0, math.inf, rid))
            grounds[key] = (n + 1,) + ((far, rid) if far < near else (near, who))
            continue
        m = marks.setdefault((rid & 255, texture, shine),
                             [0, math.inf, rid, repeats, repeats, set()])
        m[0] += 1
        if far < m[1]:
            m[1], m[2] = far, rid
        m[3], m[4] = min(m[3], repeats), max(m[4], repeats)
        m[5].add(flags)

    with open(os.path.join(out, 'kinds.tsv'), 'w', encoding='utf-8') as t:
        t.write('section\ttrack\tfamily\tkind\tcount\tmetres\tnearest\n')
        for (s, kind), (n, far, rid) in sorted(kinds.items()):
            t.write('%d\t%s\t%s\t%s\t%d\t%s\t%#x\n' % (
                s, track(s), family(kind), kind, n, metres(far), rid))
    with open(os.path.join(out, 'marks.tsv'), 'w', encoding='utf-8') as t:
        t.write('section\ttrack\ttexture\tshine\tcount\tmetres\tnearest\trepeats\tflags\n')
        for (s, tex, shine), (n, far, rid, lo, hi, flags) in sorted(marks.items()):
            t.write('%d\t%s\t%d\t%d\t%d\t%s\t%#x\t%.1f-%.1f\t%s\n' % (
                s, track(s), tex, -1 if shine == NO_SHINE else shine, n, metres(far), rid,
                lo, hi, ' '.join('%#x' % v for v in sorted(flags))))

    with open(os.path.join(out, 'grounds.tsv'), 'w', encoding='utf-8') as t:
        t.write('section\ttrack\ttexture\tcount\tmetres\tnearest\n')
        for (s, tex), (n, far, rid) in sorted(grounds.items()):
            t.write('%d\t%s\t%d\t%d\t%s\t%#x\n' % (s, track(s), tex, n, metres(far), rid))

    images = {}
    for tex in sorted({t for _, t, _ in marks} | {t for _, t in grounds}):
        d = shapes.get(tex)
        try:
            data = base64.b64encode(png(*picture(d))).decode()
            images[tex] = '<img src="data:image/png;base64,%s">' % data
        except (TypeError, ValueError, IndexError, struct.error) as e:
            head = d[:32].hex(' ') if d else 'not on the disc'
            images[tex] = '<code>%s<br>%s</code>' % (html.escape(str(e)), head)
    page = ['<!DOCTYPE html><meta charset="utf-8"><title>Free Solo survey</title><style>'
            'body{font:14px sans-serif;background:#222;color:#eee;margin:16px}'
            'figure{display:inline-block;margin:4px;width:136px;vertical-align:top;font-size:11px}'
            'img{width:128px;height:128px;object-fit:contain;background:#555}'
            'code{font-size:9px;overflow-wrap:anywhere}</style>']
    with open(os.path.join(out, 'grounds.html'), 'w', encoding='utf-8') as t:
        t.write('\n'.join(page))
        for tex in sorted({t for _, t in grounds}):
            t.write('<figure id="g%d">%s%d</figure>\n' % (tex, images[tex], tex))
    for tex, img in images.items():
        if not any(t == tex for _, t, _ in marks):
            continue
        page.append('<template id="t%d">%s</template>' % (tex, img))
    for s in sorted({k[0] for k in kinds} | {k[0] for k in marks}):
        page.append('<h2>%d %s</h2><p>' % (s, html.escape(track(s))))
        left = sorted((far, kind, n) for (x, kind), (n, far, _) in kinds.items()
                      if x == s and not family(kind) and far < math.inf)
        page.append(html.escape(', '.join(
            '%s x%d (%s m)' % (kind, n, metres(far)) for far, kind, n in left)) + '</p>')
        for (x, tex, shine), (n, far, *_rest) in sorted(marks.items()):
            if x == s:
                page.append('<figure data-t="%d">%d, shine %d<br>x%d, %s m</figure>' % (
                    tex, tex, -1 if shine == NO_SHINE else shine, n, metres(far)))
    page.append('<script>for(const f of document.querySelectorAll("figure"))f.prepend('
                'document.getElementById("t"+f.dataset.t).content.cloneNode(true))</script>')
    with open(os.path.join(out, 'report.html'), 'w', encoding='utf-8') as t:
        t.write('\n'.join(page))
    print('written: report.html, grounds.html, kinds.tsv, marks.tsv, grounds.tsv in %s' % out)


if __name__ == '__main__':
    main()
