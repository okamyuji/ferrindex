use std::cmp::Reverse;
use std::collections::HashSet;

use tree_sitter::{Node, Parser, TreeCursor};

use crate::extract::Def;
use crate::lang::{Lang, parses_safely, tags_config};

pub const REF_PLAIN: u8 = 0;
pub const REF_CALL: u8 = 1;
pub const REF_INHERIT: u8 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ref {
    pub name: String,
    /// 1 始まり
    pub line: u32,
    /// 1 始まり、UTF-16 単位
    pub col: u32,
    pub kind: u8,
    /// 参照を囲む最も内側の定義の名前
    pub container: Option<String>,
    /// その定義の名前の位置（行、列）。同名の定義を区別する。`impl Trait for Type` の参照では
    /// `container` は囲む定義でなく型の名前なので、None
    pub container_at: Option<(u32, u32)>,
}

/// 分類のために見る祖先の段数。入れ子が深い入力でも一つの参照の分類を定数時間にする。
const CLASSIFY_DEPTH: usize = 3;
const IMPL_TRAIT_DEPTH: usize = 3;
/// 分類のときに数えずに飛ばす括弧の数の上限。
const PAREN_SKIP: usize = 16;
/// マクロの中の `f::<…>(` で数える山括弧の入れ子の上限。
const TURBOFISH_DEPTH: usize = 16;
/// ブロックや無名関数の引数と中身は、外側の call の一部ではない。Rust の `'static` の `static` は
/// 識別子の葉だが、型でも呼び出しでもないので、`lifetime` の中も外側の文脈を受け継がない。
const SCOPE_WORDS: [&str; 6] = [
    "block",
    "lambda",
    "closure",
    "parameter",
    "arrow_function",
    "lifetime",
];
const CALL_WORDS: [&str; 3] = ["call", "invocation", "send"];
/// `CALL_WORDS` を含むが呼び出しでない、Kotlin の基底クラスと注釈（`A(x)`）と関数参照（`::f`）。
const NOT_CALLS: [&str; 2] = ["constructor_invocation", "callable_reference"];
const INHERIT_WORDS: [&str; 10] = [
    "superclass",
    "extends",
    "implements",
    "base_list",
    "heritage",
    "inheritance",
    "super_interfaces",
    "delegation_specifier",
    "base_class",
    "interfaces",
];

/// UTF-8 でない入力、文法に渡せない入力、Markdown は空を返す。
pub fn extract_refs(lang: Lang, src: &[u8], defs: &[Def]) -> Vec<Ref> {
    if std::str::from_utf8(src).is_err() || !parses_safely(lang, src) {
        return Vec::new();
    }
    scan(lang, src, defs).unwrap_or_default()
}

fn scan(lang: Lang, src: &[u8], defs: &[Def]) -> Option<Vec<Ref>> {
    let mut parser = Parser::new();
    parser.set_language(&tags_config(lang)?.language).ok()?;
    let tree = parser.parse(src, None)?;

    let def_names: HashSet<(u32, u32)> = defs.iter().map(|d| (d.line, d.col)).collect();
    let mut order: Vec<usize> = (0..defs.len()).collect();
    order.sort_by_key(|&i| (defs[i].body.start, Reverse(defs[i].body.end)));
    let mut next = 0;
    let mut open: Vec<usize> = Vec::new();

    let mut refs = Vec::new();
    let mut cursor = tree.walk();
    // 木の再帰では深い入れ子でスタックが溢れるので、祖先の種類は自前のスタックに持つ
    let mut ancestors: Vec<Step> = Vec::new();
    let mut cols = Cols::new(src);
    // 各階層で、いまの節点より後ろにある名前付きの兄弟の数。next_named_sibling は根からたどるので使わない
    let mut afters: Vec<usize> = vec![0];
    loop {
        let node = cursor.node();
        if node.child_count() == 0 && node.is_named() && is_reference_kind(node.kind()) {
            let start = node.start_byte();
            let pos = node.start_position();
            let (line, col) = (pos.row as u32 + 1, cols.at(start));
            if !def_names.contains(&(line, col)) {
                enclose(defs, &order, &mut next, &mut open, start);
                let impl_item = (lang == Lang::Rust).then(|| trait_impl_of(node)).flatten();
                let (kind, container, container_at) = match impl_item {
                    Some(item) => (REF_INHERIT, impl_type_name(item, src), None),
                    None => (
                        leaf_kind(&mut cursor, &ancestors, &afters, src),
                        open.last().map(|&i| defs[i].name.clone()),
                        open.last().map(|&i| (defs[i].line, defs[i].col)),
                    ),
                };
                refs.push(Ref {
                    name: String::from_utf8_lossy(&src[start..node.end_byte()]).into_owned(),
                    line,
                    col,
                    kind,
                    container,
                    container_at,
                });
            }
        }
        let here = step(&cursor, &afters, src);
        if cursor.goto_first_child() {
            ancestors.push(here);
            let named = node.named_child_count() - usize::from(cursor.node().is_named());
            afters.push(named);
            continue;
        }
        if !advance(&mut cursor, &mut ancestors, &mut afters) {
            return Some(refs);
        }
    }
}

