//! `stopbro doctor`.

use crate::cli::DoctorArgs;
use crate::config::Config;
use crate::hooks;
use crate::plugins;
use crate::report::Reporter;
use crate::tool::{self, Via};
use anyhow::Result;
use std::io::Write;
use std::path::Path;

struct Missing {
    bin: &'static str,
    install: String,
}

/// Herramientas transversales, no ligadas a un lenguaje.
static CORE: &[(&str, &str, &str)] = &[
    ("git", "--version", "https://git-scm.com"),
    (
        "gitleaks",
        "version",
        "brew install gitleaks  ·  https://github.com/gitleaks/gitleaks",
    ),
    ("semgrep", "--version", "pip install semgrep"),
    (
        "osv-scanner",
        "--version",
        "https://github.com/google/osv-scanner",
    ),
    ("trivy", "--version", "https://aquasecurity.github.io/trivy"),
    ("ollama", "--version", "https://ollama.com/download"),
];

pub fn run(root: &Path, rep: &Reporter, cfg: &Config, args: &DoctorArgs) -> Result<i32> {
    rep.header("doctor");
    let mut missing: Vec<Missing> = Vec::new();

    rep.group("Base");
    for (bin, varg, install) in CORE {
        match tool::resolve(root, Via::Bin, bin) {
            Some(argv) => {
                let v = tool::version(&argv[0], varg).unwrap_or_default();
                rep.ok(bin, Some(&v));
            }
            None => {
                rep.skip(bin, "no instalada");
                missing.push(Missing {
                    bin,
                    install: crate::pkgm::render(root, install),
                });
            }
        }
    }

    for p in plugins::registry() {
        let markers = plugins::langs::markers_of(p.name());
        let present = markers.iter().any(|m| root.join(m).exists());
        if !present {
            continue;
        }
        rep.group(p.title());
        for t in p.tools() {
            if !t.relevant(root) {
                continue;
            }
            match tool::resolve(root, t.via, t.bin) {
                Some(argv) => {
                    let v = tool::version(&argv[0], t.version_arg).unwrap_or_default();
                    rep.ok(t.bin, Some(&v));
                }
                None => {
                    rep.skip(t.bin, "no instalada");
                    missing.push(Missing {
                        bin: t.bin,
                        install: crate::pkgm::render(root, t.install),
                    });
                }
            }
        }
    }

    rep.group("Repositorio");
    let dir = crate::git::hooks_dir(root)?;
    for name in hooks::NAMES {
        match hooks::state(&dir, name) {
            hooks::State::Ours => rep.ok(name, Some("instalado por stopbro")),
            hooks::State::Foreign => rep.warn(&format!("{name} · lo gestiona otra herramienta")),
            hooks::State::Missing => rep.skip(name, "sin instalar · `stopbro init`"),
        }
    }
    match Config::load(root, None) {
        Ok((_, Some(p))) => rep.ok(&p.display().to_string(), Some("válido")),
        Ok((_, None)) => rep.skip(
            ".stopbro.toml",
            "no existe · se usan los valores por defecto",
        ),
        Err(e) => rep.fail(".stopbro.toml", Some(&e.to_string())),
    }

    if cfg.ai {
        rep.group("IA");
        match cfg.ai_cfg.provider.as_str() {
            "ollama" => {
                if tool::have("ollama") {
                    rep.ok("ollama", Some(&cfg.ai_cfg.model));
                } else {
                    rep.skip("ollama", "no instalado · https://ollama.com/download");
                }
            }
            p => {
                let var = if cfg.ai_cfg.api_key_env.is_empty() {
                    match p {
                        "anthropic" => "ANTHROPIC_API_KEY",
                        "openai" => "OPENAI_API_KEY",
                        "gemini" => "GEMINI_API_KEY",
                        _ => "",
                    }
                } else {
                    &cfg.ai_cfg.api_key_env
                };
                if var.is_empty() {
                    rep.fail(p, Some("proveedor desconocido"));
                } else if std::env::var(var).is_ok() {
                    rep.ok(p, Some(&format!("{var} definida")));
                } else {
                    rep.skip(p, &format!("falta la variable {var}"));
                }
            }
        }
    }

    rep.blank();
    if missing.is_empty() {
        rep.ok("no falta nada", None);
        return Ok(0);
    }
    rep.warn(&format!("faltan {} herramienta(s)", missing.len()));
    if !args.install {
        for m in &missing {
            rep.detail(Some(m.bin), None, &m.install);
        }
        rep.blank();
        rep.info("`stopbro doctor --install` intenta instalarlas");
        return Ok(0);
    }

    for m in &missing {
        let cmd = m.install.split('·').next().unwrap_or("").trim();
        if cmd.starts_with("http") || cmd.is_empty() {
            rep.skip(m.bin, &format!("instalación manual: {}", m.install));
            continue;
        }
        if !args.yes && !confirm(&format!("¿Ejecutar «{cmd}» para instalar {}?", m.bin))? {
            rep.skip(m.bin, "omitido");
            continue;
        }
        let argv = tool::split_cmdline(cmd);
        match tool::run_inherit(root, &argv, &[]) {
            Ok(0) => rep.ok(m.bin, Some("instalado")),
            Ok(c) => rep.fail(m.bin, Some(&format!("el instalador salió con código {c}"))),
            Err(e) => rep.fail(m.bin, Some(&e.to_string())),
        }
    }
    Ok(0)
}

fn confirm(q: &str) -> Result<bool> {
    eprint!("  {q} [s/N] ");
    std::io::stderr().flush()?;
    let mut buf = String::new();
    if std::io::stdin().read_line(&mut buf).is_err() {
        return Ok(false);
    }
    let a = buf.trim().to_lowercase();
    Ok(a == "s" || a == "si" || a == "sí" || a == "y" || a == "yes")
}
