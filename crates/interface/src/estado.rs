use calcli_calculo::{AmbienteCalculo, ErroCalculo, Expressao};
use calcli_sessao::HistoricoSessao;

/// Teto defensivo do buffer de entrada da TUI — ADR-0001.
pub const LIMITE_ENTRADA_TELA_BYTES: usize = 16 * 1024;

/// Painel lateral toggleável previsto para o layout estilo SpeedCrunch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PainelLateral {
    #[default]
    Oculto,
    Variaveis,
    Constantes,
    Funcoes,
}

/// Estado puro da tela interativa, desacoplado do backend de terminal (ADR-0001).
#[derive(Debug)]
pub struct EstadoTela {
    pub entrada: String,
    pub entrada_excedida: bool,
    pub preview: Result<String, ErroCalculo>,
    pub historico: HistoricoSessao,
    pub painel_lateral: PainelLateral,
    pub encerrar: bool,
    ambiente: AmbienteCalculo,
}

fn erro_limite_entrada() -> ErroCalculo {
    ErroCalculo::LimiteExcedido {
        recebido: format!("entrada acima de {LIMITE_ENTRADA_TELA_BYTES} bytes"),
        esperado: format!("entrada com até {LIMITE_ENTRADA_TELA_BYTES} bytes"),
    }
}

impl Default for EstadoTela {
    fn default() -> Self {
        Self::novo()
    }
}

impl EstadoTela {
    pub fn novo() -> Self {
        Self {
            entrada: String::new(),
            entrada_excedida: false,
            preview: Ok(String::new()),
            historico: HistoricoSessao::default(),
            painel_lateral: PainelLateral::Oculto,
            encerrar: false,
            ambiente: AmbienteCalculo::novo(),
        }
    }

    pub fn inserir_caractere(&mut self, ch: char) {
        self.inserir_caractere_sem_preview(ch);
        self.atualizar_preview();
    }

    pub(crate) fn inserir_caractere_sem_preview(&mut self, ch: char) -> bool {
        if ch.is_control() {
            return false;
        }
        if self.entrada_excedida || self.entrada.len() + ch.len_utf8() > LIMITE_ENTRADA_TELA_BYTES {
            self.entrada_excedida = true;
            self.preview = Err(erro_limite_entrada());
            return false;
        }
        self.entrada.push(ch);
        true
    }

    pub fn inserir_texto(&mut self, texto: &str) {
        self.inserir_texto_sem_preview(texto);
        self.atualizar_preview();
    }

    pub(crate) fn inserir_texto_sem_preview(&mut self, texto: &str) -> bool {
        let mut alterou = false;
        let mut em_quebra_linha = false;
        for ch in texto.chars() {
            if self.entrada_excedida {
                break;
            }
            alterou |= self.avancar_caractere_texto(ch, &mut em_quebra_linha);
        }
        alterou
    }

    fn avancar_caractere_texto(&mut self, ch: char, em_quebra_linha: &mut bool) -> bool {
        if matches!(ch, '\r' | '\n') {
            if *em_quebra_linha {
                return false;
            }
            *em_quebra_linha = true;
            return self.inserir_caractere_sem_preview(' ');
        }
        *em_quebra_linha = false;
        self.inserir_caractere_sem_preview(ch)
    }

    pub fn apagar_caractere(&mut self) {
        self.apagar_caractere_sem_preview();
        self.atualizar_preview();
    }

    pub(crate) fn apagar_caractere_sem_preview(&mut self) -> bool {
        if self.entrada_excedida {
            self.entrada_excedida = false;
            self.entrada.pop();
            return true;
        }
        self.entrada.pop().is_some()
    }

    pub fn confirmar_expressao(&mut self) {
        if self.entrada_excedida {
            self.preview = Err(erro_limite_entrada());
            return;
        }
        if self.entrada.trim().is_empty() {
            return;
        }
        let texto = self.entrada.clone();
        let resultado = self
            .ambiente
            .avaliar(&Expressao::nova(texto.as_str()))
            .map(|grandeza| grandeza.como_str().to_string());
        self.aplicar_confirmacao(&texto, resultado);
    }

