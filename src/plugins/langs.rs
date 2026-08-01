//! Tabla de lenguajes.

use super::{Cmd, LanguagePlugin, Spec, ToolInfo};
use crate::parse::Fmt;
use crate::tool::Via;

static TS_FORMAT: &[Cmd] = &[
    Cmd::new("prettier", &["--write", "--log-level=warn"], Via::Js)
        .needs(
            &[
                ".prettierrc",
                ".prettierrc.json",
                ".prettierrc.js",
                ".prettierrc.cjs",
                ".prettierrc.yaml",
                ".prettierrc.yml",
                "prettier.config.js",
                "prettier.config.mjs",
                "package.json#prettier",
            ],
            "el proyecto no usa prettier",
        )
        .per_file(),
];

static ESLINT_CFG: &[&str] = &[
    "eslint.config.js",
    "eslint.config.mjs",
    "eslint.config.cjs",
    "eslint.config.ts",
    ".eslintrc",
    ".eslintrc.js",
    ".eslintrc.cjs",
    ".eslintrc.json",
    ".eslintrc.yml",
    ".eslintrc.yaml",
    "package.json#eslintConfig",
];

static TS_AUTOFIX: &[Cmd] = &[Cmd::new(
    "eslint",
    &["--fix", "--no-error-on-unmatched-pattern"],
    Via::Js,
)
.needs(ESLINT_CFG, "el proyecto no usa eslint")
.per_file()];

static TS_LINT: &[Cmd] = &[Cmd::new(
    "eslint",
    &["--format", "json", "--no-error-on-unmatched-pattern"],
    Via::Js,
)
.needs(ESLINT_CFG, "el proyecto no usa eslint")
.per_file()
.fmt(Fmt::Eslint)];

static TS_BUILD: &[Cmd] = &[Cmd::new("tsc", &["--noEmit", "--pretty", "false"], Via::Js)
    .needs(&["tsconfig.json"], "no hay tsconfig.json")
    .fmt(Fmt::Tsc)];

static TS_TEST: &[Cmd] = &[
    Cmd::new(
        "vitest",
        &["related", "--run", "--passWithNoTests"],
        Via::Js,
    )
    .needs(
        &[
            "vitest.config.ts",
            "vitest.config.js",
            "vitest.config.mts",
            "vite.config.ts",
            "vite.config.js",
        ],
        "el proyecto no usa vitest",
    )
    .per_file(),
    Cmd::new(
        "jest",
        &["--findRelatedTests", "--passWithNoTests", "--silent"],
        Via::Js,
    )
    .needs(
        &[
            "jest.config.js",
            "jest.config.ts",
            "jest.config.mjs",
            "package.json#jest",
        ],
        "el proyecto no usa jest",
    )
    .per_file(),
];

static TS_TEST_FULL: &[Cmd] = &[
    Cmd::new("vitest", &["run", "--passWithNoTests"], Via::Js).needs(
        &[
            "vitest.config.ts",
            "vitest.config.js",
            "vitest.config.mts",
            "vite.config.ts",
            "vite.config.js",
        ],
        "el proyecto no usa vitest",
    ),
    Cmd::new("jest", &["--passWithNoTests", "--silent"], Via::Js).needs(
        &[
            "jest.config.js",
            "jest.config.ts",
            "jest.config.mjs",
            "package.json#jest",
        ],
        "el proyecto no usa jest",
    ),
];

static TS_AUDIT: &[Cmd] = &[Cmd::new(
    "npm",
    &["audit", "--audit-level=high", "--omit=dev"],
    Via::Bin,
)
.needs(&["package-lock.json"], "no hay package-lock.json")];

static JS_TOOLS: &[ToolInfo] = &[
    ToolInfo {
        bin: "node",
        via: Via::Bin,
        version_arg: "--version",
        install: "https://nodejs.org  ·  o: nvm install --lts",
    },
    ToolInfo {
        bin: "eslint",
        via: Via::Js,
        version_arg: "--version",
        install: "npm i -D eslint",
    },
    ToolInfo {
        bin: "prettier",
        via: Via::Js,
        version_arg: "--version",
        install: "npm i -D prettier",
    },
    ToolInfo {
        bin: "tsc",
        via: Via::Js,
        version_arg: "--version",
        install: "npm i -D typescript",
    },
];

