use std::io::{self, IsTerminal};
use std::process::ExitCode;

use calcli_interface::cli::{ArgumentosCli, executar_modo_direto};
use calcli_interface::estado::EstadoTela;
use calcli_interface::tui::executar_tui;
use clap::Parser;

fn main() -> ExitCode {
    let argumentos = ArgumentosCli::parse();
    let usar_modo_direto =
        argumentos.avaliar_direto || !argumentos.expressao.is_empty() || !io::stdin().is_terminal();

    if usar_modo_direto {
        return rodar_direto(&argumentos);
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
