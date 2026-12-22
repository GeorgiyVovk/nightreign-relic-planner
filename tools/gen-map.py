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
         4677: 'Demi-Human Queen', 4551: 'Black Knife Assassin'}
BASEMENT = {4681: 'Black Knife Assassin', 4682: 'Red Wolf of Radagon', 4686: 'Leonine Misbegotten', 4687: 'Bell Bearing Hunter',
            4688: 'Royal Revenant', 4691: 'Grafted Scion', 4695: 'Ancient Hero of Zamor'}
# the big bases (forts, camps, ruins, great churches), by piece and its variant: who's in it, named from real runs
BASES = {(3000, 0): 'Lordsworn Captain', (3000, 1): 'Abductor Virgins', (3030, 0): 'Guardian Golem', (3030, 1): 'Crystalians',
         (3200, 0): 'Banished Knights', (3200, 1): 'Elder Lion', (3210, 0): 'Misbegotten', (3210, 1): 'Redmane Knights',
         (3210, 2): 'Royal Knights', (3220, 0): 'Flame Chariots', (3220, 1): 'Frenzied Troll', (3400, 0): 'Watchdogs',
         (3400, 1): 'Sanguine Nobles', (3400, 2): 'Heroes of Zamor', (3400, 3): 'Albinaurics', (3410, 0): 'Perfumers',
         (3410, 1): 'Heroes of Zamor', (3410, 2): 'Battlemages', (3410, 3): 'Albinauric Archers', (3410, 4): 'Runebear',
         (3420, 0): 'Wormface', (3430, 0): 'Beastmen', (3800, 0): 'Oracle Envoys', (3800, 1): 'Guardian Golem',
         (3810, 0): 'Fire Monks', (3810, 1): 'Mausoleum Knight'}
BASE_KIND = {30: 5, 32: 6, 34: 7, 38: 8}   # fort, camp, ruins, great church
COURTYARD = {4941: 'Banished Knights', 4942: 'Trolls', 4943: 'Crucible Knights'}
# an evergaol's prisoner, by its piece and variation: only the ones seen felled so far
EVERGAOL = {(4650, 3): 'Grave Warden Duelist', (4660, 2): 'Crystalian', (4660, 3): 'Alabaster Lord', (4660, 5): 'Nox Warriors',
            (4670, 0): 'Dragonkin Soldier', (4670, 1): 'Godskin Apostle', (4670, 2): 'Godskin Noble', (4670, 3): 'Crucible Sword',
            (4650, 2): 'Omen', (4670, 4): 'Crucible Spear', (4680, 0): 'Death Rite Bird',
            (4650, 5): 'Beastly Brigade', (4680, 1): 'Ancient Dragon', (4680, 2): 'Godskin Duo', (4660, 4): 'Banished Knights',
            (4650, 4): 'Beastmen of Farum Azula', (4660, 6): 'Bloodhound Knight'}
# the day's event, by its LotResultMapPatternFlag category (value 800: from Day I, 801: Day II): named by the event seen
# in real runs; the Great Hollow has its own numbers for the same events (told apart by the map pieces they put down)
EVENT = {3000: 'Extra night boss', 3010: 'Meteor', 3020: 'Mausoleum', 3030: 'Night Horde', 3040: 'Margit', 3050: 'Augur',
         3060: 'Gnoster', 3070: 'Libra', 3080: 'Frenzy Tower', 3090: 'Magic Tower', 3110: 'Caligo', 3120: 'Gladius',
         3130: 'Balancers', 505: 'Extra night boss', 530: 'Extra night boss', 510: 'Caligo', 520: 'Gladius', 540: 'Augur',
         550: 'Gnoster', 560: 'Libra'}
