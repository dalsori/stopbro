//! Plugins de lenguaje.

pub mod langs;

use crate::config::Config;
use crate::parse::{Fmt, Issue, parse, split_sev};
use crate::report::Reporter;
use crate::tool::{self, Via};
use std::path::{Path, PathBuf};

/// Fase del ciclo. `Commit` corre lo rápido; `Push` lo caro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Commit,
    Push,
}

pub struct Ctx<'a> {
    pub root: &'a Path,
    pub cfg: &'a Config,
    /// Ficheros del índice que pertenecen a este lenguaje, relativos a la raíz.
    pub files: Vec<PathBuf>,
    /// Ficheros con cambios sin indexar: no se autocorrigen, porque `git add`
    pub dirty: Vec<PathBuf>,
    pub rep: &'a Reporter,
    pub stage: Stage,
}

impl Ctx<'_> {
    /// Ficheros sobre los que es seguro aplicar correcciones automáticas.
    pub fn fixable(&self) -> Vec<PathBuf> {
        self.files
            .iter()
            .filter(|f| !self.dirty.contains(f))
            .cloned()
            .collect()
    }
}

#[derive(Debug)]
pub enum Outcome {
    Ok(Option<String>),
    Skip(String),
    /// Problemas que no bloquean (avisos con `allow_warnings = true`).
    Warn(Vec<Issue>),
    Fail {
        note: String,
        issues: Vec<Issue>,
        raw: String,
    },
}

/// Cómo se construye un comando que depende del proyecto (por ejemplo la
/// auditoría, distinta en npm, pnpm, yarn y bun). El error se muestra tal cual
/// como motivo de omisión.
pub type Argv = fn(&Path) -> Result<Vec<String>, String>;

/// Un comando concreto de una fase.
pub struct Cmd {
    pub bin: &'static str,
    pub args: &'static [&'static str],
    pub via: Via,
    /// Sustituye a `(via, bin)` cuando el ejecutable depende del proyecto.
    pub argv: Option<Argv>,
    /// Al menos uno de estos ficheros debe existir para que el comando tenga
    pub needs: &'static [&'static str],
    /// Añadir al final la lista de ficheros del índice. Cuando es `false` la
    pub per_file: bool,
    pub fmt: Fmt,
    /// Motivo mostrado cuando `needs` no se cumple.
    pub why: &'static str,
    /// Binario adicional que debe existir. Sirve para subcomandos: `cargo
    pub also: &'static str,
}

impl Cmd {
    pub const fn new(bin: &'static str, args: &'static [&'static str], via: Via) -> Self {
        Cmd {
            bin,
            args,
            via,
            argv: None,
            needs: &[],
            per_file: false,
            fmt: Fmt::Exit,
            why: "sin configuración",
            also: "",
        }
    }
    /// Comando que se resuelve en tiempo de ejecución. `name` solo se usa en
    /// los mensajes.
    pub const fn dynamic(name: &'static str, argv: Argv) -> Self {
        let mut c = Cmd::new(name, &[], Via::Bin);
        c.argv = Some(argv);
        c
    }
    pub const fn also(mut self, bin: &'static str) -> Self {
        self.also = bin;
        self
    }
    pub const fn needs(mut self, n: &'static [&'static str], why: &'static str) -> Self {
        self.needs = n;
        self.why = why;
        self
    }
    pub const fn per_file(mut self) -> Self {
        self.per_file = true;
        self
    }
    pub const fn fmt(mut self, f: Fmt) -> Self {
        self.fmt = f;
        self
    }
}

/// Herramienta que `stopbro doctor` sabe comprobar y sugerir.
pub struct ToolInfo {
    pub bin: &'static str,
    pub via: Via,
    pub version_arg: &'static str,
    /// Cómo instalarla. Se muestra, nunca se ejecuta sin permiso. `{add}` y
    /// `{pip}` se sustituyen por las órdenes del gestor que use el proyecto.
    pub install: &'static str,
    /// Ficheros que indican que el proyecto usa esta herramienta. Vacío = se
    /// comprueba siempre.
    pub needs: &'static [&'static str],
}

