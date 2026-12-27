mod common;

use common::Repo;
use std::path::Path;

/// `top` → `mid` → `leaf` の呼び出しを3つのディレクトリに分けたもの。
fn chain() -> Repo {
    let r = Repo::new();
    r.write("a/leaf.rs", "fn leaf() {}\n");
    r.write("b/mid.rs", "fn mid() {\n    leaf();\n    leaf();\n}\n");
    r.write("c/top.rs", "fn top() {\n    mid();\n}\n");
    r
}

#[test]
fn depth_follows_callers_of_callers() {
    let o = chain().run(&["callers", "leaf", "--depth", "2"]);
    assert_eq!((o.code, o.err.as_str()), (0, ""));
    assert_eq!(o.lines(), ["b/mid.rs: mid:2", "c/top.rs: top:2>mid"]);
}

#[test]
fn depth_1_lists_direct_callers_only() {
    let o = chain().run(&["callers", "leaf", "--depth", "1"]);
    assert_eq!((o.code, o.err.as_str()), (0, ""));
    assert_eq!(o.lines(), ["b/mid.rs: mid:2"]);
}

#[test]
fn callers_in_one_file_share_a_line() {
    let r = Repo::new();
    r.write(
        "a.rs",
        "fn leaf() {}\nfn x() { leaf(); }\nfn y() { x(); }\n",
    );
    r.write("b.rs", "fn z() { leaf(); }\n");
    let o = r.run(&["callers", "leaf", "--depth", "9"]);
    assert_eq!(o.lines(), ["a.rs: x:2, y:3>x", "b.rs: z:1"]);
}

#[test]
fn cycles_and_recursion_end() {
    let r = Repo::new();
    r.write(
        "a.rs",
        "fn a() {\n    a();\n    b();\n}\nfn b() {\n    a();\n}\n",
    );
    let o = r.run(&["callers", "a", "--depth", "50"]);
    assert_eq!((o.code, o.err.as_str()), (0, ""));
    assert_eq!(o.lines(), ["a.rs: a:2, b:6"]);
}

#[test]
fn a_call_outside_any_definition_is_a_dash_and_ends_there() {
    let r = Repo::new();
    r.write("a.py", "def leaf():\n    pass\n\nleaf()\n");
    let o = r.run(&["callers", "leaf", "--depth", "3"]);
    assert_eq!((o.code, o.err.as_str()), (0, ""));
    assert_eq!(o.lines(), ["a.py: -:4"]);
}

/// `run` の定義が2つある。`a/` の `run` だけが `leaf` を呼ぶ。
fn same_named() -> Repo {
    let r = Repo::new();
    r.write("a/run.rs", "fn leaf() {}\nfn run() {\n    leaf();\n}\n");
    r.write("a/near.rs", "fn near() {\n    run();\n}\n");
    r.write("b/run.rs", "fn run() {}\nfn far() {\n    run();\n}\n");
    r.write("c/over.rs", "fn over() {\n    near();\n}\n");
    r
}

#[test]
fn a_name_with_several_definitions_is_followed_in_its_directory_and_marked() {
    let o = same_named().run(&["callers", "leaf", "--depth", "3"]);
    assert_eq!(o.code, 0, "{}", o.err);
    assert_eq!(
        o.lines(),
        [
            "a/run.rs: run:3",
            "a/near.rs: near:2>?run",
            "c/over.rs: over:2>?near",
        ]
    );
    assert_eq!(
        o.err,
        "ferrindex: 定義が複数ある名前は、同じディレクトリの呼び出しだけを追いました（その先は ? の行）。ほかの呼び出しは callers で引けます: run\n"
    );
}

#[test]
fn no_note_when_every_call_of_an_ambiguous_name_is_near() {
    let r = same_named();
    r.write("b/run.rs", "fn run() {}\n");
    let o = r.run(&["callers", "leaf", "--depth", "2"]);
    assert_eq!(o.lines(), ["a/run.rs: run:3", "a/near.rs: near:2>?run"]);
    assert_eq!(o.err, "");
}

#[test]
fn markdown_headings_do_not_make_a_name_ambiguous() {
    let r = chain();
    r.write("README.md", "# mid\n");
    let o = r.run(&["callers", "leaf", "--depth", "2"]);
    assert_eq!(o.err, "");
    assert_eq!(o.lines(), ["b/mid.rs: mid:2", "c/top.rs: top:2>mid"]);
}

#[test]
fn an_ambiguous_start_lists_every_call_without_suggesting_precise() {
    let o = same_named().run(&["callers", "run", "--depth", "1"]);
    assert_eq!(o.lines(), ["a/near.rs: near:2", "b/run.rs: far:3"]);
    assert_eq!(
        o.err,
        "ferrindex: run の定義が2件あります。名前一致なので、どの定義への呼び出しかを区別しません。? の無い行にも、別の定義の呼び出し元が混ざります\n"
    );
}

