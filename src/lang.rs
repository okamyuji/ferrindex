use std::{path::Path, sync::OnceLock};

use tree_sitter::Language;
use tree_sitter_tags::TagsConfiguration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Rust,
    Python,
    TypeScript,
    Tsx,
    JavaScript,
    Go,
    Ruby,
    Java,
    C,
    Cpp,
    CSharp,
    Swift,
    Dart,
    Lua,
    Kotlin,
    Markdown,
}

impl Lang {
    pub const ALL: [Lang; 16] = [
        Lang::Rust,
        Lang::Python,
        Lang::TypeScript,
        Lang::Tsx,
        Lang::JavaScript,
        Lang::Go,
        Lang::Ruby,
        Lang::Java,
        Lang::C,
        Lang::Cpp,
        Lang::CSharp,
        Lang::Swift,
        Lang::Dart,
        Lang::Lua,
        Lang::Kotlin,
        Lang::Markdown,
    ];
}

const EXTENSIONS: [(Lang, &[&str]); Lang::ALL.len()] = [
    (Lang::Rust, &["rs"]),
    (Lang::Python, &["py", "pyi"]),
    (Lang::TypeScript, &["ts", "mts", "cts"]),
    (Lang::Tsx, &["tsx"]),
    (Lang::JavaScript, &["js", "mjs", "cjs", "jsx"]),
    (Lang::Go, &["go"]),
    (Lang::Ruby, &["rb"]),
    (Lang::Java, &["java"]),
    (Lang::C, &["c"]),
    (Lang::Cpp, &["cc", "cpp", "cxx", "hpp", "hh", "hxx", "h"]),
    (Lang::CSharp, &["cs"]),
    (Lang::Swift, &["swift"]),
    (Lang::Dart, &["dart"]),
    (Lang::Lua, &["lua"]),
    (Lang::Kotlin, &["kt", "kts"]),
    (Lang::Markdown, &["md", "markdown"]),
];

pub fn lang_of(path: &Path) -> Option<Lang> {
    let ext = path.extension()?.to_str()?;
    EXTENSIONS
        .iter()
        .find(|(_, exts)| exts.contains(&ext))
        .map(|&(lang, _)| lang)
}

/// Kotlin の文法の scanner は、文字列の入れ子がこの段数を超えるとプロセスごと abort する。
const KOTLIN_STRING_DEPTH: usize = 512;

/// 文法に渡してよい入力か。入れ子の文字列は `$` の補間の中にしか書けないので、`$` の数で段数を抑える。
pub fn parses_safely(lang: Lang, src: &[u8]) -> bool {
    lang != Lang::Kotlin || src.iter().filter(|&&b| b == b'$').count() < KOTLIN_STRING_DEPTH
}

/// 同梱の tags.scm が捕捉しない定義。struct と enum は Rust の tags.scm に合わせて class にする。
/// ローカル関数の container は囲む型になる（メソッドは container にならない）。
/// 索引の指紋に入れるので、変えると既存の索引は作り直される。
const CSHARP_EXTRA: &str = "\
(enum_declaration name: (identifier) @name) @definition.class
(struct_declaration name: (identifier) @name) @definition.class
(record_declaration name: (identifier) @name) @definition.class
(local_function_statement name: (identifier) @name) @definition.function";

/// `type A = B` は tags.scm の type_spec に当たらない。同じ名前の位置を取る `@reference.type` より
/// 先に当たるよう、tags.scm の前に置く。
const GO_EXTRA: &str = "(type_alias name: (type_identifier) @name) @definition.type";

/// Java の tags.scm は class、interface、method しか捕捉しない。
const JAVA_EXTRA: &str = "\
(enum_declaration name: (identifier) @name) @definition.class
(record_declaration name: (identifier) @name) @definition.class
(annotation_type_declaration name: (identifier) @name) @definition.class";

/// 本体の無いトレイトのメソッド宣言。`extern` ブロックの関数宣言は対象にしない。
const RUST_EXTRA: &str = "\
(trait_item body: (declaration_list (function_signature_item name: (identifier) @name) @definition.method))";

/// JavaScript の tags.scm は `#name` のメソッドを捕捉しない。TypeScript と TSX にも足す。
const JS_EXTRA: &str = "\
(method_definition name: (private_property_identifier) @name) @definition.method";

