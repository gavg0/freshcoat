//! Something that works to begin with. What stands in it is all somebody has to know, a person or an agent.

use crate::effects::Tray;

const SHAPE: &str = "\
// shape: TITLE
// about: Long folds that drift, with a gloss along their edges
// slider: Folds, 1 to 6, starts at 3.2
// slider: Turn, -90 to 90, starts at 24, degrees
// slider: Gloss, 0 to 1, starts at 0.55, percent
//
// Save this file, and a moment later every picture with it is drawn again. Freshcoat says so when something is
// wrong, and in which line. The version that worked last stays until then.
//
// u           the place. u.y goes from -1 at the bottom to 1 at the top, 0 0 is the middle. A wide display reaches further in x.
// q.a.x       the first slider. Then q.a.y, q.a.z and q.a.w, and q.b.x to q.b.w for four more.
// pal(q, t)   the five colours of the picture, t from 0 (the first, mostly dark) to 1 (the last, mostly light)
// q.seed      the dice. Put it into every noise, or all pictures of this shape look alike.
// M( ... )    only while the picture moves. q.phase goes from 0 to a whole turn in 16 seconds and starts over.
// fbm(p, 4)   noise in 4 layers. Also there: vn(p), ridged(p, 4), h21(p), h22(p), rot(p, degrees)

static float4 folds(float2 u, constant P &q) {
  float2 p = rot(u, q.a.y);
  float bend = fbm(p * float2(.3, .55) + q.seed M(+ ring(q.phase, 0, .08)), 2);
  float turn = p.y * q.a.x * 2. + bend * 5.;
  float fold = .5 + .5 * sin(turn + .8 * sin(turn * .5 + p.x));
  float shade = fold * fold;
  float gloss = pow(fold, 24.) * q.a.z;
  float3 c = pal(q, .1 + .7 * shade) * (.06 + .8 * shade) + pal(q, 1.) * gloss * .7;
  return float4(c, shade);
}
";

const EFFECT: &str = "\
// effect: TITLE
// about: Bends the picture like the surface of slow water
// tray: glass
// slider: Bend, 0 to 1, starts at 0.45, percent
// slider: Width, 0.05 to 1, starts at 0.3
//
// Save this file, and a moment later every picture with it is drawn again. Freshcoat says so when something is
// wrong, and in which line. The version that worked last stays until then.
//
// c           the colour of this place so far
// uv          the place in the picture, 0 0 at the top left and 1 1 at the bottom right
// p           the same place with 0 0 in the middle and the same scale both ways. The height is 1, and p.y goes down like uv.y.
// s.sample(S, uv).rgb   the picture so far at another place
// q.a.x       the first slider. Then q.a.y, q.a.z and q.a.w, and q.b.x to q.b.z for three more.
// pal(q, t)   the five colours of the picture, t from 0 to 1. q.seed is the dice.
// tray        where it lies in the Studio: glass, print, bend or light

static float3 water(float3 c, float2 uv, float2 p, uint2 px, texture2d<float> s, constant P &q) {
  float2 at = p / q.a.y + q.seed;
  float2 slope = float2(vn(at), vn(at + 7.3)) - .5;
  float3 bent = s.sample(S, uv + slope * q.a.x * .12).rgb;
  return bent + bent * max(slope.x + slope.y, 0.) * q.a.x;
}
";

/// The text of a new shape, or of an effect for one of the other trays, that works already.
pub fn skeleton(tray: Tray, title: &str) -> String {
    let text = match tray {
        Tray::Shape => SHAPE.to_owned(),
        _ => EFFECT.replace("tray: glass", &format!("tray: {}", tray.title().to_lowercase())),
    };
    text.replace("TITLE", title)
}
