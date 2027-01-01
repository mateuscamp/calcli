mod suporte;

use suporte::coleta::{
    ArquivoFonte, coletar_fontes_producao, dependencias_do_manifesto, tokens_do_nome,
};
use suporte::visitantes::ColetorAst;

const LIMITE_LINHAS_ARQUIVO: usize = 500;
const LIMITE_LINHAS_FUNCAO: usize = 40;
const NOMES_PROIBIDOS: &[&str] = &[
    "data", "info", "handler", "manager", "helper", "utils", "process", "service", "base",
    "common", "item", "obj",
];

fn analisar(arquivo: &ArquivoFonte) -> Result<ColetorAst, String> {
    let arvore = syn::parse_file(&arquivo.conteudo)
        .map_err(|erro| format!("falha ao parsear {}: {erro}", arquivo.caminho_relativo))?;
    Ok(ColetorAst::coletar(&arvore))
}

fn sinonimos_proibidos(contexto: &str) -> &'static [(&'static str, &'static str)] {
    match contexto {
        "calculo" => &[
            ("formula", "Expressao"),
            ("query", "Expressao"),
            ("quantity", "Grandeza"),
        ],
        "sessao" => &[("log", "HistoricoSessao")],
        "interface" => &[("sidebar", "PainelLateral"), ("drawer", "PainelLateral")],
        _ => &[],
    }
}

#[test]
fn calculo_nao_depende_de_outros_contextos_nem_io() -> Result<(), String> {
    let proibidas = ["calcli-sessao", "calcli-interface", "ratatui", "crossterm"];
    let mut violacoes = Vec::new();
    for (secao, dep) in dependencias_do_manifesto("calculo")? {
        if proibidas.contains(&dep.as_str()) {
            violacoes.push(format!(
                "crates/calculo/Cargo.toml [{secao}] depende de '{dep}' — proibido por ADR-0001"
            ));
        }
    }
    for arquivo in coletar_fontes_producao()?
        .into_iter()
        .filter(|a| a.contexto == "calculo")
    {
        for referencia in analisar(&arquivo)?.referencias {
            let e_io = referencia.caminho.len() >= 2
                && referencia.caminho[0] == "std"
                && matches!(referencia.caminho[1].as_str(), "fs" | "net");
            if e_io {
                violacoes.push(format!(
                    "{}:{} usa '{}' — I/O proibido em calculo por ADR-0001",
                    arquivo.caminho_relativo,
                    referencia.linha,
                    referencia.caminho.join("::")
                ));
            }
        }
    }
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

#[test]
fn sessao_nao_depende_de_calculo_nem_interface() -> Result<(), String> {
    let proibidas = ["calcli-calculo", "calcli-interface", "ratatui", "crossterm"];
    let mut violacoes = Vec::new();
    for (secao, dep) in dependencias_do_manifesto("sessao")? {
        if proibidas.contains(&dep.as_str()) {
            violacoes.push(format!(
                "crates/sessao/Cargo.toml [{secao}] depende de '{dep}' — proibido por ADR-0001"
            ));
        }
    }
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

#[test]
fn astro_float_so_aparece_na_acl() -> Result<(), String> {
    let mut violacoes = Vec::new();
    for arquivo in coletar_fontes_producao()? {
        if arquivo
            .caminho_relativo
            .starts_with("crates/calculo/src/acl/")
        {
            continue;
        }
        for referencia in analisar(&arquivo)?.referencias {
            if referencia.caminho.first().map(String::as_str) == Some("astro_float") {
                violacoes.push(format!(
                    "{}:{} referencia '{}' fora de crates/calculo/src/acl/ — proibido por ADR-0002",
                    arquivo.caminho_relativo,
                    referencia.linha,
                    referencia.caminho.join("::")
                ));
            }
        }
    }
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

#[test]
fn arquivos_cabem_em_uma_leitura() -> Result<(), String> {
    let mut violacoes = Vec::new();
    for arquivo in coletar_fontes_producao()? {
        let total = arquivo.conteudo.lines().count();
        if total > LIMITE_LINHAS_ARQUIVO {
            violacoes.push(format!(
                "{} tem {total} linhas (máximo {LIMITE_LINHAS_ARQUIVO}) — proibido por ADR-0001",
                arquivo.caminho_relativo
            ));
        }
    }
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

#[test]
fn funcoes_dentro_do_teto() -> Result<(), String> {
    let mut violacoes = Vec::new();
    for arquivo in coletar_fontes_producao()? {
        for func in analisar(&arquivo)?.funcoes {
            if func.total_linhas > LIMITE_LINHAS_FUNCAO {
                violacoes.push(format!(
                    "{}:{} — {}() tem {} linhas (teto {LIMITE_LINHAS_FUNCAO}) — proibido por ADR-0001",
                    arquivo.caminho_relativo, func.linha_inicio, func.nome, func.total_linhas
                ));
            }
        }
    }
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

#[test]
fn nomes_publicos_sao_grepaveis() -> Result<(), String> {
    let mut violacoes = Vec::new();
    for arquivo in coletar_fontes_producao()? {
        for simbolo in analisar(&arquivo)?.simbolos_publicos {
            let tokens = tokens_do_nome(&simbolo.nome);
            if !tokens.is_empty() && tokens.iter().all(|t| NOMES_PROIBIDOS.contains(&t.as_str())) {
                violacoes.push(format!(
                    "{}:{} — símbolo público genérico '{}' — proibido por ADR-0001",
                    arquivo.caminho_relativo, simbolo.linha, simbolo.nome
                ));
            }
        }
    }
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

#[test]
fn nomes_usam_glossario_do_contexto() -> Result<(), String> {
    let mut violacoes = Vec::new();
    for arquivo in coletar_fontes_producao()? {
        let proibidos = sinonimos_proibidos(&arquivo.contexto);
        for simbolo in analisar(&arquivo)?.simbolos_publicos {
            for token in tokens_do_nome(&simbolo.nome) {
                for &(termo_errado, termo_certo) in proibidos {
                    if token == termo_errado {
                        violacoes.push(format!(
                            "{}:{} — '{}' usa '{termo_errado}'; em '{}' use '{termo_certo}' — proibido por ADR-0001",
                            arquivo.caminho_relativo, simbolo.linha, simbolo.nome, arquivo.contexto
                        ));
                    }
                }
            }
        }
    }
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

#[test]
fn sem_allow_silencioso() -> Result<(), String> {
    let mut violacoes = Vec::new();
    for arquivo in coletar_fontes_producao()? {
        let linhas: Vec<&str> = arquivo.conteudo.lines().collect();
        for num_linha in analisar(&arquivo)?.linhas_allow {
            let texto = linhas
                .get(num_linha.saturating_sub(1))
                .copied()
                .unwrap_or("");
            if !texto.contains("motivo:") || !texto.contains("ADR-") {
                violacoes.push(format!(
                    "{}:{num_linha} — #[allow(...)] sem 'motivo:' e 'ADR-' na mesma linha — proibido por ADR-0001",
                    arquivo.caminho_relativo
                ));
            }
        }
    }
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}
