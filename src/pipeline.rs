//! Orquestación: qué se ejecuta, en qué orden y qué bloquea.

use crate::config::Config;
use crate::plugins::{self, Ctx, LanguagePlugin, Outcome, Stage};
use crate::report::Reporter;
use crate::{ai, conventional, coverage, git, security};
use anyhow::Result;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Pasos que se pueden saltar con `--skip`.
pub const STEPS: [&str; 7] = [
    "commit-msg",
    "format",
    "lint",
    "build",
    "test",
    "security",
    "ai",
];

pub struct Opts {
    /// Mensaje del commit a validar. `None` = no hay mensaje todavía (lo
    pub message: Option<String>,
    pub skip: HashSet<String>,
    pub stage: Stage,
}

pub struct Summary {
    pub ok: bool,
}

impl Opts {
    fn runs(&self, step: &str) -> bool {
        !self.skip.contains(step)
    }
}

/// Vuelca un `Outcome` al informe. Devuelve `true` si fue un fallo.
fn show(rep: &Reporter, label: &str, o: Outcome) -> bool {
    match o {
        Outcome::Ok(note) => {
            rep.ok(label, note.as_deref());
            false
        }
        Outcome::Skip(why) => {
            rep.skip(label, &why);
            false
        }
        Outcome::Warn(issues) => {
            rep.warn(&format!("{label} — {} aviso(s)", issues.len()));
            for i in issues.iter().take(10) {
                rep.detail(i.loc().as_deref(), i.rule.as_deref(), &i.msg);
            }
            false
        }
        Outcome::Fail { note, issues, raw } => {
            rep.fail(label, Some(&note));
            for i in issues.iter().take(15) {
                rep.detail(i.loc().as_deref(), i.rule.as_deref(), &i.msg);
            }
            if issues.len() > 15 {
                rep.info(&format!("… y {} más", issues.len() - 15));
            }
            if issues.is_empty() {
                rep.raw(&raw);
            }
            true
        }
    }
}