impl ToolInfo {
    pub const fn new(
        bin: &'static str,
        via: Via,
        version_arg: &'static str,
        install: &'static str,
    ) -> Self {
        ToolInfo {
            bin,
            via,
            version_arg,
            install,
            needs: &[],
        }
    }
    pub const fn needs(mut self, n: &'static [&'static str]) -> Self {
        self.needs = n;
        self
    }
    /// ¿Tiene sentido pedirle esta herramienta a este proyecto?
    pub fn relevant(&self, root: &Path) -> bool {
        needs_ok(root, self.needs)
    }
}

/// Descripción declarativa de un lenguaje.
pub struct Spec {
    pub name: &'static str,
    pub title: &'static str,
    pub exts: &'static [&'static str],
    /// Ficheros en la raíz que delatan el lenguaje aunque el commit no toque
    pub markers: &'static [&'static str],
    /// Dónde se buscan los ejecutables de este lenguaje, incluidos los
    /// comandos que ponga el usuario en `.stopbro.toml`.
    pub via: Via,
    /// Formateadores: se aplican siempre que `auto_fix` esté activo.
    pub format: &'static [Cmd],
    /// Correcciones del linter: solo si el lint ha encontrado algo.
    pub autofix: &'static [Cmd],
    pub lint: &'static [Cmd],
    pub build: &'static [Cmd],
    /// Tests rápidos, para el pre-commit.
    pub test: &'static [Cmd],
    /// Suite completa, para el pre-push.
    pub test_full: &'static [Cmd],
    pub audit: &'static [Cmd],
    pub tools: &'static [ToolInfo],
}

pub trait LanguagePlugin {
    fn name(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn exts(&self) -> &'static [&'static str];
    fn tools(&self) -> &'static [ToolInfo];

    /// ¿Aplica este plugin al commit actual?
    fn detect(&self, ctx: &Ctx) -> bool;
    /// Formatear (destructivo, solo con `auto_fix`).
    fn format(&self, ctx: &Ctx) -> Outcome;
    /// Lintar, corrigiendo antes si se puede.
    fn lint(&self, ctx: &Ctx) -> Outcome;
    fn build(&self, ctx: &Ctx) -> Outcome;
    fn test(&self, ctx: &Ctx) -> Outcome;
    fn security(&self, ctx: &Ctx) -> Outcome;
}

/// ¿Se cumplen los requisitos de configuración de un comando? Además de rutas
/// admite `*.ext` y `fichero#clave.anidada` (JSON y TOML).
pub fn needs_ok(root: &Path, needs: &[&str]) -> bool {
    if needs.is_empty() {
        return true;
    }
    needs.iter().any(|n| {
        if let Some(ext) = n.strip_prefix("*.") {
            return std::fs::read_dir(root)
                .map(|d| {
                    d.flatten()
                        .any(|e| e.path().extension().and_then(|x| x.to_str()) == Some(ext))
                })
                .unwrap_or(false);
        }
        match n.split_once('#') {
            Some((file, key)) => has_key(root, file, key),
            None => root.join(n).exists(),
        }
    })
}

fn has_key(root: &Path, file: &str, key: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(root.join(file)) else {
        return false;
    };
    if file.ends_with(".toml") {
        return toml::from_str::<toml::Value>(&text)
            .ok()
            .map(|v| toml_has_path(&v, key))
            .unwrap_or(false);
    }
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .map(|v| json_has_path(&v, key))
        .unwrap_or(false)
}

fn json_has_path(v: &serde_json::Value, path: &str) -> bool {
    let mut cur = v;
    for part in path.split('.') {
        match cur.get(part) {
            Some(next) => cur = next,
            None => return false,
        }
    }
    true
}

fn toml_has_path(v: &toml::Value, path: &str) -> bool {
    let mut cur = v;
    for part in path.split('.') {
        match cur.get(part) {
            Some(next) => cur = next,
            None => return false,
        }
    }
    true
}

