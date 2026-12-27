use std::path::Path;

use ferrindex::extract::{Def, extract};
use ferrindex::lang::{Lang, kind_id, lang_of};

/// (名前, 種類, 行, container, body のソース)
type Row = (String, u8, u32, Option<String>, String);

fn rows(rel: &str) -> Vec<Row> {
    let path = Path::new("tests/fixtures/lang").join(rel);
    let src = std::fs::read(&path).unwrap();
    let lang = lang_of(&path).unwrap();
    extract(lang, &src)
        .into_iter()
        .map(|d| {
            let body = String::from_utf8(src[d.body.clone()].to_vec()).unwrap();
            (d.name, d.kind, d.line, d.container, body)
        })
        .collect()
}

fn row<'a>(rows: &'a [Row], name: &str) -> &'a Row {
    rows.iter()
        .find(|r| r.0 == name)
        .unwrap_or_else(|| panic!("{name} がない: {rows:?}"))
}

fn check(r: &Row, kind: &str, line: u32, container: Option<&str>, body: &str) {
    assert_eq!(r.1, kind_id(kind), "{}", r.0);
    assert_eq!(r.2, line, "{}", r.0);
    assert_eq!(r.3.as_deref(), container, "{}", r.0);
    assert_eq!(r.4, body, "{}", r.0);
}

fn defs_of(lang: Lang, src: &str) -> Vec<Def> {
    extract(lang, src.as_bytes())
}

#[test]
fn rust_defs_and_bodies() {
    let r = rows("rust/sample.rs");
    check(
        row(&r, "Point"),
        "class",
        1,
        None,
        "struct Point {\n    x: i32,\n}",
    );
    check(
        row(&r, "norm"),
        "method",
        6,
        Some("Point"),
        "fn norm(&self) -> i32 {\n        self.x\n    }",
    );
    check(
        row(&r, "top"),
        "function",
        11,
        None,
        "fn top(a: i32) -> i32 {\n    a + 1\n}",
    );
}

#[test]
fn python_defs_and_bodies() {
    let r = rows("python/sample.py");
    assert_eq!(
        row(&r, "Greeter").4.lines().last(),
        Some("        return 1")
    );
    check(
        row(&r, "hello"),
        "function",
        3,
        Some("Greeter"),
        "@staticmethod\n    def hello(name):\n        return \"hi \" + name",
    );
    check(
        row(&r, "plain"),
        "function",
        6,
        Some("Greeter"),
        "def plain(self):\n        return 1",
    );
    check(
        row(&r, "top"),
        "function",
        11,
        None,
        "@decorator\ndef top(a):\n    return a",
    );
}

#[test]
fn typescript_defs_and_bodies() {
    let r = rows("typescript/sample.ts");
    check(
        row(&r, "Shape"),
        "interface",
        1,
        None,
        "interface Shape {\n  area(): number;\n}",
    );
    check(
        row(&r, "area"),
        "method",
        2,
        Some("Shape"),
        "area(): number",
    );
    check(
        row(&r, "radius"),
        "method",
        6,
        Some("Circle"),
        "radius(): number {\n    return 1;\n  }",
    );
    check(
        row(&r, "top"),
        "function",
        11,
        None,
        "function top(a: number): number {\n  return a + 1;\n}",
    );
    check(
        row(&r, "#hidden"),
        "method",
        16,
        Some("Hider"),
        "#hidden(): void {}",
    );
}

#[test]
fn tsx_defs_and_bodies() {
    let r = rows("tsx/sample.tsx");
    check(
        row(&r, "render"),
        "method",
        2,
        Some("Panel"),
        "render() {\n    return <div />;\n  }",
    );
    check(
        row(&r, "top"),
        "function",
        7,
        None,
        "function top(a: number) {\n  return <span>{a}</span>;\n}",
    );
}

#[test]
fn javascript_defs_and_bodies() {
    let r = rows("javascript/sample.js");
    check(
        row(&r, "Box"),
        "class",
        1,
        None,
        "class Box {\n  size() {\n    return 1;\n  }\n}",
    );
    check(
        row(&r, "size"),
        "method",
        2,
        Some("Box"),
        "size() {\n    return 1;\n  }",
    );
    check(
        row(&r, "#hidden"),
        "method",
        12,
        Some("Hider"),
        "#hidden() {}",
    );
    check(
        row(&r, "top"),
        "function",
        7,
        None,
        "function top(a) {\n  return a + 1;\n}",
    );
}

