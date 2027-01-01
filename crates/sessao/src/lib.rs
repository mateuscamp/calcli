use std::collections::VecDeque;
use std::fmt;

/// Teto defensivo de leitura de arquivo de sessão antes do parse (ADR-0001).
pub const LIMITE_ARQUIVO_SESSAO_BYTES: u64 = 5 * 1024 * 1024;
/// Capacidade máxima do histórico em memória da sessão, descartando os mais antigos — ADR-0001.
pub const LIMITE_REGISTROS_HISTORICO: usize = 10_000;
/// Teto de bytes em memória do histórico, com margem abaixo de `LIMITE_ARQUIVO_SESSAO_BYTES` (ADR-0001).
pub const LIMITE_BYTES_HISTORICO: usize = 4 * 1024 * 1024;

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
    registros: VecDeque<RegistroHistorico>,
    total_bytes: usize,
}

impl HistoricoSessao {
    pub fn registrar(&mut self, expressao: impl Into<String>, resultado: impl Into<String>) {
        let registro = RegistroHistorico {
            expressao: expressao.into(),
            resultado: resultado.into(),
        };
        let tamanho_novo = tamanho_registro(&registro);
        if tamanho_novo > LIMITE_BYTES_HISTORICO {
            return;
        }
        self.descartar_excedentes(tamanho_novo);
        self.total_bytes = self.total_bytes.saturating_add(tamanho_novo);
        self.registros.push_back(registro);
    }

    fn descartar_excedentes(&mut self, tamanho_novo: usize) {
        while self.registros.len() >= LIMITE_REGISTROS_HISTORICO
            || self.total_bytes.saturating_add(tamanho_novo) > LIMITE_BYTES_HISTORICO
        {
            let Some(antigo) = self.registros.pop_front() else {
                break;
            };
            self.total_bytes = self.total_bytes.saturating_sub(tamanho_registro(&antigo));
        }
    }

    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn registros(&self) -> &VecDeque<RegistroHistorico> {
        &self.registros
    }
}

fn tamanho_registro(registro: &RegistroHistorico) -> usize {
    registro
        .expressao
        .len()
        .saturating_add(registro.resultado.len())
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

    #[test]
    fn historico_descarta_os_registros_mais_antigos_acima_do_teto() {
        let mut historico = HistoricoSessao::default();
        for indice in 0..=LIMITE_REGISTROS_HISTORICO {
            historico.registrar(format!("{indice}"), format!("{indice}"));
        }
        assert_eq!(historico.registros().len(), LIMITE_REGISTROS_HISTORICO);
        assert_eq!(historico.registros()[0].expressao, "1");
        assert_eq!(
            historico.registros()[LIMITE_REGISTROS_HISTORICO - 1].expressao,
            LIMITE_REGISTROS_HISTORICO.to_string()
        );
    }

    #[test]
    fn historico_descarta_antigos_ao_atingir_teto_de_bytes() {
        let mut historico = HistoricoSessao::default();
        let sufixo_expressao = "x".repeat(8 * 1024 - 3);
        let mut resultado = String::from("2");
        resultado.push_str(&"y".repeat(8 * 1024 - 1));
        for indice in 0..400 {
            let expressao = format!("{indice:03}{sufixo_expressao}");
            historico.registrar(expressao, resultado.clone());
            assert_eq!(
                historico.registros().back().unwrap().expressao.len(),
                8 * 1024
            );
        }
        assert!(historico.total_bytes() <= LIMITE_BYTES_HISTORICO);
        assert!((historico.total_bytes() as u64) < LIMITE_ARQUIVO_SESSAO_BYTES);
        assert!(historico.registros().len() < 400);
        assert_eq!(historico.registros().back().unwrap().expressao[..3], *"399");
    }

    #[test]
    fn historico_recusa_registro_individual_maior_que_teto_de_bytes() {
        let mut historico = HistoricoSessao::default();
        historico.registrar("1+1", "2");
        let gigante = "z".repeat(LIMITE_BYTES_HISTORICO + 1);
        historico.registrar(gigante, "");
        assert_eq!(historico.registros().len(), 1);
        assert_eq!(historico.registros()[0].expressao, "1+1");
        assert_eq!(historico.registros()[0].resultado, "2");
        assert_eq!(historico.total_bytes(), 4);
    }
}