/// Sustitución del comando por la configuración del usuario, si la hay.
fn user_override(ctx: &Ctx, name: &str, phase: &str) -> Option<Option<String>> {
    let lc = ctx.cfg.lang_cfg(name)?;
    let v = match phase {
        "format" => &lc.fix,
        "lint" => &lc.lint,
        "build" => &lc.build,
        "test" => &lc.test,
        "security" => &lc.security,
        _ => return None,
    };
    v.as_ref().map(|s| {
        if s.trim().is_empty() {
            None // "" = desactivar la fase
        } else {
            Some(s.clone())
        }
    })
}

/// Localiza el ejecutable de un comando, estático o dinámico. El error es el
/// motivo de omisión que se muestra.
fn resolve_cmd(root: &Path, c: &Cmd) -> Result<Vec<String>, String> {
    if let Some(f) = c.argv {
        return f(root);
    }
    tool::resolve(root, c.via, c.bin).ok_or_else(|| format!("{} no está instalado", c.bin))
}

/// Ejecuta los comandos de una fase hasta el primer fallo.
fn run_cmds(ctx: &Ctx, cmds: &[Cmd], collect: bool) -> Outcome {
    if cmds.is_empty() {
        return Outcome::Skip("nada que hacer".into());
    }
    let mut skips = Vec::new();
    let mut ran = 0;

    for c in cmds {
        if !needs_ok(ctx.root, c.needs) {
            skips.push(format!("{}: {}", c.bin, c.why));
            continue;
        }
        if !c.also.is_empty() && !tool::have(c.also) {
            skips.push(format!("{} no está instalado", c.also));
            continue;
        }
        let mut argv = match resolve_cmd(ctx.root, c) {
            Ok(a) => a,
            Err(e) => {
                skips.push(e);
                continue;
            }
        };
        argv.extend(c.args.iter().map(|s| s.to_string()));
        let targets = if c.per_file {
            let f = if collect {
                ctx.fixable()
            } else {
                ctx.files.clone()
            };
            if f.is_empty() {
                continue;
            }
            tool::rel_strings(&f)
        } else {
            vec![]
        };
        argv.extend(targets);

        let out = match tool::run(ctx.root, &argv) {
            Ok(o) => o,
            Err(e) => {
                skips.push(format!("{}: {e}", c.bin));
                continue;
            }
        };
        ran += 1;
        if out.ok() {
            continue;
        }
        let issues = parse(c.fmt, &out);
        let (blocking, warns) = split_sev(issues, ctx.cfg.allow_warnings);
        if blocking.is_empty() && !warns.is_empty() {
            return Outcome::Warn(warns);
        }
        return Outcome::Fail {
            note: format!("{} salió con código {}", c.bin, out.code),
            issues: blocking,
            raw: out.all(),
        };
    }

    if ran == 0 {
        return Outcome::Skip(if skips.is_empty() {
            "nada que hacer".into()
        } else {
            skips.join(", ")
        });
    }
    Outcome::Ok(None)
}

/// Ejecuta los comandos de lint y devuelve la lista de problemas.
fn collect_issues(ctx: &Ctx, cmds: &[Cmd]) -> Result<Vec<Issue>, Outcome> {
    let mut all = Vec::new();
    let mut ran = 0;
    let mut skips = Vec::new();

    for c in cmds {
        if !needs_ok(ctx.root, c.needs) {
            skips.push(format!("{}: {}", c.bin, c.why));
            continue;
        }
        if !c.also.is_empty() && !tool::have(c.also) {
            skips.push(format!("{} no está instalado", c.also));
            continue;
        }
        let mut argv = match resolve_cmd(ctx.root, c) {
            Ok(a) => a,
            Err(e) => {
                skips.push(e);
                continue;
            }
        };
        argv.extend(c.args.iter().map(|s| s.to_string()));
        if c.per_file {
            if ctx.files.is_empty() {
                continue;
            }
            argv.extend(tool::rel_strings(&ctx.files));
        }
        let out = match tool::run(ctx.root, &argv) {
            Ok(o) => o,
            Err(e) => {
                skips.push(format!("{}: {e}", c.bin));
                continue;
            }
        };
        ran += 1;
        if out.ok() {
            continue;
        }
        let issues = parse(c.fmt, &out);
        if issues.is_empty() {
            return Err(Outcome::Fail {
                note: format!("{} salió con código {}", c.bin, out.code),
                issues: vec![],
                raw: out.all(),
            });
        }
        all.extend(issues);
    }

    if ran == 0 {
        return Err(Outcome::Skip(if skips.is_empty() {
            "nada que lintar".into()
        } else {
            skips.join(", ")
        }));
    }
    Ok(all)
}

