mod acl;
mod avaliador;
mod erro;

use std::fmt;

pub use erro::ErroCalculo;

/// Expressão textual submetida ao núcleo de cálculo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expressao {
    texto: String,
}

impl Expressao {
    pub fn nova(texto: impl Into<String>) -> Self {
        Self {
            texto: texto.into(),
        }
    }

    pub fn como_str(&self) -> &str {
        &self.texto
    }
}

/// Resultado formatado de uma avaliação no núcleo de cálculo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grandeza {
    valor_formatado: String,
}

impl Grandeza {
    pub fn como_str(&self) -> &str {
        &self.valor_formatado
    }
}

impl fmt::Display for Grandeza {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.valor_formatado)
    }
}

/// Estado isolado de avaliação; sem I/O de disco, rede ou terminal (ADR-0001).
#[derive(Debug, Default)]
pub struct AmbienteCalculo {
    digitos_exibicao: usize,
    cache: acl::numerico::CacheNumerico,
}

impl AmbienteCalculo {
    pub fn novo() -> Self {
        Self {
            digitos_exibicao: acl::numerico::PRECISAO_EXIBICAO_PADRAO,
            cache: acl::numerico::CacheNumerico::default(),
        }
    }

    pub fn avaliar(&mut self, expressao: &Expressao) -> Result<Grandeza, ErroCalculo> {
        let valor_formatado = avaliador::avaliar_expressao(
            expressao.como_str(),
            self.digitos_exibicao,
            &mut self.cache,
        )?;
        Ok(Grandeza { valor_formatado })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn avaliar(texto: &str) -> Result<String, ErroCalculo> {
        let mut ambiente = AmbienteCalculo::novo();
        ambiente
            .avaliar(&Expressao::nova(texto))
            .map(|g| g.como_str().to_string())
    }

    #[test]
    fn soma_decimal_evita_erro_binario_ponto_flutuante() {
        assert_eq!(avaliar("0.1 + 0.2"), Ok("0.3".to_string()));
    }

    #[test]
    fn divisao_mantem_cinquenta_digitos_significativos() {
        assert_eq!(
            avaliar("1 / 3"),
            Ok("0.33333333333333333333333333333333333333333333333333".to_string())
        );
    }

    #[test]
    fn divisao_por_zero_retorna_erro_de_dominio() {
        assert_eq!(avaliar("1 / 0"), Err(ErroCalculo::DivisaoPorZero));
    }

    #[test]
    fn aninhamento_acima_do_limite_e_recusado() {
        let abre = "(".repeat(129);
        let fecha = ")".repeat(129);
        let expr = format!("{abre}1{fecha}");
        assert!(matches!(
            avaliar(&expr),
            Err(ErroCalculo::LimiteExcedido { .. })
        ));
    }

    #[test]
    fn precedencia_e_parenteses_calculam_corretamente() {
        assert_eq!(avaliar("2 + 3 * 4"), Ok("14".to_string()));
        assert_eq!(avaliar("(2 + 3) * 4"), Ok("20".to_string()));
        assert_eq!(avaliar("-5 + 8 / 2"), Ok("-1".to_string()));
    }

    #[test]
    fn expressao_vazia_retorna_erro() {
        assert_eq!(avaliar("   "), Err(ErroCalculo::ExpressaoVazia));
    }
}
