#!/usr/bin/env python3
"""Builds tools/data/map-patterns.json, the map overlay's data, from the game's regulation.bin.

  python3 tools/gen-map.py "C:/.../ELDEN RING NIGHTREIGN/Game/regulation.bin"

For every map pattern (the seed the save keeps, 1095 …): the castle (who holds the courtyard, the basement and the roof
boss), the field bosses (formidable or minor, as the game groups their map icons) and the evergaols, each with where it
is on the 1536 x 1536 map the replays use. Needs: pip install cryptography zstandard
"""
import json, struct, sys, os
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
import zstandard

KEY = bytes.fromhex('9a8ee90c4c01a43168a17d9d75e4a7d02107ebcf43d5acb0554f941601b57918')  # Nightreign's regulation key (SoulsFormats)

def params(path):
    d = open(path, 'rb').read()
    body = d[16:] + b'\0' * ((-(len(d) - 16)) % 16)
    p = Cipher(algorithms.AES(KEY), modes.CBC(d[:16])).decryptor().update(body)
    usz, csz = struct.unpack_from('>II', p, 0x1c)
    a = p.find(b'DCA\0'); off = a + struct.unpack_from('>I', p, a + 4)[0]
    bnd = zstandard.ZstdDecompressor().decompress(p[off:off + csz], max_output_size=usz)
    out = {}
    for i in range(struct.unpack_from('<i', bnd, 0x0c)[0]):
        h = 0x40 + 36 * i; sz = struct.unpack_from('<q', bnd, h + 8)[0]
        do, no = struct.unpack_from('<I', bnd, h + 24)[0], struct.unpack_from('<I', bnd, h + 32)[0]
        e = no
        while bnd[e:e + 2] != b'\0\0': e += 2
        out[bnd[no:e].decode('utf-16le').split('\\')[-1]] = bnd[do:do + sz]
    return out

def rows(d):
    n = struct.unpack_from('<H', d, 0x0a)[0]
    for i in range(n):
        h = 0x40 + 24 * i
        yield struct.unpack_from('<i', d, h)[0], struct.unpack_from('<q', d, h + 8)[0]

# the field bosses, by the small map piece that holds them: the game's two map icons for them (its SmallBaseAndSpotDefine
# groups), formidable (the castle roof's group) and minor (the basement's); names checked against the bosses felled there
FORMIDABLE = {4652: 'Draconic Tree Sentinel', 4653: 'Tree Sentinel', 4654: 'Royal Carian Knight', 4656: 'Bell Bearing Hunter',
              4658: 'Flying Dragon', 4663: 'Ulcerated Tree Spirit', 4664: 'Ancestor Spirit', 4666: 'Black Blade Kindred',
              4667: 'Erdtree Avatar', 4668: 'Magma Wyrm', 4674: 'Death Rite Bird'}
MINOR = {4651: 'Red Wolf of Radagon', 4655: 'Leonine Misbegotten', 4657: 'Elder Lion', 4659: 'Royal Revenant', 4662: "Night's Cavalry",
         4665: 'Grafted Scion', 4669: 'Ancient Hero of Zamor', 4671: 'Miranda Blossom', 4672: 'Golden Hippopotamus',
         4677: 'Demi-Human Queen', 4551: ''}
BASEMENT = {4681: 'Black Knife Assassin', 4682: 'Red Wolf of Radagon', 4686: 'Leonine Misbegotten', 4687: 'Bell Bearing Hunter',
            4688: 'Royal Revenant', 4691: 'Grafted Scion', 4695: 'Ancient Hero of Zamor'}
COURTYARD = {4941: 'Banished Knights', 4942: 'Trolls', 4943: 'Crucible Knights'}
# an evergaol's prisoner, by its piece and variation: only the ones seen felled so far
EVERGAOL = {(4650, 3): 'Grave Warden Duelist', (4660, 2): 'Crystalian', (4660, 3): 'Alabaster Lord', (4660, 5): 'Nox Swordstress',
            (4670, 0): 'Dragonkin Soldier', (4670, 1): 'Godskin Apostle', (4670, 2): 'Godskin Noble', (4670, 3): 'Crucible Knight'}
# where some spots' bosses stand, off the spot's own point (the median of where they were felled)
SHIFT = {754: (51, -28), 755: (-30, 30), 761: (-2, -19), 762: (6, -21)}

def main(path):
    P = params(path)
    att = {}
    for rid, o in rows(P['SmallBaseAndSpotAttachPoint.param']):
        d = P['SmallBaseAndSpotAttachPoint.param']
        gx, gz = d[o + 5], d[o + 6]; px, pz = struct.unpack_from('<f', d, o + 56)[0], struct.unpack_from('<f', d, o + 64)[0]
        att[rid] = (gx * 256 + px - 10368, 10368 - (gz * 256 + pz))
    names = []; ni = {}
    def name(n):
        if n not in ni: ni[n] = len(names); names.append(n)
        return ni[n]
    pats = {}
    d = P['LotResultSmallBaseAndSpot.param']
    for rid, o in rows(d):
        pid, aid, sb = struct.unpack_from('<iii', d, o + 4); var = d[o + 17]
        if aid not in att: continue
        a = aid % 1000; x, y = att[aid]; dx, dy = SHIFT.get(a, (0, 0)); x, y = round(x + dx), round(y + dy)
        p = pats.setdefault(pid, {'s': []})
        if sb in COURTYARD: c = p.setdefault('c', [-1, -1, -1, 0, 0]); c[0], c[3], c[4] = list(COURTYARD).index(sb), x, y
        elif a == 757: p.setdefault('c', [-1, -1, -1, 0, 0])[1] = name(BASEMENT.get(sb, ''))
        elif a == 756: p.setdefault('c', [-1, -1, -1, 0, 0])[2] = name(FORMIDABLE.get(sb, ''))
        elif sb in FORMIDABLE: p['s'].append([1, x, y, name(FORMIDABLE[sb])])
        elif sb in MINOR: p['s'].append([2, x, y, name(MINOR[sb])])
        elif 600 <= a <= 607 and sb in (4650, 4660, 4670, 4680): p['s'].append([3, x, y, name(EVERGAOL.get((sb, var), ''))])
    for p in pats.values():
        if 'c' in p and p['c'][0] < 0: del p['c']   # Shifting Earth maps without the castle
    out = {'v': 1, 'names': names, 'p': {str(k): v for k, v in sorted(pats.items()) if v['s'] or 'c' in v}}
    dst = os.path.join(os.path.dirname(__file__), 'data', 'map-patterns.json')
    json.dump(out, open(dst, 'w'), separators=(',', ':'))
    print(len(out['p']), 'patterns,', os.path.getsize(dst), 'bytes')

if __name__ == '__main__':
    main(sys.argv[1])
