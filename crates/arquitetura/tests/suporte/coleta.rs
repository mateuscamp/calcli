use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const CONTEXTOS: &[&str] = &["calculo", "sessao", "interface"];
const SECOES_DEPENDENCIAS: &[&str] = &["dependencies", "dev-dependencies", "build-dependencies"];

#[derive(Debug, Clone)]
pub struct ArquivoFonte {
    pub contexto: String,
    pub caminho_relativo: String,
    pub conteudo: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependenciaDeclarada {
    pub secao: String,
    pub chave: String,
    pub pacote: String,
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
    let mut arquivos = filtrar_fontes_producao(arquivos)?;
    arquivos.sort_by(|a, b| a.caminho_relativo.cmp(&b.caminho_relativo));
    Ok(arquivos)
}

#[derive(Default)]
struct ReferenciasModulos {
    producao: HashSet<String>,
    cfg_test: HashSet<String>,
}

pub fn filtrar_fontes_producao(arquivos: Vec<ArquivoFonte>) -> Result<Vec<ArquivoFonte>, String> {
    let mut referencias = ReferenciasModulos::default();
    for arquivo in &arquivos {
        let arvore = syn::parse_file(&arquivo.conteudo)
            .map_err(|erro| format!("falha ao parsear {}: {erro}", arquivo.caminho_relativo))?;
        coletar_referencias_modulos(arquivo, &arvore.items, false, &mut referencias)?;
    }
    Ok(arquivos
        .into_iter()
        .filter(|arquivo| manter_arquivo_producao(arquivo, &referencias))
        .collect())
}

fn coletar_referencias_modulos(
    arquivo: &ArquivoFonte,
    itens: &[syn::Item],
    em_cfg_test: bool,
    referencias: &mut ReferenciasModulos,
) -> Result<(), String> {
    for item in itens {
        let syn::Item::Mod(modulo) = item else {
            continue;
        };
        let sob_cfg_test = em_cfg_test || eh_cfg_test_modulo(&modulo.attrs);
        if let Some((_, filhos)) = &modulo.content {
            coletar_referencias_modulos(arquivo, filhos, sob_cfg_test, referencias)?;
            continue;
        }
        registrar_modulo_externo(arquivo, modulo, sob_cfg_test, referencias)?;
    }
    Ok(())
}

fn registrar_modulo_externo(
    arquivo: &ArquivoFonte,
    modulo: &syn::ItemMod,
    sob_cfg_test: bool,
    referencias: &mut ReferenciasModulos,
) -> Result<(), String> {
    let destinos = destinos_modulo(arquivo, modulo, sob_cfg_test)?;
    let conjunto = if sob_cfg_test {
        &mut referencias.cfg_test
    } else {
        &mut referencias.producao
    };
    conjunto.extend(destinos);
    Ok(())
}

fn destinos_modulo(
    arquivo: &ArquivoFonte,
    modulo: &syn::ItemMod,
    sob_cfg_test: bool,
) -> Result<Vec<String>, String> {
    let identificador = modulo.ident.to_string();
    let caminho_atual = Path::new(&arquivo.caminho_relativo);
    let diretorio = caminho_atual.parent().unwrap_or_else(|| Path::new(""));
    if let Some(atributo) = atributo_path(&modulo.attrs) {
        let alvo = normalizar_caminho(&diretorio.join(atributo));
        let prefixo = PathBuf::from(format!("crates/{}/src", arquivo.contexto));
        if !sob_cfg_test && !alvo.starts_with(&prefixo) {
            return Err(format!(
                "módulo '{identificador}' em {} escapa de {} com #[path]",
                arquivo.caminho_relativo,
                prefixo.display()
            ));
        }
        return Ok(vec![caminho_para_string(&alvo)]);
    }
    Ok(candidatos_modulo_sem_path(
        diretorio,
        caminho_atual,
        &identificador,
    ))
}

fn candidatos_modulo_sem_path(
    diretorio: &Path,
    caminho_atual: &Path,
    identificador: &str,
) -> Vec<String> {
    let mut candidatos = vec![
        diretorio.join(format!("{identificador}.rs")),
        diretorio.join(identificador).join("mod.rs"),
    ];
    let nome = caminho_atual
        .file_name()
        .and_then(|valor| valor.to_str())
        .unwrap_or("");
    if !matches!(nome, "lib.rs" | "main.rs" | "mod.rs")
        && let Some(subpasta) = caminho_atual.file_stem().and_then(|valor| valor.to_str())
    {
        candidatos.push(diretorio.join(subpasta).join(format!("{identificador}.rs")));
        candidatos.push(diretorio.join(subpasta).join(identificador).join("mod.rs"));
    }
    candidatos
        .into_iter()
        .map(|caminho| caminho_para_string(&normalizar_caminho(&caminho)))
        .collect()
}

fn atributo_path(attrs: &[syn::Attribute]) -> Option<String> {
    attrs.iter().find_map(|attr| {
        if !attr.path().is_ident("path") {
            return None;
        }
        let syn::Meta::NameValue(valor) = &attr.meta else {
            return None;
        };
        let syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(texto),
            ..
        }) = &valor.value
        else {
            return None;
        };
        Some(texto.value())
    })
}

