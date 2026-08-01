//! Los subcomandos que ejecutan el ciclo: commit, push, hook, security, ai.

use crate::cli::*;
use crate::config::Config;
use crate::pipeline::{self, Opts};
use crate::plugins::Stage;
use crate::report::Reporter;
use crate::{ai, conventional, git, security, tool};
use anyhow::{Context, Result, bail};
use std::collections::HashSet;
use std::path::Path;

/// Mensaje final cuando algo bloquea. Es lo último que se lee, así que dice
fn blocked(rep: &Reporter, que: &str) {
    rep.info(&format!("No puedes hacer {que} hasta corregirlo."));
    rep.info("Para saltártelo de forma excepcional: STOPBRO_SKIP=1");
    rep.blank();
}

pub fn commit(root: &Path, rep: &Reporter, cfg: &Config, args: &CommitArgs) -> Result<i32> {
    let skip = skip_set(&args.skip)?;
    if args.all {
        let argv: Vec<String> = ["git", "add", "-u"].iter().map(|s| s.to_string()).collect();
        tool::run(root, &argv).context("git add -u")?;
    }
    if !git::has_staged(root) && !args.amend {
        rep.header("commit");
        rep.warn("no hay nada en el índice");
        rep.info("añade cambios con `git add` (o usa `stopbro commit -a`)");
        return Ok(1);
    }

    let opts = Opts {
        message: args.message.clone(),
        skip,
        stage: Stage::Commit,
    };
    let sum = pipeline::run(root, cfg, rep, &opts)?;
    if !sum.ok {
        blocked(rep, "commit");
        return Ok(1);
    }
    if args.dry_run {
        rep.info("--dry-run: no se ha hecho el commit");
        return Ok(0);
    }

    let envs: Vec<(&str, &str)> = if args.message.is_some() {
        vec![("STOPBRO_SKIP", "1")]
    } else {
        vec![("STOPBRO_SKIP_PRE_COMMIT", "1")]
    };

    let mut argv = vec!["git".to_string(), "commit".to_string()];
    if args.amend {
        argv.push("--amend".into());
    }
    if let Some(m) = &args.message {
        argv.push("-m".into());
        argv.push(m.clone());
    }
    let code = tool::run_inherit(root, &argv, &envs)?;
    Ok(code)
}

pub fn push(root: &Path, rep: &Reporter, cfg: &Config, args: &PushArgs) -> Result<i32> {
    let opts = Opts {
        message: None,
        skip: skip_set(&args.skip)?,
        stage: Stage::Push,
    };
    let sum = pipeline::run(root, cfg, rep, &opts)?;
    if !sum.ok {
        blocked(rep, "push");
        return Ok(1);
    }
    if args.dry_run {
        rep.info("--dry-run: no se ha empujado nada");
        return Ok(0);
    }
    let mut argv = vec!["git".to_string(), "push".to_string()];
    argv.extend(args.rest.iter().cloned());
    let code = tool::run_inherit(root, &argv, &[("STOPBRO_SKIP", "1")])?;
    Ok(code)
}

pub fn hook(root: &Path, rep: &Reporter, cfg: &Config, args: &HookArgs) -> Result<i32> {
    match args.which.as_str() {
        "pre-commit" => {
            if !git::has_staged(root) {
                return Ok(0);
            }
            if git::is_merge(root) {
                return Ok(0);
            }
            let opts = Opts {
                message: None,
                skip: HashSet::new(),
                stage: Stage::Commit,
            };
            let sum = pipeline::run(root, cfg, rep, &opts)?;
            if sum.ok {
                Ok(0)
            } else {
                blocked(rep, "commit");
                Ok(1)
            }
        }
        "commit-msg" => {
            let path = args
                .rest
                .first()
                .context("git no pasó el fichero del mensaje")?;
            let raw = std::fs::read_to_string(path).with_context(|| format!("leyendo {path}"))?;
            if !cfg.commit.conventional {
                return Ok(0);
            }
            let clean = conventional::clean(&raw);
            if conventional::is_exempt(&clean) {
                return Ok(0);
            }
            match conventional::validate(&raw, &cfg.commit) {
                Ok(_) => Ok(0),
                Err(problems) => {
                    rep.header("commit-msg");
                    rep.group("Mensaje");
                    rep.fail("Conventional Commit inválido", None);
                    for p in &problems {
                        rep.detail(None, None, &p.msg);
                        if let Some(h) = &p.hint {
                            for l in h.lines() {
                                rep.info(&format!("  {l}"));
                            }
                        }
                    }
                    rep.blank();
                    if cfg.block_commit {
                        blocked(rep, "commit");
                        Ok(1)
                    } else {
                        rep.info("block_commit = false: se deja pasar");
                        Ok(0)
                    }
                }
            }
        }
        "pre-push" => {
            let opts = Opts {
                message: None,
                skip: HashSet::new(),
                stage: Stage::Push,
            };
            let sum = pipeline::run(root, cfg, rep, &opts)?;
            if sum.ok {
                Ok(0)
            } else {
                blocked(rep, "push");
                Ok(1)
            }
        }
        other => bail!("hook desconocido: {other}"),
    }
}

