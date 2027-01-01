use std::fmt;

const LIMITE_TRECHO_RECEBIDO: usize = 32;

/// Erros de domínio do núcleo de cálculo com contexto de entrada e esperado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroCalculo {
    ExpressaoVazia,
    SintaxeInvalida { recebido: String, esperado: String },
    DivisaoPorZero { recebido: String, esperado: String },
    LimiteExcedido { recebido: String, esperado: String },
    ErroNumerico { recebido: String, esperado: String },
}

impl ErroCalculo {
    pub(crate) fn sintaxe(recebido: impl AsRef<str>, esperado: impl Into<String>) -> Self {
        Self::SintaxeInvalida {
            recebido: sanitizar_trecho(recebido.as_ref()),
            esperado: esperado.into(),
        }
    }

    pub(crate) fn limite(recebido: impl AsRef<str>, esperado: impl Into<String>) -> Self {
        Self::LimiteExcedido {
            recebido: sanitizar_trecho(recebido.as_ref()),
            esperado: esperado.into(),
        }
    }

    pub(crate) fn numerico(recebido: impl AsRef<str>, esperado: impl Into<String>) -> Self {
        Self::ErroNumerico {
            recebido: escapar_controles(recebido.as_ref()),
            esperado: esperado.into(),
        }
    }

    pub(crate) fn divisao_por_zero() -> Self {
        Self::DivisaoPorZero {
            recebido: "0".to_string(),
            esperado: "divisor diferente de zero".to_string(),
        }
    }
}

/// Escapa caracteres de controle para impedir injeção ANSI/OSC no terminal (CWE-150).
pub(crate) fn escapar_controles(texto: &str) -> String {
    let mut saida = String::new();
    for ch in texto.chars() {
        if ch.is_control() {
            saida.extend(ch.escape_default());
        } else {
            saida.push(ch);
        }
    }
    saida
}

fn anexar_sanitizado(saida: &mut String, usados: &mut usize, ch: char) -> bool {
    let largura = if ch.is_control() {
        ch.escape_default().count()
    } else {
        1
    };
    if *usados + largura > LIMITE_TRECHO_RECEBIDO {
        return false;
    }
    if ch.is_control() {
        saida.extend(ch.escape_default());
    } else {
        saida.push(ch);
    }
    *usados += largura;
    true
}

/// Escapa controles e trunca o trecho recebido sem alocar o texto inteiro nem
/// partir uma sequência `\u{...}` ao meio.
pub(crate) fn sanitizar_trecho(texto: &str) -> String {
    let mut saida = String::with_capacity(LIMITE_TRECHO_RECEBIDO);
    let mut usados = 0usize;
    texto
        .chars()
        .map(|ch| anexar_sanitizado(&mut saida, &mut usados, ch))
        .take_while(|continuar| *continuar)
        .for_each(drop);
    saida
}

impl fmt::Display for ErroCalculo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExpressaoVazia => {
                write!(
                    f,
                    "expressão vazia: recebido '', esperado número ou operação"
                )
            }
            Self::SintaxeInvalida { recebido, esperado } => write!(
                f,
                "sintaxe inválida: recebido '{}', esperado {}",
                sanitizar_trecho(recebido),
                escapar_controles(esperado)
            ),
            Self::DivisaoPorZero { recebido, esperado } => write!(
                f,
                "divisão por zero: recebido '{}', esperado {}",
                sanitizar_trecho(recebido),
                escapar_controles(esperado)
            ),
            Self::LimiteExcedido { recebido, esperado } => write!(
                f,
                "limite excedido: recebido '{}', esperado {}",
                sanitizar_trecho(recebido),
                escapar_controles(esperado)
            ),
            Self::ErroNumerico { recebido, esperado } => write!(
                f,
                "erro numérico: recebido '{}', esperado {}",
                escapar_controles(recebido),
                escapar_controles(esperado)
            ),
        }
    }
}

impl std::error::Error for ErroCalculo {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizar_trecho_nao_parte_escape_unicode_ao_meio() {
        let texto = format!("{}\x1b", "a".repeat(30));
        assert_eq!(sanitizar_trecho(&texto), "a".repeat(30));
    }

    #[test]
    fn erro_numerico_preserva_diagnostico_interno_completo() {
        let cache = ErroCalculo::numerico("cache numérico ausente após inicialização", "cache");
        assert!(matches!(
            &cache,
            ErroCalculo::ErroNumerico { recebido, .. }
                if recebido == "cache numérico ausente após inicialização"
        ));
        assert!(
            cache
                .to_string()
                .contains("cache numérico ausente após inicialização")
        );

        let decimal =
            ErroCalculo::numerico("falha na conversão decimal: InvalidArgument", "decimal");
        assert!(matches!(
            &decimal,
            ErroCalculo::ErroNumerico { recebido, .. }
                if recebido == "falha na conversão decimal: InvalidArgument"
        ));
        assert!(
            decimal
                .to_string()
                .contains("falha na conversão decimal: InvalidArgument")
        );
    }
}
