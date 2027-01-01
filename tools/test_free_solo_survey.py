#!/usr/bin/env python3
"""tools/free_solo_survey.py on a made-up world (python3 tools/test_free_solo_survey.py)."""
import os, pathlib, struct, subprocess, sys, tempfile, unittest

import free_solo_survey as fs


def stored(d):
    """RefPack without any copy."""
    out = b'\x10\xfb' + len(d).to_bytes(3, 'big')
    whole = len(d) // 4 * 4
    for o in range(0, whole, 112):
        n = min(112, whole - o)
        out += bytes([0xe0 + n // 4 - 1]) + d[o:o + n]
    return out + bytes([0xfc + len(d) - whole]) + d[whole:]


def block(tag, d):
    p = stored(d)
    return tag + struct.pack('<I', len(p) + 8) + p


def resource(kind, rid, d):
    return struct.pack('<II', len(d) << 8 | kind, rid) + d


def patch(texture, shine, size, at):
    d = bytearray(0x1b0)
    struct.pack_into('<I', d, 0xc, 0x6001a9)
    struct.pack_into('<8f', d, 0x20, 0, size, size, size, 0, 0, size, 0)
    struct.pack_into('<3f', d, 0x140, *at)
    struct.pack_into('<HHH', d, 0x1a0, texture, 0, shine)
    return bytes(d)


def instance(at):
    return bytes(0x50) + struct.pack('<4f', *at, 1) + bytes(0x50)


def table(kind, n, d):
    return struct.pack('<II', len(d) << 8 | kind, n) + d


def line():
    """A path file: one AI line of 100 m along x, no race line."""
    path = struct.pack('<3I', 1, 7, 4) + bytes(4) + struct.pack('<II', 2, 1)
    path += bytes(36) + struct.pack('<4f', 1, 0, 0, 5000) * 2 + bytes(16)
    return struct.pack('<II', 0, 1) + path + struct.pack('<I', 0)


def world():
    names = [(0x108, 'mdl_ARA1_neontube_1'), (0x208, 'mdl_ARA1_hut_2'), (0x308, 'mdl_ARA1_hut_3')]
    head = struct.pack('<3I', 0, 0, 2) + table(0, 0, b'')
    psm = head + table(1, 3, b''.join(n.encode() + b'\0' for _, n in names))
    phm = head + table(1, 3, b''.join(struct.pack('<4I', 0, 0, rid, 0) for rid, _ in names))
    sdb = bytes(8) + struct.pack('<I', 9) + bytes(0x44)
    sdb += b''.join(('S%d' % i).encode().ljust(0x58, b'\0') for i in range(9))
    shape = struct.pack('<I4HI', (16 + 4) << 8 | 2, 2, 2, 0, 0, 0) + bytes([0, 8, 16, 255])
    shape += struct.pack('<I4HI', 0x21, 256, 1, 0, 0, 0)
    shape += b''.join(bytes([i, i, i, 128]) for i in range(256))
    run = b''.join([
        resource(3, 0x108, instance((100, 0, 0))), resource(3, 0x208, instance((9000, 300, 0))),
        resource(3, 0x308, instance((90000, 0, 0))), resource(14, 8, line()),
        resource(1, 0x508, patch(5, 62, 1, (0, 0, 0))), resource(1, 0x608, patch(6, 0xffff, 8, (0, 0, 0))),
        resource(9, 0x5ff, shape)])
    ssb = block(b'CBXS', run[:301]) + block(b'CEND', run[301:]) + bytes(64) + block(b'CEND', b'')
    big, at = b'', 0x200
    index = b'BIGF' + struct.pack('>III', 0, 4, 0)
    for name, d in [('bam.sdb', sdb), ('bam.ssb', ssb), ('bam.phm', phm), ('bam.psm', psm)]:
        index += struct.pack('>II', at + len(big), len(d)) + b'data/worlds/' + name.encode() + b'\0'
        big += d
    return index.ljust(at, b'\0') + big


class Survey(unittest.TestCase):
    def test_every_command_of_the_packing(self):
        s = b'\x10\xfb\0\0\0' + b'\xe0abcd'
        s += bytes([0x01 | 1 << 2, 3]) + b'e'               # 1 literal, 4 bytes from 4 back
        s += bytes([0x80 | 1, 1 << 6, 0]) + b'f'            # 1 literal, 5 bytes from 1 back
        s += bytes([0xc0 | 1, 0, 9, 1]) + b'g'              # 1 literal, 6 bytes from 10 back
        want = b'abcde'; want += want[-4:] + b'f'; want += b'f' * 5 + b'g'; want += want[-10:-4]
        self.assertEqual(fs.unpack(s + b'\xfexy'), want + b'xy')

    def test_the_families_are_the_game_module_s(self):
        family = fs.families()
        for name, want in [('mdl_ARA1_neontube_12', 'Néons'), ('top_ERA5_LogA_04', 'Enseignes et écrans'),
                           ('mdl_A_CRA3_searchlight_a_3_1', 'Projecteurs, lasers et flashs'),
                           ('mdl_ERA5_crbillboardtrigger_1', ''), ('mdl_ARA1_neontube_collision_1', 'kept'),
                           ('mdl_ARA1_lodge_1', '')]:
            self.assertEqual(family(fs.kind_of(name)), want, name)

    def test_a_world(self):
        with tempfile.TemporaryDirectory() as d:
            big = os.path.join(d, 'BAM.BIG')
            pathlib.Path(big).write_bytes(world())
            read = lambda n: pathlib.Path(d, n).read_text(encoding='utf-8')
            subprocess.run([sys.executable, fs.__file__, big, d], check=True, capture_output=True)
            rows = lambda n: [r.split('\t') for r in read(n).splitlines()[1:]]
            self.assertEqual(rows('kinds.tsv'), [
                ['8', 'S8', '', 'hut', '2', '3', '0x208'],
                ['8', 'S8', 'Néons', 'neontube', '1', '1', '0x108']])
            self.assertEqual([r[:7] for r in rows('marks.tsv')], [['8', 'S8', '5', '62', '1', '0', '0x508']])
            self.assertEqual([r[:5] for r in rows('grounds.tsv')], [['8', 'S8', '6', '1', '0']])
            self.assertIn('id="g6"', read('grounds.html'))
            page = read('report.html')
            self.assertIn('hut x2 (3 m)', page)
            self.assertIn('data:image/png', page)

    def test_a_palette_picture(self):
        shape = struct.pack('<I4HI', 20 << 8 | 2, 2, 2, 0, 0, 0) + bytes([0, 8, 16, 255]) + bytes(16)
        shape += b''.join(bytes([i] * 4) for i in range(256))
        self.assertEqual(fs.picture(shape)[2], bytes([0] * 3 + [16] * 3 + [8] * 3 + [255] * 3))


if __name__ == '__main__':
    unittest.main()
