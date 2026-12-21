"""Writes sky.holo, the time-of-day program (a port of src/world/sun.ts): python3 tools/gen_sky.py sky.holo

The sky's own colours by day come from the physically based atmosphere (shaders/atmosphere.wgsl);
this program drives it: the sun and moon, night and golden hour, the exposure, the air's aerosol
density, and the share of windows lit at the hour. Its night colours light the moonlit scene."""
import json, math, sys
nodes = {}
def node(nid, op, *args, **kw):
    assert nid not in nodes, nid
    n = {"op": op}
    if args: n["args"] = list(args)
    n.update(kw)
    nodes[nid] = n
    return nid
def const(name, v): return node(name, "const", value=v)
def data(name, v): return node(name, "data", values=list(v))
c = {}
def k(v):
    key = repr(v)
    if key not in c:
        c[key] = const("k%d" % len(c), v)
    return c[key]

node("hours", "input", name="hours")
node("hoursWrapped", "mod", "hours", k(24.0))
node("hourFromNoon", "sub", "hoursWrapped", k(12.0))
node("hourAngle", "mul", "hourFromNoon", k(2*math.pi/24))
lat, dec = math.radians(26), math.radians(18)
# sin(elevation) = sin(lat) sin(dec) + cos(lat) cos(dec) cos(hourAngle)
node("cosHour", "cos", "hourAngle")
node("sinElB", "mul", "cosHour", k(math.cos(lat)*math.cos(dec)))
node("sinEl", "add", "sinElB", k(math.sin(lat)*math.sin(dec)))
node("sinEl2", "mul", "sinEl", "sinEl")
node("cosEl2", "sub", k(1.0), "sinEl2")
node("cosElRoot", "sqrt", "cosEl2")
node("elevation", "atan2", "sinEl", "cosElRoot")
node("cosEl", "cos", "elevation")
node("sinElLat", "mul", "sinEl", k(math.sin(lat)))
node("azNum", "sub", k(math.sin(dec)), "sinElLat")
node("azDen", "mul", "cosEl", k(math.cos(lat)))
node("cosAzRaw", "div", "azNum", "azDen")
node("cosAz", "clamp", "cosAzRaw", k(-1.0), k(1.0))
node("cosAz2", "mul", "cosAz", "cosAz")
node("sinAz2", "sub", k(1.0), "cosAz2")
node("sinAzRoot", "sqrt", "sinAz2")
node("azMorning", "atan2", "sinAzRoot", "cosAz")
node("azAfternoon", "sub", k(2*math.pi), "azMorning")
node("afternoon", "lt", k(0.0), "hourAngle")
node("azimuth", "select", "afternoon", "azAfternoon", "azMorning")
node("elevationDeg", "mul", "elevation", k(180/math.pi))

def direction(prefix, el, az):
    node(prefix+"CosEl", "cos", el)
    node(prefix+"SinEl", "sin", el)
    node(prefix+"SinAz", "sin", az)
    node(prefix+"CosAz", "cos", az)
    node(prefix+"X", "mul", prefix+"CosEl", prefix+"SinAz")
    node(prefix+"Zp", "mul", prefix+"CosEl", prefix+"CosAz")
    node(prefix+"Z", "neg", prefix+"Zp")
    return prefix+"X", prefix+"SinEl", prefix+"Z"

sun = direction("sun", "elevation", "azimuth")
node("moonAz", "add", "azimuth", k(math.pi*0.85))
moon = direction("moon", k(math.radians(48)), "moonAz")
node("lightEl", "max", "elevation", k(math.radians(1.5)))
lit = direction("low", "lightEl", "azimuth")
node("sunUp", "lt", k(math.radians(-3)), "elevation")
dirs = []
for axis, a, b in zip("xyz", lit, moon):
    dirs.append(node("light"+axis.upper(), "select", "sunUp", a, b))

def smooth(name, a, b, x):
    node(name+"Off", "sub", x, k(float(a)))
    node(name+"Scaled", "mul", name+"Off", k(1.0/(b-a)))
    node(name+"T", "clamp", name+"Scaled", k(0.0), k(1.0))
    node(name+"T2", "mul", name+"T", name+"T")
    node(name+"Twice", "mul", name+"T", k(2.0))
    node(name+"Shape", "sub", k(3.0), name+"Twice")
    return node(name, "mul", name+"T2", name+"Shape")

