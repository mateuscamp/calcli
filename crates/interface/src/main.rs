use std::env;
use std::io::{self, IsTerminal};
use std::process::ExitCode;

use calcli_interface::cli::{ArgumentosCli, executar_modo_direto, normalizar_argumentos_cli};
use calcli_interface::estado::EstadoTela;
use calcli_interface::tui::executar_tui;
use clap::Parser;

fn main() -> ExitCode {
    let argumentos = ArgumentosCli::parse_from(normalizar_argumentos_cli(env::args_os()));
    if argumentos.avaliar_direto || !argumentos.expressao.is_empty() {
        return rodar_direto(&argumentos);
    }
    if !io::stdin().is_terminal() {
        return rodar_direto(&argumentos);
    }
    if !io::stdout().is_terminal() {
        eprintln!(
            "erro: a TUI interativa exige terminal no stdout; use --eval ou redirecione a entrada padrão"
        );
        return ExitCode::FAILURE;
    }
    rodar_tui()
}

fn rodar_direto(argumentos: &ArgumentosCli) -> ExitCode {
    match executar_modo_direto(argumentos) {
        Ok(resultado) => {
            println!("{resultado}");
            ExitCode::SUCCESS
        }
        Err(erro) => {
            eprintln!("erro: {erro}");
            ExitCode::FAILURE
        }
    }
}

fn rodar_tui() -> ExitCode {
    let mut estado = EstadoTela::novo();
    match executar_tui(&mut estado) {
        Ok(()) => ExitCode::SUCCESS,
        Err(erro) => {
            eprintln!("erro na interface de terminal: {erro}");
            ExitCode::FAILURE
        }
    }
}