#[test]
fn go_defs_and_bodies() {
    let r = rows("go/sample.go");
    check(
        row(&r, "Server"),
        "type",
        3,
        None,
        "Server struct {\n\tport int\n}",
    );
    check(
        row(&r, "Start"),
        "method",
        7,
        Some("Server"),
        "func (s *Server) Start() int {\n\treturn s.port\n}",
    );
    check(
        row(&r, "Top"),
        "function",
        11,
        None,
        "func Top(a int) int {\n\treturn a + 1\n}",
    );
}

#[test]
fn ruby_defs_and_bodies() {
    let r = rows("ruby/sample.rb");
    check(
        row(&r, "Worker"),
        "class",
        2,
        Some("Util"),
        "class Worker\n    def run(x)\n      x + 1\n    end\n  end",
    );
    check(
        row(&r, "run"),
        "method",
        3,
        Some("Worker"),
        "def run(x)\n      x + 1\n    end",
    );
    let util = &row(&r, "Util").4;
    assert!(
        util.starts_with("module Util\n") && util.ends_with("\nend") && !util.contains("def top")
    );
    assert_eq!(row(&r, "Util").1, kind_id("module"));
    check(row(&r, "top"), "method", 9, None, "def top(a)\n  a\nend");
}

#[test]
fn java_defs_and_bodies() {
    let r = rows("java/Sample.java");
    check(
        row(&r, "run"),
        "method",
        2,
        Some("Sample"),
        "int run(int x) {\n        return x + 1;\n    }",
    );
    check(
        row(&r, "Runner"),
        "interface",
        7,
        None,
        "interface Runner {\n    void go();\n}",
    );
    check(row(&r, "go"), "method", 8, Some("Runner"), "void go();");
}

#[test]
fn c_defs_and_bodies() {
    let r = rows("c/sample.c");
    check(row(&r, "proto"), "function", 5, None, "int proto(int a);");
    check(
        row(&r, "top"),
        "function",
        7,
        None,
        "int top(int a)\n{\n    int inner(int b);\n    return a + 1;\n}",
    );
    // 関数本体の中のプロトタイプは外側の関数に飲まれず自分の1行になる
    check(row(&r, "inner"), "function", 9, None, "int inner(int b);");
}

#[test]
fn cpp_defs_and_bodies() {
    let r = rows("cpp/sample.cpp");
    check(
        row(&r, "size"),
        "function",
        3,
        Some("Widget"),
        "int size() const {\n        return 1;\n    }",
    );
    // クラス内の宣言は外側のクラスへ広がらない
    check(
        row(&r, "decl"),
        "function",
        6,
        Some("Widget"),
        "int decl(int a);",
    );
    check(
        row(&r, "top"),
        "function",
        10,
        None,
        "template <typename T>\nT top(T a) {\n    return a;\n}",
    );
}

#[test]
fn csharp_defs_and_bodies() {
    let r = rows("csharp/Sample.cs");
    check(
        row(&r, "Worker"),
        "class",
        3,
        Some("Demo"),
        "class Worker\n    {\n        public int Run(int x)\n        {\n            return x + 1;\n        }\n    }",
    );
    check(
        row(&r, "Run"),
        "method",
        5,
        Some("Worker"),
        "public int Run(int x)\n        {\n            return x + 1;\n        }",
    );
    check(row(&r, "Go"), "method", 13, Some("IRunner"), "void Go();");
}

#[test]
fn rust_trait_method_declarations_belong_to_the_trait() {
    let r = rows("rust/trait.rs");
    check(
        row(&r, "area"),
        "method",
        2,
        Some("Shape"),
        "fn area(&self) -> i32;",
    );
    check(
        row(&r, "name"),
        "method",
        3,
        Some("Shape"),
        "fn name(&self) -> &str {\n        \"shape\"\n    }",
    );
    assert!(
        r.iter().all(|x| x.0 != "ext"),
        "extern の宣言は取らない: {r:?}"
    );
}