/// Dart の tags.scm は関数内の関数（`local_function_declaration`）を捕捉しない。
const DART_EXTRA: &str = "\
(local_function_declaration (function_signature name: (identifier) @name)) @definition.function";

/// crate の queries/tags.scm は interface と class、メソッドと関数を分けず、ローカル変数も捕捉するので、
/// 全文をここに持つ。同じ名前は先のパターンが勝つので、狭いパターンを先に置く。
const KOTLIN_TAGS: &str = "\
(class_declaration \"interface\" (type_identifier) @name) @definition.interface
(class_declaration (type_identifier) @name) @definition.class
(object_declaration (type_identifier) @name) @definition.class
(companion_object (type_identifier) @name) @definition.class
(type_alias . (type_identifier) @name) @definition.type
(enum_entry (simple_identifier) @name) @definition.constant
(class_body (function_declaration (simple_identifier) @name) @definition.method)
(enum_class_body (function_declaration (simple_identifier) @name) @definition.method)
(function_declaration (simple_identifier) @name) @definition.function
(class_parameter (binding_pattern_kind) (simple_identifier) @name) @definition.property
(source_file (property_declaration (variable_declaration (simple_identifier) @name)) @definition.property)
(class_body (property_declaration (variable_declaration (simple_identifier) @name)) @definition.property)
(enum_class_body (property_declaration (variable_declaration (simple_identifier) @name)) @definition.property)";

/// 追加した query の全文。索引の指紋の入力にする。
pub fn extra_queries() -> String {
    format!(
        "{CSHARP_EXTRA}\n{GO_EXTRA}\n{JAVA_EXTRA}\n{RUST_EXTRA}\n{JS_EXTRA}\n{DART_EXTRA}\n{KOTLIN_TAGS}"
    )
}

static CONFIGS: [OnceLock<TagsConfiguration>; Lang::ALL.len()] =
    [const { OnceLock::new() }; Lang::ALL.len()];

/// Markdown の見出しは tags ではなく別経路で取るので None を返す。
/// 言語ごとに初回だけコンパイルする（Swift は約170msかかり、全言語を一度に作ると起動が遅れる）。
pub fn tags_config(lang: Lang) -> Option<&'static TagsConfiguration> {
    if lang == Lang::Markdown {
        return None;
    }
    Some(CONFIGS[lang as usize].get_or_init(|| build(lang)))
}