static TYPESCRIPT: Spec = Spec {
    name: "typescript",
    title: "TypeScript / JavaScript",
    exts: &["ts", "mts", "cts", "js", "mjs", "cjs"],
    markers: &["tsconfig.json", "package.json"],
    format: TS_FORMAT,
    autofix: TS_AUTOFIX,
    lint: TS_LINT,
    build: TS_BUILD,
    test: TS_TEST,
    test_full: TS_TEST_FULL,
    audit: TS_AUDIT,
    tools: JS_TOOLS,
};

static REACT: Spec = Spec {
    name: "react",
    title: "React",
    exts: &["tsx", "jsx"],
    markers: &["package.json"],
    format: TS_FORMAT,
    autofix: TS_AUTOFIX,
    lint: TS_LINT,
    build: TS_BUILD,
    test: TS_TEST,
    test_full: TS_TEST_FULL,
    audit: TS_AUDIT,
    tools: JS_TOOLS,
};

static VUE_LINT: &[Cmd] = &[Cmd::new(
    "eslint",
    &["--format", "json", "--no-error-on-unmatched-pattern"],
    Via::Js,
)
.needs(ESLINT_CFG, "el proyecto no usa eslint")
.per_file()
.fmt(Fmt::Eslint)];

static VUE_BUILD: &[Cmd] = &[
    Cmd::new("vue-tsc", &["--noEmit", "--pretty", "false"], Via::Js)
        .needs(&["tsconfig.json"], "no hay tsconfig.json")
        .fmt(Fmt::Tsc),
];

static VUE: Spec = Spec {
    name: "vue",
    title: "Vue",
    exts: &["vue"],
    markers: &["vite.config.ts", "nuxt.config.ts"],
    format: TS_FORMAT,
    autofix: TS_AUTOFIX,
    lint: VUE_LINT,
    build: VUE_BUILD,
    test: TS_TEST,
    test_full: TS_TEST_FULL,
    audit: TS_AUDIT,
    tools: JS_TOOLS,
};

static PY_CFG: &[&str] = &["pyproject.toml", "ruff.toml", ".ruff.toml", "setup.cfg"];

static PY_FORMAT: &[Cmd] = &[
    Cmd::new("ruff", &["format", "--quiet"], Via::Py)
        .needs(PY_CFG, "no hay configuración de ruff")
        .per_file(),
    Cmd::new("black", &["--quiet"], Via::Py)
        .needs(PY_CFG, "no hay configuración de black")
        .per_file(),
];

static PY_AUTOFIX: &[Cmd] = &[Cmd::new("ruff", &["check", "--fix", "--quiet"], Via::Py)
    .needs(PY_CFG, "no hay configuración de ruff")
    .per_file()];

static PY_LINT: &[Cmd] = &[
    Cmd::new("ruff", &["check", "--output-format", "json"], Via::Py)
        .needs(PY_CFG, "no hay configuración de ruff")
        .per_file()
        .fmt(Fmt::Ruff),
    Cmd::new("flake8", &[], Via::Py)
        .needs(
            &[".flake8", "setup.cfg", "tox.ini"],
            "el proyecto no usa flake8",
        )
        .per_file()
        .fmt(Fmt::Text),
    Cmd::new(
        "mypy",
        &["--no-color-output", "--no-error-summary"],
        Via::Py,
    )
    .needs(&["mypy.ini", ".mypy.ini"], "el proyecto no usa mypy")
    .per_file()
    .fmt(Fmt::Text),
];

static PY_BUILD: &[Cmd] = &[Cmd::new("python", &["-m", "py_compile"], Via::Py)
    .per_file()
    .fmt(Fmt::Text)];

static PY_TEST: &[Cmd] = &[Cmd::new(
    "pytest",
    &["-q", "-x", "--no-header", "-p", "no:cacheprovider"],
    Via::Py,
)
.needs(
    &[
        "pytest.ini",
        "pyproject.toml",
        "setup.cfg",
        "tox.ini",
        "tests",
        "test",
    ],
    "no se encontró configuración de pytest",
)];

static PY_AUDIT: &[Cmd] = &[Cmd::new(
    "pip-audit",
    &["--strict", "--progress-spinner=off"],
    Via::Py,
)
.needs(
    &["requirements.txt", "pyproject.toml", "poetry.lock"],
    "no hay manifiesto de dependencias",
)];

