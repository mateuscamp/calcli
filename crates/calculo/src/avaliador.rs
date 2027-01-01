use crate::acl::numerico::{CacheNumerico, NumeroReal};
use crate::erro::ErroCalculo;

/// Teto defensivo compartilhado de profundidade de AST (parênteses e unários) — ADR-0001.
pub(crate) const LIMITE_PROFUNDIDADE_AST: usize = 128;
/// Teto de bytes da expressão antes do parser para evitar DoS de CPU/RAM — ADR-0001.
pub const LIMITE_COMPRIMENTO_EXPRESSAO_BYTES: usize = 16 * 1024;
/// Teto de dígitos da mantissa de um literal decimal — ADR-0001.
pub const LIMITE_DIGITOS_LITERAL: usize = 1024;
/// Teto absoluto do expoente decimal textual antes de chamar o motor numérico — ADR-0001.
pub const LIMITE_EXPOENTE_DECIMAL: i32 = 100_000;

/// Avalia uma expressão aritmética decimal usando descida recursiva.
pub(crate) fn avaliar_expressao(
    texto: &str,
    digitos_exibicao: usize,
    cache: &mut CacheNumerico,
    deve_cancelar: &dyn Fn() -> bool,
) -> Result<String, ErroCalculo> {
    let recortado = validar_entrada_avaliacao(texto, deve_cancelar)?;
    let mut analisador = Analisador {
        texto: recortado,
        bytes: recortado.as_bytes(),
        posicao: 0,
        profundidade: 0,
        cache,
        deve_cancelar,
    };
    let resultado = analisador.analisar_soma()?;
    analisador.pular_espacos();
    if analisador.posicao < analisador.bytes.len() {
        let restante = analisador
            .texto
            .get(analisador.posicao..)
            .unwrap_or("bytes inválidos");
        return Err(ErroCalculo::sintaxe(
            restante,
            "operador ou fim da expressão",
        ));
    }
    analisador.verificar_cancelamento()?;
    resultado.formatar_decimal(digitos_exibicao, analisador.cache)
}

fn validar_entrada_avaliacao<'a>(
    texto: &'a str,
    deve_cancelar: &dyn Fn() -> bool,
) -> Result<&'a str, ErroCalculo> {
    if texto.len() > LIMITE_COMPRIMENTO_EXPRESSAO_BYTES {
        return Err(ErroCalculo::limite(
            format!("{} bytes", texto.len()),
            format!("expressão com até {LIMITE_COMPRIMENTO_EXPRESSAO_BYTES} bytes"),
        ));
    }
    if deve_cancelar() {
        return Err(ErroCalculo::limite(
            "cancelamento solicitado",
            "avaliação concluída em até 100 ms",
        ));
    }
    let recortado = texto.trim();
    if recortado.is_empty() {
        return Err(ErroCalculo::ExpressaoVazia);
    }
    Ok(recortado)
}

struct Analisador<'a, 'b> {
    texto: &'a str,
    bytes: &'a [u8],
    posicao: usize,
    profundidade: usize,
    cache: &'b mut CacheNumerico,
    deve_cancelar: &'b dyn Fn() -> bool,
}