#[test]
fn java_enums_records_and_annotation_types_are_classes() {
    let r = rows("java/Types.java");
    check(
        row(&r, "Mode"),
        "class",
        4,
        Some("Types"),
        "public enum Mode {\n        A, B\n    }",
    );
    check(
        row(&r, "Pair"),
        "class",
        8,
        Some("Types"),
        "public record Pair(int a, int b) {}",
    );
    check(
        row(&r, "Marker"),
        "class",
        10,
        Some("Types"),
        "public @interface Marker {}",
    );
}

#[test]
fn csharp_local_functions_belong_to_the_enclosing_type() {
    let r = rows("csharp/Local.cs");
    check(
        row(&r, "Inner"),
        "function",
        5,
        Some("Host"),
        "static void Inner()\n        {\n        }",
    );
    check(
        row(&r, "Later"),
        "function",
        9,
        Some("Host"),
        "async Task Later()\n        {\n        }",
    );
}

#[test]
fn ruby_scope_resolution_names_use_the_scope_as_container() {
    let r = rows("ruby/scope.rb");
    let base: Vec<_> = r.iter().filter(|x| x.0 == "BaseController").collect();
    check(
        base[0],
        "class",
        1,
        Some("ActivityPub"),
        "class ActivityPub::BaseController\n  def show; end\nend",
    );
    check(
        base[1],
        "class",
        6,
        Some("Admin"),
        "class BaseController\n  end",
    );
    check(
        row(&r, "show"),
        "method",
        2,
        Some("ActivityPub.BaseController"),
        "def show; end",
    );
    check(row(&r, "C"), "class", 10, Some("A.B"), "class A::B::C\nend");
    check(
        row(&r, "Inner"),
        "module",
        13,
        Some("Outer"),
        "module Outer::Inner\nend",
    );
    check(
        row(&r, "show?"),
        "method",
        17,
        Some("Admin.StatusPolicy"),
        "def show?; end",
    );
}

#[test]
fn go_type_aliases_are_types() {
    let r = rows("go/alias.go");
    check(
        row(&r, "GitInfo"),
        "type",
        3,
        None,
        "GitInfo = gitmap.GitInfo",
    );
}

#[test]
fn csharp_enums_structs_and_records_are_classes_inside_their_namespace() {
    let r = rows("csharp/Types.cs");
    check(
        row(&r, "Color"),
        "class",
        3,
        Some("Demo"),
        "public enum Color\n    {\n        Red,\n    }",
    );
    check(
        row(&r, "Point"),
        "class",
        8,
        Some("Demo"),
        "public struct Point\n    {\n        public int X;\n    }",
    );
    check(
        row(&r, "Person"),
        "class",
        13,
        Some("Demo"),
        "public record Person(string Name);",
    );
    check(
        row(&r, "Pair"),
        "class",
        15,
        Some("Demo"),
        "public record struct Pair(int A, int B);",
    );
    check(
        row(&r, "Plain"),
        "class",
        17,
        Some("Demo"),
        "public record class Plain\n    {\n        public int Id { get; set; }\n    }",
    );
}

#[test]
fn swift_defs_and_bodies() {
    let r = rows("swift/sample.swift");
    // メソッドとプロパティはクラス全体ではなく自分の宣言だけを返す
    check(
        row(&r, "bump"),
        "method",
        4,
        Some("Counter"),
        "func bump() {\n        value += 1\n    }",
    );
    check(
        row(&r, "init"),
        "method",
        8,
        Some("Counter"),
        "init() {\n        value = 0\n    }",
    );
    check(
        row(&r, "value"),
        "property",
        2,
        Some("Counter"),
        "var value = 0",
    );
    check(row(&r, "go"), "method", 14, Some("Runner"), "func go()");
    check(
        row(&r, "top"),
        "function",
        17,
        None,
        "func top(a: Int) -> Int {\n    return a + 1\n}",
    );
    assert!(
        row(&r, "Counter").4.starts_with("class Counter {") && row(&r, "Counter").4.ends_with("}")
    );
}

#[test]
fn dart_defs_and_bodies() {
    let r = rows("dart/sample.dart");
    check(
        row(&r, "bump"),
        "method",
        4,
        Some("Counter"),
        "void bump() {\n    value += 1;\n  }",
    );
    check(
        row(&r, "top"),
        "function",
        9,
        None,
        "int top(int a) {\n  return a + 1;\n}",
    );
}