static PY_TOOLS: &[ToolInfo] = &[
    ToolInfo {
        bin: "python3",
        via: Via::Bin,
        version_arg: "--version",
        install: "apt install python3  ·  brew install python",
    },
    ToolInfo {
        bin: "ruff",
        via: Via::Py,
        version_arg: "--version",
        install: "pip install ruff  ·  uv tool install ruff",
    },
    ToolInfo {
        bin: "black",
        via: Via::Py,
        version_arg: "--version",
        install: "pip install black",
    },
    ToolInfo {
        bin: "mypy",
        via: Via::Py,
        version_arg: "--version",
        install: "pip install mypy",
    },
    ToolInfo {
        bin: "pytest",
        via: Via::Py,
        version_arg: "--version",
        install: "pip install pytest",
    },
    ToolInfo {
        bin: "pip-audit",
        via: Via::Py,
        version_arg: "--version",
        install: "pip install pip-audit",
    },
];

static PYTHON: Spec = Spec {
    name: "python",
    title: "Python",
    exts: &["py", "pyi"],
    markers: &["pyproject.toml", "requirements.txt", "setup.py"],
    format: PY_FORMAT,
    autofix: PY_AUTOFIX,
    lint: PY_LINT,
    build: PY_BUILD,
    test: PY_TEST,
    test_full: PY_TEST,
    audit: PY_AUDIT,
    tools: PY_TOOLS,
};

static RS_FORMAT: &[Cmd] =
    &[Cmd::new("cargo", &["fmt", "--all"], Via::Bin).needs(&["Cargo.toml"], "no hay Cargo.toml")];

static RS_LINT: &[Cmd] = &[Cmd::new(
    "cargo",
    &["clippy", "--all-targets", "--quiet", "--", "-D", "warnings"],
    Via::Bin,
)
.needs(&["Cargo.toml"], "no hay Cargo.toml")
.also("cargo-clippy")
.fmt(Fmt::Cargo)];

static RS_BUILD: &[Cmd] = &[
    Cmd::new("cargo", &["check", "--all-targets", "--quiet"], Via::Bin)
        .needs(&["Cargo.toml"], "no hay Cargo.toml")
        .fmt(Fmt::Cargo),
];

static RS_TEST: &[Cmd] = &[Cmd::new("cargo", &["test", "--quiet"], Via::Bin)
    .needs(&["Cargo.toml"], "no hay Cargo.toml")
    .fmt(Fmt::Cargo)];

static RS_AUDIT: &[Cmd] = &[Cmd::new("cargo", &["audit", "--quiet"], Via::Bin)
    .needs(&["Cargo.lock"], "no hay Cargo.lock")
    .also("cargo-audit")];

static RS_TOOLS: &[ToolInfo] = &[
    ToolInfo {
        bin: "cargo",
        via: Via::Bin,
        version_arg: "--version",
        install: "https://rustup.rs",
    },
    ToolInfo {
        bin: "cargo-clippy",
        via: Via::Bin,
        version_arg: "--version",
        install: "rustup component add clippy",
    },
    ToolInfo {
        bin: "cargo-audit",
        via: Via::Bin,
        version_arg: "--version",
        install: "cargo install cargo-audit",
    },
];

static RUST: Spec = Spec {
    name: "rust",
    title: "Rust",
    exts: &["rs"],
    markers: &["Cargo.toml"],
    format: RS_FORMAT,
    autofix: &[],
    lint: RS_LINT,
    build: RS_BUILD,
    test: RS_TEST,
    test_full: RS_TEST,
    audit: RS_AUDIT,
    tools: RS_TOOLS,
};

static GO_FORMAT: &[Cmd] = &[Cmd::new("gofmt", &["-w"], Via::Bin).per_file()];

static GO_LINT: &[Cmd] = &[
    Cmd::new("golangci-lint", &["run"], Via::Bin)
        .needs(
            &[".golangci.yml", ".golangci.yaml", ".golangci.toml"],
            "el proyecto no usa golangci-lint",
        )
        .fmt(Fmt::Text),
    Cmd::new("go", &["vet", "./..."], Via::Bin)
        .needs(&["go.mod"], "no hay go.mod")
        .fmt(Fmt::Text),
];

static GO_BUILD: &[Cmd] = &[Cmd::new("go", &["build", "./..."], Via::Bin)
    .needs(&["go.mod"], "no hay go.mod")
    .fmt(Fmt::Text)];

static GO_TEST: &[Cmd] = &[Cmd::new("go", &["test", "-short", "./..."], Via::Bin)
    .needs(&["go.mod"], "no hay go.mod")
    .fmt(Fmt::Text)];

static GO_TEST_FULL: &[Cmd] = &[Cmd::new("go", &["test", "./..."], Via::Bin)
    .needs(&["go.mod"], "no hay go.mod")
    .fmt(Fmt::Text)];

