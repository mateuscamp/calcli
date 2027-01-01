// ADR-0002: único módulo autorizado a importar `astro_float`.
use astro_float::{BigFloat, Consts, Radix, RoundingMode, Sign};

use crate::erro::ErroCalculo;

/// 256 bits internos (~77 dígitos decimais) dão margem contra ruído binário
/// ao arredondar a saída para 50 dígitos significativos (ADR-0002).
pub(crate) const PRECISAO_INTERNA_BITS: usize = 256;
pub(crate) const PRECISAO_EXIBICAO_PADRAO: usize = 50;
const MODO_ARREDONDAMENTO: RoundingMode = RoundingMode::ToEven;

/// Cache reutilizável de constantes internas da biblioteca numérica.
#[derive(Default)]
pub(crate) struct CacheNumerico {
    constantes: Option<Consts>,
}

impl std::fmt::Debug for CacheNumerico {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CacheNumerico")
            .field("inicializado", &self.constantes.is_some())
            .finish()
    }
}

impl CacheNumerico {
    fn obter_constantes(&mut self) -> Result<&mut Consts, ErroCalculo> {
        if self.constantes.is_none() {
            let novas = Consts::new().map_err(|erro| {
                ErroCalculo::numerico(
                    format!("falha ao inicializar cache: {erro:?}"),
                    "constantes numéricas válidas",
                )
            })?;
            self.constantes = Some(novas);
        }
        self.constantes.as_mut().ok_or_else(|| {
            ErroCalculo::numerico(
                "cache numérico ausente após inicialização",
                "constantes numéricas disponíveis",
            )
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct NumeroReal {
    valor: BigFloat,
}

impl NumeroReal {
    pub(crate) fn de_decimal(texto: &str, cache: &mut CacheNumerico) -> Result<Self, ErroCalculo> {
        let constantes = cache.obter_constantes()?;
        let valor = BigFloat::parse(
            texto,
            Radix::Dec,
            PRECISAO_INTERNA_BITS,
            MODO_ARREDONDAMENTO,
            constantes,
        );
        validar_finito(valor, texto)
    }

    pub(crate) fn somar(&self, outro: &Self) -> Result<Self, ErroCalculo> {
        let valor = self
            .valor
            .add(&outro.valor, PRECISAO_INTERNA_BITS, MODO_ARREDONDAMENTO);
        validar_finito(valor, "+")
    }

    pub(crate) fn subtrair(&self, outro: &Self) -> Result<Self, ErroCalculo> {
        let valor = self
            .valor
            .sub(&outro.valor, PRECISAO_INTERNA_BITS, MODO_ARREDONDAMENTO);
        validar_finito(valor, "-")
    }

    pub(crate) fn multiplicar(&self, outro: &Self) -> Result<Self, ErroCalculo> {
        let valor = self
            .valor
            .mul(&outro.valor, PRECISAO_INTERNA_BITS, MODO_ARREDONDAMENTO);
        validar_finito(valor, "*")
    }

    pub(crate) fn dividir(&self, outro: &Self) -> Result<Self, ErroCalculo> {
        if outro.valor.is_zero() {
            return Err(ErroCalculo::divisao_por_zero());
        }
        let valor = self
            .valor
            .div(&outro.valor, PRECISAO_INTERNA_BITS, MODO_ARREDONDAMENTO);
        validar_finito(valor, "/")
    }

    pub(crate) fn negar(&self) -> Self {
        Self {
            valor: self.valor.neg(),
        }
    }

    pub(crate) fn formatar_decimal(
        &self,
        digitos_significativos: usize,
        cache: &mut CacheNumerico,
    ) -> Result<String, ErroCalculo> {
        if self.valor.is_zero() {
            return Ok("0".to_string());
        }
        let constantes = cache.obter_constantes()?;
        let (sinal, mut digitos, mut expoente) = self
            .valor
            .convert_to_radix(Radix::Dec, MODO_ARREDONDAMENTO, constantes)
            .map_err(|erro| {
                ErroCalculo::numerico(
                    format!("falha na conversão decimal: {erro:?}"),
                    "conversão decimal válida",
                )
            })?;
        arredondar_para_digitos(&mut digitos, &mut expoente, digitos_significativos);
        if digitos.is_empty() || digitos.iter().all(|&d| d == 0) {
            return Ok("0".to_string());
        }
        Ok(montar_string_decimal(
            sinal,
            &digitos,
            expoente,
            digitos_significativos,
        ))
    }
}

fn validar_finito(valor: BigFloat, contexto: &str) -> Result<NumeroReal, ErroCalculo> {
    if valor.is_nan() || valor.is_inf() {
        let sanitizado = crate::erro::sanitizar_trecho(contexto);
        return Err(ErroCalculo::numerico(
            format!("resultado não finito em '{sanitizado}'"),
            "número finito",
        ));
    }
    Ok(NumeroReal { valor })
}

fn precisa_subir_arredondamento(digitos: &[u8], corte: usize) -> bool {
    let proximo = digitos[corte];
    if proximo != 5 {
        return proximo > 5;
    }
    let cauda_nao_zero = digitos[corte + 1..].iter().any(|&d| d != 0);
    let anterior_impar = digitos[corte - 1] % 2 == 1;
    cauda_nao_zero || anterior_impar
}

fn arredondar_para_digitos(digitos: &mut Vec<u8>, expoente: &mut i32, limite: usize) {
    let corte = limite.max(1);
    if digitos.len() > corte {
        let subir = precisa_subir_arredondamento(digitos, corte);
        digitos.truncate(corte);
        if subir {
            aplicar_vai_um(digitos, expoente);
        }
    }
    while digitos.last() == Some(&0) {
        digitos.pop();
    }
}

fn aplicar_vai_um(digitos: &mut Vec<u8>, expoente: &mut i32) {
    for digito in digitos.iter_mut().rev() {
        if *digito < 9 {
            *digito += 1;
            return;
        }
        *digito = 0;
    }
    digitos.clear();
    digitos.push(1);
    *expoente += 1;
}

fn montar_string_decimal(sinal: Sign, digitos: &[u8], expoente: i32, limite: usize) -> String {
    let mut saida = String::new();
    if sinal == Sign::Neg {
        saida.push('-');
    }
    if expoente > limite as i32 || expoente <= -6 {
        escrever_cientifico(&mut saida, digitos, expoente);
    } else {
        escrever_fixo(&mut saida, digitos, expoente);
    }
    saida
}

fn escrever_cientifico(saida: &mut String, digitos: &[u8], expoente: i32) {
    saida.push((b'0' + digitos[0]) as char);
    if digitos.len() > 1 {
        saida.push('.');
        for &d in &digitos[1..] {
            saida.push((b'0' + d) as char);
        }
    }
    let exp_cientifico = expoente - 1;
    let sinal_exp = if exp_cientifico >= 0 { '+' } else { '-' };
    saida.push('e');
    saida.push(sinal_exp);
    saida.push_str(&exp_cientifico.abs().to_string());
}

fn escrever_fixo(saida: &mut String, digitos: &[u8], expoente: i32) {
    if expoente <= 0 {
        saida.push_str("0.");
        for _ in 0..(-expoente) {
            saida.push('0');
        }
        anexar_digitos(saida, digitos);
        return;
    }
    let parte_inteira = expoente as usize;
    let cabem = parte_inteira.min(digitos.len());
    anexar_digitos(saida, &digitos[..cabem]);
    for _ in cabem..parte_inteira {
        saida.push('0');
    }
    if cabem < digitos.len() {
        saida.push('.');
        anexar_digitos(saida, &digitos[cabem..]);
    }
}

fn anexar_digitos(saida: &mut String, digitos: &[u8]) {
    for &d in digitos {
        saida.push((b'0' + d) as char);
    }
}
