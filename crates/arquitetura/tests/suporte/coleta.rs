use std::fs;
use std::path::{Path, PathBuf};

pub const CONTEXTOS: &[&str] = &["calculo", "sessao", "interface"];

#[derive(Debug, Clone)]
pub struct ArquivoFonte {
    pub contexto: String,
    pub caminho_relativo: String,
    pub conteudo: String,
}

pub fn raiz_workspace() -> Result<PathBuf, String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .ok_or_else(|| "crate arquitetura deve estar em crates/arquitetura".to_string())
}

pub fn coletar_fontes_producao() -> Result<Vec<ArquivoFonte>, String> {
    let raiz = raiz_workspace()?;
    let mut arquivos = Vec::new();
    for contexto in CONTEXTOS {
        let dir_src = raiz.join("crates").join(contexto).join("src");
        coletar_rs_recursivo(&raiz, contexto, &dir_src, &mut arquivos)?;
    }
    arquivos.sort_by(|a, b| a.caminho_relativo.cmp(&b.caminho_relativo));
    Ok(arquivos)
}

fn coletar_rs_recursivo(
    raiz: &Path,
    contexto: &str,
    dir: &Path,
    saida: &mut Vec<ArquivoFonte>,
) -> Result<(), String> {
    let entradas = fs::read_dir(dir)
        .map_err(|erro| format!("falha ao ler diretório {}: {erro}", dir.display()))?;
    for entrada in entradas {
        let caminho = entrada
            .map_err(|erro| format!("entrada inválida em {}: {erro}", dir.display()))?
            .path();
        if caminho.is_dir() {
            coletar_rs_recursivo(raiz, contexto, &caminho, saida)?;
            continue;
        }
        if caminho.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let relativo = caminho
            .strip_prefix(raiz)
            .map_err(|erro| format!("caminho fora do workspace {}: {erro}", caminho.display()))?
            .to_string_lossy()
            .replace('\\', "/");
        let conteudo = fs::read_to_string(&caminho)
            .map_err(|erro| format!("falha ao ler {}: {erro}", caminho.display()))?;
        saida.push(ArquivoFonte {
            contexto: contexto.to_string(),
            caminho_relativo: relativo,
            conteudo,
        });
    }
    Ok(())
}

pub fn dependencias_do_manifesto(contexto: &str) -> Result<Vec<(String, String)>, String> {
    let caminho = raiz_workspace()?
        .join("crates")
        .join(contexto)
        .join("Cargo.toml");
    let texto = fs::read_to_string(&caminho)
        .map_err(|erro| format!("falha ao ler {}: {erro}", caminho.display()))?;
    let valor: toml::Value = toml::from_str(&texto)
        .map_err(|erro| format!("Cargo.toml inválido em {}: {erro}", caminho.display()))?;
    let mut deps = Vec::new();
    for secao in ["dependencies", "dev-dependencies", "build-dependencies"] {
        let Some(tabela) = valor.get(secao).and_then(toml::Value::as_table) else {
            continue;
        };
        for chave in tabela.keys() {
            deps.push((secao.to_string(), chave.clone()));
        }
    }
    Ok(deps)
}

pub fn tokens_do_nome(nome: &str) -> Vec<String> {
    let mut palavras = Vec::new();
    for pedaco in nome.split('_').filter(|p| !p.is_empty()) {
        separar_camel_case(pedaco, &mut palavras);
    }
    palavras
}

fn separar_camel_case(pedaco: &str, palavras: &mut Vec<String>) {
    let mut atual = String::new();
    for ch in pedaco.chars() {
        if ch.is_uppercase() && !atual.is_empty() {
            palavras.push(atual.to_lowercase());
            atual.clear();
        }
        atual.push(ch);
    }
    if !atual.is_empty() {
        palavras.push(atual.to_lowercase());
    }
}