static GO_AUDIT: &[Cmd] = &[Cmd::new("govulncheck", &["./..."], Via::Bin)
    .needs(&["go.mod"], "no hay go.mod")
    .also("govulncheck")];

static GO_TOOLS: &[ToolInfo] = &[
    ToolInfo {
        bin: "go",
        via: Via::Bin,
        version_arg: "version",
        install: "https://go.dev/dl",
    },
    ToolInfo {
        bin: "golangci-lint",
        via: Via::Bin,
        version_arg: "--version",
        install: "go install github.com/golangci/golangci-lint/cmd/golangci-lint@latest",
    },
    ToolInfo {
        bin: "govulncheck",
        via: Via::Bin,
        version_arg: "-version",
        install: "go install golang.org/x/vuln/cmd/govulncheck@latest",
    },
];

static GO: Spec = Spec {
    name: "go",
    title: "Go",
    exts: &["go"],
    markers: &["go.mod"],
    format: GO_FORMAT,
    autofix: &[],
    lint: GO_LINT,
    build: GO_BUILD,
    test: GO_TEST,
    test_full: GO_TEST_FULL,
    audit: GO_AUDIT,
    tools: GO_TOOLS,
};

static PHP_FORMAT: &[Cmd] = &[
    Cmd::new("pint", &[], Via::Php).needs(&["pint.json", "artisan"], "el proyecto no usa pint"),
    Cmd::new("php-cs-fixer", &["fix", "--quiet"], Via::Php).needs(
        &[".php-cs-fixer.php", ".php-cs-fixer.dist.php"],
        "el proyecto no usa php-cs-fixer",
    ),
];

static PHP_LINT: &[Cmd] = &[Cmd::new(
    "phpstan",
    &["analyse", "--no-progress", "--error-format=raw"],
    Via::Php,
)
.needs(
    &["phpstan.neon", "phpstan.neon.dist", "phpstan.dist.neon"],
    "el proyecto no usa phpstan",
)
.per_file()
.fmt(Fmt::Text)];

static PHP_BUILD: &[Cmd] = &[Cmd::new("php", &["-l"], Via::Bin).per_file().fmt(Fmt::Text)];

static PHP_TEST: &[Cmd] = &[
    Cmd::new("pest", &["--compact"], Via::Php)
        .needs(&["tests/Pest.php"], "el proyecto no usa pest"),
    Cmd::new("phpunit", &["--no-progress"], Via::Php).needs(
        &["phpunit.xml", "phpunit.xml.dist"],
        "el proyecto no usa phpunit",
    ),
];

static PHP_AUDIT: &[Cmd] = &[
    Cmd::new("composer", &["audit", "--no-interaction"], Via::Bin)
        .needs(&["composer.lock"], "no hay composer.lock"),
];

static PHP_TOOLS: &[ToolInfo] = &[
    ToolInfo {
        bin: "php",
        via: Via::Bin,
        version_arg: "--version",
        install: "apt install php-cli  ·  brew install php",
    },
    ToolInfo {
        bin: "composer",
        via: Via::Bin,
        version_arg: "--version",
        install: "https://getcomposer.org",
    },
    ToolInfo {
        bin: "phpstan",
        via: Via::Php,
        version_arg: "--version",
        install: "composer require --dev phpstan/phpstan",
    },
];

static PHP: Spec = Spec {
    name: "php",
    title: "PHP",
    exts: &["php"],
    markers: &["composer.json"],
    format: PHP_FORMAT,
    autofix: &[],
    lint: PHP_LINT,
    build: PHP_BUILD,
    test: PHP_TEST,
    test_full: PHP_TEST,
    audit: PHP_AUDIT,
    tools: PHP_TOOLS,
};

static JAVA_BUILD: &[Cmd] = &[
    Cmd::new(
        "./gradlew",
        &["compileJava", "--quiet", "--offline"],
        Via::Bin,
    )
    .needs(
        &["build.gradle", "build.gradle.kts"],
        "no es un proyecto gradle",
    )
    .fmt(Fmt::Text),
    Cmd::new("mvn", &["-q", "-o", "compile"], Via::Bin)
        .needs(&["pom.xml"], "no es un proyecto maven")
        .fmt(Fmt::Text),
];

static JAVA_TEST_FULL: &[Cmd] = &[
    Cmd::new("./gradlew", &["test", "--quiet"], Via::Bin).needs(
        &["build.gradle", "build.gradle.kts"],
        "no es un proyecto gradle",
    ),
    Cmd::new("mvn", &["-q", "-o", "test"], Via::Bin).needs(&["pom.xml"], "no es un proyecto maven"),
];