impl Analisador<'_, '_> {
    fn analisar_soma(&mut self) -> Result<NumeroReal, ErroCalculo> {
        self.verificar_cancelamento()?;
        let mut acumulado = self.analisar_produto()?;
        while let Some(op) = self.consumir_operador(b"+-") {
            self.verificar_cancelamento()?;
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
        self.verificar_cancelamento()?;
        let mut acumulado = self.analisar_unario()?;
        while let Some(op) = self.consumir_operador(b"*/") {
            self.verificar_cancelamento()?;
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
        let mut negar = false;
        let mut operadores = 0usize;
        while let Some(op) = self.consumir_operador(b"+-") {
            self.verificar_cancelamento()?;
            operadores += 1;
            if self.profundidade + operadores > LIMITE_PROFUNDIDADE_AST {
                return Err(ErroCalculo::limite(
                    format!("{} operadores unários", self.profundidade + operadores),
                    format!("até {LIMITE_PROFUNDIDADE_AST} níveis de AST"),
                ));
            }
            if op == b'-' {
                negar = !negar;
            }
        }
        self.profundidade += operadores;
        let resultado = self.analisar_primario();
        self.profundidade -= operadores;
        let operando = resultado?;
        Ok(if negar { operando.negar() } else { operando })
    }

    fn analisar_primario(&mut self) -> Result<NumeroReal, ErroCalculo> {
        self.verificar_cancelamento()?;
        self.pular_espacos();
        match self.proximo_char() {
            Some('(') => self.analisar_parenteses(),
            Some(c) if c.is_ascii_digit() || c == '.' => self.analisar_numero(),
            Some(c) => Err(ErroCalculo::sintaxe(c.to_string(), "número ou '('")),
            None => Err(ErroCalculo::sintaxe("fim da expressão", "número ou '('")),
        }
    }

    fn analisar_parenteses(&mut self) -> Result<NumeroReal, ErroCalculo> {
        self.verificar_cancelamento()?;
        self.profundidade += 1;
        if self.profundidade > LIMITE_PROFUNDIDADE_AST {
            return Err(ErroCalculo::limite(
                format!("aninhamento acima de {LIMITE_PROFUNDIDADE_AST}"),
                format!("até {LIMITE_PROFUNDIDADE_AST} níveis de parênteses"),
            ));
        }
        self.posicao += 1;
        let valor = self.analisar_soma()?;
        self.pular_espacos();
        if self.proximo_char() != Some(')') {
            return Err(ErroCalculo::sintaxe(self.char_atual_descrito(), "')'"));
        }
        self.posicao += 1;
        self.profundidade -= 1;
        Ok(valor)
    }

    fn analisar_numero(&mut self) -> Result<NumeroReal, ErroCalculo> {
        self.verificar_cancelamento()?;
        let inicio = self.posicao;
        self.avancar_digitos();
        if self.bytes.get(self.posicao).copied() == Some(b'.') {
            self.posicao += 1;
            self.avancar_digitos();
        }
        let fim_mantissa = self.posicao;
        self.validar_mantissa(inicio, fim_mantissa)?;
        self.avancar_expoente_opcional()?;
        let trecho = self
            .texto
            .get(inicio..self.posicao)
            .ok_or_else(|| ErroCalculo::sintaxe("literal inválido", "literal decimal UTF-8"))?;
        NumeroReal::de_decimal(trecho, self.cache)
    }

    fn validar_mantissa(&self, inicio: usize, fim: usize) -> Result<(), ErroCalculo> {
        let Some(trecho) = self.texto.get(inicio..fim) else {
            return Err(ErroCalculo::sintaxe(
                "literal inválido",
                "literal decimal UTF-8",
            ));
        };
        let digitos = trecho.bytes().filter(u8::is_ascii_digit).count();
        if digitos == 0 {
            return Err(ErroCalculo::sintaxe(trecho, "dígito na mantissa"));
        }
        if digitos > LIMITE_DIGITOS_LITERAL {
            return Err(ErroCalculo::limite(
                format!("{digitos} dígitos na mantissa"),
                format!("até {LIMITE_DIGITOS_LITERAL} dígitos no literal"),
            ));
        }
        Ok(())
    }

    fn avancar_expoente_opcional(&mut self) -> Result<(), ErroCalculo> {
        if !matches!(self.bytes.get(self.posicao), Some(b'e' | b'E')) {
            return Ok(());
        }
        let inicio_exp = self.posicao;
        self.posicao += 1;
        if matches!(self.bytes.get(self.posicao), Some(b'+' | b'-')) {
            self.posicao += 1;
        }
        let inicio_digitos = self.posicao;
        self.avancar_digitos();
        if self.posicao == inicio_digitos {
            return Err(ErroCalculo::sintaxe(
                self.char_atual_descrito(),
                "dígito no expoente",
            ));
        }
        let texto_exp = self
            .texto
            .get(inicio_digitos..self.posicao)
            .unwrap_or("expoente inválido");
        let magnitude = texto_exp.bytes().fold(0i64, |acumulado, byte| {
            let digito = i64::from(byte.saturating_sub(b'0'));
            acumulado.saturating_mul(10).saturating_add(digito)
        });
        if magnitude > i64::from(LIMITE_EXPOENTE_DECIMAL) {
            let recebido = self
                .texto
                .get(inicio_exp..self.posicao)
                .unwrap_or(texto_exp);
            return Err(ErroCalculo::limite(
                recebido,
                format!("expoente entre -{LIMITE_EXPOENTE_DECIMAL} e {LIMITE_EXPOENTE_DECIMAL}"),
            ));
        }
        self.verificar_cancelamento()?;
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

    fn verificar_cancelamento(&self) -> Result<(), ErroCalculo> {
        if (self.deve_cancelar)() {
            return Err(ErroCalculo::limite(
                "cancelamento solicitado",
                "avaliação concluída em até 100 ms",
            ));
        }
        Ok(())
    }

    fn proximo_char(&self) -> Option<char> {
        self.texto.get(self.posicao..)?.chars().next()
    }

    fn char_atual_descrito(&self) -> String {
        self.proximo_char()
            .map_or_else(|| "fim da expressão".to_string(), |c| c.to_string())
    }
}