fn eh_cfg_test_modulo(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if !attr.path().is_ident("cfg") {
            return false;
        }
        attr.meta
            .require_list()
            .is_ok_and(|lista| lista.tokens.to_string().trim() == "test")
    })
}

fn normalizar_caminho(caminho: &Path) -> PathBuf {
    let mut normalizado = PathBuf::new();
    for componente in caminho.components() {
        match componente {
            Component::CurDir => {}
            Component::ParentDir => {
                normalizado.pop();
            }
            outro => normalizado.push(outro.as_os_str()),
        }
    }
    normalizado
}

fn caminho_para_string(caminho: &Path) -> String {
    caminho.to_string_lossy().replace('\\', "/")
}

fn manter_arquivo_producao(arquivo: &ArquivoFonte, referencias: &ReferenciasModulos) -> bool {
    let caminho = Path::new(&arquivo.caminho_relativo);
    let nome = caminho
        .file_name()
        .and_then(|valor| valor.to_str())
        .unwrap_or("");
    if matches!(nome, "lib.rs" | "main.rs") {
        return true;
    }
    let chave = caminho_para_string(caminho);
    if referencias.producao.contains(&chave) {
        return true;
    }
    !referencias.cfg_test.contains(&chave)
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
        coletar_entrada(raiz, contexto, &caminho, saida)?;
    }
    Ok(())
}

fn coletar_entrada(
    raiz: &Path,
    contexto: &str,
    caminho: &Path,
    saida: &mut Vec<ArquivoFonte>,
) -> Result<(), String> {
    if caminho.is_dir() {
        return coletar_rs_recursivo(raiz, contexto, caminho, saida);
    }
    if caminho.extension().and_then(|extensao| extensao.to_str()) != Some("rs") {
        return Ok(());
    }
    let relativo = caminho
        .strip_prefix(raiz)
        .map_err(|erro| format!("caminho fora do workspace {}: {erro}", caminho.display()))?
        .to_string_lossy()
        .replace('\\', "/");
    let conteudo = fs::read_to_string(caminho)
        .map_err(|erro| format!("falha ao ler {}: {erro}", caminho.display()))?;
    saida.push(ArquivoFonte {
        contexto: contexto.to_string(),
        caminho_relativo: relativo,
        conteudo,
    });
    Ok(())
}

fn ler_manifesto_raiz() -> Result<String, String> {
    let caminho = raiz_workspace()?.join("Cargo.toml");
    fs::read_to_string(&caminho)
        .map_err(|erro| format!("falha ao ler {}: {erro}", caminho.display()))
}

fn ler_manifesto_contexto(contexto: &str) -> Result<String, String> {
    let caminho = raiz_workspace()?
        .join("crates")
        .join(contexto)
        .join("Cargo.toml");
    fs::read_to_string(&caminho)
        .map_err(|erro| format!("falha ao ler {}: {erro}", caminho.display()))
}