# the night bosses, by the ids the patterns give them (LotResultPlayAreaParam): named by the boss felled at that night in
# real runs, and against seed-finder (seed 040: Night's Cavalry, then Ancient Dragon); the DLC's left blank are not seen yet
NIGHT = {4770: 'Tibia Mariner', 4780: 'Gaping Dragon', 4790: 'Centipede Demon', 4800: "Duke's Dear Freja", 4810: 'Smelter Demon',
         4820: 'Nameless King', 4830: 'Dancer of the Boreal Valley', 4840: 'Morgott', 4850: 'Draconic Tree Sentinel',
         4860: 'Tree Sentinel', 4880: 'Godskin Noble', 4890: 'Large Wormface', 4910: 'Godrick the Grafted', 4917: 'Valiant Gargoyle',
         4918: 'Great Wyrm', 4919: 'Ancient Dragon', 4920: 'Fallingstar Beast', 4921: 'Death Rite Bird', 4923: 'Dragonkin Soldier',
         4924: 'Bell Bearing Hunter', 4925: 'Crucible Knight', 4926: 'Battlefield Commander', 4927: 'Battlefield Commander',
         4928: "Night's Cavalry", 4929: 'Demi-Human Queen', 4930: 'Royal Revenant', 4990: 'Ulcerated Tree Spirit',
         5200: 'Divine Beast and Curseblade', 5201: 'Great Red Bear', 5202: 'Death Knight', 5203: 'Demon from Below', 5210: 'Mohg', 5211: 'Divine Beast Dancing Lion',
         5212: 'Artorias', 5213: 'Demon Prince'}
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
        if 1111 <= aid <= 1116:   # Great Hollow's two boss-rush towers: three bosses each, in the order you fight them
            t = p.setdefault('t', [[0, 0, -1, -1, -1], [0, 0, -1, -1, -1]])[(aid - 1111) // 3]
            t[0], t[1] = round(att[aid][0]), round(att[aid][1]); t[2 + (aid - 1111) % 3] = name(NIGHT.get(sb, ''))
        elif sb in COURTYARD: c = p.setdefault('c', [-1, -1, -1, 0, 0]); c[0], c[3], c[4] = list(COURTYARD).index(sb), x, y
        elif a == 757: p.setdefault('c', [-1, -1, -1, 0, 0])[1] = name(BASEMENT.get(sb, ''))
        elif a == 756: p.setdefault('c', [-1, -1, -1, 0, 0])[2] = name(FORMIDABLE.get(sb, ''))
        elif sb in FORMIDABLE: p['s'].append([1, x, y, name(FORMIDABLE[sb])])
        elif sb in MINOR: p['s'].append([2, x, y, name(MINOR[sb])])
        # (4: the old evergaol, the event's own: drawn darker)
        elif (sb, var) in BASES and 100 <= a < 200: p['s'].append([BASE_KIND[sb // 100], x, y, name(BASES[(sb, var)])])
        elif sb in (4100, 4101) and 300 <= a < 400: p['s'].append([9, x, y, -1])   # a church (Sacred Flask charges); no name
        elif sb in (4000, 4001) and 300 <= a < 400: p['s'].append([10, x, y, -1])   # a Sorcerer's Rise (light the candle); no name
        elif 600 <= a <= 607 and sb in (4650, 4660, 4670, 4680): p['s'].append([4 if sb == 4680 else 3, x, y, name(EVERGAOL.get((sb, var), ''))])
    # where each night's circle closes (PlayAreaCreateParam: the radius-40 circle it shrinks to, where the night boss is)
    zone = {}
    for rid, o in rows(P['PlayAreaCreateParam.param']):
        d = P['PlayAreaCreateParam.param']; gx, gz = d[o + 5], d[o + 6]; px, pz = struct.unpack_from('<ff', d, o + 8)
        zone[rid] = [round(gx * 256 + px - 10368), round(10368 - (gz * 256 + pz))]
    d = P['LotResultPlayAreaParam.param']
    for rid, o in rows(d):
        pid, a1, a2 = struct.unpack_from('<iii', d, o + 4); b1, b2, x1, x2 = struct.unpack_from('<hhhh', d, o + 16)
        if pid in pats:
            pats[pid]['n'] = [name(NIGHT.get(b1, '')), name(NIGHT.get(b2, ''))]
            # a second boss that night (the 3000 event: x1 on Night I, x2 on Night II; -1 none)
            if x1 != -1 or x2 != -1: pats[pid]['x'] = [name(NIGHT.get(x, '')) if x != -1 else -1 for x in (x1, x2)]
            if a1 in zone and a2 in zone: pats[pid]['z'] = [zone[a1], zone[a2]]
    for rid, o in rows(P['LotResultMapPatternFlag.param']):
        d = P['LotResultMapPatternFlag.param']; pid, cat, val = struct.unpack_from('<iii', d, o + 4)
        if cat in EVENT and val in (800, 801) and pid in pats: pats[pid]['e'] = [name(EVENT[cat]), val - 799]   # [name, day]
    for p in pats.values():
        if 'c' in p and p['c'][0] < 0: del p['c']   # Shifting Earth maps without the castle
    # the Great Hollow's map screen is zoomed in (about 1.26x): fitted to the game's map screen (its two towers, checked on Night II's arena)
    d = P['LotResultMapPatternFlag.param']
    hollow = {struct.unpack_from('<i', d, o + 4)[0] for rid, o in rows(d) if struct.unpack_from('<ii', d, o + 8) == (0, 14)}
    gx, gy = lambda x: round(x * 1.258 - 144), lambda y: round(y * 1.272 - 222)
    for pid in hollow & set(pats):
        p = pats[pid]
        for s in p['s']: s[1], s[2] = gx(s[1]), gy(s[2])
        for t in p.get('t', []): t[0], t[1] = gx(t[0]), gy(t[1])
        if 'z' in p: p['z'] = [[gx(x), gy(y)] for x, y in p['z']]
        if 'c' in p: p['c'][3], p['c'][4] = gx(p['c'][3]), gy(p['c'][4])
    out = {'v': 1, 'names': names, 'p': {str(k): v for k, v in sorted(pats.items()) if v['s'] or 'c' in v}}
    dst = os.path.join(os.path.dirname(__file__), 'data', 'map-patterns.json')
    json.dump(out, open(dst, 'w'), separators=(',', ':'))
    print(len(out['p']), 'patterns,', os.path.getsize(dst), 'bytes')

if __name__ == '__main__':
    main(sys.argv[1])
