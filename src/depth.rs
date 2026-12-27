//! `callers --depth N`。呼び出し元の呼び出し元を、索引だけで N 段までたどる。
//! 名前一致のままたどると誤りが段ごとに増えるので、2段目以降で定義が複数ある名前は、
//! 同じディレクトリの呼び出しだけをたどり、その先の行の呼び先に `?` を付ける。

use std::{
    collections::{HashMap, HashSet},
    ffi::OsStr,
    io::Write,
    os::unix::ffi::OsStrExt,
    path::Path,
};

use crate::fresh::{Found, View};
use crate::lang::{Lang, kind_id, lang_of};
use crate::query::{Ctx, Res, cached, corrupt, escape_control, more};
use crate::refcmd::{ambiguity_note, last_segment, refs_hint};
use crate::refs::REF_CALL;

/// 落とした呼び出しのある名前を知らせる数の上限。
const DROPPED_SHOWN: usize = 10;

const HEADERS: [&[u8]; 4] = [b".h", b".hh", b".hpp", b".hxx"];

/// `?` は途中の名前にだけ付くので、起点の名前が複数の定義を指すときは行だけでは見分けられない。
const AMBIGUOUS_START: &str = "? の無い行にも、別の定義の呼び出し元が混ざります";

/// 呼び出しを囲む定義。`via` は2段目以降で、呼び先の名前。
struct Row {
    path: Vec<u8>,
    name: Option<Vec<u8>>,
    line: u32,
    via: Option<Vec<u8>>,
    unsure: bool,
}

struct Callee {
    ambiguous: bool,
    /// ほかのディレクトリの呼び出しを落としたことを `dropped` に入れたか。
    dropped: bool,
    calls: Vec<Found>,
}

struct Walk<'a> {
    ctx: &'a Ctx,
    view: &'a View,
    callees: HashMap<Vec<u8>, Callee>,
    /// たどり終えた名前。ディレクトリで絞ったときは、そのディレクトリも添える。
    followed: HashSet<(Vec<u8>, Option<Vec<u8>>)>,
    seen: HashSet<(Vec<u8>, Option<Vec<u8>>)>,
    rows: Vec<Row>,
    dropped: Vec<Vec<u8>>,
}

pub(crate) fn run(
    ctx: &Ctx,
    view: &View,
    (term, depth): (&str, usize),
    limit: usize,
    out: &mut impl Write,
    err: &mut impl Write,
) -> Res {
    let mut walk = Walk {
        ctx,
        view,
        callees: HashMap::new(),
        followed: HashSet::new(),
        seen: HashSet::new(),
        rows: Vec::new(),
        dropped: Vec::new(),
    };
    let name = last_segment(term);
    walk.start(name.clone().into_bytes())?;
    let mut from = 0;
    for _ in 1..depth {
        let to = walk.rows.len();
        if from == to {
            break;
        }
        for i in from..to {
            walk.follow(i)?;
        }
        from = to;
    }
    if walk.rows.is_empty() {
        refs_hint(ctx, view, &name, err)?;
        return Ok(false);
    }
    ambiguity_note(ctx, view, term, |_, _| AMBIGUOUS_START, err)?;
    dropped_note(&walk.dropped, err)?;
    let shown = walk.rows.len().min(limit);
    for line in by_file(ctx, &walk.rows[..shown]) {
        out.write_all(&line)?;
        out.write_all(b"\n")?;
    }
    more(err, walk.rows.len() - shown)?;
    Ok(true)
}

impl Walk<'_> {
    fn start(&mut self, name: Vec<u8>) -> Res<()> {
        let callee = load(self.ctx, self.view, &name)?;
        for call in &callee.calls {
            push(&mut self.rows, &mut self.seen, call, None, false);
        }
        self.followed.insert((name, None));
        Ok(())
    }

    /// `at` 番目の行の定義を呼ぶ行を足す。
    fn follow(&mut self, at: usize) -> Res<()> {
        let Row {
            path, name, unsure, ..
        } = &self.rows[at];
        let Some(name) = name.clone() else {
            return Ok(());
        };
        let (dir, unsure) = (dir_of(path).to_vec(), *unsure);
        let (ctx, view) = (self.ctx, self.view);
        let callee = cached(&mut self.callees, name.clone(), || load(ctx, view, &name))?;
        let ambiguous = callee.ambiguous;
        let near = |c: &Found| !ambiguous || dir_of(&c.path) == dir;
        // 絞らずにたどった名前（起点を含む）は、ディレクトリで絞っても行が増えない。
        if self.followed.contains(&(name.clone(), None))
            || !self
                .followed
                .insert((name.clone(), ambiguous.then(|| dir.clone())))
        {
            return Ok(());
        }
        for call in callee.calls.iter().filter(|c| near(c)) {
            let unsure = unsure || ambiguous;
            push(&mut self.rows, &mut self.seen, call, Some(&name), unsure);
        }
        if !callee.dropped && !callee.calls.iter().all(near) {
            callee.dropped = true;
            self.dropped.push(name);
        }
        Ok(())
    }
}