pub fn dependencias_do_manifesto(contexto: &str) -> Result<Vec<(String, String)>, String> {
    let texto = ler_manifesto_contexto(contexto)?;
    dependencias_de_texto(&texto)
}

pub fn dependencias_declaradas_do_manifesto(
    contexto: &str,
) -> Result<Vec<DependenciaDeclarada>, String> {
    let texto = ler_manifesto_contexto(contexto)?;
    let texto_raiz = ler_manifesto_raiz()?;
    dependencias_declaradas_de_texto(&texto, &texto_raiz)
}

pub fn dependencias_de_texto(texto: &str) -> Result<Vec<(String, String)>, String> {
    let texto_raiz = ler_manifesto_raiz()?;
    let declaradas = dependencias_declaradas_de_texto(texto, &texto_raiz)?;
    Ok(achatar_dependencias(declaradas))
}

fn achatar_dependencias(declaradas: Vec<DependenciaDeclarada>) -> Vec<(String, String)> {
    let mut deps = Vec::new();
    for dep in declaradas {
        deps.push((dep.secao.clone(), dep.chave.clone()));
        deps.extend((dep.pacote != dep.chave).then(|| (dep.secao.clone(), dep.pacote.clone())));
    }
    deps
}

pub fn dependencias_declaradas_de_texto(
    texto: &str,
    texto_raiz: &str,
) -> Result<Vec<DependenciaDeclarada>, String> {
    let valor: toml::Value =
        toml::from_str(texto).map_err(|erro| format!("Cargo.toml inválido: {erro}"))?;
    let raiz: toml::Value =
        toml::from_str(texto_raiz).map_err(|erro| format!("Cargo.toml raiz inválido: {erro}"))?;
    let deps_workspace = raiz
        .get("workspace")
        .and_then(toml::Value::as_table)
        .and_then(|workspace| workspace.get("dependencies"))
        .and_then(toml::Value::as_table);
    let mut deps = Vec::new();
    for secao in SECOES_DEPENDENCIAS {
        registrar_secao_raiz(&valor, secao, deps_workspace, &mut deps);
    }
    registrar_alvos(&valor, deps_workspace, &mut deps);
    Ok(deps)
}

fn registrar_secao_raiz(
    valor: &toml::Value,
    secao: &str,
    deps_workspace: Option<&toml::map::Map<String, toml::Value>>,
    deps: &mut Vec<DependenciaDeclarada>,
) {
    let Some(tabela) = valor.get(secao).and_then(toml::Value::as_table) else {
        return;
    };
    coletar_dependencias_de_tabela(secao, tabela, deps_workspace, deps);
}

fn registrar_alvos(
    valor: &toml::Value,
    deps_workspace: Option<&toml::map::Map<String, toml::Value>>,
    deps: &mut Vec<DependenciaDeclarada>,
) {
    let Some(alvos) = valor.get("target").and_then(toml::Value::as_table) else {
        return;
    };
    for (alvo, corpo) in alvos {
        registrar_alvo(alvo, corpo, deps_workspace, deps);
    }
}

fn registrar_alvo(
    alvo: &str,
    corpo: &toml::Value,
    deps_workspace: Option<&toml::map::Map<String, toml::Value>>,
    deps: &mut Vec<DependenciaDeclarada>,
) {
    let Some(corpo_tabela) = corpo.as_table() else {
        return;
    };
    for secao in SECOES_DEPENDENCIAS {
        let rotulo = format!("target.{alvo}.{secao}");
        registrar_tabela_opcional(corpo_tabela, secao, &rotulo, deps_workspace, deps);
    }
}

fn registrar_tabela_opcional(
    tabela_pai: &toml::map::Map<String, toml::Value>,
    secao: &str,
    rotulo: &str,
    deps_workspace: Option<&toml::map::Map<String, toml::Value>>,
    deps: &mut Vec<DependenciaDeclarada>,
) {
    let Some(tabela) = tabela_pai.get(secao).and_then(toml::Value::as_table) else {
        return;
    };
    coletar_dependencias_de_tabela(rotulo, tabela, deps_workspace, deps);
}