#[test]
fn lua_defs_and_bodies() {
    let r = rows("lua/sample.lua");
    check(
        row(&r, "top"),
        "function",
        3,
        Some("M"),
        "function M.top(a)\n  return a + 1\nend",
    );
    // table 全体ではなく `run = function ... end` のフィールドだけを返す
    check(
        row(&r, "run"),
        "function",
        8,
        None,
        "run = function(x)\n    return x\n  end",
    );
}

#[test]
fn markdown_defs_and_bodies() {
    let r = rows("markdown/sample.md");
    let names: Vec<_> = r.iter().map(|x| x.0.as_str()).collect();
    assert_eq!(names, ["Title", "Sub", "Next"]);
    assert_eq!(row(&r, "Title").4.lines().next(), Some("# Title"));
    assert!(row(&r, "Title").4.contains("## Sub"));
    assert!(row(&r, "Sub").4.contains("#tag"));
    assert_eq!(row(&r, "Next").4, "# Next\n");
    assert_eq!(row(&r, "Sub").1, kind_id("section"));
}

#[test]
fn markdown_atx_rules() {
    let src = "---\n# in frontmatter\n---\n   # Three\n    # Four\n#\n## closed ##\n~~~\n# in tilde\n~~~\n####### seven\n###### six\n#\ttab\n# 日本 x\n";
    let d = defs_of(Lang::Markdown, src);
    let got: Vec<_> = d.iter().map(|d| (d.name.as_str(), d.line, d.col)).collect();
    assert_eq!(
        got,
        [
            ("Three", 4, 6),
            ("closed", 7, 4),
            ("six", 12, 8),
            ("tab", 13, 3),
            ("日本 x", 14, 3)
        ]
    );
    // 空見出し `#` も節の境界になる
    assert_eq!(&src[d[0].body.clone()], "   # Three\n    # Four\n");
    // 同じか上のレベルが出るまで続く
    assert!(src[d[1].body.clone()].ends_with("###### six\n"));
}

#[test]
fn markdown_unclosed_frontmatter_and_fence() {
    let d = defs_of(Lang::Markdown, "---\n# a\n");
    assert_eq!(d.len(), 1);
    // 閉じないフェンスは終端まで続く
    assert!(defs_of(Lang::Markdown, "```\n# a\n").is_empty());
    // 閉じのフェンスは開きより短くできない
    assert!(defs_of(Lang::Markdown, "````\n```\n# a\n````\n").is_empty());
    assert_eq!(defs_of(Lang::Markdown, "```\n# a\n```\n# b\n").len(), 1);
    // バッククォートのフェンスの info string に ` があればフェンスではない
    assert_eq!(defs_of(Lang::Markdown, "``` a`b\n# a\n").len(), 1);
}

#[test]
fn column_is_utf16_and_one_based() {
    let d = defs_of(Lang::Rust, "/* 😀 */ fn f() {}\n");
    assert_eq!((d[0].line, d[0].col), (1, 13));
    let d = defs_of(Lang::Rust, "fn f() {}\n");
    assert_eq!(d[0].col, 4);
}

#[test]
fn invalid_utf8_gives_nothing() {
    assert!(extract(Lang::Rust, b"fn f() {}\n\xff").is_empty());
    assert!(extract(Lang::Markdown, b"# a\n\xff").is_empty());
}

#[test]
fn nested_container_is_innermost() {
    let d = defs_of(
        Lang::Ruby,
        "module A\n  class B\n    def m\n    end\n  end\nend\n",
    );
    let c = |n: &str| d.iter().find(|d| d.name == n).unwrap().container.clone();
    assert_eq!(
        (c("A"), c("B"), c("m")),
        (None, Some("A".into()), Some("B".into()))
    );
}

#[test]
fn every_language_extracts_something() {
    for dir in std::fs::read_dir("tests/fixtures/lang").unwrap() {
        for f in std::fs::read_dir(dir.unwrap().path()).unwrap() {
            let p = f.unwrap().path();
            let src = std::fs::read(&p).unwrap();
            assert!(
                !extract(lang_of(&p).unwrap(), &src).is_empty(),
                "{}",
                p.display()
            );
        }
    }
}

