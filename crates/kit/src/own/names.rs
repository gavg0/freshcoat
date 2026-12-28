//! The words a shape can use. Everything else gets an answer with a line, before a compiler has seen it.

/// Values, without `vec<…>` and the like.
pub fn is_type(name: &str) -> bool {
    const PLAIN: [&str; 9] = ["float", "half", "int", "uint", "bool", "short", "ushort", "char", "uchar"];
    if matches!(name, "void" | "size_t" | "sampler" | "texture2d" | "vec" | "matrix" | "P") {
        return true;
    }
    let Some(rest) = PLAIN.iter().find_map(|plain| name.strip_prefix(plain)) else { return false };
    let is_side = |c: char| matches!(c, '2'..='4');
    match rest.chars().collect::<Vec<_>>().as_slice() {
        [] => true,
        [n] => is_side(*n),
        [columns, 'x', rows] => is_side(*columns) && is_side(*rows) && (name.starts_with("float") || name.starts_with("half")),
        _ => false,
    }
}

/// What can stand before another name.
pub const LEADING: [&str; 13] =
    ["const", "constant", "thread", "constexpr", "static", "inline", "struct", "return", "case", "else", "do", "unsigned", "signed"];

pub const CONTROL: [&str; 6] = ["if", "for", "while", "switch", "return", "sizeof"];

/// Freshcoat's own, and what one call costs, in words of an ordinary line.
pub const HELPERS: [(&str, u32); 11] = [
    ("h21", 12),
    ("h22", 14),
    ("vn", 60),
    ("fbm", 8),
    ("ridged", 8),
    ("rot", 14),
    ("pal", 40),
    ("ring", 12),
    ("wave", 6),
    ("luma", 4),
    ("bayer", 40),
];

/// Metal's.
pub const MATHS: [&str; 98] = [
    "abs",
    "absdiff",
    "acos",
    "acosh",
    "all",
    "any",
    "asin",
    "asinh",
    "atan",
    "atan2",
    "atanh",
    "ceil",
    "clamp",
    "clz",
    "copysign",
    "cos",
    "cosh",
    "cospi",
    "cross",
    "ctz",
    "determinant",
    "distance",
    "distance_squared",
    "divide",
    "dot",
    "exp",
    "exp10",
    "exp2",
    "extract_bits",
    "fabs",
    "faceforward",
    "fdim",
    "floor",
    "fma",
    "fmax",
    "fmax3",
    "fmedian3",
    "fmin",
    "fmin3",
    "fmod",
    "fract",
    "frexp",
    "ilogb",
    "insert_bits",
    "isfinite",
    "isinf",
    "isnan",
    "isnormal",
    "ldexp",
    "length",
    "length_squared",
    "log",
    "log10",
    "log2",
    "mad24",
    "max",
    "max3",
    "median3",
    "min",
    "min3",
    "mix",
    "modf",
    "mul24",
    "mulhi",
    "nextafter",
    "normalize",
    "popcount",
    "pow",
    "powr",
    "reflect",
    "refract",
    "reverse_bits",
    "rint",
    "rotate",
    "round",
    "rsqrt",
    "saturate",
    "select",
    "sign",
    "signbit",
    "sin",
    "sincos",
    "sinh",
    "sinpi",
    "smoothstep",
    "sqrt",
    "step",
    "subsat",
    "addsat",
    "tan",
    "tanh",
    "tanpi",
    "transpose",
    "trunc",
    "level",
    "bias",
    "gradient2d",
    "hadd",
];

/// Those of them that are more work than the others.
pub const DEAR_MATHS: [(&str, u32); 24] = [
    ("sin", 8),
    ("cos", 8),
    ("tan", 12),
    ("asin", 8),
    ("acos", 8),
    ("atan", 10),
    ("atan2", 14),
    ("sinh", 12),
    ("cosh", 12),
    ("tanh", 12),
    ("asinh", 12),
    ("acosh", 12),
    ("atanh", 12),
    ("sinpi", 8),
    ("cospi", 8),
    ("tanpi", 12),
    ("sincos", 14),
    ("exp", 6),
    ("exp10", 6),
    ("log", 6),
    ("log10", 6),
    ("pow", 10),
    ("powr", 10),
    ("fmod", 8),
];

