//! `.stopbro.toml`.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const FILE: &str = ".stopbro.toml";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Lenguajes permitidos. Vacío = los que se detecten en el repositorio.
    pub languages: Vec<String>,
    /// Intentar corregir automáticamente antes de dar por fallido un lint.
    pub auto_fix: bool,
    pub tests: bool,
    pub security: bool,
    pub ai: bool,
    /// Un fallo impide el commit. En `false` solo avisa: útil para adoptar
    pub block_commit: bool,
    pub block_push: bool,
    /// Tratar los avisos de los linters como errores.
    pub allow_warnings: bool,
    pub minimum_coverage: u8,
    /// Rutas (glob) excluidas de todas las comprobaciones.
    pub exclude: Vec<String>,

    pub commit: CommitCfg,
    pub push: PushCfg,
    #[serde(rename = "security_scan")]
    pub sec: SecurityCfg,
    pub ai_cfg: AiCfg,
    pub hooks: HooksCfg,
    /// Ajustes por lenguaje: `[lang.typescript]`.
    pub lang: BTreeMap<String, LangCfg>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            languages: vec![],
            auto_fix: true,
            tests: true,
            security: true,
            ai: false, // exige un modelo local o una clave: se activa a mano.
            block_commit: true,
            block_push: true,
            allow_warnings: false,
            minimum_coverage: 0,
            exclude: vec![],
            commit: CommitCfg::default(),
            push: PushCfg::default(),
            sec: SecurityCfg::default(),
            ai_cfg: AiCfg::default(),
            hooks: HooksCfg::default(),
            lang: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CommitCfg {
    pub conventional: bool,
    pub types: Vec<String>,
    /// Scopes permitidos. Vacío = cualquiera.
    pub scopes: Vec<String>,
    pub require_scope: bool,
    pub max_subject: usize,
    /// Exigir cuerpo cuando el diff supera este número de líneas. 0 = nunca.
    pub body_required_over: usize,
}

