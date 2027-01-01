use std::fmt;

/// Erros de domínio do núcleo de cálculo com contexto de entrada e esperado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroCalculo {
    ExpressaoVazia,
    SintaxeInvalida { recebido: String, esperado: String },
    DivisaoPorZero,
    LimiteExcedido { motivo: String },
    ErroNumerico { detalhe: String },
}

impl fmt::Display for ErroCalculo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExpressaoVazia => write!(f, "expressão vazia; esperado número ou operação"),
            Self::SintaxeInvalida { recebido, esperado } => {
                write!(
                    f,
                    "sintaxe inválida: recebido '{recebido}', esperado {esperado}"
                )
            }
            Self::DivisaoPorZero => write!(f, "divisão por zero não permitida"),
            Self::LimiteExcedido { motivo } => write!(f, "limite excedido: {motivo}"),
            Self::ErroNumerico { detalhe } => write!(f, "erro numérico: {detalhe}"),
        }
    }
}

impl std::error::Error for ErroCalculo {}