pub fn security_cmd(root: &Path, rep: &Reporter, cfg: &Config, args: &SecurityArgs) -> Result<i32> {
    let files = if args.full {
        let out = tool::run(
            root,
            &["git", "ls-files"]
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>(),
        )?;
        out.stdout.lines().map(std::path::PathBuf::from).collect()
    } else {
        git::staged_files(root)?
    };
    let diff = if args.full {
        tool::run(
            root,
            &[
                "git",
                "diff",
                "--no-color",
                "4b825dc642cb6eb9a060e54bf8d69288fbee4904",
                "HEAD",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>(),
        )
        .map(|o| o.stdout)
        .unwrap_or_default()
    } else {
        git::staged_diff(root)?
    };

    if args.json {
        let r = security::scan(
            root,
            cfg,
            &files,
            &diff,
            &Reporter::silent(rep.st),
            args.full,
        );
        let items: Vec<serde_json::Value> = r
            .findings
            .iter()
            .map(|f| {
                serde_json::json!({
                    "tool": f.tool, "severity": f.sev, "file": f.file,
                    "line": f.line, "rule": f.rule, "message": f.msg,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&items)?);
        return Ok(if r.blocking(cfg).is_empty() { 0 } else { 1 });
    }

    rep.header("security");
    rep.group("Análisis");
    let r = security::scan(root, cfg, &files, &diff, rep, args.full);
    let bad = r.blocking(cfg);
    rep.blank();
    if bad.is_empty() {
        rep.ok(
            "sin hallazgos bloqueantes",
            Some(&format!("{} en total", r.findings.len())),
        );
    } else {
        rep.fail(&format!("{} hallazgo(s)", bad.len()), None);
        for f in &bad {
            rep.detail(
                f.loc().as_deref(),
                Some(&format!("{}:{}", f.tool, f.rule)),
                &format!("[{}] {}", f.sev, f.msg),
            );
        }
    }
    for s in &r.skipped {
        rep.info(s);
    }
    rep.blank();
    Ok(if bad.is_empty() { 0 } else { 1 })
}

pub fn ai_cmd(root: &Path, rep: &Reporter, cfg: &Config, args: &AiArgs) -> Result<i32> {
    let diff = match &args.range {
        Some(r) => {
            let argv: Vec<String> = ["git", "diff", "--no-color", r]
                .iter()
                .map(|s| s.to_string())
                .collect();
            tool::run(root, &argv)?.stdout
        }
        None => git::staged_diff(root)?,
    };
    if diff.trim().is_empty() {
        if args.json {
            println!("[]");
        } else {
            rep.header("ai");
            rep.warn("no hay nada que revisar");
        }
        return Ok(0);
    }

    let revision = match ai::review(&cfg.ai_cfg, &diff) {
        Ok(v) => v,
        Err(e) => {
            if args.json {
                println!("{}", serde_json::json!({"error": e}));
            } else {
                rep.header("ai");
                rep.fail(&cfg.ai_cfg.provider, Some(&e));
            }
            return Ok(2);
        }
    };
    let findings = revision.findings;

    if args.json {
        let items: Vec<serde_json::Value> = findings
            .iter()
            .map(|f| {
                serde_json::json!({
                    "severity": f.sev, "category": f.kind, "file": f.file,
                    "line": f.line, "message": f.msg, "suggestion": f.fix,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&items)?);
        return Ok(if ai::blocking(&findings, &cfg.ai_cfg).is_empty() {
            0
        } else {
            1
        });
    }

    rep.header("ai");
    rep.group(&format!("{} · {}", cfg.ai_cfg.provider, cfg.ai_cfg.model));
    if revision.truncated {
        rep.info("el diff se analizó parcialmente (max_diff_bytes)");
    }
    if revision.unreadable > 0 {
        rep.info(&format!(
            "{} fichero(s) sin respuesta legible del modelo",
            revision.unreadable
        ));
    }
    if findings.is_empty() {
        rep.ok("sin code smells", None);
        rep.blank();
        return Ok(0);
    }
    for f in &findings {
        let label = format!("[{}] {}", f.sev, f.kind);
        rep.fail(&label, f.loc().as_deref());
        rep.detail(None, None, &f.msg);
        if let Some(s) = &f.fix {
            rep.info(&format!("  → {s}"));
        }
    }
    rep.blank();
    Ok(if ai::blocking(&findings, &cfg.ai_cfg).is_empty() {
        0
    } else {
        1
    })
}

fn skip_set(list: &[String]) -> Result<HashSet<String>> {
    let mut out = HashSet::new();
    for s in list {
        let s = s.trim().to_lowercase();
        if s.is_empty() {
            continue;
        }
        if !pipeline::STEPS.contains(&s.as_str()) {
            bail!(
                "paso «{s}» desconocido; los válidos son: {}",
                pipeline::STEPS.join(", ")
            );
        }
        out.insert(s);
    }
    Ok(out)
}