impl Default for CommitCfg {
    fn default() -> Self {
        CommitCfg {
            conventional: true,
            types: [
                "feat", "fix", "docs", "test", "style", "refactor", "perf", "ci", "build", "chore",
                "revert",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
            scopes: vec![],
            require_scope: false,
            max_subject: 72,
            body_required_over: 0,
        }
    }
}

/// El pre-push es el sitio para lo caro: se ejecuta una vez por rama, no una
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PushCfg {
    pub tests: bool,
    pub coverage: bool,
    pub security: bool,
    pub benchmarks: bool,
    /// Ramas protegidas a las que stopbro nunca deja empujar directamente.
    pub protected: Vec<String>,
}

impl Default for PushCfg {
    fn default() -> Self {
        PushCfg {
            tests: true,
            coverage: false,
            security: true,
            benchmarks: false,
            protected: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SecurityCfg {
    /// Escáner de secretos propio (regex + entropía). No necesita instalar nada.
    pub secrets: bool,
    pub gitleaks: bool,
    pub semgrep: bool,
    /// Paquete de reglas de semgrep. Un `.semgrep.yml` en el repositorio manda
    pub semgrep_config: String,
    pub trivy: bool,
    /// `npm audit`, `cargo audit`, `pip-audit`, `osv-scanner`.
    pub deps: bool,
    /// Nivel mínimo que bloquea: low | medium | high | critical.
    pub fail_on: String,
    /// Globs y cadenas exactas que el escáner de secretos debe ignorar.
    pub allowlist: Vec<String>,
}

impl Default for SecurityCfg {
    fn default() -> Self {
        SecurityCfg {
            secrets: true,
            gitleaks: true,
            semgrep: true,
            semgrep_config: "p/default".into(),
            trivy: false,
            deps: true,
            fail_on: "high".into(),
            allowlist: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AiCfg {
    /// ollama | anthropic | openai | gemini
    pub provider: String,
    pub model: String,
    /// Solo para ollama u otros compatibles autoalojados.
    pub endpoint: String,
    /// Variable de entorno de donde sale la clave. Nunca la clave en sí.
    pub api_key_env: String,
    /// Diffs mayores se recortan: ni el modelo ni el desarrollador quieren
    pub max_diff_bytes: usize,
    pub timeout_secs: u64,
    /// Severidad a partir de la cual el hallazgo bloquea: low | medium | high |
    pub block_on: String,
}

impl Default for AiCfg {
    fn default() -> Self {
        AiCfg {
            provider: "ollama".into(),
            model: "qwen2.5-coder:7b".into(),
            endpoint: "http://localhost:11434".into(),
            api_key_env: String::new(),
            max_diff_bytes: 60_000,
            timeout_secs: 90,
            block_on: "high".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HooksCfg {
    pub pre_commit: bool,
    pub commit_msg: bool,
    pub pre_push: bool,
}

impl Default for HooksCfg {
    fn default() -> Self {
        HooksCfg {
            pre_commit: true,
            commit_msg: true,
            pre_push: true,
        }
    }
}

/// Sustituye los comandos por defecto de un lenguaje. Cada campo es una línea
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LangCfg {
    pub enabled: Option<bool>,
    pub fix: Option<String>,
    pub lint: Option<String>,
    pub build: Option<String>,
    pub test: Option<String>,
    pub security: Option<String>,
}

/// Severidades, ordenadas. Se comparan como enteros para resolver `fail_on`.
pub fn severity_rank(s: &str) -> u8 {
    match s.to_ascii_lowercase().as_str() {
        "info" | "note" | "low" => 1,
        "medium" | "warning" | "moderate" => 2,
        "high" | "error" => 3,
        "critical" | "blocker" => 4,
        "never" => 99,
        _ => 2,
    }
}

impl Config {
    pub fn load(root: &Path, explicit: Option<&Path>) -> Result<(Config, Option<PathBuf>)> {
        let path = match explicit {
            Some(p) => p.to_path_buf(),
            None => root.join(FILE),
        };
        if !path.exists() {
            if explicit.is_some() {
                anyhow::bail!("no existe el fichero de configuración {}", path.display());
            }
            return Ok((Config::default(), None));
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("leyendo {}", path.display()))?;
        let cfg: Config = toml::from_str(&text)
            .with_context(|| format!("{} tiene errores de sintaxis", path.display()))?;
        Ok((cfg, Some(path)))
    }

    /// ¿Está este lenguaje activo? `languages` actúa como lista blanca cuando
    pub fn lang_enabled(&self, name: &str) -> bool {
        if let Some(l) = self.lang.get(name)
            && l.enabled == Some(false)
        {
            return false;
        }
        if self.languages.is_empty() {
            return true;
        }
        self.languages.iter().any(|l| l == name)
    }

    pub fn lang_cfg(&self, name: &str) -> Option<&LangCfg> {
        self.lang.get(name)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }
}

/// Plantilla que escribe `stopbro init`. Se genera a mano y no desde `Default`
pub const TEMPLATE: &str = r#"# .stopbro.toml — configuración de stopbro
# Todo lo que no aparezca aquí usa el valor por defecto: `stopbro config show`
# imprime la configuración efectiva.

# Vacío = detectar los lenguajes presentes en cada commit.
languages = []

auto_fix = true      # eslint --fix, prettier, ruff --fix, cargo fmt…
tests = true         # tests rápidos antes del commit
security = true      # secretos, SAST y dependencias
ai = false           # revisión con IA (requiere ollama o una clave)

block_commit = true  # false = solo avisa, no bloquea
block_push = true
allow_warnings = false
minimum_coverage = 0

exclude = ["**/vendor/**", "**/node_modules/**"]

[commit]
conventional = true
require_scope = false
max_subject = 72
# scopes = ["auth", "api", "core"]   # vacío = cualquiera

[push]
tests = true
coverage = false
security = true
benchmarks = false
# protected = ["main", "master"]

[security_scan]
secrets = true       # escáner propio, sin dependencias externas
gitleaks = true      # si está instalado
semgrep = true       # si está instalado
semgrep_config = "p/default"   # o "p/security-audit", o un .semgrep.yml propio
trivy = false
deps = true          # npm audit / cargo audit / pip-audit / osv-scanner
fail_on = "high"
allowlist = []

[ai_cfg]
provider = "ollama"                  # ollama | anthropic | openai | gemini
model = "qwen2.5-coder:7b"
endpoint = "http://localhost:11434"  # solo ollama
# api_key_env = "ANTHROPIC_API_KEY"  # el nombre de la variable, nunca la clave
max_diff_bytes = 60000
timeout_secs = 90
block_on = "high"

[hooks]
pre_commit = true
commit_msg = true
pre_push = true

# Ajustes por lenguaje. Cada campo sustituye al comando por defecto;
# "" desactiva esa fase.
# [lang.typescript]
# test = "vitest run --passWithNoTests --changed"
# build = "tsc --noEmit -p tsconfig.build.json"
"#;