/// `open` を、位置 `start` を囲む定義の入れ子にそろえる。
fn enclose(defs: &[Def], order: &[usize], next: &mut usize, open: &mut Vec<usize>, start: usize) {
    while *next < order.len() && defs[order[*next]].body.start <= start {
        open.push(order[*next]);
        *next += 1;
    }
    while open.last().is_some_and(|&i| defs[i].body.end <= start) {
        open.pop();
    }
}

/// 次の兄弟か、祖先の次の兄弟へ進む。木の終わりなら false。
fn advance(cursor: &mut TreeCursor, ancestors: &mut Vec<Step>, afters: &mut Vec<usize>) -> bool {
    while !cursor.goto_next_sibling() {
        if !cursor.goto_parent() {
            return false;
        }
        ancestors.pop();
        afters.pop();
    }
    if cursor.node().is_named()
        && let Some(n) = afters.last_mut()
    {
        *n -= 1;
    }
    true
}

/// `impl Trait for Type` のトレイト名そのもの（`a::Tr<T>` なら `Tr`）なら、その `impl_item`。
fn trait_impl_of(node: Node) -> Option<Node> {
    if node.kind() != "type_identifier" {
        return None;
    }
    let mut top = node;
    // トレイトの名前は impl_item の直下から数段のパスとジェネリクスの中にしか入らない
    for _ in 0..IMPL_TRAIT_DEPTH {
        let parent = top.parent()?;
        if parent.kind() == "impl_item" {
            let named = last_type_name(parent.child_by_field_name("trait")?)?;
            return (named.id() == node.id()).then_some(parent);
        }
        top = parent;
    }
    None
}

/// `impl` の型の名前。パスとジェネリクスは最後の名前だけを見る。
fn impl_type_name(item: Node, src: &[u8]) -> Option<String> {
    let name = last_type_name(item.child_by_field_name("type")?)?;
    std::str::from_utf8(&src[name.byte_range()])
        .ok()
        .map(str::to_string)
}

/// `a::b::Tr<T>` や `&mut Tr` の `Tr`。これ以外の型（タプルなど）は名前を持たない。
fn last_type_name(mut node: Node) -> Option<Node> {
    loop {
        node = match node.kind() {
            "generic_type" | "reference_type" => node.child_by_field_name("type")?,
            "scoped_type_identifier" => node.child_by_field_name("name")?,
            "type_identifier" => return Some(node),
            _ => return None,
        };
    }
}

fn step<'a>(cursor: &TreeCursor<'a>, afters: &[usize], src: &[u8]) -> Step<'a> {
    let node = cursor.node();
    let kind = node.kind();
    Step {
        kind,
        field: cursor.field_name(),
        last: afters.last() == Some(&0),
        self_bound: kind == "where_predicate"
            && node
                .child_by_field_name("left")
                .is_some_and(|l| &src[l.byte_range()] == b"Self"),
    }
}

fn leaf_kind(cursor: &mut TreeCursor, ancestors: &[Step], afters: &[usize], src: &[u8]) -> u8 {
    if let Some(kind) = ancestors.last().and_then(|a| flat_kind(a.kind, cursor)) {
        return kind;
    }
    let rest = &src[cursor.node().end_byte()..];
    kind_of(ancestors, step(cursor, afters, src), rest)
}

/// 子を平たく並べる親の中で、後ろの兄弟だけで決まる分類。`user_type`（Kotlin と Swift）の
/// `Outer<T>.Inner` は最後の名前だけが型で、`infix_expression`（Kotlin）は左辺、関数名、右辺の順に並ぶ。
fn flat_kind(parent: &str, cursor: &mut TreeCursor) -> Option<u8> {
    match parent {
        "user_type" => {
            (later_siblings(cursor, |n| n.kind() == "type_identifier") > 0).then_some(REF_PLAIN)
        }
        "infix_expression" => (later_siblings(cursor, |_| true) == 1).then_some(REF_CALL),
        _ => None,
    }
}