#[test]
fn c_struct_in_declaration_keeps_its_own_range() {
    let src = "struct q { int a; } v;\n";
    let d = defs_of(Lang::C, src);
    assert_eq!(&src[d[0].body.clone()], "struct q { int a; }");
}

#[test]
fn c_typedef_name_is_not_its_own_container() {
    let d = defs_of(Lang::C, "typedef struct Foo { int x; } Bar;\n");
    let bar = d.iter().find(|d| d.name == "Bar").unwrap();
    assert_eq!(bar.container, None);
}

#[test]
fn lua_function_inside_table_field_keeps_its_own_range() {
    let src = "local T = { run = function()\n  function inner() end\nend }\n";
    let d = defs_of(Lang::Lua, src);
    let inner = d.iter().find(|d| d.name == "inner").unwrap();
    assert_eq!(&src[inner.body.clone()], "function inner() end");
}

#[test]
fn swift_nested_class_keeps_its_own_range() {
    let src = "func f() {\n    class Inner {}\n}\n";
    let d = defs_of(Lang::Swift, src);
    let inner = d.iter().find(|d| d.name == "Inner").unwrap();
    assert_eq!(&src[inner.body.clone()], "class Inner {}");
}

#[test]
fn many_nested_and_flat_holders_get_the_right_container() {
    let depth = 300;
    let mut src = String::new();
    for i in 0..depth {
        src.push_str(&format!("mod m{i} {{\n"));
    }
    src.push_str("fn leaf() {}\n");
    src.push_str(&"}\n".repeat(depth));
    for i in 0..20_000 {
        src.push_str(&format!("struct S{i};\nfn f{i}() {{}}\n"));
    }
    let d = defs_of(Lang::Rust, &src);
    let c = |n: &str| d.iter().find(|d| d.name == n).unwrap().container.clone();
    assert_eq!(c("leaf"), Some(format!("m{}", depth - 1)));
    assert_eq!(c("m0"), None);
    assert_eq!(c("m17"), Some("m16".into()));
    assert_eq!(c("f19999"), None);
    assert_eq!(d.len(), depth + 1 + 40_000);
}

fn container_of(lang: Lang, src: &str, name: &str) -> Option<String> {
    let d = defs_of(lang, src);
    d.iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("{name}: {d:?}"))
        .container
        .clone()
}

#[test]
fn rust_impl_methods_get_the_impl_type() {
    let c = |src: &str| container_of(Lang::Rust, src, "m");
    assert_eq!(c("struct Foo;\nimpl Foo { fn m() {} }"), Some("Foo".into()));
    assert_eq!(c("impl<T> Foo<T> { fn m() {} }"), Some("Foo".into()));
    assert_eq!(c("impl Tr for X { fn m() {} }"), Some("X".into()));
    assert_eq!(c("mod a { impl Foo { fn m() {} } }"), Some("Foo".into()));
    assert_eq!(c("impl a::Foo { fn m() {} }"), Some("Foo".into()));
    assert_eq!(c("trait T { fn m() {} }"), Some("T".into()));
    // impl の中の関数の中の関数は impl の直下ではない
    assert_eq!(
        container_of(Lang::Rust, "impl Foo { fn o() { fn n() {} } }", "n"),
        None
    );
    assert_eq!(c("mod a { fn m() {} }"), Some("a".into()));
}

#[test]
fn go_receiver_methods_get_the_receiver_type() {
    let c = |src: &str| container_of(Lang::Go, src, "Run");
    assert_eq!(
        c("package p\nfunc (s *Server) Run() {}"),
        Some("Server".into())
    );
    assert_eq!(
        c("package p\nfunc (Server) Run() {}"),
        Some("Server".into())
    );
    assert_eq!(
        c("package p\nfunc (s *Server[T]) Run() {}"),
        Some("Server".into())
    );
    assert_eq!(c("package p\nfunc Run() {}"), None);
}

#[test]
fn cpp_qualified_methods_get_the_scope() {
    let c = |src: &str| container_of(Lang::Cpp, src, "f");
    assert_eq!(c("void A::f() {}"), Some("A".into()));
    assert_eq!(c("namespace n { void A::f() {} }"), Some("A".into()));
    assert_eq!(c("void f() {}"), None);
}

