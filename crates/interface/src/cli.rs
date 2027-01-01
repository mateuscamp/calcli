use std::ffi::OsString;
use std::fmt;
use std::io::{self, IsTerminal, Read};

use calcli_calculo::{AmbienteCalculo, ErroCalculo, Expressao};
use clap::Parser;

/// Teto defensivo de leitura da entrada padrão no modo direto — ADR-0001.
pub const LIMITE_ENTRADA_STDIN_BYTES: usize = 64 * 1024;

const FLAGS_CONHECIDAS: &[&str] = &[
    "-e",
    "--eval",
    "--stateless",
    "-h",
    "--help",
    "-V",
    "--version",
];

/// Erros do adaptador CLI, separando falhas de entrada da avaliação numérica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroCli {
    ExpressaoVazia,
    LeituraEntrada {
        detalhe: String,
    },
    EntradaStdinGrandeDemais {
        recebido_bytes: usize,
        teto_bytes: usize,
    },
    ErroCalculo(ErroCalculo),
}

impl fmt::Display for ErroCli {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExpressaoVazia => write!(f, "{}", ErroCalculo::ExpressaoVazia),
            Self::LeituraEntrada { detalhe } => {
                write!(f, "falha ao ler entrada padrão: {detalhe}")
            }
            Self::EntradaStdinGrandeDemais {
                recebido_bytes,
                teto_bytes,
            } => write!(
                f,
                "entrada padrão excede o limite: recebido {recebido_bytes} bytes, máximo {teto_bytes} bytes"
            ),
            Self::ErroCalculo(erro) => write!(f, "{erro}"),
        }
    }
}

impl std::error::Error for ErroCli {}

impl From<ErroCalculo> for ErroCli {
    fn from(erro: ErroCalculo) -> Self {
        Self::ErroCalculo(erro)
    }
}

/// Argumentos de linha de comando do binário único `calcli` (ADR-0001).
#[derive(Debug, Parser)]
#[command(name = "calcli", version, about = "Calculadora científica no terminal")]
pub struct ArgumentosCli {
    /// Avalia a expressão em modo direto e imprime apenas o resultado no stdout.
    #[arg(short = 'e', long = "eval")]
    pub avaliar_direto: bool,

    /// Não lê nem grava sessão persistida (reservado para integração com `sessao`).
    #[arg(long = "stateless")]
    pub stateless: bool,

    /// Expressão opcional (suporta tokens soltos como `calcli --eval 2 + 2`).
    pub expressao: Vec<String>,
}

struct NormalizacaoCli {
    programa: OsString,
    flags: Vec<OsString>,
    termos_expressao: Vec<OsString>,
    apos_separador: bool,
}

impl NormalizacaoCli {
    fn iniciar(programa: OsString) -> Self {
        Self {
            programa,
            flags: Vec::new(),
            termos_expressao: Vec::new(),
            apos_separador: false,
        }
    }

    fn registrar(&mut self, argumento: OsString) {
        if self.apos_separador {
            self.termos_expressao.push(argumento);
            return;
        }
        match argumento.to_str() {
            Some("--") => {
                self.apos_separador = true;
            }
            Some(texto) if eh_flag_repassavel(texto) => {
                self.flags.push(argumento);
            }
            _ => self.termos_expressao.push(argumento),
        }
    }

    fn montar(self) -> Vec<OsString> {
        let mut normalizados =
            Vec::with_capacity(1 + self.flags.len() + 1 + self.termos_expressao.len());
        normalizados.push(self.programa);
        normalizados.extend(self.flags);
        if !self.termos_expressao.is_empty() {
            normalizados.push(OsString::from("--"));
            normalizados.extend(self.termos_expressao);
        }
        normalizados
    }
}

fn eh_flag_repassavel(argumento: &str) -> bool {
    FLAGS_CONHECIDAS.contains(&argumento)
        || eh_flag_curta_combinada(argumento)
        || eh_flag_longa_desconhecida(argumento)
}

fn eh_flag_curta_combinada(argumento: &str) -> bool {
    let Some(resto) = argumento.strip_prefix('-') else {
        return false;
    };
    !resto.is_empty() && resto.chars().all(|ch| matches!(ch, 'e' | 'h' | 'V'))
}

fn eh_flag_longa_desconhecida(argumento: &str) -> bool {
    let Some(resto) = argumento.strip_prefix("--") else {
        return false;
    };
    resto
        .chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic())
}

/// Normaliza `argv` (em `OsString`, preservando bytes não-UTF-8 para o erro do clap) para
/// proteger expressões negativas e literais iniciados por `-`.
/// O clap interpreta tokens iniciados por `-` como flags mesmo após `--eval`;
/// agrupar os termos atrás de `--` mantém a validação de flags reais intacta,
/// incluindo flags curtas combinadas como `-eh`, `-he` e `-eV`.
pub fn normalizar_argumentos_cli(args: impl IntoIterator<Item = OsString>) -> Vec<OsString> {
    let mut iterador = args.into_iter();
    let Some(programa) = iterador.next() else {
        return Vec::new();
    };
    let mut normalizacao = NormalizacaoCli::iniciar(programa);
    for argumento in iterador {
        normalizacao.registrar(argumento);
    }
    normalizacao.montar()
}