/// いまの節点より後ろの、コメントを除く名前付きの兄弟のうち `pred` に当たる数。2 で打ち切る
/// （長い `A.B.C…` で名前ごとに全部を数えない）。cursor の複製は木の深さに比例して遅いので、同じ cursor を進めてから戻す。
fn later_siblings(cursor: &mut TreeCursor, pred: impl Fn(Node) -> bool) -> usize {
    let (mut steps, mut found) = (0, 0);
    while found != 2 && cursor.goto_next_sibling() {
        steps += 1;
        let n = cursor.node();
        found += usize::from(n.is_named() && !n.is_extra() && pred(n));
    }
    for _ in 0..steps {
        cursor.goto_previous_sibling();
    }
    found
}

/// `rest` は参照の後ろのソース。マクロの token tree の直下では、呼び出しの形でない名前を
/// 外側の文脈によらず plain にする。呼び出しの形なら外側の文脈で分類する。
fn kind_of(ancestors: &[Step], leaf: Step, rest: &[u8]) -> u8 {
    let in_macro = ancestors.last().is_some_and(|a| a.kind == "token_tree");
    if in_macro && !call_follows(rest) {
        REF_PLAIN
    } else {
        classify(ancestors, leaf)
    }
}

/// マクロの token tree は中の呼び出しを call_expression にせず字句を平たく並べるので、名前の
/// 後ろの字句で見分ける。`f(` と `f::<T>(`、入れ子のマクロの `m!(`、`m![`、`m!{` を呼び出しとする。
fn call_follows(rest: &[u8]) -> bool {
    let rest = rest.trim_ascii_start();
    let rest = after_turbofish(rest).map_or(rest, <[u8]>::trim_ascii_start);
    match rest.split_first() {
        Some((b'(', _)) => true,
        Some((b'!', after)) => matches!(after.trim_ascii_start().first(), Some(b'(' | b'[' | b'{')),
        _ => false,
    }
}

/// `::<…>` の後ろ。山括弧が閉じないか、入れ子が上限を超えれば None。`->` の `>` は数えない。
/// 上限で、閉じない `<` が続く入力でも一つの名前に費やす走査を止める。
fn after_turbofish(rest: &[u8]) -> Option<&[u8]> {
    let mut rest = rest
        .strip_prefix(b"::")?
        .trim_ascii_start()
        .strip_prefix(b"<")?;
    let (mut depth, mut prev) = (1, b'<');
    while depth > 0 {
        let (&b, tail) = rest.split_first()?;
        match b {
            b'<' if depth == TURBOFISH_DEPTH => return None,
            b'<' => depth += 1,
            b'>' if prev != b'-' => depth -= 1,
            _ => {}
        }
        (prev, rest) = (b, tail);
    }
    Some(rest)
}

fn is_reference_kind(kind: &str) -> bool {
    kind.ends_with("identifier") || kind == "constant"
}

/// 木の一つの節点。`field` は親の中のフィールド名、`last` は親の最後の名前付きの子かどうか。
/// `self_bound` は左辺が `Self` の where 述語かどうか。
#[derive(Clone, Copy)]
struct Step<'a> {
    kind: &'a str,
    field: Option<&'a str>,
    last: bool,
    self_bound: bool,
}

const MEMBER_WORDS: [&str; 13] = [
    "member",
    "field_expression",
    "selector_expression",
    "navigation",
    "attribute",
    "scoped_identifier",
    "scoped_type_identifier",
    "scope_resolution",
    "nested_type_identifier",
    "nested_identifier",
    "qualified",
    "dot_index_expression",
    "method_index_expression",
];

/// `below` が `a` の中で、外側の呼び出しの対象にならない位置か。添字の中身と、メンバー参照の
/// 最後でない名前がそれに当たる。
fn off_the_callee(a: Step, below: Step) -> bool {
    is_index(a, below) || !below.last && MEMBER_WORDS.iter().any(|w| a.kind.contains(w))
}

/// `below` が添字 `a[i]` の `i` の側か。`index` と `subscript` のフィールドは添字にしか使われない。
/// Lua の `field` は `a.b` にも使われるので種類で絞る。Ruby と Rust の添字はフィールドを持たず、
/// Ruby は添字される側だけが `object`、Rust は添字が 2 つ目の最後の子。Kotlin は添字だけを
/// `indexing_suffix` に包む。
fn is_index(a: Step, below: Step) -> bool {
    match (a.kind, below.field) {
        (_, Some("index" | "subscript"))
        | ("bracket_index_expression", Some("field"))
        | ("element_reference", None)
        | ("indexing_suffix", _) => true,
        ("index_expression", None) => below.last,
        _ => false,
    }
}