impl LanguagePlugin for Spec {
    fn name(&self) -> &'static str {
        self.name
    }
    fn title(&self) -> &'static str {
        self.title
    }
    fn exts(&self) -> &'static [&'static str] {
        self.exts
    }
    fn tools(&self) -> &'static [ToolInfo] {
        self.tools
    }

    fn detect(&self, ctx: &Ctx) -> bool {
        if !ctx.cfg.lang_enabled(self.name) {
            return false;
        }
        if !ctx.files.is_empty() {
            return true;
        }
        false
    }

    fn format(&self, ctx: &Ctx) -> Outcome {
        if !ctx.cfg.auto_fix {
            return Outcome::Skip("auto_fix desactivado".into());
        }
        if let Some(ov) = user_override(ctx, self.name, "format") {
            return run_user(ctx, self.via, ov, "formateo");
        }
        let fixable = ctx.fixable();
        if fixable.is_empty() && !ctx.files.is_empty() {
            return Outcome::Skip("los ficheros tienen cambios sin indexar".into());
        }
        let r = run_cmds(ctx, self.format, true);
        if let Outcome::Ok(_) = r
            && let Err(e) = crate::git::add(ctx.root, &fixable)
        {
            return Outcome::Fail {
                note: format!("no se pudo reindexar tras formatear: {e}"),
                issues: vec![],
                raw: String::new(),
            };
        }
        r
    }

    fn lint(&self, ctx: &Ctx) -> Outcome {
        if let Some(ov) = user_override(ctx, self.name, "lint") {
            return run_user(ctx, self.via, ov, "lint");
        }
        let before = match collect_issues(ctx, self.lint) {
            Ok(v) => v,
            Err(o) => return o,
        };
        if before.is_empty() {
            return Outcome::Ok(None);
        }
        if !ctx.cfg.auto_fix || self.autofix.is_empty() {
            return fail_issues(ctx, before, None);
        }
        let fixable = ctx.fixable();
        if fixable.is_empty() {
            return fail_issues(ctx, before, None);
        }
        ctx.rep.info(&format!(
            "{} problema(s) de lint; intentando corregir…",
            before.len()
        ));
        let _ = run_cmds(ctx, self.autofix, true);
        if let Err(e) = crate::git::add(ctx.root, &fixable) {
            return Outcome::Fail {
                note: format!("no se pudo reindexar tras corregir: {e}"),
                issues: vec![],
                raw: String::new(),
            };
        }
        let after = match collect_issues(ctx, self.lint) {
            Ok(v) => v,
            Err(o) => return o,
        };
        let quedan: std::collections::HashSet<String> = after.iter().map(|i| i.key()).collect();
        let fixed = before.iter().filter(|i| !quedan.contains(&i.key())).count();
        if after.is_empty() {
            return Outcome::Ok(Some(format!("{fixed} corregido(s) automáticamente")));
        }
        let note = if fixed > 0 {
            Some(format!("se corrigieron {fixed}, queda(n) {}", after.len()))
        } else {
            None
        };
        fail_issues(ctx, after, note)
    }

    fn build(&self, ctx: &Ctx) -> Outcome {
        if let Some(ov) = user_override(ctx, self.name, "build") {
            return run_user(ctx, self.via, ov, "compilación");
        }
        run_cmds(ctx, self.build, false)
    }

    fn test(&self, ctx: &Ctx) -> Outcome {
        if !ctx.cfg.tests {
            return Outcome::Skip("tests desactivados".into());
        }
        if let Some(ov) = user_override(ctx, self.name, "test") {
            return run_user(ctx, self.via, ov, "tests");
        }
        let cmds = match ctx.stage {
            Stage::Commit => self.test,
            Stage::Push => {
                if self.test_full.is_empty() {
                    self.test
                } else {
                    self.test_full
                }
            }
        };
        run_cmds(ctx, cmds, false)
    }

    fn security(&self, ctx: &Ctx) -> Outcome {
        if let Some(ov) = user_override(ctx, self.name, "security") {
            return run_user(ctx, self.via, ov, "auditoría");
        }
        run_cmds(ctx, self.audit, false)
    }
}