    pub(crate) fn aplicar_confirmacao(
        &mut self,
        texto: &str,
        resultado: Result<String, ErroCalculo>,
    ) {
        let valor = match resultado {
            Ok(valor) => valor,
            Err(erro) => {
                self.preview = Err(erro);
                return;
            }
        };
        self.historico.registrar(texto.to_string(), valor);
        if self.entrada == texto {
            self.entrada.clear();
        }
        self.preview = Ok(String::new());
    }

    pub(crate) fn registrar_confirmacao(&mut self, texto: &str, valor: String) {
        self.historico.registrar(texto.to_string(), valor);
    }

    pub(crate) fn restaurar_confirmacao_com_erro(&mut self, texto: &str, erro: ErroCalculo) {
        if !self.entrada.is_empty() || self.entrada_excedida {
            return;
        }
        self.entrada = texto.to_string();
        self.preview = Err(erro);
    }

    pub fn aplicar_resultado_preview(&mut self, resultado: Result<String, ErroCalculo>) {
        if !self.entrada_excedida {
            self.preview = resultado;
        }
    }

    pub fn alternar_painel(&mut self, alvo: PainelLateral) {
        self.painel_lateral = if self.painel_lateral == alvo {
            PainelLateral::Oculto
        } else {
            alvo
        };
    }

    pub fn solicitar_saida(&mut self) {
        self.encerrar = true;
    }