#[test]
fn an_ambiguous_start_that_calls_itself_is_not_followed_again() {
    let r = Repo::new();
    r.write("a/x.rs", "fn run() {\n    run();\n}\n");
    r.write("b/y.rs", "fn run() {}\nfn far() {\n    run();\n}\n");
    let o = r.run(&["callers", "run", "--depth", "3"]);
    assert_eq!(o.lines(), ["a/x.rs: run:2", "b/y.rs: far:3"]);
    assert_eq!(o.err.lines().count(), 1, "{}", o.err);
}

#[test]
fn a_qualified_start_uses_the_last_segment() {
    let o = chain().run(&["callers", "Foo::leaf", "--depth", "1"]);
    assert_eq!(o.lines(), ["b/mid.rs: mid:2"]);
    assert_eq!(
        o.err,
        "ferrindex: 名前一致では Foo::leaf の修飾を使わず、leaf の呼び出しをすべて出します。? の無い行にも、別の定義の呼び出し元が混ざります\n"
    );
}

#[test]
fn dropped_names_are_capped_at_ten() {
    let r = Repo::new();
    r.write("z/leaf.rs", "fn leaf() {}\n");
    for i in 0..12 {
        r.write(
            &format!("a/f{i:02}.rs"),
            &format!("fn n{i:02}() {{\n    leaf();\n}}\n"),
        );
        r.write(
            &format!("b/g{i:02}.rs"),
            &format!("fn n{i:02}() {{}}\nfn u{i:02}() {{\n    n{i:02}();\n}}\n"),
        );
    }
    let o = r.run(&["callers", "leaf", "--depth", "2"]);
    assert!(
        o.err
            .ends_with(": n00, n01, n02, n03, n04, n05, n06, n07, n08, n09 ほか2個\n"),
        "{}",
        o.err
    );
}

#[test]
fn limit_keeps_the_nearest_callers_and_counts_the_rest() {
    let r = Repo::new();
    r.write("z.rs", "fn leaf() {}\nfn near() { leaf(); }\n");
    r.write("a.rs", "fn far() { near(); }\nfn farther() { far(); }\n");
    let o = r.run(&["callers", "leaf", "--depth", "3", "--limit", "1"]);
    assert_eq!(o.lines(), ["z.rs: near:2"]);
    assert_eq!(o.err, "… 2 more\n");
}

#[test]
fn the_default_limit_is_50() {
    let r = Repo::new();
    let mut src = String::from("fn leaf() {}\n");
    for i in 0..51 {
        src.push_str(&format!("fn f{i}() {{ leaf(); }}\n"));
    }
    r.write("a.rs", &src);
    let o = r.run(&["callers", "leaf", "--depth", "1"]);
    assert_eq!(o.out.matches(':').count(), 51, "{}", o.out);
    assert_eq!(o.err, "… 1 more\n");
}

#[test]
fn kotlin_names_in_backticks_are_followed() {
    let r = Repo::new();
    r.write(
        "a.kt",
        "fun leaf() {}\nfun `x, y`() {\n    leaf()\n}\nfun top() {\n    `x, y`()\n}\n",
    );
    let o = r.run(&["callers", "leaf", "--depth", "2"]);
    assert_eq!(o.lines(), ["a.kt: `x, y`:3, top:6>`x, y`"]);
}

#[test]
fn paths_are_relative_to_the_current_directory() {
    let o = chain().run_in(Path::new("b"), &["callers", "leaf", "--depth", "2"]);
    assert_eq!(o.lines(), ["mid.rs: mid:2", "../c/top.rs: top:2>mid"]);
}

#[test]
fn no_callers_exits_1() {
    let o = chain().run(&["callers", "top", "--depth", "2"]);
    assert_eq!((o.code, o.out.as_str(), o.err.as_str()), (1, "", ""));
}

#[test]
fn wrong_uses_of_depth_exit_2() {
    let r = chain();
    for (args, msg) in [
        (
            &["refs", "leaf", "--depth", "2"][..],
            "--depth belongs to callers",
        ),
        (&["update", "--depth", "2"], "--depth belongs to callers"),
        (
            &["callers", "leaf", "--depth", "2", "--precise"],
            "--depth and --precise cannot be combined",
        ),
        (
            &["callers", "leaf", "--depth", "0"],
            "--depth needs a positive number",
        ),
        (
            &["callers", "leaf", "--depth"],
            "--depth needs a positive number",
        ),
        (
            &["callers", "leaf", "--limit", "0"],
            "--limit needs a positive number",
        ),
    ] {
        let o = r.run(args);
        assert_eq!((o.code, o.out.as_str()), (2, ""), "{args:?}");
        assert!(
            o.err.starts_with(&format!("ferrindex: {msg}\n")),
            "{}",
            o.err
        );
        assert!(
            o.err
                .contains("callers <name> [--limit N] [--precise | --depth N]")
        );
    }
}