/// Of a picture that an effect reads.
pub const OF_A_PICTURE: [&str; 4] = ["sample", "read", "get_width", "get_height"];

/// With what they make in `<…>`.
pub const TEMPLATES: [&str; 4] = ["as_type", "static_cast", "vec", "matrix"];

/// In front of `::`.
pub const SCOPES: [&str; 9] = ["metal", "filter", "address", "coord", "mip_filter", "min_filter", "mag_filter", "s_address", "t_address"];

/// What somebody wanted who wrote it, as an answer. None: the word is fine.
pub fn refused(name: &str) -> Option<&'static str> {
    const NEVER: &str = "can't be used in a shape: it only gets a place and gives back a colour.";
    const PREFIXES: [&str; 9] = ["simd", "quad_", "atomic", "threadgroup", "intersect", "raytracing", "os_log", "imageblock", "tensor"];
    match name {
        "template" | "typename" | "class" | "union" | "namespace" | "using" | "typedef" | "operator" | "friend" | "virtual"
        | "decltype" | "concept" | "requires" => Some("isn't possible here. Functions, constant values and simple structs are."),
        "goto"
        | "asm"
        | "throw"
        | "try"
        | "catch"
        | "new"
        | "delete"
        | "extern"
        | "mutable"
        | "volatile"
        | "register"
        | "alignas"
        | "alignof"
        | "this"
        | "device"
        | "kernel"
        | "vertex"
        | "fragment"
        | "visible"
        | "stitchable"
        | "ray_data"
        | "object_data"
        | "discard_fragment"
        | "reinterpret_cast"
        | "const_cast"
        | "dynamic_cast"
        | "thread_local"
        | "co_await"
        | "co_yield"
        | "co_return"
        | "instance_acceleration_structure"
        | "ray" => Some(NEVER),
        "auto" => Some("isn't possible here. Write what it is: float, float2, float3 \u{2026}"),
        _ if name.trim_end_matches(['2', '3', '4']).trim_start_matches('u') == "long" => Some("isn't needed. Take int or uint."),
        "array" => Some("isn't needed: write \u{201c}float a[4]\u{201d}."),
        "not" | "and" | "or" | "xor" | "bitand" | "bitor" | "compl" | "and_eq" | "or_eq" | "xor_eq" | "not_eq" => {
            Some("isn't possible as a word. Use the sign: ! && || ^ & | ~.")
        }
        "MOVING" | "HAND" => Some("is Freshcoat's own. What only belongs to the movement stands in M(\u{2026})."),
        _ if name.ends_with("_t") && name != "size_t" => Some("isn't needed. Take int, uint or float, or another name."),
        _ if ["packed_", "bfloat"].iter().any(|start| name.starts_with(start)) => {
            Some("isn't needed. Take float, float2, float3 or float4.")
        }
        _ if name.contains("__") || name.starts_with("own_") => Some("is a name the compiler or Freshcoat needs. Take another one."),
        _ if name.starts_with('_') && name[1..].starts_with(|c: char| c.is_ascii_uppercase()) => {
            Some("is a name the compiler needs. Take another one.")
        }
        _ if PREFIXES.iter().any(|prefix| name.starts_with(prefix)) || name.ends_with("_barrier") => Some(NEVER),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_are_known_by_their_names() {
        for name in ["float", "float2", "float3x3", "half4", "uint2", "bool", "texture2d", "P"] {
            assert!(is_type(name), "{name}");
        }
        for name in ["float5", "float1", "int2x2", "floats", "atomic_int", "q", "float2x", "packed_float3"] {
            assert!(!is_type(name), "{name}");
        }
    }

    #[test]
    fn what_reaches_out_of_a_shape_is_refused() {
        for name in [
            "device",
            "simd_sum",
            "threadgroup_barrier",
            "atomic_int",
            "__builtin_trap",
            "own_spent",
            "_Pragma",
            "bitand",
            "this",
            "auto",
            "uint32_t",
            "packed_float3",
            "not",
        ] {
            assert!(refused(name).is_some(), "{name}");
        }
        for name in ["u", "ring", "simple", "quads", "_x", "arrays", "andy"] {
            assert!(refused(name).is_none(), "{name}");
        }
    }
}
