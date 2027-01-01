use crate::acl::numerico::{CacheNumerico, NumeroReal};
use crate::erro::ErroCalculo;

/// Teto defensivo de aninhamento para evitar estouro de pilha na UI ao vivo (ADR-0001).
const PROFUNDIDADE_MAXIMA_PARENTESES: usize = 128;

/// Avalia uma expressão aritmética decimal usando descida recursiva.
pub(crate) fn avaliar_expressao(
    texto: &str,
    digitos_exibicao: usize,
    cache: &mut CacheNumerico,
) -> Result<String, ErroCalculo> {
    let recortado = texto.trim();
    if recortado.is_empty() {
        return Err(ErroCalculo::ExpressaoVazia);
    }
    let mut analisador = Analisador {
        bytes: recortado.as_bytes(),
        posicao: 0,
        profundidade: 0,
        cache,
    };
    let resultado = analisador.analisar_soma()?;
    analisador.pular_espacos();
    if analisador.posicao < analisador.bytes.len() {
        let restante = &recortado[analisador.posicao..];
        return Err(ErroCalculo::SintaxeInvalida {
            recebido: restante.to_string(),
            esperado: "operador ou fim da expressão".to_string(),
        });
    }
    resultado.formatar_decimal(digitos_exibicao, analisador.cache)
}

struct Analisador<'a> {
    bytes: &'a [u8],
    posicao: usize,
    profundidade: usize,
    cache: &'a mut CacheNumerico,
}

impl Analisador<'_> {
    fn analisar_soma(&mut self) -> Result<NumeroReal, ErroCalculo> {
        let mut acumulado = self.analisar_produto()?;
        while let Some(op) = self.consumir_operador(b"+-") {
            let direito = self.analisar_produto()?;
            acumulado = if op == b'+' {
                acumulado.somar(&direito)?
            } else {
                acumulado.subtrair(&direito)?
            };
        }
        Ok(acumulado)
    }

    fn analisar_produto(&mut self) -> Result<NumeroReal, ErroCalculo> {
        let mut acumulado = self.analisar_unario()?;
        while let Some(op) = self.consumir_operador(b"*/") {
            let direito = self.analisar_unario()?;
            acumulado = if op == b'*' {
                acumulado.multiplicar(&direito)?
            } else {
                acumulado.dividir(&direito)?
            };
        }
        Ok(acumulado)
    }

    fn analisar_unario(&mut self) -> Result<NumeroReal, ErroCalculo> {
        if let Some(op) = self.consumir_operador(b"+-") {
            let operando = self.analisar_unario()?;
            return Ok(if op == b'-' {
                operando.negar()
            } else {
                operando
            });
        }
        self.analisar_primario()
    }

    fn analisar_primario(&mut self) -> Result<NumeroReal, ErroCalculo> {
        self.pular_espacos();
        match self.bytes.get(self.posicao).copied() {
            Some(b'(') => self.analisar_parenteses(),
            Some(c) if c.is_ascii_digit() || c == b'.' => self.analisar_numero(),
            Some(c) => Err(ErroCalculo::SintaxeInvalida {
                recebido: (c as char).to_string(),
                esperado: "número ou '('".to_string(),
            }),
            None => Err(ErroCalculo::SintaxeInvalida {
                recebido: "fim da expressão".to_string(),
                esperado: "número ou '('".to_string(),
            }),
        }
    }

    fn analisar_parenteses(&mut self) -> Result<NumeroReal, ErroCalculo> {
        self.profundidade += 1;
        if self.profundidade > PROFUNDIDADE_MAXIMA_PARENTESES {
            return Err(ErroCalculo::LimiteExcedido {
                motivo: format!(
                    "aninhamento de parênteses acima de {PROFUNDIDADE_MAXIMA_PARENTESES}"
                ),
            });
        }
        self.posicao += 1;
        let valor = self.analisar_soma()?;
        self.pular_espacos();
        if self.bytes.get(self.posicao).copied() != Some(b')') {
            return Err(ErroCalculo::SintaxeInvalida {
                recebido: self.char_atual_descrito(),
                esperado: "')'".to_string(),
            });
        }
        self.posicao += 1;
        self.profundidade -= 1;
        Ok(valor)
    }

    fn analisar_numero(&mut self) -> Result<NumeroReal, ErroCalculo> {
        let inicio = self.posicao;
        self.avancar_digitos();
        if self.bytes.get(self.posicao).copied() == Some(b'.') {
            self.posicao += 1;
            self.avancar_digitos();
        }
        self.avancar_expoente_opcional()?;
        let trecho = std::str::from_utf8(&self.bytes[inicio..self.posicao]).map_err(|_| {
            ErroCalculo::SintaxeInvalida {
                recebido: "bytes inválidos".to_string(),
                esperado: "literal decimal UTF-8".to_string(),
            }
        })?;
        if trecho == "." {
            return Err(ErroCalculo::SintaxeInvalida {
                recebido: ".".to_string(),
                esperado: "dígito antes ou depois do ponto".to_string(),
            });
        }
        NumeroReal::de_decimal(trecho, self.cache)
    }

    fn avancar_expoente_opcional(&mut self) -> Result<(), ErroCalculo> {
        if !matches!(self.bytes.get(self.posicao), Some(b'e' | b'E')) {
            return Ok(());
        }
        self.posicao += 1;
        if matches!(self.bytes.get(self.posicao), Some(b'+' | b'-')) {
            self.posicao += 1;
        }
        let inicio_exp = self.posicao;
        self.avancar_digitos();
        if self.posicao == inicio_exp {
            return Err(ErroCalculo::SintaxeInvalida {
                recebido: self.char_atual_descrito(),
                esperado: "dígito no expoente".to_string(),
            });
        }
        Ok(())
    }

    fn avancar_digitos(&mut self) {
        while self.bytes.get(self.posicao).is_some_and(u8::is_ascii_digit) {
            self.posicao += 1;
        }
    }

    fn consumir_operador(&mut self, permitidos: &[u8]) -> Option<u8> {
        self.pular_espacos();
        let atual = self.bytes.get(self.posicao).copied()?;
        if permitidos.contains(&atual) {
            self.posicao += 1;
            return Some(atual);
        }
        None
    }

    fn pular_espacos(&mut self) {
        while self
            .bytes
            .get(self.posicao)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.posicao += 1;
        }
    }

    fn char_atual_descrito(&self) -> String {
        self.bytes.get(self.posicao).map_or_else(
            || "fim da expressão".to_string(),
            |&c| (c as char).to_string(),
        )
    }
}
