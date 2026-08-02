//! Implementación de los subcomandos.

pub mod doctor;
pub mod run;

use crate::cli::*;
use crate::config::{self, Config};
use crate::hooks;
use crate::plugins;
use crate::report::Reporter;
use crate::tool;
use anyhow::{Context, Result, bail};
use std::path::Path;

/// Código de salida de un subcomando. 0 = bien, 1 = bloqueado.
pub type Code = i32;

pub fn init(root: &Path, rep: &Reporter, args: &InitArgs) -> Result<Code> {
    let dir = crate::git::hooks_dir(root)?;

    if args.uninstall {
        rep.header("init --uninstall");
        rep.group("Hooks");
        for name in hooks::NAMES {
            if hooks::uninstall(&dir, name)? {
                rep.ok(name, Some("desinstalado"));
            } else {
                rep.skip(name, "no lo había puesto stopbro");
            }
        }
        rep.blank();
        rep.info(".stopbro.toml se conserva; bórralo a mano si ya no lo quieres");
        return Ok(0);
    }

    rep.header("init");

    rep.group("Configuración");
    let cfg_path = root.join(config::FILE);
    if cfg_path.exists() && !args.force {
        rep.skip(config::FILE, "ya existe (usa --force para regenerarlo)");
    } else {
        std::fs::write(&cfg_path, config::TEMPLATE)
            .with_context(|| format!("escribiendo {}", cfg_path.display()))?;
        rep.ok(config::FILE, Some("creado"));
    }

    let (cfg, _) = Config::load(root, None)?;

    if !args.no_hooks {
        rep.group("Hooks");
        let bin = hooks::self_path();
        let wanted = [
            ("pre-commit", cfg.hooks.pre_commit),
            ("commit-msg", cfg.hooks.commit_msg),
            ("pre-push", cfg.hooks.pre_push),
        ];
        for (name, on) in wanted {
            if !on {
                rep.skip(name, "desactivado en .stopbro.toml");
                continue;
            }
            let preserved = hooks::install(&dir, name, &bin)?;
            rep.ok(
                name,
                Some(if preserved {
                    "instalado · el hook anterior se conservó como .local"
                } else {
                    "instalado"
                }),
            );
        }
    }

    rep.group("Detectado");
    let mut any = false;
    for p in plugins::registry() {
        let markers = plugins::langs::markers_of(p.name());
        if markers.iter().any(|m| marker_present(root, m)) {
            any = true;
            let faltan: Vec<&str> = p
                .tools()
                .iter()
                .filter(|t| t.relevant(root) && tool::resolve(root, t.via, t.bin).is_none())
                .map(|t| t.bin)
                .collect();
            if faltan.is_empty() {
                rep.ok(p.title(), None);
            } else {
                rep.warn(&format!("{} · faltan: {}", p.title(), faltan.join(", ")));
            }
        }
    }
    if !any {
        rep.info("ningún lenguaje reconocido todavía");
    }

    rep.blank();
    rep.info("Listo. `git commit` ya pasa por stopbro.");
    rep.info("`stopbro doctor` te dice qué herramientas faltan.");
    rep.blank();
    Ok(0)
}

fn marker_present(root: &Path, marker: &str) -> bool {
    if let Some(ext) = marker.strip_prefix("*.") {
        return std::fs::read_dir(root)
            .map(|d| {
                d.flatten()
                    .any(|e| e.path().extension().and_then(|x| x.to_str()) == Some(ext))
            })
            .unwrap_or(false);
    }
    root.join(marker).exists()
}

pub fn config_cmd(root: &Path, rep: &Reporter, cfg: &Config, args: &ConfigArgs) -> Result<Code> {
    match &args.what {
        ConfigCmd::Show => {
            print!("{}", cfg.to_toml());
            Ok(0)
        }
        ConfigCmd::Path => {
            let p = root.join(config::FILE);
            if p.exists() {
                println!("{}", p.display());
                Ok(0)
            } else {
                println!(
                    "{} (no existe: se usan los valores por defecto)",
                    p.display()
                );
                Ok(0)
            }
        }
        ConfigCmd::Check => {
            rep.header("config check");
            match Config::load(root, None) {
                Ok((_, Some(p))) => {
                    rep.ok(&p.display().to_string(), Some("válido"));
                    Ok(0)
                }
                Ok((_, None)) => {
                    rep.skip(config::FILE, "no existe; todo por defecto");
                    Ok(0)
                }
                Err(e) => {
                    rep.fail(config::FILE, None);
                    rep.detail(None, None, &e.to_string());
                    Ok(1)
                }
            }
        }
        ConfigCmd::Set { clave, valor } => {
            let path = root.join(config::FILE);
            let text = std::fs::read_to_string(&path).unwrap_or_else(|_| String::new());
            let mut doc: toml::Value = if text.trim().is_empty() {
                toml::Value::Table(toml::map::Map::new())
            } else {
                toml::from_str(&text).context("el .stopbro.toml actual no es válido")?
            };
            set_path(&mut doc, clave, parse_value(valor))?;
            let out = toml::to_string_pretty(&doc)?;
            toml::from_str::<Config>(&out)
                .with_context(|| format!("«{clave} = {valor}» no es una opción válida"))?;
            std::fs::write(&path, out)?;
            rep.header("config set");
            rep.ok(&format!("{clave} = {valor}"), None);
            Ok(0)
        }
    }
}