KEYS = [
  (-18, (0.09,0.13,0.26), (0.003,0.006,0.02), (0.016,0.026,0.06), (0.03,0.045,0.09), 1.8),
  (-8, (0.12,0.15,0.3), (0.01,0.016,0.05), (0.08,0.05,0.11), (0.045,0.055,0.11), 2.2),
  (-2, (0.7,0.24,0.1), (0.035,0.05,0.16), (0.75,0.28,0.17), (0.09,0.08,0.14), 2.8),
  (3, (2.6,1.05,0.38), (0.08,0.14,0.36), (1.15,0.52,0.27), (0.12,0.13,0.22), 1.05),
  (10, (3.1,1.85,0.95), (0.1,0.22,0.55), (0.95,0.72,0.55), (0.17,0.2,0.32), 0.9),
  (25, (3.4,3.0,2.5), (0.08,0.22,0.65), (0.55,0.68,0.85), (0.22,0.28,0.42), 0.82),
  (90, (3.6,3.45,3.2), (0.06,0.2,0.7), (0.48,0.64,0.86), (0.24,0.31,0.46), 0.8),
]
steps = [smooth("key%d" % i, KEYS[i][0], KEYS[i+1][0], "elevationDeg") for i in range(len(KEYS)-1)]
outs = {}
for ci, cname in enumerate(["light", "zenith", "horizon", "ambient"]):
    prev = data("%sKey0" % cname, KEYS[0][1+ci])
    for i, s in enumerate(steps):
        nxt = data("%sKey%d" % (cname, i+1), KEYS[i+1][1+ci])
        prev = node("%sMix%d" % (cname, i+1), "mix", prev, nxt, s)
    outs[cname] = prev
prev = k(KEYS[0][5])
for i, s in enumerate(steps):
    prev = node("exposureMix%d" % (i+1), "mix", prev, k(KEYS[i+1][5]), s)
outs["exposure"] = prev
night = smooth("night", 2, -7, "elevationDeg")
glowIn = smooth("goldenIn", -3, 2, "elevationDeg")
glowOut = smooth("goldenOut", 6, 16, "elevationDeg")
node("goldenKeep", "sub", k(1.0), glowOut)
golden = node("golden", "mul", glowIn, "goldenKeep")
# Florida air: a little thicker at golden hour, clear at night.
node("hazeGolden", "mul", golden, k(0.6))
node("hazeGoldenFactor", "add", k(1.0), "hazeGolden")
node("hazeNight", "mul", night, k(0.4))
node("hazeNightFactor", "sub", k(1.0), "hazeNight")
node("hazeBoth", "mul", "hazeGoldenFactor", "hazeNightFactor")
haze = node("haze", "mul", "hazeBoth", k(1/30000))
# The air's aerosol (Mie) density relative to a clear day: Florida's humid haze, thicker when the
# sun is low.
node("aerosolLow", "sub", k(1.0), steps[4])
node("aerosolLowScaled", "mul", "aerosolLow", k(0.6))
node("aerosolBase", "add", "aerosolLowScaled", k(1.1))
node("aerosolGolden", "mul", golden, k(0.15))
aerosol = node("aerosol", "add", "aerosolBase", "aerosolGolden")
# The share of windows lit: most in the evening, few in the small hours, some again at dawn.
node("fromNoonRaw", "add", "hoursWrapped", k(12.0))
node("fromNoon", "mod", "fromNoonRaw", k(24.0))
lateNight = smooth("lateNight", 10.5, 15.0, "fromNoon")
dawn = smooth("dawn", 16.0, 18.5, "fromNoon")
node("occupancyLate", "mul", lateNight, k(0.65))
node("occupancyDawn", "mul", dawn, k(0.35))
node("occupancyFalling", "sub", k(0.9), "occupancyLate")
occupancy = node("occupancy", "add", "occupancyFalling", "occupancyDawn")
# Windows light up as the sun goes: about a third lit, bright enough to read at dusk.
windows = node("windows", "mul", night, k(1.5))
outputs = {
  "light_x": dirs[0], "light_y": dirs[1], "light_z": dirs[2],
  "sun_x": sun[0], "sun_y": sun[1], "sun_z": sun[2],
  "elevation": "elevationDeg", "hours": "hoursWrapped",
  "light": outs["light"], "zenith": outs["zenith"], "horizon": outs["horizon"], "ambient": outs["ambient"],
  "night": night, "golden": golden, "exposure": outs["exposure"], "haze": haze, "windows": windows,
  "aerosol": aerosol, "occupancy": occupancy,
}
prog = {"version": 1, "size": 3, "nodes": nodes, "outputs": outputs}
print(len(nodes), file=sys.stderr)
out = ['{', '  "version": 1,', '  "size": 3,', '  "nodes": {']
items = list(nodes.items())
for i, (key, n) in enumerate(items):
    out.append('    %s: %s%s' % (json.dumps(key), json.dumps(n, separators=(", ", ": ")), "," if i < len(items) - 1 else ""))
out.append('  },')
out.append('  "outputs": %s' % json.dumps(outputs, separators=(", ", ": ")))
out.append('}')
open(sys.argv[1], "w").write("\n".join(out) + "\n")
