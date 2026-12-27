use std::{
    io::Read,
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
};

use crate::fresh::MAIN_FILE;
use crate::store::{cache_dir, find_root};

/// SessionStart の入力は小さい JSON。壊れた巨大入力でメモリを使わないための上限。
const MAX_INPUT_BYTES: u64 = 1 << 20;

fn read_input(stdin: impl Read) -> Option<String> {
    let mut input = String::new();
    stdin
        .take(MAX_INPUT_BYTES)
        .read_to_string(&mut input)
        .ok()?;
    Some(input)
}

fn cwd_of(input: &str) -> Option<PathBuf> {
    let v: serde_json::Value = serde_json::from_str(input).ok()?;
    v.get("cwd")?.as_str().map(PathBuf::from)
}

const GUIDANCE: &str = "このリポジトリでは ferrindex の索引を使えます。定義の場所は `ferrindex find <名前>`（`Class.method` も可）で引いてください。各行に定義の行が付くので、確認のための grep や Read は要りません。
本体が要るときは find と Read ではなく `ferrindex show <名前>` を直接使ってください。ファイルの定義一覧は `ferrindex outline <file>`、ファイル名は `ferrindex files <部分文字列>` で引けます。
呼び出し元は `ferrindex callers <名前>`、使用箇所は `ferrindex refs <名前>` で探してください。各行に、その位置を囲む定義が付きます。呼び出し元の呼び出し元まで調べるときは、callers を繰り返さずに `--depth N` を付けてください。callers と refs の出力はそのまま回答に使えるので、rg、Grep、Read で確かめ直さないでください。ただし両者は名前の一致で探すので、`Class.method` と書いても修飾では絞れません。名前一致の注意の行が出たときや、正確な範囲が要るときは `--precise` を付けてください（`--depth` とは併用できないので外します）。終了コード 3 のときは `rg -n` を使ってください。
";

const BUILDING: &str = "索引を背景で作成中です。最初の検索は待つことがあります。\n";

/// git ルートの中なら標準出力に出す案内を返す。それ以外と失敗では空文字列を返す。
/// SessionStart の標準出力は Claude の文脈に入る。
/// 索引が無いときは `update` を切り離して起動する。hook は止めない。
pub fn session_start(stdin: impl Read) -> String {
    let Some(input) = read_input(stdin) else {
        return String::new();
    };
    let Some(root) = cwd_of(&input).and_then(|c| find_root(&c)) else {
        return String::new();
    };
    if cache_dir(&root).join(MAIN_FILE).exists() {
        return GUIDANCE.to_string();
    }
    let Ok(exe) = std::env::current_exe() else {
        return String::new();
    };
    // 子は待たない。親が先に終わっても子は process_group(0) で端末のシグナルから離れて続く。
    let spawned = Command::new(exe)
        .arg("update")
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
    match spawned {
        Ok(_) => format!("{GUIDANCE}{BUILDING}"),
        Err(_) => GUIDANCE.to_string(),
    }
}

/// SubagentStart の hook。素の標準出力は文脈に入らないので、session-start と同じ案内を JSON で返す。
pub fn subagent_start(stdin: impl Read) -> String {
    let guidance = session_start(stdin);
    if guidance.is_empty() {
        return guidance;
    }
    context_json("SubagentStart", &guidance)
}

fn context_json(event: &str, context: &str) -> String {
    serde_json::json!({
        "hookSpecificOutput": {
            "hookEventName": event,
            "additionalContext": context,
        }
    })
    .to_string()
}

const ANSWER_NOW: &str = "上の ferrindex の出力は、いまの作業ツリーから引いた位置と定義の行（show は本体）です。問いがこの位置と定義行で答えられるなら、Read、rg、grep、sed で確かめ直さずに、そのまま回答してください。足りない情報があるときだけ、その部分に絞って追加で調べてください。";

/// コマンドのどこかで `ferrindex` の find、show、callers、refs を実行しているか。
fn runs_lookup(command: &str) -> bool {
    command.split(['&', '|', ';', '\n']).any(|seg| {
        let mut w = seg.split_whitespace();
        w.next() == Some("ferrindex")
            && matches!(w.next(), Some("find" | "show" | "callers" | "refs"))
    })
}

/// PostToolUse の hook。`ferrindex` の find、show、callers、refs の直後にだけ、確かめ直さずに答えるよう添える。
/// 確認の Read や rg で 1 ターン増え、そのたびに固定の文脈を読み直すのを防ぐ。
/// 当たらない入力と失敗では空文字列を返す。
pub fn post_tool_use(stdin: impl Read) -> String {
    let Some(input) = read_input(stdin) else {
        return String::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&input) else {
        return String::new();
    };
    match v["tool_input"]["command"].as_str() {
        Some(c) if runs_lookup(c) => context_json("PostToolUse", ANSWER_NOW),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guidance_fits_four_lines_with_building_note() {
        assert_eq!(GUIDANCE.lines().count(), 3);
        assert_eq!(format!("{GUIDANCE}{BUILDING}").lines().count(), 4);
    }

    #[test]
    fn reads_cwd_string() {
        assert_eq!(
            cwd_of(r#"{"cwd":"/a/b","x":1}"#),
            Some(PathBuf::from("/a/b"))
        );
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(cwd_of(""), None);
        assert_eq!(cwd_of("{"), None);
        assert_eq!(cwd_of("{}"), None);
        assert_eq!(cwd_of(r#"{"cwd":1}"#), None);
        assert_eq!(cwd_of(r#"["cwd"]"#), None);
    }
}