#[test]
fn a_ruby_predicate_is_not_taken_for_an_unsure_row() {
    let r = Repo::new();
    r.write(
        "a.rb",
        "def leaf; end\ndef ok?\n  leaf()\nend\ndef runner\n  ok?()\nend\n",
    );
    let o = r.run(&["callers", "leaf", "--depth", "2"]);
    assert_eq!(o.lines(), ["a.rb: ok?:3, runner:6>ok?"]);
}

#[test]
fn a_c_header_declaration_does_not_make_a_name_ambiguous() {
    let r = Repo::new();
    r.write("include/x.h", "void mid(void);\n");
    r.write(
        "src/x.c",
        "static void own(void);\nvoid leaf(void) {}\nvoid mid(void) { own(); }\nstatic void own(void) { leaf(); }\n",
    );
    r.write("app/main.c", "int app(void) { mid(); return 0; }\n");
    let o = r.run(&["callers", "leaf", "--depth", "3"]);
    assert_eq!(o.err, "");
    assert_eq!(
        o.lines(),
        ["src/x.c: own:4, mid:3>own", "app/main.c: app:1>mid"]
    );
}

#[test]
fn c_functions_defined_in_two_places_stay_ambiguous() {
    let r = Repo::new();
    r.write("a/x.c", "void leaf(void) {}\nvoid mid(void) { leaf(); }\n");
    r.write("a/y.c", "void near(void) { mid(); }\n");
    r.write("b/x.c", "void mid(void) {}\n");
    let o = r.run(&["callers", "leaf", "--depth", "2"]);
    assert_eq!(o.lines(), ["a/x.c: mid:2", "a/y.c: near:1>?mid"]);
    // 定義がヘッダにしか無いときは、ヘッダも数える。
    let r = Repo::new();
    r.write("a/x.h", "inline void mid() { leaf(); }\n");
    r.write("a/y.cc", "void near() { mid(); }\n");
    r.write("b/x.h", "inline void mid() {}\n");
    let o = r.run(&["callers", "leaf", "--depth", "2"]);
    assert_eq!(o.lines(), ["a/x.h: mid:1", "a/y.cc: near:1>?mid"]);
}

#[test]
fn a_sibling_directory_is_not_near_and_a_dropped_name_is_noted_once() {
    let r = Repo::new();
    r.write("z.rs", "fn leaf() {}\n");
    r.write("top/a/run.rs", "fn run() {\n    leaf();\n}\n");
    r.write(
        "top/b/run.rs",
        "fn run() {\n    leaf();\n}\nfn b() {\n    run();\n}\n",
    );
    r.write("top/c/far.rs", "fn far() {\n    run();\n}\n");
    let o = r.run(&["callers", "leaf", "--depth", "2"]);
    assert_eq!(
        o.lines(),
        ["top/a/run.rs: run:2", "top/b/run.rs: run:2, b:5>?run"]
    );
    assert!(o.err.ends_with(" callers で引けます: run\n"), "{}", o.err);
}

#[test]
fn control_characters_in_names_are_escaped_everywhere() {
    let r = Repo::new();
    let run = "`r\u{1b}n`";
    r.write(
        "a/x.kt",
        &format!(
            "fun leaf() {{}}\nfun {run}() {{\n    leaf()\n}}\nfun near() {{\n    {run}()\n}}\n"
        ),
    );
    r.write(
        "b/y.kt",
        &format!("fun {run}() {{}}\nfun far() {{\n    {run}()\n}}\n"),
    );
    let o = r.run(&["callers", "leaf", "--depth", "2"]);
    assert_eq!(o.lines(), ["a/x.kt: `r\\x1bn`:3, near:6>?`r\\x1bn`"]);
    assert!(o.err.ends_with(": `r\\x1bn`\n"), "{:?}", o.err);
}

#[test]
fn private_methods_of_javascript_and_typescript_are_followed() {
    for file in ["a.js", "a.ts"] {
        let r = Repo::new();
        r.write(
            file,
            "function leaf() {}\nclass C {\n  #mid() { leaf(); }\n  go() { this.#mid(); }\n}\n",
        );
        let o = r.run(&["callers", "leaf", "--depth", "2"]);
        assert_eq!(o.lines(), [format!("{file}: #mid:3, go:4>#mid")]);
    }
}