/// Avalia uma expressão recebida por argumento ou stdin sem abrir a TUI.
pub fn executar_modo_direto(argumentos: &ArgumentosCli) -> Result<String, ErroCli> {
    let texto = resolver_texto_expressao(argumentos)?;
    let mut ambiente = AmbienteCalculo::novo();
    let grandeza = ambiente.avaliar(&Expressao::nova(texto))?;
    Ok(grandeza.como_str().to_string())
}

fn resolver_texto_expressao(argumentos: &ArgumentosCli) -> Result<String, ErroCli> {
    if !argumentos.expressao.is_empty() {
        return Ok(argumentos.expressao.join(" "));
    }
    if argumentos.avaliar_direto && io::stdin().is_terminal() {
        return Err(ErroCli::ExpressaoVazia);
    }
    ler_entrada_stdin_limitada()
}

fn ler_entrada_stdin_limitada() -> Result<String, ErroCli> {
    let mut bytes = Vec::new();
    io::stdin()
        .take(LIMITE_ENTRADA_STDIN_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|erro| ErroCli::LeituraEntrada {
            detalhe: erro.to_string(),
        })?;
    if bytes.len() > LIMITE_ENTRADA_STDIN_BYTES {
        return Err(ErroCli::EntradaStdinGrandeDemais {
            recebido_bytes: bytes.len(),
            teto_bytes: LIMITE_ENTRADA_STDIN_BYTES,
        });
    }
    String::from_utf8(bytes).map_err(|_| ErroCli::LeituraEntrada {
        detalhe: "entrada padrão não é UTF-8 válido".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    fn argumentos(partes: &[&str]) -> Vec<OsString> {
        partes.iter().map(OsString::from).collect()
    }

    #[test]
    fn normalizacao_preserva_programa_e_recolhe_flags() {
        let normalizados =
            normalizar_argumentos_cli(argumentos(&["calcli", "--eval", "-5 + 2", "--stateless"]));
        assert_eq!(
            normalizados,
            argumentos(&["calcli", "--eval", "--stateless", "--", "-5 + 2"])
        );
    }

    #[test]
    fn normalizacao_trata_separador_e_flag_longa_desconhecida() {
        assert_eq!(
            normalizar_argumentos_cli(argumentos(&["calcli", "--eval", "--", "-h", "-e"])),
            argumentos(&["calcli", "--eval", "--", "-h", "-e"])
        );
        assert_eq!(
            normalizar_argumentos_cli(argumentos(&["calcli", "--flag-inexistente"])),
            argumentos(&["calcli", "--flag-inexistente"])
        );
        assert_eq!(
            normalizar_argumentos_cli(argumentos(&["calcli", "--eval", "--1"])),
            argumentos(&["calcli", "--eval", "--", "--1"])
        );
    }

    #[test]
    fn normalizacao_suporta_stateless_antes_e_depois_da_expressao() {
        let antes =
            normalizar_argumentos_cli(argumentos(&["calcli", "--stateless", "--eval", "-5 + 2"]));
        let parseados_antes = ArgumentosCli::try_parse_from(antes).unwrap();
        assert!(parseados_antes.stateless);
        assert!(parseados_antes.avaliar_direto);
        assert_eq!(parseados_antes.expressao, ["-5 + 2"]);

        let depois =
            normalizar_argumentos_cli(argumentos(&["calcli", "--eval", "2 + 2", "--stateless"]));
        let parseados_depois = ArgumentosCli::try_parse_from(depois).unwrap();
        assert!(parseados_depois.stateless);
        assert_eq!(parseados_depois.expressao, ["2 + 2"]);
    }

    #[test]
    fn normalizacao_reconhece_flags_curtas_combinadas() {
        for flag in ["-eh", "-he", "-eV", "-ee"] {
            assert_eq!(
                normalizar_argumentos_cli(argumentos(&["calcli", flag, "-5"])),
                argumentos(&["calcli", flag, "--", "-5"]),
                "flag combinada {flag}"
            );
        }
        for expressao in ["-5", "-5 + 2", "-(2 + 3)", "-.5", "-1e-5", "--1"] {
            assert_eq!(
                normalizar_argumentos_cli(argumentos(&["calcli", "--eval", expressao])),
                argumentos(&["calcli", "--eval", "--", expressao]),
                "expressão {expressao} não pode virar flag"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn normalizacao_preserva_argumento_nao_utf8_para_erro_do_clap() {
        use std::os::unix::ffi::OsStringExt;

        let nao_utf8 = OsString::from_vec(vec![0xff]);
        let normalizados = normalizar_argumentos_cli(vec![
            OsString::from("calcli"),
            OsString::from("--eval"),
            nao_utf8.clone(),
        ]);
        assert_eq!(
            normalizados,
            vec![
                OsString::from("calcli"),
                OsString::from("--eval"),
                OsString::from("--"),
                nao_utf8,
            ]
        );
        assert!(ArgumentosCli::try_parse_from(normalizados).is_err());
    }
}
