use std::io::{self, Read};

use calcli_calculo::{AmbienteCalculo, ErroCalculo, Expressao};
use clap::Parser;

/// Argumentos de linha de comando do binário único `calcli` (ADR-0001).
#[derive(Debug, Parser)]
#[command(name = "calcli", about = "Calculadora científica no terminal")]
pub struct ArgumentosCli {
    /// Avalia a expressão em modo direto e imprime apenas o resultado no stdout.
    #[arg(short = 'e', long = "eval")]
    pub avaliar_direto: bool,

    /// Não lê nem grava sessão persistida (reservado para integração com `sessao`).
    #[arg(long = "stateless")]
    pub stateless: bool,

    /// Expressão opcional (suporta tokens soltos como `calcli --eval 2 + 2`).
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub expressao: Vec<String>,
}

/// Avalia uma expressão recebida por argumento ou stdin sem abrir a TUI.
pub fn executar_modo_direto(argumentos: &ArgumentosCli) -> Result<String, ErroCalculo> {
    let texto = resolver_texto_expressao(argumentos)?;
    let mut ambiente = AmbienteCalculo::novo();
    let grandeza = ambiente.avaliar(&Expressao::nova(texto))?;
    Ok(grandeza.como_str().to_string())
}

fn resolver_texto_expressao(argumentos: &ArgumentosCli) -> Result<String, ErroCalculo> {
    if !argumentos.expressao.is_empty() {
        return Ok(argumentos.expressao.join(" "));
    }
    let mut buffer = String::new();
    io::stdin()
        .read_to_string(&mut buffer)
        .map_err(|erro| ErroCalculo::ErroNumerico {
            detalhe: format!("falha ao ler entrada padrão: {erro}"),
        })?;
    Ok(buffer)
}