fn build(lang: Lang) -> TagsConfiguration {
    let js = format!("{}\n{JS_EXTRA}", tree_sitter_javascript::TAGS_QUERY);
    let (language, query): (Language, String) = match lang {
        Lang::Rust => (
            tree_sitter_rust::LANGUAGE.into(),
            format!("{}\n{RUST_EXTRA}", tree_sitter_rust::TAGS_QUERY),
        ),
        // TS の tags query は JS の query を継承する前提で書かれている
        Lang::TypeScript => (
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            format!("{js}\n{}", tree_sitter_typescript::TAGS_QUERY),
        ),
        Lang::JavaScript => (tree_sitter_javascript::LANGUAGE.into(), js),
        Lang::Tsx => (
            tree_sitter_typescript::LANGUAGE_TSX.into(),
            format!("{js}\n{}", tree_sitter_typescript::TAGS_QUERY),
        ),
        Lang::Go => (
            tree_sitter_go::LANGUAGE.into(),
            format!("{GO_EXTRA}\n{}", tree_sitter_go::TAGS_QUERY),
        ),
        Lang::Java => (
            tree_sitter_java::LANGUAGE.into(),
            format!("{}\n{JAVA_EXTRA}", tree_sitter_java::TAGS_QUERY),
        ),
        // `@module` だけを捕捉するパターンを tree-sitter-tags が InvalidCapture で拒否する
        Lang::CSharp => (
            tree_sitter_c_sharp::LANGUAGE.into(),
            tree_sitter_c_sharp::TAGS_QUERY
                .lines()
                .filter(|l| !l.trim_end().ends_with(" @module"))
                .chain([CSHARP_EXTRA])
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        Lang::Dart => (
            tree_sitter_dart::LANGUAGE.into(),
            format!("{}\n{DART_EXTRA}", tree_sitter_dart::TAGS_QUERY),
        ),
        _ => bundled(lang),
    };
    TagsConfiguration::new(language, &query, "")
        .unwrap_or_else(|e| panic!("{lang:?} の tags query を読めない: {e}"))
}

/// 文法と、手を加えずに使う query。
fn bundled(lang: Lang) -> (Language, String) {
    match lang {
        Lang::Python => (
            tree_sitter_python::LANGUAGE.into(),
            tree_sitter_python::TAGS_QUERY.into(),
        ),
        Lang::Ruby => (
            tree_sitter_ruby::LANGUAGE.into(),
            tree_sitter_ruby::TAGS_QUERY.into(),
        ),
        Lang::C => (
            tree_sitter_c::LANGUAGE.into(),
            tree_sitter_c::TAGS_QUERY.into(),
        ),
        Lang::Cpp => (
            tree_sitter_cpp::LANGUAGE.into(),
            tree_sitter_cpp::TAGS_QUERY.into(),
        ),
        Lang::Swift => (
            tree_sitter_swift::LANGUAGE.into(),
            tree_sitter_swift::TAGS_QUERY.into(),
        ),
        Lang::Lua => (
            tree_sitter_lua::LANGUAGE.into(),
            tree_sitter_lua::TAGS_QUERY.into(),
        ),
        Lang::Kotlin => (tree_sitter_kotlin_sg::LANGUAGE.into(), KOTLIN_TAGS.into()),
        _ => unreachable!("{lang:?} の query は build が組み立てる"),
    }
}

/// 種類名（`definition.` を除いた capture 名）を保存用の固定番号にする。
pub fn kind_id(capture: &str) -> u8 {
    match capture {
        "class" => 1,
        "constant" => 2,
        "function" => 3,
        "interface" => 4,
        "macro" => 5,
        "method" => 6,
        "module" => 7,
        "property" => 8,
        "type" => 9,
        "variable" => 10,
        "section" => 11,
        _ => 0,
    }
}

const KIND_NAMES: [&str; 12] = [
    "other",
    "class",
    "constant",
    "function",
    "interface",
    "macro",
    "method",
    "module",
    "property",
    "type",
    "variable",
    "section",
];

/// `kind_id` の逆引き。未知の番号は "other"。
pub fn kind_name(id: u8) -> &'static str {
    KIND_NAMES
        .get(usize::from(id))
        .copied()
        .unwrap_or(KIND_NAMES[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_query_compiles() {
        for lang in Lang::ALL {
            assert_eq!(
                tags_config(lang).is_some(),
                lang != Lang::Markdown,
                "{lang:?}"
            );
        }
    }

    #[test]
    fn extra_queries_feed_the_index_fingerprint() {
        let all = extra_queries();
        assert!(
            [
                CSHARP_EXTRA,
                GO_EXTRA,
                JAVA_EXTRA,
                RUST_EXTRA,
                DART_EXTRA,
                KOTLIN_TAGS
            ]
            .iter()
            .all(|q| all.contains(q))
        );
    }

    #[test]
    fn extension_mapping() {
        let of = |p: &str| lang_of(Path::new(p));
        assert_eq!(of("a.h"), Some(Lang::Cpp));
        assert_eq!(of("a.tsx"), Some(Lang::Tsx));
        assert_eq!(of("a.md"), Some(Lang::Markdown));
        assert_eq!(of("a.kt"), Some(Lang::Kotlin));
        assert_eq!(of("build.gradle.kts"), Some(Lang::Kotlin));
        assert_eq!(of("a.scala"), None);
        assert_eq!(of("Makefile"), None);
    }

    #[test]
    fn kind_ids_are_fixed() {
        let names = [
            "other",
            "class",
            "constant",
            "function",
            "interface",
            "macro",
            "method",
            "module",
            "property",
            "type",
            "variable",
            "section",
        ];
        for (id, name) in names.iter().enumerate() {
            assert_eq!(kind_id(name) as usize, id, "{name}");
            assert_eq!(kind_name(id as u8), *name);
        }
        assert_eq!(kind_id("nope"), 0);
        assert_eq!(kind_name(12), "other");
        assert_eq!(kind_name(255), "other");
    }
}