    fn atualizar_preview(&mut self) {
        if self.entrada_excedida {
            self.preview = Err(erro_limite_entrada());
            return;
        }
        if self.entrada.trim().is_empty() {
            self.preview = Ok(String::new());
            return;
        }
        let expressao = Expressao::nova(self.entrada.as_str());
        self.preview = self
            .ambiente
            .avaliar(&expressao)
            .map(|grandeza| grandeza.como_str().to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserir_caractere_atualiza_entrada_e_preview() {
        let mut estado = EstadoTela::novo();
        estado.inserir_caractere('4');
        assert_eq!(estado.entrada, "4");
        assert_eq!(estado.preview, Ok("4".to_string()));
        estado.inserir_caractere('2');
        assert_eq!(estado.entrada, "42");
        assert_eq!(estado.preview, Ok("42".to_string()));
    }

    #[test]
    fn inserir_texto_atualiza_preview_decimal() {
        let mut estado = EstadoTela::novo();
        estado.inserir_texto("0.1 + 0.2");
        assert_eq!(estado.entrada, "0.1 + 0.2");
        assert_eq!(estado.preview, Ok("0.3".to_string()));
    }

    #[test]
    fn apagar_caractere_recalcula_preview() {
        let mut estado = EstadoTela::novo();
        estado.inserir_texto("12");
        estado.apagar_caractere();
        assert_eq!(estado.entrada, "1");
        assert_eq!(estado.preview, Ok("1".to_string()));
        estado.apagar_caractere();
        assert_eq!(estado.entrada, "");
        assert_eq!(estado.preview, Ok(String::new()));
    }

    #[test]
    fn inserir_respeita_teto_de_bytes_da_entrada() {
        let mut estado = EstadoTela::novo();
        let excesso = "x".repeat(LIMITE_ENTRADA_TELA_BYTES + 100);
        estado.inserir_texto(&excesso);
        assert_eq!(estado.entrada.len(), LIMITE_ENTRADA_TELA_BYTES);
        assert!(estado.entrada_excedida);
    }

    #[test]
    fn colar_excedente_nao_avalia_prefixo_truncado() {
        let mut estado = EstadoTela::novo();
        let excesso = format!("{}{}", "1+".repeat(8191), "10+999");
        estado.inserir_texto(&excesso);
        assert!(estado.entrada_excedida);
        assert!(estado.preview.is_err());
        assert_ne!(estado.preview, Ok("8201".to_string()));
        estado.confirmar_expressao();
        assert!(estado.historico.registros().is_empty());
        assert!(estado.preview.is_err());
    }

    #[test]
    fn limite_rejeita_unicode_e_respeita_fail_closed() {
        let mut estado = EstadoTela::novo();
        estado.entrada = "1".repeat(LIMITE_ENTRADA_TELA_BYTES - 2);
        estado.inserir_caractere('€');
        assert!(estado.entrada_excedida);
        assert!(!estado.entrada.contains('€'));
        estado.inserir_caractere('5');
        assert!(!estado.entrada.ends_with('5'));
        assert!(estado.preview.is_err());
    }

    #[test]
    fn apagar_depois_de_excesso_limpa_flag_e_permite_editar() {
        let mut estado = EstadoTela::novo();
        estado.entrada = "1".repeat(LIMITE_ENTRADA_TELA_BYTES - 1);
        estado.inserir_caractere('2');
        estado.inserir_caractere('3');
        assert!(estado.entrada_excedida);
        assert_eq!(estado.entrada.len(), LIMITE_ENTRADA_TELA_BYTES);
        estado.apagar_caractere();
        assert!(!estado.entrada_excedida);
        estado.inserir_caractere('4');
        assert!(estado.entrada.ends_with('4'));
    }

    #[test]
    fn confirmar_sucesso_registra_historico_e_limpa_entrada() {
        let mut estado = EstadoTela::novo();
        estado.inserir_texto("2 + 2");
        estado.confirmar_expressao();
        assert_eq!(estado.entrada, "");
        assert_eq!(estado.preview, Ok(String::new()));
        assert_eq!(estado.historico.registros().len(), 1);
        let registro = &estado.historico.registros()[0];
        assert_eq!(registro.expressao, "2 + 2");
        assert_eq!(registro.resultado, "4");
    }

    #[test]
    fn confirmar_entrada_vazia_e_noop() {
        let mut estado = EstadoTela::novo();
        estado.inserir_texto("   ");
        estado.confirmar_expressao();
        assert_eq!(estado.entrada, "   ");
        assert!(estado.historico.registros().is_empty());
    }

    #[test]
    fn confirmar_erro_mantem_entrada_e_exibe_erro_no_preview() {
        let mut estado = EstadoTela::novo();
        estado.inserir_texto("1 / 0");
        estado.confirmar_expressao();
        assert_eq!(estado.entrada, "1 / 0");
        assert!(matches!(
            estado.preview,
            Err(ErroCalculo::DivisaoPorZero { .. })
        ));
        assert!(estado.historico.registros().is_empty());
    }

    #[test]
    fn alternar_painel_liga_troca_e_oculta() {
        let mut estado = EstadoTela::novo();
        assert_eq!(estado.painel_lateral, PainelLateral::Oculto);
        estado.alternar_painel(PainelLateral::Variaveis);
        assert_eq!(estado.painel_lateral, PainelLateral::Variaveis);
        estado.alternar_painel(PainelLateral::Constantes);
        assert_eq!(estado.painel_lateral, PainelLateral::Constantes);
        estado.alternar_painel(PainelLateral::Constantes);
        assert_eq!(estado.painel_lateral, PainelLateral::Oculto);
    }

    #[test]
    fn solicitar_saida_marca_encerrar() {
        let mut estado = EstadoTela::novo();
        assert!(!estado.encerrar);
        estado.solicitar_saida();
        assert!(estado.encerrar);
    }

    #[test]
    fn inserir_texto_converte_quebras_de_linha_em_espaco_unico() {
        let casos = [
            ("10\n20", "10 20"),
            ("10\r\n20", "10 20"),
            ("10\r20", "10 20"),
            ("2 +\n\n2", "2 + 2"),
            ("2 +\r\n\r\n2", "2 + 2"),
        ];
        for (entrada, esperado) in casos {
            let mut estado = EstadoTela::novo();
            estado.inserir_texto(entrada);
            assert_eq!(estado.entrada, esperado, "entrada {entrada:?}");
        }

        let mut soma = EstadoTela::novo();
        soma.inserir_texto("2 +\n\n2");
        assert_eq!(soma.entrada, "2 + 2");
        assert_eq!(soma.preview, Ok("4".to_string()));

        let mut controle = EstadoTela::novo();
        controle.inserir_texto("1\x1b+1");
        assert_eq!(controle.entrada, "1+1");
    }
}
