use std::fmt;

/// Teto defensivo de leitura de arquivo de sessão antes do parse (ADR-0001).
pub const LIMITE_ARQUIVO_SESSAO_BYTES: u64 = 5 * 1024 * 1024;

/// Preferências persistíveis do usuário (dono exclusivo: `calcli-sessao`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preferencias {
    pub digitos_significativos: usize,
}

impl Default for Preferencias {
    fn default() -> Self {
        Self {
            digitos_significativos: 50,
        }
    }
}

/// Entrada canônica de histórico independente da AST de `calcli-calculo`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistroHistorico {
    pub expressao: String,
    pub resultado: String,
}

/// Histórico em memória da sessão atual.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct HistoricoSessao {
    registros: Vec<RegistroHistorico>,
}

impl HistoricoSessao {
    pub fn registrar(&mut self, expressao: impl Into<String>, resultado: impl Into<String>) {
        self.registros.push(RegistroHistorico {
            expressao: expressao.into(),
            resultado: resultado.into(),
        });
    }

    pub fn registros(&self) -> &[RegistroHistorico] {
        &self.registros
    }
}

/// Erros de persistência e validação do contexto de sessão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroSessao {
    ArquivoGrandeDemais {
        recebido_bytes: u64,
        teto_bytes: u64,
    },
}

impl fmt::Display for ErroSessao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ArquivoGrandeDemais {
                recebido_bytes,
                teto_bytes,
            } => write!(
                f,
                "arquivo de sessão excede o limite: recebido {recebido_bytes} bytes, máximo {teto_bytes} bytes"
            ),
        }
    }
}

impl std::error::Error for ErroSessao {}

/// Recusa arquivos de sessão acima de 5 MB antes de qualquer leitura/parse (ADR-0001).
pub fn validar_tamanho_arquivo_sessao(tamanho_bytes: u64) -> Result<(), ErroSessao> {
    if tamanho_bytes > LIMITE_ARQUIVO_SESSAO_BYTES {
        return Err(ErroSessao::ArquivoGrandeDemais {
            recebido_bytes: tamanho_bytes,
            teto_bytes: LIMITE_ARQUIVO_SESSAO_BYTES,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recusa_arquivo_sessao_acima_do_limite() {
        let acima = LIMITE_ARQUIVO_SESSAO_BYTES + 1;
        assert_eq!(
            validar_tamanho_arquivo_sessao(acima),
            Err(ErroSessao::ArquivoGrandeDemais {
                recebido_bytes: acima,
                teto_bytes: LIMITE_ARQUIVO_SESSAO_BYTES,
            })
        );
    }

    #[test]
    fn aceita_arquivo_sessao_no_limite() {
        assert_eq!(
            validar_tamanho_arquivo_sessao(LIMITE_ARQUIVO_SESSAO_BYTES),
            Ok(())
        );
    }
}
