//! stopbro — un guardián entre tú y un mal commit.

mod ai;
mod cli;
mod cmd;
mod config;
mod conventional;
mod coverage;
mod git;
mod hooks;
mod parse;
mod pipeline;
mod pkgm;
mod plugins;
mod report;
mod security;
mod tool;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Cmd};
use config::Config;
use report::{Reporter, Style};

fn main() {
    let code = match real_main() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("stopbro: {e:#}");
            2
        }
    };
    std::process::exit(code);
}

fn real_main() -> Result<i32> {
    let cli = Cli::parse();
    let rep = Reporter::new(Style::detect(cli.no_color), cli.verbose);

    let root = git::root()?;
    std::env::set_current_dir(&root)?;

    let (cfg, _) = Config::load(&root, cli.config.as_deref())?;

    match &cli.cmd {
        Cmd::Init(a) => cmd::init(&root, &rep, a),
        Cmd::Commit(a) => cmd::run::commit(&root, &rep, &cfg, a),
        Cmd::Push(a) => cmd::run::push(&root, &rep, &cfg, a),
        Cmd::Doctor(a) => cmd::doctor::run(&root, &rep, &cfg, a),
        Cmd::Config(a) => cmd::config_cmd(&root, &rep, &cfg, a),
        Cmd::Plugins(a) => cmd::plugins_cmd(&root, &rep, &cfg, a),
        Cmd::Security(a) => cmd::run::security_cmd(&root, &rep, &cfg, a),
        Cmd::Ai(a) => cmd::run::ai_cmd(&root, &rep, &cfg, a),
        Cmd::Update(a) => cmd::update(&rep, a),
        Cmd::Hook(a) => cmd::run::hook(&root, &rep, &cfg, a),
    }
}
