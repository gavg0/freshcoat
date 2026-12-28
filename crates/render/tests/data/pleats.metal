// shape: Pleats
// by: Claude Code
// about: a sheet of long glossy ribs that swings through the dark, wide where it lies open and narrow where it turns away
// slider: Ribs, 4 to 26, starts at 11, whole, shuffle 7 to 20
// slider: Swing, 0 to 1.5, starts at 0.8, shuffle 0.5 to 1.2
// slider: Turn, -90 to 90, starts at 28, degrees
// slider: Gloss, 0 to 1, starts at 0.65, percent, shuffle 0.45 to 0.9
// slider: Depth, 0 to 1, starts at 0.6, percent, shuffle 0.4 to 0.85
// colours: cobalt, ember, foil, bone
// grain: 0.12

struct Sheet { float across; float lean; };

static Sheet sheet(float2 p, constant P &q) {
  float bend = fbm(p * float2(.3, .42) + q.seed M(+ ring(q.phase, 0, .06)), 2) - .47;
  float x = p.x + q.a.y * (bend * 2.6 + .34 * sin(p.y * 1.5 + q.seed * 2.3 M(+ wave(q.phase, 1) * .12)));
  float k = 1.45;
  float steep = q.b.x * 3.;
  float at = k * x + q.seed * 1.7;
  float s = x + .5 * steep * steep * (x * .5 - sin(2. * at) / (4. * k));
  return Sheet{s, steep * sin(at)};
}

static float4 pleats(float2 u, constant P &q) {
  float2 p = rot(u, q.a.z);
  float e = .004;
  Sheet here = sheet(p, q);
  float2 g = float2(sheet(p + float2(e, 0), q).across, sheet(p + float2(0, e), q).across) - here.across;
  float2 dir = normalize(g + 1e-6);
  float narrow = length(g) / e;

  float x = 2. * fract(here.across * q.a.x * .5) - 1.;
  float tilt = atan(here.lean) * .8 + asin(x * .97) * .85;
  float3 n = float3(dir * sin(tilt), cos(tilt));
  float along = p.y + .5 * vn(p * .8 + q.seed + 5.);
  n = normalize(n + float3(-dir.y, dir.x, 0) * .34 * sin(along * 1.6 + q.seed));

  float3 back = float3(0, 0, -1) + 2. * n.z * n;
  float3 key = normalize(float3(-.55, .62, .6));
  float lit = max(dot(n, key), 0.);
  float strip = pow(smoothstep(.55, 1., dot(back, key)), 1.6);
  float spark = pow(max(dot(back, normalize(float3(-.3, .5, .85))), 0.), 90.);
  float under = pow(max(dot(back, normalize(float3(.8, -.45, .25))), 0.), 14.);
  float crease = 1. - pow(abs(x), 6.);
  float pool = smoothstep(.3, .64, fbm(p * float2(.75, .42) + q.seed * 1.3 + 9., 2));
  float deep = 1. / (1. + .16 * max(narrow - 1.5, 0.));

  float shade = lit * lit * crease * (.18 + .82 * pool) * deep;
  float3 c = pal(q, .06 + .66 * shade) * (.02 + .85 * shade);
  c += pal(q, .58 + .2 * strip) * strip * crease * q.a.w * (.05 + .75 * pool) * deep;
  c += pal(q, 1.) * spark * crease * q.a.w * (.25 + 1.3 * pool);
  c += pal(q, .46) * under * crease * (.12 + .3 * pool) * q.a.w;
  return float4(c, shade);
}