#[test]
fn swift_extension_methods_get_the_extended_type() {
    let c = |src: &str, n: &str| container_of(Lang::Swift, src, n);
    assert_eq!(
        c("extension K {\n    func f() {}\n}\n", "f"),
        Some("K".into())
    );
    assert_eq!(
        c("extension K {\n    class N {}\n}\n", "N"),
        Some("K".into())
    );
    assert_eq!(c("class C {\n    func f() {}\n}\n", "f"), Some("C".into()));
    assert_eq!(c("func f() {}\n", "f"), None);
}

#[test]
fn lua_qualified_functions_get_the_table() {
    let c = |src: &str| container_of(Lang::Lua, src, "f");
    assert_eq!(c("function M.f() end"), Some("M".into()));
    assert_eq!(c("function M:f() end"), Some("M".into()));
    assert_eq!(c("function a.b.f() end"), Some("b".into()));
    assert_eq!(c("M.f = function() end"), Some("M".into()));
    assert_eq!(c("function f() end"), None);
}

#[test]
fn ruby_singleton_and_js_prototype_methods_get_their_owner() {
    let r = |src: &str| container_of(Lang::Ruby, src, "f");
    assert_eq!(r("def Foo.f\nend\n"), Some("Foo".into()));
    assert_eq!(r("class K\n  def self.f\n  end\nend\n"), Some("K".into()));
    let j = |src: &str| container_of(Lang::JavaScript, src, "f");
    assert_eq!(j("Foo.prototype.f = function() {};"), Some("Foo".into()));
    assert_eq!(j("Foo.f = function() {};"), Some("Foo".into()));
    assert_eq!(j("f = function() {};"), None);
}

#[test]
fn deeply_nested_owner_expressions_do_not_overflow_the_stack() {
    let nested = |depth: usize| {
        format!(
            "{}Foo{}.f = function(){{}};\n",
            "(".repeat(depth),
            ")".repeat(depth)
        )
    };
    let f = |depth: usize| container_of(Lang::JavaScript, &nested(depth), "f");
    assert_eq!(f(1), Some("Foo".into()));
    assert_eq!(f(63), Some("Foo".into()));
    assert_eq!(f(64), None);
    // 型名が見つからないだけで、定義そのものは残る
    assert_eq!(f(100_000), None);
}

#[test]
fn swift_member_far_below_its_class_keeps_the_stack_container() {
    let depth = 40;
    let mut src = String::from("class Outer {\n");
    for i in 0..depth {
        src.push_str(&format!("func a{i}() {{\n"));
    }
    src.push_str("func f() {}\n");
    src.push_str(&"}\n".repeat(depth));
    src.push_str("}\n");
    assert_eq!(container_of(Lang::Swift, &src, "f"), Some("Outer".into()));
    assert_eq!(container_of(Lang::Swift, &src, "a39"), Some("Outer".into()));
}

#[test]
fn swift_extension_owner_is_found_only_within_the_climb_cap() {
    let nested = |depth: usize| {
        let mut src = String::from("extension K {\n");
        for i in 0..depth {
            src.push_str(&format!("func a{i}() {{\n"));
        }
        src.push_str("func f() {}\n");
        src.push_str(&"}\n".repeat(depth + 1));
        src
    };
    assert_eq!(container_of(Lang::Swift, &nested(0), "f"), Some("K".into()));
    assert_eq!(container_of(Lang::Swift, &nested(1), "f"), Some("K".into()));
    assert_eq!(container_of(Lang::Swift, &nested(40), "f"), None);
}