static JVM_TOOLS: &[ToolInfo] = &[
    ToolInfo {
        bin: "java",
        via: Via::Bin,
        version_arg: "-version",
        install: "apt install default-jdk  ·  brew install openjdk",
    },
    ToolInfo {
        bin: "mvn",
        via: Via::Bin,
        version_arg: "-v",
        install: "apt install maven  ·  brew install maven",
    },
];

static JAVA: Spec = Spec {
    name: "java",
    title: "Java",
    exts: &["java"],
    markers: &["pom.xml", "build.gradle", "build.gradle.kts"],
    format: &[],
    autofix: &[],
    lint: &[],
    build: JAVA_BUILD,
    test: &[],
    test_full: JAVA_TEST_FULL,
    audit: &[],
    tools: JVM_TOOLS,
};

static KT_FORMAT: &[Cmd] = &[
    Cmd::new("ktlint", &["--format", "--log-level=error"], Via::Bin)
        .also("ktlint")
        .per_file(),
];

static KT_LINT: &[Cmd] = &[Cmd::new("ktlint", &["--log-level=error"], Via::Bin)
    .also("ktlint")
    .per_file()
    .fmt(Fmt::Text)];

static KT_BUILD: &[Cmd] = &[Cmd::new(
    "./gradlew",
    &["compileKotlin", "--quiet", "--offline"],
    Via::Bin,
)
.needs(
    &["build.gradle.kts", "build.gradle"],
    "no es un proyecto gradle",
)
.fmt(Fmt::Text)];

static KOTLIN: Spec = Spec {
    name: "kotlin",
    title: "Kotlin",
    exts: &["kt", "kts"],
    markers: &["build.gradle.kts"],
    format: KT_FORMAT,
    autofix: &[],
    lint: KT_LINT,
    build: KT_BUILD,
    test: &[],
    test_full: JAVA_TEST_FULL,
    audit: &[],
    tools: JVM_TOOLS,
};

static CS_FORMAT: &[Cmd] = &[
    Cmd::new("dotnet", &["format", "--verbosity", "quiet"], Via::Bin)
        .needs(&["*.sln", "*.csproj"], "no hay solución ni proyecto"),
];

static CS_BUILD: &[Cmd] = &[Cmd::new(
    "dotnet",
    &["build", "--nologo", "-v", "q", "--no-restore"],
    Via::Bin,
)
.needs(&["*.sln", "*.csproj"], "no hay solución ni proyecto")
.fmt(Fmt::Text)];

static CS_TEST_FULL: &[Cmd] = &[
    Cmd::new("dotnet", &["test", "--nologo", "-v", "q"], Via::Bin)
        .needs(&["*.sln", "*.csproj"], "no hay solución ni proyecto"),
];

static CS_TOOLS: &[ToolInfo] = &[ToolInfo {
    bin: "dotnet",
    via: Via::Bin,
    version_arg: "--version",
    install: "https://dotnet.microsoft.com/download",
}];

static CSHARP: Spec = Spec {
    name: "csharp",
    title: "C#",
    exts: &["cs"],
    markers: &["*.csproj", "*.sln"],
    format: CS_FORMAT,
    autofix: &[],
    lint: &[],
    build: CS_BUILD,
    test: &[],
    test_full: CS_TEST_FULL,
    audit: &[],
    tools: CS_TOOLS,
};

/// Orden del informe: primero lo que más gente toca.
pub fn all() -> Vec<&'static dyn LanguagePlugin> {
    vec![
        &TYPESCRIPT,
        &REACT,
        &VUE,
        &PYTHON,
        &RUST,
        &GO,
        &PHP,
        &JAVA,
        &KOTLIN,
        &CSHARP,
    ]
}

/// Marcadores de todos los lenguajes, para `stopbro doctor` y `stopbro plugins`.
pub fn markers_of(name: &str) -> &'static [&'static str] {
    match name {
        "typescript" => TYPESCRIPT.markers,
        "react" => REACT.markers,
        "vue" => VUE.markers,
        "python" => PYTHON.markers,
        "rust" => RUST.markers,
        "go" => GO.markers,
        "php" => PHP.markers,
        "java" => JAVA.markers,
        "kotlin" => KOTLIN.markers,
        "csharp" => CSHARP.markers,
        _ => &[],
    }
}