fn parse_value(v: &str) -> toml::Value {
    if let Ok(b) = v.parse::<bool>() {
        return toml::Value::Boolean(b);
    }
    if let Ok(i) = v.parse::<i64>() {
        return toml::Value::Integer(i);
    }
    if v.starts_with('[') && v.ends_with(']') {
        let items: Vec<toml::Value> = v[1..v.len() - 1]
            .split(',')
            .map(|s| s.trim().trim_matches(['"', '\'']))
            .filter(|s| !s.is_empty())
            .map(|s| toml::Value::String(s.to_string()))
            .collect();
        return toml::Value::Array(items);
    }
    toml::Value::String(v.to_string())
}

fn set_path(doc: &mut toml::Value, key: &str, val: toml::Value) -> Result<()> {
    let parts: Vec<&str> = key.split('.').collect();
    let mut cur = doc;
    for p in &parts[..parts.len() - 1] {
        let table = cur
            .as_table_mut()
            .ok_or_else(|| anyhow::anyhow!("«{key}» no apunta a una sección"))?;
        cur = table
            .entry(p.to_string())
            .or_insert_with(|| toml::Value::Table(toml::map::Map::new()));
    }
    cur.as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("«{key}» no apunta a una sección"))?
        .insert(parts[parts.len() - 1].to_string(), val);
    Ok(())
}

pub fn plugins_cmd(root: &Path, rep: &Reporter, cfg: &Config, args: &PluginsArgs) -> Result<Code> {
    rep.header("plugins");
    let mut mostrados = 0;
    for p in plugins::registry() {
        let markers = plugins::langs::markers_of(p.name());
        let present = markers.iter().any(|m| marker_present(root, m));
        if !present && !args.all {
            continue;
        }
        let estado = if !cfg.lang_enabled(p.name()) {
            "desactivado en .stopbro.toml"
        } else if present {
            "en este proyecto"
        } else {
            "no detectado"
        };
        rep.group(&format!("{} — {estado}", p.title()));
        rep.info(&format!("extensiones: {}", p.exts().join(", ")));
        for t in p.tools() {
            if present && !t.relevant(root) {
                continue;
            }
            match tool::resolve(root, t.via, t.bin) {
                Some(argv) => {
                    let v = tool::version(&argv[0], t.version_arg).unwrap_or_default();
                    rep.ok(t.bin, Some(&v));
                }
                None => rep.skip(
                    t.bin,
                    &format!("falta · {}", crate::pkgm::render(root, t.install)),
                ),
            }
        }
        mostrados += 1;
    }
    if mostrados == 0 {
        rep.group("Nada que mostrar");
        rep.info("ningún lenguaje conocido tiene marcadores en este proyecto");
    }
    if !args.all {
        rep.blank();
        rep.info("`stopbro plugins --all` muestra también los lenguajes ausentes");
    }
    Ok(0)
}

/// Repositorio del que se actualiza, tomado de `Cargo.toml`.
const REPO: &str = env!("CARGO_PKG_REPOSITORY");

pub fn update(rep: &Reporter, args: &UpdateArgs) -> Result<Code> {
    rep.header("update");
    let actual = env!("CARGO_PKG_VERSION");
    rep.info(&format!("versión instalada: {actual}"));
    if REPO.is_empty() {
        bail!("esta compilación no sabe de dónde actualizarse (falta `repository` en Cargo.toml)");
    }

    match &latest_release() {
        Ok(v) if v.trim_start_matches('v') == actual => {
            rep.ok("ya está al día", None);
            return Ok(0);
        }
        Ok(v) => rep.warn(&format!("hay una versión nueva: {v}")),
        Err(e) => rep.skip("comprobación de versión", e),
    }

    if args.check {
        return Ok(0);
    }
    if !tool::have("cargo") {
        bail!("hace falta cargo para actualizar: https://rustup.rs");
    }
    let cmd = format!("cargo install --git {REPO} --force --locked");
    rep.info(&format!("ejecutando: {cmd}"));
    let argv = tool::split_cmdline(&cmd);
    let code = tool::run_inherit(Path::new("."), &argv, &[])?;
    Ok(code)
}

/// Última release publicada en GitHub. Que no se pueda consultar no impide
fn latest_release() -> Result<String, String> {
    let slug = REPO
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .split("github.com/")
        .nth(1)
        .ok_or("el repositorio no está en GitHub")?;
    let url = format!("https://api.github.com/repos/{slug}/releases/latest");
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(10)))
        .user_agent(concat!("stopbro/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut res = agent.get(&url).call().map_err(|e| e.to_string())?;
    let v: serde_json::Value = res
        .body_mut()
        .read_json()
        .map_err(|e| format!("respuesta ilegible: {e}"))?;
    v.get("tag_name")
        .and_then(|x| x.as_str())
        .map(str::to_string)
        .ok_or_else(|| "el repositorio no tiene releases".into())
}
