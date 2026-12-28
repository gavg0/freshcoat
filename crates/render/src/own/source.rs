use freshcoat_kit::OwnFile;

use crate::gpu::Movement;

const SHADER: &str = include_str!("../shader.metal");
const AROUND: &str = include_str!("own.metal");

/// What every included shape has too, so one can become the other by copying: the noises, the colours, the turns.
fn helpers() -> &'static str {
    SHADER.split("// Soft pools of colour").next().unwrap_or(SHADER)
}

/// And what an effect has. It stands further down.
fn helpers_of_effects() -> impl Iterator<Item = &'static str> {
    let is_one =
        |line: &&str| ["constexpr sampler S(", "static float luma(", "static float bayer("].iter().any(|start| line.starts_with(start));
    SHADER.lines().filter(is_one)
}

/// The whole text for the graphics chip. What the compiler says about the file has the file's own lines.
pub fn source(file: &OwnFile, movement: Movement, is_trial: bool) -> String {
    let mut text = String::with_capacity(helpers().len() + AROUND.len() + file.text.len() * 3);
    text.push_str(match movement {
        Movement::Still => "",
        Movement::Moving => "#define MOVING\n#define HAND\n",
        Movement::Bending => "#define MOVING\n#define HAND u=bent(u,q);\n",
    });
    if file.is_effect {
        text.push_str("#define own_EFFECT\n");
    }
    if is_trial {
        text.push_str("#define own_TRYING\n");
    }
    let bounded = file.moving.as_ref().filter(|_| movement != Movement::Still).unwrap_or(&file.bounded);
    text.push_str(&format!("#define own_LIMIT {}u\n#define own_MAIN {}\n", file.limit, bounded.main));
    text.push_str(helpers());
    helpers_of_effects().for_each(|line| {
        text.push_str(line);
        text.push('\n');
    });
    let (before, after) = AROUND.split_once("//OUTSIDE").unwrap_or((AROUND, ""));
    let (between, after) = after.split_once("//INSIDE").unwrap_or((after, ""));
    let name = file.own.id();
    for (ours, theirs) in [(before, &bounded.outside), (between, &bounded.inside)] {
        text.push_str(ours);
        text.push_str(&format!("\n#line 1 \"{name}\"\n{theirs}\n#line 1 \"freshcoat\"\n"));
    }
    text.push_str(after);
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_gets_what_an_included_one_has() {
        for name in ["h21(", "h22(", "vn(", "fbm(", "ridged(", "rot(", "pal(", "struct P", "ring(", "wave("] {
            assert!(helpers().contains(name), "{name}");
        }
        assert!(!helpers().contains("veil"));
        assert_eq!(helpers_of_effects().count(), 3);
    }
}
