//! Interfaz de línea de comandos.

use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "stopbro",
    version,
    about = "Un guardián entre tú y un mal commit.",
    long_about = "stopbro ejecuta formateo, lint, compilación, tests, análisis de seguridad y \
revisión con IA antes de dejar pasar un commit. Se instala como hook de git \
con `stopbro init` y a partir de ahí funciona con `git commit` de siempre."
)]
pub struct Cli {
    /// Fichero de configuración (por defecto: .stopbro.toml en la raíz)
    #[arg(long, global = true, value_name = "RUTA")]
    pub config: Option<PathBuf>,

    /// Detalle completo de la salida de las herramientas
    #[arg(short, long, global = true)]
    pub verbose: bool,

    /// Sin colores
    #[arg(long, global = true)]
    pub no_color: bool,

    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Subcommand, Debug)]
pub enum Cmd {
    /// Instala los hooks y crea .stopbro.toml
    Init(InitArgs),
    /// Comprueba el índice y hace el commit
    Commit(CommitArgs),
    /// Comprueba la rama y la empuja
    Push(PushArgs),
    /// Qué herramientas hay instaladas y cuáles faltan
    Doctor(DoctorArgs),
    /// Consulta y edita la configuración
    Config(ConfigArgs),
    /// Lenguajes soportados y su estado en este proyecto
    Plugins(PluginsArgs),
    /// Solo el análisis de seguridad
    Security(SecurityArgs),
    /// Solo la revisión con IA
    Ai(AiArgs),
    /// Actualiza stopbro
    Update(UpdateArgs),

    /// Punto de entrada de los hooks de git (uso interno)
    #[command(hide = true)]
    Hook(HookArgs),
}

#[derive(Args, Debug)]
pub struct InitArgs {
    /// Sobrescribe .stopbro.toml si ya existe
    #[arg(long)]
    pub force: bool,
    /// Solo escribe .stopbro.toml, sin tocar los hooks
    #[arg(long)]
    pub no_hooks: bool,
    /// Desinstala los hooks de stopbro
    #[arg(long)]
    pub uninstall: bool,
}

#[derive(Args, Debug)]
pub struct CommitArgs {
    /// Mensaje del commit
    #[arg(short, long)]
    pub message: Option<String>,
    /// Añade todos los ficheros modificados antes de comprobar
    #[arg(short, long)]
    pub all: bool,
    /// Enmienda el commit anterior
    #[arg(long)]
    pub amend: bool,
    /// Solo comprueba: no llega a hacer el commit
    #[arg(long)]
    pub dry_run: bool,
    /// Pasos a omitir: commit-msg, format, lint, build, test, security, ai
    #[arg(long, value_delimiter = ',', value_name = "PASO")]
    pub skip: Vec<String>,
}

#[derive(Args, Debug)]
pub struct PushArgs {
    /// Solo comprueba: no llega a empujar
    #[arg(long)]
    pub dry_run: bool,
    #[arg(long, value_delimiter = ',', value_name = "PASO")]
    pub skip: Vec<String>,
    /// Argumentos que se pasan tal cual a `git push`
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub rest: Vec<String>,
}

#[derive(Args, Debug)]
pub struct DoctorArgs {
    /// Instala lo que falte (pregunta antes de cada comando)
    #[arg(long)]
    pub install: bool,
    /// No preguntar. Requiere --install
    #[arg(long)]
    pub yes: bool,
}

#[derive(Args, Debug)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub what: ConfigCmd,
}

#[derive(Subcommand, Debug)]
pub enum ConfigCmd {
    /// Imprime la configuración efectiva (defectos incluidos)
    Show,
    /// Ruta del fichero de configuración en uso
    Path,
    /// Cambia un valor: `stopbro config set ai true`
    Set { clave: String, valor: String },
    /// Comprueba que .stopbro.toml es válido
    Check,
}

#[derive(Args, Debug)]
pub struct PluginsArgs {
    /// Incluye los lenguajes que no aparecen en este proyecto
    #[arg(long)]
    pub all: bool,
}

#[derive(Args, Debug)]
pub struct SecurityArgs {
    /// Analiza todo el árbol en vez del índice
    #[arg(long)]
    pub full: bool,
    /// Salida JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct AiArgs {
    /// Revisa un rango de commits en vez del índice: `stopbro ai --range main..HEAD`
    #[arg(long, value_name = "RANGO")]
    pub range: Option<String>,
    /// Salida JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug)]
pub struct UpdateArgs {
    /// Solo comprueba si hay versión nueva
    #[arg(long)]
    pub check: bool,
}

#[derive(Args, Debug)]
pub struct HookArgs {
    /// pre-commit | commit-msg | pre-push
    pub which: String,
    /// Argumentos que git le pasa al hook
    pub rest: Vec<String>,
}