#[test]
fn kotlin_defs_and_bodies() {
    let r = rows("kotlin/Sample.kt");
    let names: Vec<&str> = r.iter().map(|r| r.0.as_str()).collect();
    // 本体の中の `local` と、val も var も付かない引数 `seed` は定義にしない
    assert_eq!(
        names,
        [
            "Order", "id", "note", "total", "add", "inner", "empty", "Runner", "go", "Task", "run",
            "Mode", "code", "ON", "OFF", "flip", "Registry", "LIMIT", "Orders", "top", "main",
        ]
    );
    for (name, kind, line, container, body) in [
        ("id", "property", 4, Some("Order"), "val id: Int"),
        (
            "total",
            "property",
            5,
            Some("Order"),
            "val total = seed * 2",
        ),
        ("inner", "function", 9, Some("Order"), "fun inner() = local"),
        (
            "empty",
            "method",
            14,
            Some("Order"),
            "fun empty() = Order(0, seed = 0)",
        ),
        (
            "Runner",
            "interface",
            18,
            None,
            "interface Runner {\n    fun go()\n}",
        ),
        ("go", "method", 19, Some("Runner"), "fun go()"),
        (
            "Task",
            "interface",
            22,
            None,
            "fun interface Task {\n    fun run()\n}",
        ),
        ("ON", "constant", 27, Some("Mode"), "ON(1)"),
        (
            "flip",
            "method",
            30,
            Some("Mode"),
            "fun flip() = if (this == ON) OFF else ON",
        ),
        (
            "Registry",
            "class",
            33,
            None,
            "object Registry {\n    const val LIMIT = 10\n}",
        ),
        (
            "LIMIT",
            "property",
            34,
            Some("Registry"),
            "const val LIMIT = 10",
        ),
        ("Orders", "type", 37, None, "typealias Orders = List<Order>"),
        ("top", "property", 39, None, "val top = 1"),
        (
            "main",
            "function",
            42,
            None,
            "@Deprecated(\"x\")\nfun main() {\n    println(top)\n}",
        ),
    ] {
        check(row(&r, name), kind, line, container, body);
    }
    assert_eq!(row(&r, "Order").1, kind_id("class"));
    assert_eq!(row(&r, "add").1, kind_id("method"));
    assert_eq!(row(&r, "Mode").1, kind_id("class"));
}

#[test]
fn kotlin_extensions_get_the_receiver_type() {
    let c = |src: &str| container_of(Lang::Kotlin, src, "f");
    for (src, want) in [
        ("fun String.f() {}\n", Some("String")),
        ("fun <T> List<T>.f() {}\n", Some("List")),
        ("fun Outer.Inner.f() {}\n", Some("Inner")),
        ("val String?.f: Int get() = 1\n", Some("String")),
        ("fun @receiver:Ann String.f() {}\n", Some("String")),
        ("fun @Ann(1) String.f() {}\n", Some("String")),
        ("fun (String).f() {}\n", Some("String")),
        ("fun ((String?)).f() {}\n", Some("String")),
        ("fun @Ann /* n */ String.f() {}\n", Some("String")),
        ("fun (/* n */ String).f() {}\n", Some("String")),
        ("fun f(): Foo = x\n", None),
        ("fun (() -> Unit).f() {}\n", None),
        ("class Dsl {\n    fun String.f() {}\n}\n", Some("String")),
    ] {
        assert_eq!(c(src).as_deref(), want, "{src}");
    }
}

#[test]
fn kotlin_named_companion_is_a_class_and_holds_its_members() {
    let src = "class C {\n    companion object Factory {\n        fun make() = 1\n    }\n}\n";
    assert_eq!(
        container_of(Lang::Kotlin, src, "make").as_deref(),
        Some("Factory")
    );
    assert_eq!(
        container_of(Lang::Kotlin, src, "Factory").as_deref(),
        Some("C")
    );
}

/// 文法の scanner は文字列の入れ子が512段を超えると abort する。段数は `$` の数を超えて深くならない。
#[test]
fn kotlin_files_with_too_many_interpolations_are_not_parsed() {
    let src = |n: usize| format!("fun f() {{}}\nval s = {}", "\"${".repeat(n));
    assert!(!defs_of(Lang::Kotlin, &src(511)).is_empty());
    for n in [512, 513, 5000] {
        assert!(defs_of(Lang::Kotlin, &src(n)).is_empty(), "{n}");
        assert!(ferrindex::refs::extract_refs(Lang::Kotlin, src(n).as_bytes(), &[]).is_empty());
    }
    // ほかの言語の `$` は数えない
    let js = format!("function f() {{}}\n`{}`;\n", "${a}".repeat(600));
    assert!(!defs_of(Lang::JavaScript, &js).is_empty());
}
