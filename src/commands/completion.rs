//! Shell completion generation command

use crate::cli::{Cli, Shell};
use crate::errors::CliError;
use clap::CommandFactory;
use clap_complete::{generate, Shell as ClapShell};
use std::io;

/// Execute the completion command
pub fn execute(_cli: &Cli, shell: &Shell) -> Result<(), CliError> {
    let mut cmd = Cli::command();
    let shell_type = match shell {
        Shell::Bash => ClapShell::Bash,
        Shell::Zsh => ClapShell::Zsh,
        Shell::Fish => ClapShell::Fish,
        Shell::PowerShell => ClapShell::PowerShell,
        Shell::Elvish => ClapShell::Elvish,
    };

    generate(shell_type, &mut cmd, "gibraltar-rails", &mut io::stdout());
    Ok(())
}