/// Ejecuta el ciclo completo. `Ok(Summary)` incluso cuando algo falla: el
pub fn run(root: &Path, cfg: &Config, rep: &Reporter, opts: &Opts) -> Result<Summary> {
    let t0 = Instant::now();
    let mut blocking = 0usize;

    rep.header(match opts.stage {
        Stage::Commit => "commit",
        Stage::Push => "push",
    });

    if let Some(msg) = &opts.message
        && opts.runs("commit-msg")
        && cfg.commit.conventional
    {
        rep.group("Mensaje");
        if conventional::is_exempt(&conventional::clean(msg)) {
            rep.skip("Conventional Commit", "mensaje generado por git");
        } else {
            match conventional::validate(msg, &cfg.commit) {
                Ok(c) => {
                    rep.ok(
                        "Conventional Commit",
                        Some(&format!(
                            "{}{} · «{}»{}",
                            c.kind,
                            c.scope
                                .as_ref()
                                .map(|s| format!("({s})"))
                                .unwrap_or_default(),
                            c.subject,
                            if c.breaking {
                                " · BREAKING CHANGE"
                            } else {
                                ""
                            }
                        )),
                    );
                    let limite = cfg.commit.body_required_over;
                    if limite > 0 && c.body.is_empty() {
                        let n = git::staged_diff(root)
                            .map(|d| d.lines().filter(|l| l.starts_with('+')).count())
                            .unwrap_or(0);
                        if n > limite {
                            blocking += 1;
                            rep.fail(
                                "Cuerpo del mensaje",
                                Some(&format!("{n} líneas añadidas, más de {limite}")),
                            );
                            rep.info("explica el porqué tras una línea en blanco");
                        }
                    }
                }
                Err(problems) => {
                    blocking += 1;
                    rep.fail("Conventional Commit", None);
                    for p in &problems {
                        rep.detail(None, None, &p.msg);
                        if let Some(h) = &p.hint {
                            for l in h.lines() {
                                rep.info(&format!("  {l}"));
                            }
                        }
                    }
                }
            }
        }
    }

    let candidatos = match opts.stage {
        Stage::Commit => git::staged_files(root)?,
        Stage::Push => git::push_files(root).unwrap_or_default(),
    };
    let files: Vec<PathBuf> = candidatos
        .into_iter()
        .filter(|f| !excluded(f, &cfg.exclude))
        .filter(|f| root.join(f).exists())
        .collect();
    let dirty = git::dirty_files(root).unwrap_or_default();
    let registry = plugins::registry();
    let assigned = plugins::assign(&registry, &files);

    if assigned.is_empty() && !files.is_empty() {
        rep.group("Lenguajes");
        rep.skip(
            "detección",
            "ningún fichero del índice pertenece a un lenguaje conocido",
        );
    }

    let mut active: Vec<&'static dyn LanguagePlugin> = Vec::new();

    for (plugin, mine) in assigned {
        let ctx = Ctx {
            root,
            cfg,
            files: mine,
            dirty: dirty.clone(),
            rep,
            stage: opts.stage,
        };
        if !plugin.detect(&ctx) {
            continue;
        }
        active.push(plugin);
        rep.group(&format!(
            "{} ({} fichero(s))",
            plugin.title(),
            ctx.files.len()
        ));

        if opts.runs("format") && show(rep, "Formato", plugin.format(&ctx)) {
            blocking += 1;
        }
        if opts.runs("lint") && show(rep, "Lint", plugin.lint(&ctx)) {
            blocking += 1;
        }
        if opts.runs("build") && show(rep, "Compilación", plugin.build(&ctx)) {
            blocking += 1;
        }
        let test_wanted = match opts.stage {
            Stage::Commit => cfg.tests,
            Stage::Push => cfg.push.tests,
        };
        if opts.runs("test") && test_wanted && show(rep, "Tests", plugin.test(&ctx)) {
            blocking += 1;
        }
    }

    let sec_wanted = match opts.stage {
        Stage::Commit => cfg.security,
        Stage::Push => cfg.security && cfg.push.security,
    };
    if opts.runs("security") && sec_wanted {
        rep.group("Seguridad");
        let diff = match opts.stage {
            Stage::Commit => git::staged_diff(root)?,
            Stage::Push => git::push_diff(root).unwrap_or_default(),
        };
        let deep = opts.stage == Stage::Push;
        let report = security::scan(root, cfg, &files, &diff, rep, deep);

        for plugin in &active {
            let ctx = Ctx {
                root,
                cfg,
                files: files.clone(),
                dirty: dirty.clone(),
                rep,
                stage: opts.stage,
            };
            if show(
                rep,
                &format!("Dependencias · {}", plugin.title()),
                plugin.security(&ctx),
            ) {
                blocking += 1;
            }
        }

        let bad = report.blocking(cfg);
        if !bad.is_empty() {
            blocking += 1;
            rep.fail(
                "Resumen de seguridad",
                Some(&format!(
                    "{} hallazgo(s) de nivel {} o superior",
                    bad.len(),
                    cfg.sec.fail_on
                )),
            );
            for f in bad.iter().take(15) {
                rep.detail(
                    f.loc().as_deref(),
                    Some(&format!("{}:{}", f.tool, f.rule)),
                    &format!("[{}] {}", f.sev, f.msg),
                );
            }
        }
        let ignored = report.findings.len() - report.blocking(cfg).len();
        if ignored > 0 {
            rep.info(&format!(
                "{ignored} hallazgo(s) por debajo de fail_on = {}",
                cfg.sec.fail_on
            ));
        }
    }

    if opts.runs("ai") && cfg.ai {
        rep.group("Análisis IA");
        let diff = match opts.stage {
            Stage::Commit => git::staged_diff(root)?,
            Stage::Push => git::push_diff(root).unwrap_or_default(),
        };
        match ai::review(&cfg.ai_cfg, &diff) {
            Err(why) => {
                rep.skip(
                    &format!("{} · {}", cfg.ai_cfg.provider, cfg.ai_cfg.model),
                    &why,
                );
            }
            Ok(r) => {
                let findings = r.findings;
                if r.truncated {
                    rep.info("el diff se analizó parcialmente (max_diff_bytes)");
                }
                if r.unreadable > 0 {
                    rep.info(&format!(
                        "{} fichero(s) sin respuesta legible del modelo",
                        r.unreadable
                    ));
                }
                let bad = ai::blocking(&findings, &cfg.ai_cfg);
                if findings.is_empty() {
                    rep.ok("Sin code smells", None);
                } else if bad.is_empty() {
                    rep.warn(&format!(
                        "{} observación(es), ninguna bloqueante",
                        findings.len()
                    ));
                    for f in findings.iter().take(10) {
                        rep.detail(f.loc().as_deref(), Some(&f.kind), &f.msg);
                    }
                } else {
                    blocking += 1;
                    rep.fail("Revisión IA", Some(&format!("{} problema(s)", bad.len())));
                    for f in bad.iter().take(10) {
                        rep.detail(
                            f.loc().as_deref(),
                            Some(&format!("{} · {}", f.kind, f.sev)),
                            &f.msg,
                        );
                        if let Some(s) = &f.fix {
                            rep.info(&format!("  → {s}"));
                        }
                    }
                }
            }
        }
    }

    if opts.stage == Stage::Push {
        if !cfg.push.protected.is_empty() {
            let b = git::branch(root);
            if cfg.push.protected.contains(&b) {
                blocking += 1;
                rep.group("Rama");
                rep.fail(
                    &format!("«{b}» está protegida"),
                    Some("abre una pull request"),
                );
            }
        }
        if cfg.push.coverage && cfg.minimum_coverage > 0 {
            rep.group("Cobertura");
            let names: Vec<&str> = active.iter().map(|p| p.name()).collect();
            match coverage::measure(root, &names) {
                Ok(m) => {
                    let min = cfg.minimum_coverage as f64;
                    if m.pct + 0.05 < min {
                        blocking += 1;
                        rep.fail(
                            &format!("{:.1} % en {}", m.pct, m.lang),
                            Some(&format!("mínimo {min:.0} %")),
                        );
                    } else {
                        rep.ok(
                            &format!("{:.1} % en {}", m.pct, m.lang),
                            Some(&format!("mínimo {min:.0} %")),
                        );
                    }
                }
                Err(why) => rep.skip("Cobertura", &why),
            }
        }
        if cfg.push.benchmarks {
            rep.group("Benchmarks");
            run_benchmarks(root, rep, &active);
        }
    }

    let elapsed = t0.elapsed();
    let blocks = match opts.stage {
        Stage::Commit => cfg.block_commit,
        Stage::Push => cfg.block_push,
    };
    let ok = blocking == 0;
    rep.summary(ok, elapsed, !ok && blocks);

    if !ok && !blocks {
        rep.info("block_commit/block_push están desactivados: se deja pasar");
    }

    Ok(Summary { ok: ok || !blocks })
}

