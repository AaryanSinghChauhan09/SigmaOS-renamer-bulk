#![forbid(unsafe_code)]
//! SigmaOS-renamer-bulk CLI — batch file renaming with dry-run planning.
//!
//! Usage: sigmaos-renamer-bulk <dir> [--apply] <op> [args]
//!
//! Ops (applied to each filename's stem-preserving full name):
//!   replace <pattern> <replacement>   substring replace
//!   prefix <text>                     prepend to filename
//!   suffix <text>                     append before extension
//!   number [start] [pad]              insert _NNN before extension
//!   lower | upper | title             case transforms
//!
//! Without --apply, prints the plan only (dry run). With --apply, performs
//! real renames after collision-checked planning.

use sigmaos_renamer_bulk::{plan, RenameOp};
use std::path::PathBuf;
use std::process::exit;

fn usage() -> ! {
    eprintln!("Usage: sigmaos-renamer-bulk <dir> [--apply] <op> [args]");
    eprintln!("Ops: replace <pat> <repl> | prefix <t> | suffix <t> | number [start] [pad] | lower | upper | title");
    exit(2);
}

fn transform_for(args: &[String]) -> Box<dyn Fn(&str) -> String> {
    match args[0].as_str() {
        "replace" => {
            let pat = args.get(1).cloned().unwrap_or_else(|| usage());
            let rep = args.get(2).cloned().unwrap_or_else(|| usage());
            Box::new(move |n| n.replace(&pat, &rep))
        }
        "prefix" => {
            let p = args.get(1).cloned().unwrap_or_else(|| usage());
            Box::new(move |n| format!("{p}{n}"))
        }
        "suffix" => {
            let s = args.get(1).cloned().unwrap_or_else(|| usage());
            Box::new(move |n| match n.rfind('.') {
                Some(i) if i > 0 => format!("{}{}{}", &n[..i], s, &n[i..]),
                _ => format!("{n}{s}"),
            })
        }
        "lower" => Box::new(|n| n.to_lowercase()),
        "upper" => Box::new(|n| n.to_uppercase()),
        "title" => Box::new(sigmaos_renamer_bulk::to_title),
        other => {
            eprintln!("sigmaos-renamer-bulk: unknown op {other:?}");
            usage();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        usage();
    }
    let dir = PathBuf::from(&args[0]);
    let mut rest = &args[1..];
    let apply = if rest.first().map(String::as_str) == Some("--apply") {
        rest = &rest[1..];
        true
    } else {
        false
    };
    if rest.is_empty() || !dir.is_dir() {
        usage();
    }

    // collect regular files (skip hidden + dirs)
    let mut files: Vec<String> = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap_or_else(|e| {
        eprintln!("sigmaos-renamer-bulk: cannot read {}: {e}", dir.display());
        exit(1);
    }) {
        let e = e.unwrap();
        let p = e.path();
        if p.is_file() {
            if let Some(name) = e.file_name().to_str() {
                if !name.starts_with('.') {
                    files.push(name.to_string());
                }
            }
        }
    }
    files.sort();
    if files.is_empty() {
        println!("(no files in {})", dir.display());
        return;
    }

    // number op needs enumerate — handle separately
    let ops: Vec<RenameOp> = if rest[0] == "number" {
        let start: usize = rest.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
        let pad: usize = rest.get(2).and_then(|s| s.parse().ok()).unwrap_or(3);
        // build manually with index
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for (i, f) in files.iter().enumerate() {
            let to = sigmaos_renamer_bulk::numbered(f, i, start, pad);
            if !seen.insert(to.clone()) {
                eprintln!("sigmaos-renamer-bulk: collision on {to:?}");
                exit(1);
            }
            out.push(RenameOp {
                from: f.clone(),
                to,
            });
        }
        out
    } else {
        let t = transform_for(rest);
        match plan(&files, |f| t(f)) {
            Ok(ops) => ops,
            Err(e) => {
                eprintln!("sigmaos-renamer-bulk: {e:?}");
                exit(1);
            }
        }
    };

    for op in &ops {
        println!("{} -> {}", op.from, op.to);
    }
    if !apply {
        println!("(dry run — {} file(s); pass --apply to rename)", ops.len());
        return;
    }
    for op in &ops {
        if op.from == op.to {
            continue;
        }
        let from: PathBuf = dir.join(&op.from);
        let to: PathBuf = dir.join(&op.to);
        if to.exists() {
            eprintln!("sigmaos-renamer-bulk: target exists: {}", to.display());
            exit(1);
        }
        std::fs::rename(&from, &to).unwrap_or_else(|e| {
            eprintln!(
                "sigmaos-renamer-bulk: rename {} -> {}: {e}",
                from.display(),
                to.display()
            );
            exit(1);
        });
    }
    println!(
        "renamed {} file(s)",
        ops.iter().filter(|o| o.from != o.to).count()
    );
}