fn load(ctx: &Ctx, view: &View, name: &[u8]) -> Res<Callee> {
    let defs = view.lookup(name).map_err(|c| corrupt(c, ctx))?;
    let mut calls = view.lookup_refs(name).map_err(|c| corrupt(c, ctx))?;
    calls.retain(|c| c.kind == REF_CALL);
    Ok(Callee {
        ambiguous: is_ambiguous(&defs),
        dropped: false,
        calls,
    })
}

/// 索引は C と C++ の宣言も定義として持つ。ソースに定義があればヘッダの宣言は数えず、
/// C の1ファイルの中の前方宣言と定義は1つに数える。
fn is_ambiguous(defs: &[Found]) -> bool {
    let section = kind_id("section");
    let file = |d: &Found| lang_of(Path::new(OsStr::from_bytes(&d.path)));
    let header = |d: &Found| HEADERS.iter().any(|h| d.path.ends_with(h));
    let in_source = |d: &Found| matches!(file(d), Some(Lang::C | Lang::Cpp)) && !header(d);
    let has_source = defs.iter().any(in_source);
    let distinct: HashSet<(&[u8], u32, u32)> = defs
        .iter()
        .filter(|d| d.kind != section && !(has_source && header(d)))
        .map(|d| match file(d) {
            Some(Lang::C) => (&d.path[..], 0, 0),
            _ => (&d.path[..], d.line, d.col),
        })
        .collect();
    distinct.len() > 1
}

fn push(
    rows: &mut Vec<Row>,
    seen: &mut HashSet<(Vec<u8>, Option<Vec<u8>>)>,
    call: &Found,
    via: Option<&[u8]>,
    unsure: bool,
) {
    if seen.insert((call.path.clone(), call.container.clone())) {
        rows.push(Row {
            path: call.path.clone(),
            name: call.container.clone(),
            line: call.line,
            via: via.map(<[u8]>::to_vec),
            unsure,
        });
    }
}

fn dir_of(path: &[u8]) -> &[u8] {
    let end = path.iter().rposition(|&b| b == b'/').unwrap_or(0);
    &path[..end]
}

/// `path: 名前:行, 名前:行>呼び先`。ファイルは最初に現れた順。Ruby の名前は `?` で終わりうるので、
/// 不確かの印は呼び先の前に置く。
fn by_file(ctx: &Ctx, rows: &[Row]) -> Vec<Vec<u8>> {
    let mut slot: HashMap<&[u8], usize> = HashMap::new();
    let mut lines: Vec<Vec<u8>> = Vec::new();
    for r in rows {
        let i = *slot.entry(&r.path).or_insert(lines.len());
        if i == lines.len() {
            let mut head = ctx.display(&r.path);
            head.push(b':');
            lines.push(head);
        } else {
            lines[i].push(b',');
        }
        let line = &mut lines[i];
        line.push(b' ');
        line.extend(escape_control(r.name.as_deref().unwrap_or(b"-")));
        line.extend(format!(":{}", r.line).bytes());
        if let Some(via) = &r.via {
            line.extend_from_slice(if r.unsure { b">?" } else { b">" });
            line.extend(escape_control(via));
        }
    }
    lines
}

fn dropped_note(dropped: &[Vec<u8>], err: &mut impl Write) -> Res<()> {
    if dropped.is_empty() {
        return Ok(());
    }
    let names: Vec<Vec<u8>> = dropped
        .iter()
        .take(DROPPED_SHOWN)
        .map(|n| escape_control(n))
        .collect();
    write!(
        err,
        "ferrindex: 定義が複数ある名前は、同じディレクトリの呼び出しだけを追いました（その先は ? の行）。ほかの呼び出しは callers で引けます: "
    )?;
    err.write_all(&names.join(&b", "[..]))?;
    if dropped.len() > names.len() {
        write!(err, " ほか{}個", dropped.len() - names.len())?;
    }
    writeln!(err)?;
    Ok(())
}
