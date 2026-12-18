"""The coast under the map preview in Settings, as a line on the 1536 x 1536 map (the map overlay's own coordinates):
traced where the game's map picture turns solid, then thinned to the points that matter. Writes "coast" into
tools/data/map-features.json, beside the Spectral Hawks' flight paths and trees and the Spiritstreams already there.
Run: python3 tools/gen-map-outline.py <the map picture, 1536 x 1536 with transparency>"""
import sys, os, json, cv2, numpy as np
im = cv2.imread(sys.argv[1], cv2.IMREAD_UNCHANGED)
assert im is not None and im.shape[:2] == (1536, 1536) and im.shape[2] == 4, 'a 1536 x 1536 picture with transparency'
land = cv2.morphologyEx((im[..., 3] > 240).astype(np.uint8), cv2.MORPH_OPEN, np.ones((5, 5), np.uint8))
cs, _ = cv2.findContours(land, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
c = max(cs, key=cv2.contourArea)
c = cv2.approxPolyDP(c, 2.0, True).reshape(-1, 2)
p = os.path.join(os.path.dirname(__file__), 'data', 'map-features.json')
F = json.load(open(p)); F['coast'] = c.tolist()
F['_note'] = ("On the 1536 x 1536 map: the coast traced from the game's map picture (tools/gen-map-outline.py), the Spectral "
              "Hawks' flight paths (its white cloud lines) traced from it, the hawk trees and the Spiritstreams read off an "
              "in-game map screenshot lined up with it.")
json.dump(F, open(p, 'w'), separators=(',', ':'))
print('coast points', len(c))
