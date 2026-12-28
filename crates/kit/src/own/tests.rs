use super::*;

const HEAD: &str = "// shape: Test\n// slider: Length, 0 to 1\n";

fn shape(body: &str) -> Result<OwnFile, Vec<Mistake>> {
    OwnFile::read("test", &format!("{HEAD}{body}"))
}

/// Of the version that moves where there is one.
fn inside(body: &str) -> String {
    let file = shape(body).unwrap_or_else(|mistakes| panic!("{body}: {mistakes:?}"));
    file.moving.unwrap_or(file.bounded).inside.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The body of the function the picture comes from, as it is handed on.
fn main(body: &str) -> String {
    let text = inside(&format!("float4 f(float2 u,constant P&q){{{body}}}"));
    let start = text.find("{};").expect("the function asks") + 3;
    text[start..text.len() - 1].to_owned()
}

fn refused(body: &str) -> Mistake {
    let mut mistakes = shape(body).err().unwrap_or_else(|| panic!("this went through: {body}"));
    mistakes.remove(0)
}

fn refused_in_main(body: &str) -> Mistake {
    refused(&format!("float4 f(float2 u,constant P&q){{\n{body}\nreturn 0;}}"))
}

#[test]
fn a_file_is_read_with_its_lines() {
    let text = "// shape: Night Rain\n// slider: Length, 0.2 to 1.6, starts at 0.9, percent\nconstant float K = 2; // two\nstruct R { float2 at; float w[2]; };\n\nstatic float help(float x) { return x * K; }\nstatic float4 rain(float2 u, constant P &q) {\n  return float4(pal(q, help(u.x)), 1);\n}\n";
    let file = OwnFile::read("night-rain", text).expect("a file");
    assert_eq!(
        (file.title, file.own.id(), file.bounded.main.as_str(), file.is_effect, file.moves),
        ("Night Rain", "night-rain", "rain", false, false)
    );
    assert_eq!(file.params.iter().map(|param| (param.id, param.slot)).collect::<Vec<_>>(), [("length", 0)]);
    let line = |of: &str, line: usize| of.lines().nth(line - 1).unwrap_or_default().trim().to_owned();
    assert_eq!(line(&file.bounded.outside, 3), "constant float K = 2;");
    assert_eq!(line(&file.bounded.outside, 4), "struct R { float2 at; float w[2]; };");
    assert_eq!(line(&file.bounded.outside, 6), "");
    assert_eq!(line(&file.bounded.inside, 3), "");
    assert!(line(&file.bounded.inside, 6).starts_with("float help(float x) {if(!own_go("), "{}", line(&file.bounded.inside, 6));
    assert!(line(&file.bounded.inside, 6).contains(",6))return float{};"));
    assert!(line(&file.bounded.inside, 8).starts_with("return float4("));
    assert_eq!(OwnFile::read("night-rain", text).expect("again").stamp, file.stamp);
}

#[test]
fn every_loop_asks_whether_it_may_go_on() {
    let has = |body: &str, wanted: &str| {
        let found = main(body);
        assert!(found.contains(wanted), "{body}\n  gave {found}\n  and not {wanted}");
    };
    has("for(int i=0;i<9;i++)u.x+=1;return 0;", "for(int i=0;(i<9)&&own_go(");
    has("for(;;){}return 0;", "for(;own_go(");
    has("while(u.x<1||u.y<1)u*=2;return 0;", "while((u.x<1||u.y<1)&&own_go(");
    has("do{u*=2;}while(u.x<1);return 0;", "while((u.x<1)&&own_go(");
    has("do u*=2; while(true);return 0;", "while((true)&&own_go(");
    has("for(int i=0;i<9 M(-1);i++)for(int k=0;k<9;k++)u.x+=1;return 0;", "for(int k=0;(k<9)&&own_go(");
    has("M(for(int i=0;i<9;i++)u.x+=1;)return 0;", "for(int i=0;(i<9)&&own_go(");
    has("float a[2]={1,2};while(a[int(u.x)]>1)u.x+=1;return 0;", "while((a[own_ix(a,int(u.x))]>1)&&own_go(");
}

#[test]
fn a_round_costs_what_is_in_it() {
    let cost = |body: &str| {
        let text = main(body);
        let from = text.find("&&own_go(").expect("a loop that asks") + 9;
        text[from..].split(',').next().and_then(|cost| cost.parse::<u32>().ok()).expect("a number")
    };
    let small = cost("for(int i=0;i<9;i++)u.x+=1;return 0;");
    let large = cost("for(int i=0;i<9;i++){u.x+=1;u.x+=vn(u);if(u.x>1)u.y=pal(q,u.x).x;else u.y=2;}return 0;");
    assert!(small > 5 && large > small + 90, "{small} {large}");
    assert!(cost("do{u.x+=vn(u);}while(u.x<1);return 0;") > 60);
    // What is asked at the end of a round is a part of it.
    assert!(cost("do ; while((u.x+=vn(u)+vn(u),u.x<1));return 0;") > 120);
    // Large values are a lot of work to copy, also behind another name.
    let copied = cost("float4x4 a,b;for(int i=0;i<9;i++)a=b;return 0;");
    assert!(copied >= small + 6, "{copied} {small}");
    let made = cost("for(int i=0;i<9;i++){float a[256]={0};u.x+=a[i];}return 0;");
    assert!(made > small + 60, "{made}");
}

#[test]
fn a_large_struct_costs_what_it_weighs() {
    let cost = |code: &str| {
        let text = inside(&format!("struct A{{float4 m[30];}};{code}"));
        let from = text.find("&&own_go(").expect("a loop that asks") + 9;
        text[from..].split(',').next().and_then(|cost| cost.parse::<u32>().ok()).expect("a number")
    };
    for body in [
        "float4 f(float2 u,constant P&q){A a,b;for(int i=0;i<9;i++)a=b;return 0;}",
        "void g(thread A&a,thread A&b){for(int i=0;i<9;i++)a=b;} float4 f(float2 u,constant P&q){return 0;}",
        "A g(){A a;return a;} float4 f(float2 u,constant P&q){for(int i=0;i<9;i++)g();return 0;}",
        "struct B{float x;A a;};float4 f(float2 u,constant P&q){B b,c;for(int i=0;i<9;i++)b.a=c.a;return 0;}",
    ] {
        assert!(cost(body) > 60, "{body}");
    }
    assert!(cost("float4 f(float2 u,constant P&q){A a;for(int i=0;i<9;i++)a.m[i]=1;return 0;}") < 70);
}

/// The compiler gets the text with what stands in `M(…)` or without it. Both are read, so nothing hides in one of them.
#[test]
fn both_versions_keep_to_the_rules() {
    let with = |body: &str| shape(&format!("float4 f(float2 u,constant P&q){{\n{body}\nreturn 0;}}"));
    for body in ["float x=1;x=(x M(+1))*u.x;", "float a[4];u.x=*(a M(,1));", "do M(u.x=vn(u);) while(*u);"] {
        assert!(with(body).is_err(), "{body}");
    }
    let mistake = with("float x=1;\nx=M(2)*x;").expect_err("a pointer").remove(0);
    assert!(mistake.line == Some(5) && mistake.says.contains("still picture"), "{mistake}");
    // Made in one version, looked into in the other.
    let file = with("float a[2];{float x M(= 1; x = 0), a[99] M(= 9);}").expect("an array and an index");
    assert!(file.bounded.inside.contains("a[99]") && file.moving.expect("both").inside.contains("a[own_ix(a,99)]"));
    let file = with("for(int i=0;i<9;i++)M(for(int k=0;k<9;k++))u.x=vn(u);").expect("two loops in one version");
    let loops = |bounded: &Bounded| bounded.inside.matches("&&own_go(").count();
    assert_eq!((loops(&file.bounded), file.moving.as_ref().map(loops)), (1, Some(2)));
    // One that is only longer in the moving version costs more there.
    let file = with("do M(u.x=vn(u)+vn(u)+vn(u);) while(u.x<1); while(u.y<1);").expect("loops");
    let first = |bounded: &Bounded| {
        let from = bounded.inside.find("&&own_go(").expect("a loop") + 9;
        bounded.inside[from..].split(',').next().and_then(|cost| cost.parse::<u32>().ok()).expect("a number")
    };
    assert!(file.moving.as_ref().map(first) > Some(180), "{:?}", file.moving);
}

#[test]
fn an_index_stays_inside() {
    assert_eq!(main("float3 c;c[int(u.x)]=1;return 0;"), "float3 c;c[own_ix(c,int(u.x))]=1;return 0;");
    assert_eq!(main("return q.pal[int(u.x)];"), "return q.pal[own_ix(q.pal,int(u.x))];");
    assert_eq!(main("float a[4],b[2]={1,2};return a[int(b[1])];"), "float a[4],b[2]={1,2};return a[own_ix(a,int(b[own_ix(b,1)]))];");
    assert_eq!(main("float a[2][3];a[1][2]=1;return 0;"), "float a[2][3];a[own_ix(a,1)][own_ix(a[own_ix(a,1)],2)]=1;return 0;");
    for body in ["float a[2];return (a)[5];", "return f(u,q)[9];", "float a[9999];return 0;", "int n=3;float a[n];return 0;"] {
        refused(&format!("float4 f(float2 u,constant P&q){{{body}}}"));
    }
    let deep = (0..40).fold("0".to_owned(), |inside, _| format!("a[{inside}][0][0]"));
    refused_in_main(&format!("float a[2][2][2];return {deep};"));
}

#[test]
fn nothing_reaches_out_of_a_shape() {
    for body in [
        "float x;thread float *p=&x;",
        "float x;auto p=&x;",
        "float x;float *p;",
        "float x=*u;",
        "auto p=q.pal;p->x;",
        "float x=(float*)0;",
        "return M()*u;",
        "float M(*)p;",
        "x=M(*)p;",
        "float x=M(1)*u.x;",
        "device float x;",
        "threadgroup_barrier(1);",
        "simd_sum(1.);",
        "s.write(1,1);",
        "goto a;",
        "auto f=[&](float x){return x;};",
        "auto f=[](float x){return x;};",
        "metal::raytracing::ray r;",
        "::fbm(u,99999999);",
        "this;",
        "own_spent=0;",
        "own_Shape z;",
        "asm(1);",
        "__builtin_trap();",
        "reinterpret_cast<float>(1);",
        "unknown(1);",
        "unknown M()(1);",
        "unknown M((1));",
        "f(u,q);",
        "f M()(u,q);",
        "auto g=f;",
        "(f)(u,q);",
        "Thing t;",
        "for(float x:u){}",
        "M;",
        "float x=1;x bitand x;",
        "float a[4];auto p=a+0;",
        "float a[4];float x=(float)*(a+9999);",
        "float a[4];float x=(const float)*(a+9999);",
        "float a[4];float x=(vec<float,2>)*(a+9999);",
        "float a[4];float x=(metal::float4)*(a+9999);",
        "float a[4];float x=(filter)*(a+9999);",
        "float a[4];float x=(Thing)*(a+9999);",
        "float a[4];if(true)*(a+9999)=42;",
        "float a[4];while(true)*(a+9999)=42;",
        "float a[4];for(;;)*(a+9999)=42;",
        "float a[4];if constexpr(true)*(a+9999)=42;",
        "float a[4];bool x=not*(a+9999);",
        "float a[4];uint32_t*p=a+0;",
        "float a[4];float x=static_cast<float>(1)+static_cast<thread float*>(a)[9];",
        "float x=1;ulong a=(ulong)&x;",
        "metal::unknown(1);",
        "unknown<float>(1);",
        "unknown<(1)>(1);",
        "metal::unknown<float>(1);",
        "metal::fbm(u,99999999);",
        "struct L{float x;}l;",
        "texture2d<float> t;",
        "sampler s;",
        "P p=q;",
        "float4x4 a[256];",
        "float a[256][256];",
    ] {
        let mistake = refused_in_main(body);
        assert_eq!(mistake.line, Some(4), "{body}: {mistake}");
    }
}

#[test]
fn ordinary_lines_are_fine() {
    for body in [
        "return (u.x+1)*u.y;",
        "float a[4]={1,2,3,4};return a[1]*(u.x)+a[2];",
        "return float2(1,2).x*float(u.x)*vec<float,2>(1,2).y;",
        "return as_type<uint>(u.x)*2;",
        "return static_cast<float>(u.x)*2+metal::fract(u.x);",
        "return sizeof(float)*u.x;",
        "constexpr sampler N(filter::nearest);return 0;",
        "if(u.x<1&&u.y>(2))return 0;return u.x<(1)?u.x:u.y;",
        "for(int i=0;i<9;i++)if(i>(2))u.x*=2;return 0;",
        "const float a=1,b[2]={1,2};return a*b[0];",
        "uint n=1u;n=(n<<13u)^n;return n&7u;",
    ] {
        let _ = main(body);
    }
}

#[test]
fn only_values_and_functions_stand_outside() {
    for text in [
        "#include <x>",
        "\\",
        "float x = 1;",
        "using namespace metal;",
        "template<typename T> T f(T x){return x;}",
        "struct A{float x;float f(){return 1;}};",
        "struct A{float x=1;};",
        "struct A:B{float x;};",
        "struct P{float x;};",
        "constexpr float f(float x){return x;}",
        "constant float a=b();",
        "constant float a[2]={1,2};constant float b=a[7];",
        "float fbm(float2 p,int o){return 1;}",
        "float g(float a[4]){return 1;}",
        "float g(float x);",
        "atomic_int g(float x){return 1;}",
        "thread float &g(float x){return x;}",
        "kernel void k(){}",
        "[[kernel]] void k(){}",
        "float a(float x){return b(x);} float b(float x){return a(x);}",
        "struct A{float4x4 m[9];};",
        "struct A{float a[128];float b;};",
        "constant float a[256][256]={};",
        "P g(){return 0;}",
        "float g(float x){return x;} constant float c=g(1);",
        ";",
        "}",
    ] {
        let mistake = refused(&format!("{text}\nfloat4 f(float2 u,constant P&q){{return 0;}}"));
        assert_eq!(mistake.line, Some(3), "{text}: {mistake}");
    }
    let many = (0..101).map(|at| format!("float g{at}(float x){{return x;}}\n")).collect::<String>();
    refused(&many);
}

#[test]
fn the_function_of_the_picture_is_found() {
    assert!(refused("float g(float x){return x;}").says.contains("static float4 rain"));
    assert!(refused("float3 f(float2 u,constant P&q){return 0;}").says.contains("float4"));
    let two = "float4 a(float2 u,constant P&q){return 0;} float4 b(const float2 u, constant P &z){return a(u,z);}";
    assert_eq!(shape(two).expect("two").bounded.main, "b");
    let effect = "// effect: Wet Glass\nstatic float3 glass(float3 c,float2 uv,float2 p,uint2 px,texture2d<float> s,constant P&q){ return s.sample(S,uv).rgb; }";
    let file = OwnFile::read("wet", effect).expect("an effect");
    assert_eq!((file.is_effect, file.bounded.main.as_str(), file.tray), (true, "glass", Tray::Glass));
    assert!(OwnFile::read("wet", &effect.replace("effect:", "shape:")).is_err());
}

#[test]
fn a_huge_or_oddly_named_file_is_not_read() {
    let text = format!("{HEAD}float4 f(float2 u,constant P&q){{return 0;}}");
    for id in ["", "..", "../x", "a/b", ".hidden", "a:b", "a\nb", " a", &"a".repeat(61)] {
        assert!(OwnFile::read(id, &text).is_err(), "{id:?}");
    }
    assert!(OwnFile::read("Night Rain (2)", &text).is_ok());
    assert!(OwnFile::read("a", &format!("{text}{}", " ".repeat(OwnFile::MOST_BYTES))).is_err());
    assert_eq!(
        (Own::id_for("Night Rain!"), Own::id_for("\u{96e8}"), Own::id_for("../../x")),
        ("night-rain".into(), "shape".into(), "x".into())
    );
}

/// Whatever the bytes are, an answer comes and it comes soon.
#[test]
fn nonsense_gets_an_answer() {
    let mut dice = crate::random::Dice::new(7);
    use crate::random::RandomNumberGenerator;
    let bits = [
        "for", "(", ")", "{", "}", ";", "[", "]", "M", "if", "else", "do", "while", "float", "u", "*", "&", ",", "f", "1", "=", "\n", "q",
        ".", "::", "static", "struct", "constant", "return", "/*", "*/", "//", " ", "\u{e4}",
    ];
    for _ in 0..4000 {
        let text: String = (0..dice.below(60)).map(|_| bits[dice.below(bits.len() as u64) as usize]).collect::<Vec<_>>().join(" ");
        let _ = shape(&text);
        let _ = shape(&format!("float4 f(float2 u,constant P&q){{{text}}}"));
    }
    let started = std::time::Instant::now();
    for bit in ["if(u.x>1)", "for(;;)", "(", "[", "{", "a[", "do ", "float a(float x){return a(x);}", "M(", "u.x*", "f,", "-"] {
        let _ = shape(&format!("float4 f(float2 u,constant P&q){{{}}}", bit.repeat(60_000 / bit.len())));
        let _ = shape(&bit.repeat(60_000 / bit.len()));
    }
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}