fn run_benchmarks(root: &Path, rep: &Reporter, active: &[&'static dyn LanguagePlugin]) {
    use crate::tool::{self, Via};
    for p in active {
        let argv = match p.name() {
            "rust" => vec!["cargo".to_string(), "bench".into(), "--quiet".into()],
            "go" => vec![
                "go".to_string(),
                "test".into(),
                "-run=^$".into(),
                "-bench=.".into(),
                "./...".into(),
            ],
            _ => continue,
        };
        let Some(mut resolved) = tool::resolve(root, Via::Bin, &argv[0]) else {
            rep.skip(p.title(), "herramienta no disponible");
            continue;
        };
        resolved.extend(argv[1..].iter().cloned());
        match tool::run(root, &resolved) {
            Ok(o) if o.ok() => rep.ok(p.title(), None),
            Ok(o) => {
                rep.fail(p.title(), Some(&format!("código {}", o.code)));
                rep.raw(&o.all());
            }
            Err(e) => rep.skip(p.title(), &e.to_string()),
        }
    }
}

fn excluded(f: &Path, patterns: &[String]) -> bool {
    let s = f.to_string_lossy();
    patterns.iter().any(|p| glob_match(p, &s))
}

/// Coincidencia de globs suficiente para `exclude`: `*` no cruza `/`, `**` sí.
pub fn glob_match(pat: &str, s: &str) -> bool {
    fn inner(p: &[u8], s: &[u8]) -> bool {
        if p.is_empty() {
            return s.is_empty();
        }
        if p[0] == b'*' {
            if p.len() > 1 && p[1] == b'*' {
                let rest = if p.len() > 2 && p[2] == b'/' {
                    &p[3..]
                } else {
                    &p[2..]
                };
                if inner(rest, s) {
                    return true;
                }
                for i in 0..s.len() {
                    if inner(rest, &s[i + 1..]) {
                        return true;
                    }
                }
                return false;
            }
            if inner(&p[1..], s) {
                return true;
            }
            for i in 0..s.len() {
                if s[i] == b'/' {
                    break;
                }
                if inner(&p[1..], &s[i + 1..]) {
                    return true;
                }
            }
            return false;
        }
        if s.is_empty() {
            return false;
        }
        if p[0] == b'?' || p[0] == s[0] {
            return inner(&p[1..], &s[1..]);
        }
        false
    }
    inner(pat.as_bytes(), s.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::glob_match;

    #[test]
    fn los_globs_distinguen_una_estrella_de_dos() {
        assert!(glob_match("src/*.ts", "src/a.ts"));
        assert!(!glob_match("src/*.ts", "src/sub/a.ts"));
        assert!(glob_match("**/node_modules/**", "web/node_modules/x/y.js"));
        assert!(glob_match("vendor/**", "vendor/a/b.php"));
        assert!(!glob_match("vendor/**", "src/a.php"));
    }
}