fn coletar_dependencias_de_tabela(
    secao: &str,
    tabela: &toml::map::Map<String, toml::Value>,
    deps_workspace: Option<&toml::map::Map<String, toml::Value>>,
    deps: &mut Vec<DependenciaDeclarada>,
) {
    for (chave, valor) in tabela {
        let pacote = resolver_dependencia(chave, valor, deps_workspace);
        deps.push(DependenciaDeclarada {
            secao: secao.to_string(),
            chave: chave.clone(),
            pacote,
        });
    }
}

fn resolver_dependencia(
    chave: &str,
    valor: &toml::Value,
    deps_workspace: Option<&toml::map::Map<String, toml::Value>>,
) -> String {
    if let Some(pacote) = campo_texto(valor, "package") {
        return pacote.to_string();
    }
    if usa_workspace(valor) {
        return resolver_pacote_workspace(chave, deps_workspace)
            .unwrap_or_else(|| chave.to_string());
    }
    chave.to_string()
}

fn campo_texto<'a>(valor: &'a toml::Value, campo: &str) -> Option<&'a str> {
    valor
        .as_table()
        .and_then(|tabela| tabela.get(campo))
        .and_then(toml::Value::as_str)
}

fn usa_workspace(valor: &toml::Value) -> bool {
    valor
        .as_table()
        .and_then(|tabela| tabela.get("workspace"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(false)
}

fn resolver_pacote_workspace(
    chave: &str,
    deps_workspace: Option<&toml::map::Map<String, toml::Value>>,
) -> Option<String> {
    let entrada = deps_workspace?.get(chave)?;
    if let Some(pacote) = campo_texto(entrada, "package") {
        return Some(pacote.to_string());
    }
    Some(chave.to_string())
}

pub fn membros_do_workspace() -> Result<Vec<String>, String> {
    let caminho = raiz_workspace()?.join("Cargo.toml");
    let texto = fs::read_to_string(&caminho)
        .map_err(|erro| format!("falha ao ler {}: {erro}", caminho.display()))?;
    let valor: toml::Value = toml::from_str(&texto)
        .map_err(|erro| format!("Cargo.toml raiz inválido em {}: {erro}", caminho.display()))?;
    let membros = valor
        .get("workspace")
        .and_then(toml::Value::as_table)
        .and_then(|workspace| workspace.get("members"))
        .and_then(toml::Value::as_array)
        .ok_or_else(|| "Cargo.toml raiz sem [workspace.members]".to_string())?;
    membros
        .iter()
        .map(|membro| {
            membro
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| "membro de workspace não textual".to_string())
        })
        .collect()
}

pub fn tokens_do_nome(nome: &str) -> Vec<String> {
    let mut palavras = Vec::new();
    for pedaco in nome.split('_').filter(|p| !p.is_empty()) {
        separar_camel_case(pedaco, &mut palavras);
    }
    palavras
}

pub fn separar_camel_case(pedaco: &str, palavras: &mut Vec<String>) {
    let caracteres: Vec<char> = pedaco.chars().collect();
    let mut atual = String::new();
    for (indice, &ch) in caracteres.iter().enumerate() {
        acrescentar_caractere_camel(palavras, &mut atual, &caracteres, indice, ch);
    }
    if !atual.is_empty() {
        palavras.push(atual.to_lowercase());
    }
}

fn acrescentar_caractere_camel(
    palavras: &mut Vec<String>,
    atual: &mut String,
    caracteres: &[char],
    indice: usize,
    ch: char,
) {
    if ch.is_uppercase() && !atual.is_empty() && deve_quebrar(caracteres, indice) {
        palavras.push(atual.to_lowercase());
        atual.clear();
    }
    atual.push(ch);
}

fn deve_quebrar(caracteres: &[char], indice: usize) -> bool {
    let anterior_minuscula = caracteres
        .get(indice.saturating_sub(1))
        .is_some_and(|ch| ch.is_lowercase() || ch.is_numeric());
    let proxima_minuscula = caracteres
        .get(indice + 1)
        .is_some_and(|ch| ch.is_lowercase());
    anterior_minuscula || proxima_minuscula
}