/// 引数の中の識別子と `obj.method()` の `obj` は呼び出しではない。
/// `argument` を通ったら打ち切り、メンバー参照では最後の名前だけを先へ進める。
/// Ruby の `call` は receiver と method を子に持つので、`receiver` フィールドで受け手を見分ける。
/// Java の `method_invocation` も受け手を `object` フィールドに持つ。
/// method は `a.b.c` の `.b` も呼び出しなので、種類に `call` を含む規則のまま CALL になる。
/// Python の基底クラスは `class_definition` の `superclasses` フィールドの argument_list に入る。
/// Rust の `trait_bounds` は型引数の境界にも使われるので、トレイトの宣言の `trait C: Base` と
/// `trait C where Self: Base` の境界だけを継承にする。
/// Kotlin の委譲 `I by x` では型だけを継承にする。
/// 括弧は文脈を変えないので段数に数えない。
fn classify(ancestors: &[Step], leaf: Step) -> u8 {
    let mut below = leaf;
    let (mut depth, mut skipped) = (0, 0);
    // `Fn(A) -> R` の境界で、`Fn` 以外（引数と戻り値の型）を通ったか
    let mut fn_signature = false;
    for (i, a) in ancestors.iter().enumerate().rev() {
        if below.field == Some("receiver") {
            return REF_PLAIN;
        }
        if a.kind == "parenthesized_expression" && skipped < PAREN_SKIP {
            skipped += 1;
            below = *a;
            continue;
        }
        if depth == CLASSIFY_DEPTH {
            break;
        }
        depth += 1;
        if let Some(kind) = step_kind(*a, below) {
            return kind;
        }
        fn_signature |= a.kind == "function_type" && below.field != Some("trait");
        let supertrait =
            !fn_signature && a.kind == "trait_bounds" && supertrait_bounds(&ancestors[..i]);
        if supertrait || INHERIT_WORDS.iter().any(|w| a.kind.contains(w)) {
            return REF_INHERIT;
        }
        if SCOPE_WORDS.iter().any(|w| a.kind.contains(w)) {
            return REF_PLAIN;
        }
        below = *a;
    }
    REF_PLAIN
}

/// 祖先 `a` とその子 `below` だけで決まる分類。決まらなければ None で、外側の祖先を見る。
fn step_kind(a: Step, below: Step) -> Option<u8> {
    if a.field == Some("superclasses") {
        return Some(REF_INHERIT);
    }
    let delegate = a.kind == "explicit_delegation" && below.kind != "user_type";
    if delegate || a.kind.contains("argument") || off_the_callee(a, below) {
        return Some(REF_PLAIN);
    }
    let call = !NOT_CALLS.contains(&a.kind) && CALL_WORDS.iter().any(|w| a.kind.contains(w));
    call.then_some(if below.field == Some("object") {
        REF_PLAIN
    } else {
        REF_CALL
    })
}

/// `trait_bounds` の祖先の並びが、トレイトの宣言の境界か、その where 節の `Self` の境界か。
fn supertrait_bounds(above: &[Step]) -> bool {
    match above {
        [.., t] if t.kind == "trait_item" => true,
        [.., t, w, p] => t.kind == "trait_item" && w.kind == "where_clause" && p.self_bound,
        _ => false,
    }
}

/// 1 始まりの UTF-16 列を、前に問うた位置からの差分だけ数えて求める。木を順にたどると位置は
/// 戻らないので、1 行に参照が多くても行頭から数え直さない。src 全体は UTF-8 として検査済み。
struct Cols<'a> {
    src: &'a [u8],
    at: usize,
    col: u32,
}

impl<'a> Cols<'a> {
    fn new(src: &'a [u8]) -> Self {
        Cols { src, at: 0, col: 1 }
    }

    /// `start` は文字の境界。前より手前の位置は行頭から数え直す。
    fn at(&mut self, start: usize) -> u32 {
        if self.src.get(self.at..start).is_none() {
            *self = Cols::new(self.src);
        }
        let gap = &self.src[self.at..start];
        let (from, base) = match gap.iter().rposition(|&b| b == b'\n') {
            Some(i) => (self.at + i + 1, 1),
            None => (self.at, self.col),
        };
        let text = std::str::from_utf8(&self.src[from..start]).unwrap_or_default();
        self.col = base + text.encode_utf16().count() as u32;
        self.at = start;
        self.col
    }
}

#[cfg(test)]
mod tests {
    use super::Cols;

    #[test]
    fn cols_count_utf16_units_and_restart_when_going_back() {
        let src = "a\u{e9}\u{1F600}b\ncd".as_bytes();
        let mut cols = Cols::new(src);
        assert_eq!(cols.at(0), 1);
        assert_eq!(cols.at(1), 2);
        // é は 2 バイト 1 単位、絵文字は 4 バイト 2 単位
        assert_eq!(cols.at(7), 5);
        assert_eq!(cols.at(9), 1);
        assert_eq!(cols.at(10), 2);
        assert_eq!(cols.at(3), 3);
        assert_eq!(cols.at(3), 3);
    }
}