fn fail_issues(ctx: &Ctx, issues: Vec<Issue>, note: Option<String>) -> Outcome {
    let (blocking, warns) = split_sev(issues, ctx.cfg.allow_warnings);
    if blocking.is_empty() {
        return Outcome::Warn(warns);
    }
    Outcome::Fail {
        note: note.unwrap_or_else(|| format!("{} problema(s)", blocking.len())),
        issues: blocking,
        raw: String::new(),
    }
}

/// Comando puesto por el usuario en `.stopbro.toml`. El ejecutable se busca
/// donde el lenguaje busca los suyos (`node_modules/.bin`, `.venv/bin`…).
fn run_user(ctx: &Ctx, via: Via, line: Option<String>, phase: &str) -> Outcome {
    let Some(line) = line else {
        return Outcome::Skip("desactivado en .stopbro.toml".into());
    };
    let Some(argv) = tool::resolve_user_cmd(ctx.root, via, &line) else {
        return Outcome::Skip(format!("comando de {phase} no encontrado: {line}"));
    };
    match tool::run(ctx.root, &argv) {
        Ok(o) if o.ok() => Outcome::Ok(None),
        Ok(o) => Outcome::Fail {
            note: format!("`{line}` salió con código {}", o.code),
            issues: crate::parse::parse(Fmt::Text, &o),
            raw: o.all(),
        },
        Err(e) => Outcome::Fail {
            note: format!("no se pudo ejecutar `{line}`: {e}"),
            issues: vec![],
            raw: String::new(),
        },
    }
}

/// Todos los plugins conocidos, en orden de informe.
pub fn registry() -> Vec<&'static dyn LanguagePlugin> {
    langs::all()
}

/// Reparte los ficheros del índice entre los plugins que los reclaman.
pub fn assign<'a>(
    plugins: &[&'a dyn LanguagePlugin],
    files: &[PathBuf],
) -> Vec<(&'a dyn LanguagePlugin, Vec<PathBuf>)> {
    plugins
        .iter()
        .map(|p| {
            let mine: Vec<PathBuf> = files
                .iter()
                .filter(|f| {
                    f.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| p.exts().contains(&e))
                        .unwrap_or(false)
                })
                .cloned()
                .collect();
            (*p, mine)
        })
        .filter(|(_, f)| !f.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_acepta_claves_de_package_json() {
        let d = std::env::temp_dir().join("stopbro-test-needs");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("package.json"), r#"{"scripts":{"test":"vitest"}}"#).unwrap();
        assert!(needs_ok(&d, &["package.json#scripts.test"]));
        assert!(!needs_ok(&d, &["package.json#scripts.lint"]));
        assert!(needs_ok(&d, &[])); // vacío = siempre
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn assign_reparte_por_extension() {
        let plugins = registry();
        let files = vec![PathBuf::from("src/a.rs"), PathBuf::from("src/b.ts")];
        let got = assign(&plugins, &files);
        let names: Vec<&str> = got.iter().map(|(p, _)| p.name()).collect();
        assert!(names.contains(&"rust"));
        assert!(names.contains(&"typescript"));
    }
}
