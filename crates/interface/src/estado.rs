use calcli_calculo::{AmbienteCalculo, ErroCalculo, Expressao};
use calcli_sessao::HistoricoSessao;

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
    pub preview: Result<String, ErroCalculo>,
    pub historico: HistoricoSessao,
    pub painel_lateral: PainelLateral,
    pub encerrar: bool,
    ambiente: AmbienteCalculo,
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
            preview: Ok(String::new()),
            historico: HistoricoSessao::default(),
            painel_lateral: PainelLateral::Oculto,
            encerrar: false,
            ambiente: AmbienteCalculo::novo(),
        }
    }

    pub fn inserir_caractere(&mut self, ch: char) {
        self.entrada.push(ch);
        self.atualizar_preview();
    }

    pub fn inserir_texto(&mut self, texto: &str) {
        self.entrada.push_str(texto);
        self.atualizar_preview();
    }

    pub fn apagar_caractere(&mut self) {
        self.entrada.pop();
        self.atualizar_preview();
    }

    pub fn confirmar_expressao(&mut self) {
        if self.entrada.trim().is_empty() {
            return;
        }
        let expressao = Expressao::nova(self.entrada.clone());
        match self.ambiente.avaliar(&expressao) {
            Ok(grandeza) => {
                self.historico
                    .registrar(self.entrada.clone(), grandeza.como_str());
                self.entrada.clear();
                self.preview = Ok(String::new());
            }
            Err(erro) => {
                self.preview = Err(erro);
            }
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
