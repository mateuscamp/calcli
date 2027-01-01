mod acl;
mod avaliador;
mod erro;

use std::fmt;

pub use avaliador::{
    LIMITE_COMPRIMENTO_EXPRESSAO_BYTES, LIMITE_DIGITOS_LITERAL, LIMITE_EXPOENTE_DECIMAL,
};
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
#[derive(Debug)]
pub struct AmbienteCalculo {
    digitos_exibicao: usize,
    cache: acl::numerico::CacheNumerico,
}

impl Default for AmbienteCalculo {
    fn default() -> Self {
        Self::novo()
    }
}

impl AmbienteCalculo {
    pub fn novo() -> Self {
        Self {
            digitos_exibicao: acl::numerico::PRECISAO_EXIBICAO_PADRAO,
            cache: acl::numerico::CacheNumerico::default(),
        }
    }

    pub fn avaliar(&mut self, expressao: &Expressao) -> Result<Grandeza, ErroCalculo> {
        self.avaliar_cancelavel(expressao, &|| false)
    }

    pub fn avaliar_cancelavel(
        &mut self,
        expressao: &Expressao,
        deve_cancelar: &dyn Fn() -> bool,
    ) -> Result<Grandeza, ErroCalculo> {
        let valor_formatado = avaliador::avaliar_expressao(
            expressao.como_str(),
            self.digitos_exibicao,
            &mut self.cache,
            deve_cancelar,
        )?;
        Ok(Grandeza { valor_formatado })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::time::{Duration, Instant};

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
        assert!(matches!(
            avaliar("1 / 0"),
            Err(ErroCalculo::DivisaoPorZero { .. })
        ));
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

    #[test]
    fn entradas_explosivas_falham_com_limite_excedido_em_menos_de_50_ms() {
        let casos = [
            ("1e-999999999".to_string(), "expoente -999999999"),
            ("1e-650000000".to_string(), "expoente -650000000"),
            ("1".repeat(2000), "literal com 2000 dígitos"),
            (
                format!("1 + {}", "1".repeat(16 * 1024)),
                "expressão > 16 KB",
            ),
        ];
        for (expressao, descricao) in casos {
            let inicio = Instant::now();
            let resultado = avaliar(&expressao);
            let decorrido = inicio.elapsed();
            let ErroCalculo::LimiteExcedido { recebido, esperado } = resultado
                .as_ref()
                .err()
                .cloned()
                .unwrap_or_else(|| panic!("esperava LimiteExcedido em {descricao}"))
            else {
                panic!("esperava LimiteExcedido em {descricao}, recebido {resultado:?}");
            };
            assert!(!recebido.is_empty());
            assert!(!esperado.is_empty());
            assert!(
                decorrido < Duration::from_millis(50),
                "{descricao} levou {decorrido:?}"
            );
        }
    }

    #[test]
    fn avaliar_cancelavel_aborta_quando_cancelado() {
        let mut ambiente = AmbienteCalculo::novo();
        let resultado = ambiente.avaliar_cancelavel(&Expressao::nova("1 + 1"), &|| true);
        assert!(matches!(resultado, Err(ErroCalculo::LimiteExcedido { .. })));
    }

    #[test]
    fn avaliar_cancelavel_aborta_no_meio_da_avaliacao() {
        let mut ambiente = AmbienteCalculo::novo();
        let chamadas = Cell::new(0usize);
        let deve_cancelar = || {
            let atual = chamadas.get() + 1;
            chamadas.set(atual);
            atual == 3
        };
        let resultado = ambiente.avaliar_cancelavel(&Expressao::nova("1 + 2"), &deve_cancelar);
        assert!(matches!(resultado, Err(ErroCalculo::LimiteExcedido { .. })));
        assert_eq!(chamadas.get(), 3);
    }

    #[test]
    fn unario_encadeado_acima_de_128_e_recusado_sem_estouro_de_pilha() {
        for quantidade in [129usize, 200] {
            let expresao = format!("{}1", "-".repeat(quantidade));
            assert!(
                matches!(avaliar(&expresao), Err(ErroCalculo::LimiteExcedido { .. })),
                "esperava LimiteExcedido para {quantidade} sinais unários"
            );
        }
    }

    #[test]
    fn profundidade_compartilhada_entre_parenteses_e_unarios() {
        let aninhado = format!("{}{}1{}", "(".repeat(128), "-".repeat(128), ")".repeat(128));
        assert!(matches!(
            avaliar(&aninhado),
            Err(ErroCalculo::LimiteExcedido { .. })
        ));

        let alternado = format!("{}1{}", "-(".repeat(65), ")".repeat(65));
        assert!(matches!(
            avaliar(&alternado),
            Err(ErroCalculo::LimiteExcedido { .. })
        ));
    }

    #[test]
    fn default_usa_precisao_padrao_e_avalia_dois() {
        let mut ambiente = AmbienteCalculo::default();
        let terco = ambiente
            .avaliar(&Expressao::nova("1 / 3"))
            .map(|g| g.como_str().to_string());
        assert_eq!(
            terco,
            Ok("0.33333333333333333333333333333333333333333333333333".to_string())
        );
        let dois = ambiente
            .avaliar(&Expressao::nova("2"))
            .map(|g| g.como_str().to_string());
        assert_eq!(dois, Ok("2".to_string()));
    }

    #[test]
    fn erro_de_sintaxe_escapa_controles_e_trunca_trecho() {
        let entrada = "1 \x1b]52;c;dGVzdA==\x07";
        let erro = avaliar(entrada).unwrap_err();
        let ErroCalculo::SintaxeInvalida { recebido, .. } = &erro else {
            panic!("esperava SintaxeInvalida, recebido {erro:?}");
        };
        assert!(!recebido.contains('\x1b'));
        assert!(!recebido.contains('\x07'));
        let texto_erro = erro.to_string();
        assert!(!texto_erro.contains('\x1b'));
        assert!(!texto_erro.contains('\x07'));

        let longo = format!("1 {}", "x".repeat(100));
        let ErroCalculo::SintaxeInvalida { recebido, .. } = avaliar(&longo).unwrap_err() else {
            panic!("esperava SintaxeInvalida para trecho longo");
        };
        assert_eq!(recebido.chars().count(), 32);
    }

    #[test]
    fn caractere_utf8_invalido_aparece_inteiro_na_mensagem() {
        assert!(matches!(
            avaliar("π"),
            Err(ErroCalculo::SintaxeInvalida { recebido, .. }) if recebido == "π"
        ));
        assert!(matches!(
            avaliar("(1π)"),
            Err(ErroCalculo::SintaxeInvalida { recebido, .. }) if recebido == "π"
        ));
    }

    #[test]
    fn literal_com_ponto_sem_digitos_antes_do_expoente_e_sintaxe_invalida() {
        assert!(matches!(
            avaliar(".e1"),
            Err(ErroCalculo::SintaxeInvalida { .. })
        ));
        assert!(matches!(
            avaliar(".E+2"),
            Err(ErroCalculo::SintaxeInvalida { .. })
        ));
    }

    #[test]
    fn erros_de_dominio_carregam_recebido_e_esperado() {
        let erro = avaliar("1 / 0").unwrap_err();
        let ErroCalculo::DivisaoPorZero { recebido, esperado } = &erro else {
            panic!("esperava DivisaoPorZero, recebido {erro:?}");
        };
        assert_eq!(recebido, "0");
        assert!(esperado.contains("divisor"));
        let vazio = ErroCalculo::ExpressaoVazia.to_string();
        assert!(vazio.contains("recebido ''"));
        assert!(vazio.contains("esperado"));
    }
}
