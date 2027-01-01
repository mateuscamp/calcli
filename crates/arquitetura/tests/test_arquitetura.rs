mod suporte;

use suporte::coleta::{
    ArquivoFonte, CONTEXTOS, DependenciaDeclarada, coletar_fontes_producao, dependencias_de_texto,
    dependencias_declaradas_de_texto, dependencias_declaradas_do_manifesto,
    dependencias_do_manifesto, filtrar_fontes_producao, membros_do_workspace, separar_camel_case,
    tokens_do_nome,
};
use suporte::visitantes::{ColetorAst, ReferenciaModulo, SimboloPublico};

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

fn sinonimos_proibidos(contexto: &str) -> &'static [(&'static [&'static str], &'static str)] {
    match contexto {
        "calculo" => &[
            (&["formula"], "Expressao"),
            (&["query"], "Expressao"),
            (&["input"], "Expressao"),
            (&["quantity"], "Grandeza"),
            (&["data"], "Grandeza"),
            (&["number", "info"], "Grandeza"),
            (&["context"], "AmbienteCalculo"),
            (&["manager"], "AmbienteCalculo"),
            (&["calc", "state"], "AmbienteCalculo"),
            (&["error", "info"], "ErroCalculo"),
            (&["calc", "exception"], "ErroCalculo"),
        ],
        "sessao" => &[
            (&["log"], "HistoricoSessao"),
            (&["history", "data"], "HistoricoSessao"),
            (&["config", "data"], "Preferencias"),
            (&["settings", "info"], "Preferencias"),
        ],
        "interface" => &[
            (&["app", "manager"], "EstadoTela"),
            (&["ui", "context"], "EstadoTela"),
            (&["sidebar"], "PainelLateral"),
            (&["drawer"], "PainelLateral"),
        ],
        _ => &[],
    }
}

fn contem_sequencia(tokens: &[String], sequencia: &[&str]) -> bool {
    if sequencia.is_empty() || tokens.len() < sequencia.len() {
        return false;
    }
    tokens.windows(sequencia.len()).any(|janela| {
        janela
            .iter()
            .zip(sequencia)
            .all(|(token, proibido)| token == proibido)
    })
}

fn segmento_io_proibido(contexto: &str, caminho: &[String]) -> Option<String> {
    if caminho.first().map(String::as_str) != Some("std") {
        return None;
    }
    if caminho.len() == 1 || caminho.get(1).map(String::as_str) == Some("self") {
        return Some(caminho.join("::"));
    }
    let raiz = caminho[1].as_str();
    if raiz == "os" {
        return segmento_os_proibido(contexto, caminho);
    }
    if matches!(raiz, "net" | "process") && !exit_code_permitido(contexto, caminho) {
        return Some(caminho.join("::"));
    }
    if matches!(raiz, "fs" | "path") && contexto != "sessao" {
        return Some(caminho.join("::"));
    }
    if contexto == "calculo" && matches!(raiz, "io" | "env" | "time") {
        return Some(caminho.join("::"));
    }
    None
}

fn exit_code_permitido(contexto: &str, caminho: &[String]) -> bool {
    contexto == "interface"
        && caminho.len() >= 3
        && caminho[1] == "process"
        && caminho[2] == "ExitCode"
}

fn segmento_os_proibido(contexto: &str, caminho: &[String]) -> Option<String> {
    if contexto != "sessao" {
        return Some(caminho.join("::"));
    }
    let apenas_unix_fs = caminho.len() >= 4 && caminho[2] == "unix" && caminho[3] == "fs";
    if apenas_unix_fs {
        return None;
    }
    Some(caminho.join("::"))
}

fn violacao_io_referencia(
    arquivo: &ArquivoFonte,
    referencia: &ReferenciaModulo,
    contexto: &str,
) -> Option<String> {
    let caminho = segmento_io_proibido(contexto, &referencia.caminho)?;
    Some(format!(
        "{}:{} usa '{caminho}' — I/O proibido em '{contexto}' por ADR-0001",
        arquivo.caminho_relativo, referencia.linha
    ))
}

fn violacoes_do_arquivo(arquivo: &ArquivoFonte, contexto: &str) -> Result<Vec<String>, String> {
    let referencias = analisar(arquivo)?.referencias;
    Ok(referencias
        .iter()
        .filter_map(|referencia| violacao_io_referencia(arquivo, referencia, contexto))
        .collect())
}

fn verificar_io_do_contexto(contexto: &str) -> Result<Vec<String>, String> {
    let mut violacoes = Vec::new();
    for arquivo in coletar_fontes_producao()?
        .into_iter()
        .filter(|arquivo| arquivo.contexto == contexto)
    {
        violacoes.extend(violacoes_do_arquivo(&arquivo, contexto)?);
    }
    Ok(violacoes)
}

fn formatar_violacao_dep(contexto: &str, secao: &str, dep: &str) -> String {
    format!("crates/{contexto}/Cargo.toml [{secao}] depende de '{dep}' — proibido por ADR-0001")
}

fn violacoes_dependencia(contexto: &str, proibidas: &[&str]) -> Result<Vec<String>, String> {
    let deps = dependencias_do_manifesto(contexto)?;
    Ok(deps
        .into_iter()
        .filter(|(_, dep)| proibidas.contains(&dep.as_str()))
        .map(|(secao, dep)| formatar_violacao_dep(contexto, &secao, &dep))
        .collect())
}

#[test]
fn calculo_nao_depende_de_outros_contextos_nem_io() -> Result<(), String> {
    let proibidas = ["calcli-sessao", "calcli-interface", "ratatui", "crossterm"];
    let mut violacoes = violacoes_dependencia("calculo", &proibidas)?;
    violacoes.extend(verificar_io_do_contexto("calculo")?);
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

#[test]
fn contextos_respeitam_fronteiras_de_io() -> Result<(), String> {
    let mut violacoes = Vec::new();
    for contexto in CONTEXTOS {
        violacoes.extend(verificar_io_do_contexto(contexto)?);
    }
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

#[test]
fn sessao_nao_depende_de_calculo_nem_interface() -> Result<(), String> {
    let proibidas = ["calcli-calculo", "calcli-interface", "ratatui", "crossterm"];
    let violacoes = violacoes_dependencia("sessao", &proibidas)?;
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

fn membro_conhecido(membro: &str) -> bool {
    membro == "crates/arquitetura"
        || CONTEXTOS
            .iter()
            .any(|contexto| membro == format!("crates/{contexto}"))
}

#[test]
fn membros_do_workspace_pertencem_aos_contextos_conhecidos() -> Result<(), String> {
    let membros = membros_do_workspace()?;
    assert!(!membros.is_empty(), "workspace sem membros");
    let inesperado = membros.into_iter().find(|membro| !membro_conhecido(membro));
    if let Some(membro) = inesperado {
        return Err(format!("membro inesperado no workspace: {membro}"));
    }
    Ok(())
}

fn dep_usa_astro_float(dep: &DependenciaDeclarada) -> bool {
    matches!(dep.chave.as_str(), "astro-float" | "astro_float")
        || matches!(dep.pacote.as_str(), "astro-float" | "astro_float")
}

fn formatar_violacao_astro(contexto: &str, dep: &DependenciaDeclarada) -> String {
    format!(
        "crates/{contexto}/Cargo.toml [{}] depende de '{}' — proibido por ADR-0002",
        dep.secao, dep.pacote
    )
}

fn violacoes_astro_dependencia(contexto: &str) -> Result<Vec<String>, String> {
    let deps = dependencias_declaradas_do_manifesto(contexto)?;
    Ok(deps
        .iter()
        .filter(|dep| dep_usa_astro_float(dep))
        .map(|dep| formatar_violacao_astro(contexto, dep))
        .collect())
}

fn violacoes_alias_astro_calculo(deps: &[DependenciaDeclarada]) -> Vec<String> {
    deps.iter()
        .filter(|dep| dep.pacote == "astro-float" && dep.chave != "astro-float")
        .map(|dep| {
            format!(
                "crates/calculo/Cargo.toml [{}] declara alias '{}' para 'astro-float' — proibido por ADR-0002",
                dep.secao, dep.chave
            )
        })
        .collect()
}

fn violacoes_astro_arquivo(arquivo: &ArquivoFonte) -> Result<Vec<String>, String> {
    let referencias = analisar(arquivo)?.referencias;
    Ok(referencias
        .into_iter()
        .filter(|referencia| referencia.caminho.first().map(String::as_str) == Some("astro_float"))
        .map(|referencia| {
            format!(
                "{}:{} referencia '{}' fora de crates/calculo/src/acl/ — proibido por ADR-0002",
                arquivo.caminho_relativo,
                referencia.linha,
                referencia.caminho.join("::")
            )
        })
        .collect())
}

fn violacoes_astro_fora_acl() -> Result<Vec<String>, String> {
    let mut violacoes = Vec::new();
    for arquivo in coletar_fontes_producao()?.into_iter().filter(|arquivo| {
        !arquivo
            .caminho_relativo
            .starts_with("crates/calculo/src/acl/")
    }) {
        violacoes.extend(violacoes_astro_arquivo(&arquivo)?);
    }
    Ok(violacoes)
}

#[test]
fn astro_float_so_aparece_na_acl() -> Result<(), String> {
    let mut violacoes = Vec::new();
    for contexto in ["sessao", "interface"] {
        violacoes.extend(violacoes_astro_dependencia(contexto)?);
    }
    let calculo = dependencias_declaradas_do_manifesto("calculo")?;
    violacoes.extend(violacoes_alias_astro_calculo(&calculo));
    violacoes.extend(violacoes_astro_fora_acl()?);
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

fn violacao_tamanho_arquivo(arquivo: &ArquivoFonte) -> Option<String> {
    let total = arquivo.conteudo.lines().count();
    (total > LIMITE_LINHAS_ARQUIVO).then(|| {
        format!(
            "{} tem {total} linhas (máximo {LIMITE_LINHAS_ARQUIVO}) — proibido por ADR-0001",
            arquivo.caminho_relativo
        )
    })
}

#[test]
fn arquivos_cabem_em_uma_leitura() -> Result<(), String> {
    let violacoes: Vec<String> = coletar_fontes_producao()?
        .iter()
        .filter_map(violacao_tamanho_arquivo)
        .collect();
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

fn violacoes_funcoes_arquivo(arquivo: &ArquivoFonte) -> Result<Vec<String>, String> {
    let funcoes = analisar(arquivo)?.funcoes;
    Ok(funcoes
        .into_iter()
        .filter(|func| func.total_linhas > LIMITE_LINHAS_FUNCAO)
        .map(|func| {
            format!(
                "{}:{} — {}() tem {} linhas (teto {LIMITE_LINHAS_FUNCAO}) — proibido por ADR-0001",
                arquivo.caminho_relativo, func.linha_inicio, func.nome, func.total_linhas
            )
        })
        .collect())
}

#[test]
fn funcoes_dentro_do_teto() -> Result<(), String> {
    let mut violacoes = Vec::new();
    for arquivo in coletar_fontes_producao()? {
        violacoes.extend(violacoes_funcoes_arquivo(&arquivo)?);
    }
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

fn token_generico(nome: &str) -> bool {
    let tokens = tokens_do_nome(nome);
    !tokens.is_empty()
        && tokens
            .iter()
            .all(|token| NOMES_PROIBIDOS.contains(&token.as_str()))
}

fn violacoes_publicos_arquivo(arquivo: &ArquivoFonte) -> Result<Vec<String>, String> {
    let simbolos = analisar(arquivo)?.simbolos_publicos;
    Ok(simbolos
        .into_iter()
        .filter(|simbolo| token_generico(&simbolo.nome))
        .map(|simbolo| {
            format!(
                "{}:{} — símbolo público genérico '{}' — proibido por ADR-0001",
                arquivo.caminho_relativo, simbolo.linha, simbolo.nome
            )
        })
        .collect())
}

#[test]
fn nomes_publicos_sao_grepaveis() -> Result<(), String> {
    let mut violacoes = Vec::new();
    for arquivo in coletar_fontes_producao()? {
        violacoes.extend(violacoes_publicos_arquivo(&arquivo)?);
    }
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

fn violacoes_glossario_simbolo(
    arquivo: &ArquivoFonte,
    simbolo: &SimboloPublico,
    proibidos: &[(&'static [&'static str], &'static str)],
) -> Vec<String> {
    let tokens = tokens_do_nome(&simbolo.nome);
    proibidos
        .iter()
        .filter(|(sequencia, _)| contem_sequencia(&tokens, sequencia))
        .map(|(sequencia, termo_certo)| {
            let termo_errado = sequencia.join(" ");
            format!(
                "{}:{} — '{}' usa '{termo_errado}'; em '{}' use '{termo_certo}' — proibido por ADR-0001",
                arquivo.caminho_relativo, simbolo.linha, simbolo.nome, arquivo.contexto
            )
        })
        .collect()
}

fn violacoes_glossario_arquivo(arquivo: &ArquivoFonte) -> Result<Vec<String>, String> {
    let proibidos = sinonimos_proibidos(&arquivo.contexto);
    let simbolos = analisar(arquivo)?.simbolos_publicos;
    let mut violacoes = Vec::new();
    for simbolo in simbolos {
        violacoes.extend(violacoes_glossario_simbolo(arquivo, &simbolo, proibidos));
    }
    Ok(violacoes)
}

#[test]
fn nomes_usam_glossario_do_contexto() -> Result<(), String> {
    let mut violacoes = Vec::new();
    for arquivo in coletar_fontes_producao()? {
        violacoes.extend(violacoes_glossario_arquivo(&arquivo)?);
    }
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

fn linha_permite_allow(linhas: &[&str], num_linha: usize) -> bool {
    let texto = linhas
        .get(num_linha.saturating_sub(1))
        .copied()
        .unwrap_or("");
    texto.contains("motivo:") && texto.contains("ADR-")
}

fn violacoes_allow_arquivo(arquivo: &ArquivoFonte) -> Result<Vec<String>, String> {
    let linhas: Vec<&str> = arquivo.conteudo.lines().collect();
    let numeros = analisar(arquivo)?.linhas_allow;
    Ok(numeros
        .into_iter()
        .filter(|num_linha| !linha_permite_allow(&linhas, *num_linha))
        .map(|num_linha| {
            format!(
                "{}:{num_linha} — #[allow(...)] sem 'motivo:' e 'ADR-' na mesma linha — proibido por ADR-0001",
                arquivo.caminho_relativo
            )
        })
        .collect())
}

#[test]
fn sem_allow_silencioso() -> Result<(), String> {
    let mut violacoes = Vec::new();
    for arquivo in coletar_fontes_producao()? {
        violacoes.extend(violacoes_allow_arquivo(&arquivo)?);
    }
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

#[test]
fn casamento_de_sinonimos_compostos_detecta_sequencias() {
    let tokens = tokens_do_nome("NumberInfo");
    assert!(contem_sequencia(&tokens, &["number", "info"]));
    assert!(!contem_sequencia(&tokens, &["error", "info"]));
    assert!(contem_sequencia(
        &tokens_do_nome("CalcState"),
        &["calc", "state"]
    ));
    assert!(contem_sequencia(
        &tokens_do_nome("UIContext"),
        &["ui", "context"]
    ));
    assert!(contem_sequencia(
        &tokens_do_nome("HistoryData"),
        &["history", "data"]
    ));
}

#[test]
fn glossario_proibido_cobre_todos_os_termos() {
    assert_eq!(sinonimos_proibidos("calculo").len(), 11);
    assert_eq!(sinonimos_proibidos("sessao").len(), 4);
    assert_eq!(sinonimos_proibidos("interface").len(), 4);
}

fn coletar(codigo: &str) -> Result<ColetorAst, syn::Error> {
    let arquivo = syn::parse_file(codigo)?;
    Ok(ColetorAst::coletar(&arquivo))
}

#[test]
fn separar_camel_case_agrupa_siglas_e_palavras() {
    let mut data = Vec::new();
    separar_camel_case("DATA", &mut data);
    assert_eq!(data, ["data"]);

    let mut log = Vec::new();
    separar_camel_case("LOG", &mut log);
    assert_eq!(log, ["log"]);

    assert_eq!(tokens_do_nome("UIContext"), ["ui", "context"]);
    assert_eq!(tokens_do_nome("HistoryData"), ["history", "data"]);
}

#[test]
fn coletor_detecta_expect_e_cfg_attr_allow() {
    let codigo = concat!(
        "#[expect(dead_code)]\n",
        "fn primeira() {}\n",
        "#[cfg_attr(feature = \"x\", allow(clippy::dead_code))]\n",
        "fn segunda() {}\n",
    );
    let coletor = coletar(codigo).unwrap();
    assert_eq!(coletor.linhas_allow, [1, 3]);
}

#[test]
fn coletor_detecta_allow_em_impl_let_e_const() {
    let codigo = r#"
struct Amostra;

#[allow(dead_code)]
impl Amostra {
    #[allow(dead_code)]
    fn metodo(&self) {}
}

fn funcao() {
    #[allow(unused_variables)]
    let valor = 1;
    #[allow(dead_code)]
    const VALOR: i32 = 1;
}
"#;
    let coletor = coletar(codigo).unwrap();
    assert_eq!(coletor.linhas_allow.len(), 4, "{:?}", coletor.linhas_allow);
}

#[test]
fn coletor_ignora_cfg_test_em_mod_e_impl() {
    let codigo = concat!(
        "#[cfg(test)]\n",
        "impl Amostra {\n",
        "    #[allow(dead_code)]\n",
        "    fn teste_impl(&self) {}\n",
        "}\n",
        "#[cfg(test)]\n",
        "mod testes {\n",
        "    #[allow(dead_code)]\n",
        "    fn teste_mod() {}\n",
        "}\n",
    );
    let coletor = coletar(codigo).unwrap();
    assert!(
        coletor.linhas_allow.is_empty(),
        "{:?}",
        coletor.linhas_allow
    );
}

#[test]
fn coletor_registra_extern_crate_com_nome_real() {
    let coletor = coletar("extern crate astro_float as af;").unwrap();
    assert!(
        coletor
            .referencias
            .iter()
            .any(|referencia| referencia.caminho == ["astro_float"]),
        "{:?}",
        coletor.referencias
    );
}

#[test]
fn coletor_registra_publicos_mod_type_const_e_static() {
    let coletor = coletar(concat!(
        "pub mod visivel {}\n",
        "pub type Tipo = i32;\n",
        "pub const CONSTANTE: i32 = 1;\n",
        "pub static ESTATICO: i32 = 2;\n",
    ))
    .unwrap();
    let nomes: Vec<&str> = coletor
        .simbolos_publicos
        .iter()
        .map(|simbolo| simbolo.nome.as_str())
        .collect();
    for esperado in ["visivel", "Tipo", "CONSTANTE", "ESTATICO"] {
        assert!(nomes.contains(&esperado), "faltou {esperado} em {nomes:?}");
    }
}

#[test]
fn dependencias_detectam_alias_package_e_target() {
    let texto = concat!(
        "[dependencies]\n",
        "motor = { package = \"astro-float\", version = \"0.9\" }\n",
        "\n",
        "[target.'cfg(unix)'.dependencies]\n",
        "rede = { package = \"crate-rede\", version = \"1\" }\n",
    );
    let deps = dependencias_de_texto(texto).unwrap();
    assert!(deps.iter().any(|(_, dep)| dep == "astro-float"), "{deps:?}");
    assert!(deps.iter().any(|(_, dep)| dep == "crate-rede"), "{deps:?}");
    assert!(
        deps.iter()
            .any(|(secao, _)| secao.contains("target.cfg(unix).dependencies")),
        "{deps:?}"
    );
}

fn caminho_std(partes: &[&str]) -> Vec<String> {
    let mut caminho = vec!["std".to_string()];
    caminho.extend(partes.iter().map(|parte| parte.to_string()));
    caminho
}

#[test]
fn segmento_io_bloqueia_std_isolado_em_todos_os_contextos() {
    for contexto in CONTEXTOS {
        assert!(segmento_io_proibido(contexto, &caminho_std(&[])).is_some());
    }
}

#[test]
fn segmento_io_bloqueia_path_fora_de_sessao() {
    let caminho = caminho_std(&["path", "Path"]);
    assert!(segmento_io_proibido("calculo", &caminho).is_some());
    assert!(segmento_io_proibido("interface", &caminho).is_some());
    assert!(segmento_io_proibido("sessao", &caminho).is_none());
}

#[test]
fn segmento_io_bloqueia_os_fora_do_unix_fs_da_sessao() {
    for contexto in CONTEXTOS {
        assert!(segmento_io_proibido(contexto, &caminho_std(&["os", "linux", "net"])).is_some());
    }
    for contexto in ["interface", "sessao"] {
        assert!(segmento_io_proibido(contexto, &caminho_std(&["os", "unix", "net"])).is_some());
    }
    assert!(segmento_io_proibido("interface", &caminho_std(&["os", "unix", "fs"])).is_some());
    assert!(segmento_io_proibido("sessao", &caminho_std(&["os", "unix", "fs"])).is_none());
    assert!(segmento_io_proibido("sessao", &caminho_std(&["os", "unix", "process"])).is_some());
    assert!(segmento_io_proibido("sessao", &caminho_std(&["os", "fd"])).is_some());
    assert!(segmento_io_proibido("sessao", &caminho_std(&["os"])).is_some());
    assert!(segmento_io_proibido("sessao", &caminho_std(&["os", "unix"])).is_some());
}

#[test]
fn segmento_io_bloqueia_process_e_net_com_exit_code_so_em_interface() {
    let exit_code = caminho_std(&["process", "ExitCode"]);
    assert!(segmento_io_proibido("calculo", &exit_code).is_some());
    assert!(segmento_io_proibido("sessao", &exit_code).is_some());
    assert!(segmento_io_proibido("interface", &exit_code).is_none());
    assert!(segmento_io_proibido("interface", &caminho_std(&["process", "Command"])).is_some());
    assert!(segmento_io_proibido("interface", &caminho_std(&["net"])).is_some());
}

#[test]
fn coletor_normaliza_use_std_self_como_std_isolado() {
    for codigo in ["use std::{self as s};", "use std::{self};"] {
        let coletor = coletar(codigo).unwrap();
        let caminhos: Vec<Vec<String>> = coletor
            .referencias
            .iter()
            .map(|referencia| referencia.caminho.clone())
            .collect();
        assert!(
            caminhos.contains(&caminho_std(&[])),
            "{codigo}: {caminhos:?}"
        );
        for contexto in CONTEXTOS {
            let bloqueado = coletor
                .referencias
                .iter()
                .any(|referencia| segmento_io_proibido(contexto, &referencia.caminho).is_some());
            assert!(bloqueado, "contexto {contexto} deveria bloquear {codigo}");
        }
    }

    let io_self = coletar("use std::io::{self, Read};").unwrap();
    let caminhos_io: Vec<Vec<String>> = io_self
        .referencias
        .iter()
        .map(|referencia| referencia.caminho.clone())
        .collect();
    assert!(
        caminhos_io.contains(&caminho_std(&["io"])),
        "{caminhos_io:?}"
    );
    assert!(
        caminhos_io.contains(&caminho_std(&["io", "Read"])),
        "{caminhos_io:?}"
    );
    assert!(
        io_self
            .referencias
            .iter()
            .all(|referencia| segmento_io_proibido("interface", &referencia.caminho).is_none())
    );
    assert!(
        io_self
            .referencias
            .iter()
            .any(|referencia| segmento_io_proibido("calculo", &referencia.caminho).is_some())
    );

    let os_fs = coletar("use std::os::unix::fs::{self};").unwrap();
    let caminhos_os: Vec<Vec<String>> = os_fs
        .referencias
        .iter()
        .map(|referencia| referencia.caminho.clone())
        .collect();
    assert!(
        caminhos_os.contains(&caminho_std(&["os", "unix", "fs"])),
        "{caminhos_os:?}"
    );
    assert!(
        os_fs
            .referencias
            .iter()
            .all(|referencia| segmento_io_proibido("sessao", &referencia.caminho).is_none())
    );
    assert!(
        os_fs
            .referencias
            .iter()
            .any(|referencia| segmento_io_proibido("calculo", &referencia.caminho).is_some())
    );
    assert!(
        os_fs
            .referencias
            .iter()
            .any(|referencia| segmento_io_proibido("interface", &referencia.caminho).is_some())
    );
}

#[test]
fn coletor_detecta_io_astro_float_e_allow_dentro_de_macros() {
    let io = coletar("fn f() { let _ = matches!(std::fs::metadata(\"/\"), Ok(_)); }").unwrap();
    assert!(
        io.referencias
            .iter()
            .any(|referencia| referencia.caminho == ["std", "fs", "metadata"]),
        "{:?}",
        io.referencias
    );
    let caminho_metadata = caminho_std(&["fs", "metadata"]);
    assert!(segmento_io_proibido("interface", &caminho_metadata).is_some());

    let astro = coletar("fn f() { let _ = vec![astro_float::BigFloat::new(64)]; }").unwrap();
    assert!(
        astro
            .referencias
            .iter()
            .any(|referencia| { referencia.caminho == ["astro_float", "BigFloat", "new"] }),
        "{:?}",
        astro.referencias
    );

    let permitido = coletar(concat!(
        "macro_rules! m {\n",
        "    () => {\n",
        "        #[allow(dead_code)]\n",
        "        fn f() {}\n",
        "    };\n",
        "}\n",
    ))
    .unwrap();
    assert!(
        permitido.linhas_allow.contains(&3),
        "{:?}",
        permitido.linhas_allow
    );

    let cfg_test = coletar(concat!(
        "#[cfg(test)]\n",
        "macro_rules! m {\n",
        "    () => {\n",
        "        #[allow(dead_code)]\n",
        "        fn f() {}\n",
        "    };\n",
        "}\n",
    ))
    .unwrap();
    assert!(
        cfg_test.linhas_allow.is_empty(),
        "{:?}",
        cfg_test.linhas_allow
    );

    let inclusao = coletar("include!(\"../fora.rs\");").unwrap();
    assert_eq!(
        inclusao.macros_inclusao,
        [("include".to_string(), 1)],
        "{:?}",
        inclusao.macros_inclusao
    );
}

#[test]
fn coletar_fontes_producao_exclui_tui_testes_e_mantem_producao() -> Result<(), String> {
    let arquivos = coletar_fontes_producao()?;
    assert!(
        !arquivos
            .iter()
            .any(|arquivo| arquivo.caminho_relativo == "crates/interface/src/tui_testes.rs"),
        "tui_testes.rs não deveria estar na auditoria de produção"
    );
    for esperado in [
        "crates/interface/src/tui.rs",
        "crates/interface/src/tui_worker.rs",
        "crates/sessao/src/lib.rs",
    ] {
        assert!(
            arquivos
                .iter()
                .any(|arquivo| arquivo.caminho_relativo == esperado),
            "faltou {esperado} na auditoria de produção"
        );
    }
    Ok(())
}

#[test]
fn filtrar_fontes_producao_respeita_cfg_test_e_recusa_evasao() -> Result<(), String> {
    let arquivo = |contexto: &str, caminho: &str, conteudo: &str| ArquivoFonte {
        contexto: contexto.to_string(),
        caminho_relativo: caminho.to_string(),
        conteudo: conteudo.to_string(),
    };
    let exclusivo = vec![
        arquivo(
            "interface",
            "crates/interface/src/lib.rs",
            "#[cfg(test)]\n#[path = \"so_teste.rs\"]\nmod t;\n",
        ),
        arquivo(
            "interface",
            "crates/interface/src/so_teste.rs",
            "fn aux() {}\n",
        ),
    ];
    let filtrados = filtrar_fontes_producao(exclusivo)?;
    assert!(
        filtrados
            .iter()
            .any(|fonte| fonte.caminho_relativo == "crates/interface/src/lib.rs")
    );
    assert!(
        !filtrados
            .iter()
            .any(|fonte| fonte.caminho_relativo == "crates/interface/src/so_teste.rs")
    );

    let compartilhado = vec![
        arquivo(
            "interface",
            "crates/interface/src/lib.rs",
            concat!(
                "mod compartilhado;\n",
                "#[cfg(test)]\n",
                "#[path = \"compartilhado.rs\"]\n",
                "mod compartilhado_testes;\n",
            ),
        ),
        arquivo(
            "interface",
            "crates/interface/src/compartilhado.rs",
            "fn aux() {}\n",
        ),
    ];
    let filtrados = filtrar_fontes_producao(compartilhado)?;
    assert!(
        filtrados
            .iter()
            .any(|fonte| fonte.caminho_relativo == "crates/interface/src/compartilhado.rs")
    );

    let fuga = vec![arquivo(
        "interface",
        "crates/interface/src/lib.rs",
        "#[path = \"../fora.rs\"]\nmod fuga;\n",
    )];
    assert!(filtrar_fontes_producao(fuga).is_err());
    Ok(())
}

#[test]
fn sem_macros_de_inclusao_em_producao() -> Result<(), String> {
    let mut violacoes = Vec::new();
    for arquivo in coletar_fontes_producao()? {
        for (caminho, linha) in analisar(&arquivo)?.macros_inclusao {
            violacoes.push(format!(
                "{}:{linha} usa macro de inclusão '{caminho}' — proibido por ADR-0001",
                arquivo.caminho_relativo
            ));
        }
    }
    assert!(violacoes.is_empty(), "\n{}", violacoes.join("\n"));
    Ok(())
}

#[test]
fn dependencias_resolvem_workspace_e_alias_de_astro_float() {
    let raiz = concat!(
        "[workspace.dependencies]\n",
        "motor = { package = \"astro-float\", version = \"0.9\" }\n",
        "outro = \"1\"\n",
    );
    let texto = concat!(
        "[dependencies]\n",
        "motor = { workspace = true }\n",
        "outro = { workspace = true }\n",
    );
    let declaradas = dependencias_declaradas_de_texto(texto, raiz).unwrap();
    let motor = declaradas.iter().find(|dep| dep.chave == "motor").unwrap();
    assert_eq!(motor.pacote, "astro-float");
    let outro = declaradas.iter().find(|dep| dep.chave == "outro").unwrap();
    assert_eq!(outro.pacote, "outro");

    let alias_direto = concat!(
        "[dependencies]\n",
        "motor = { package = \"astro-float\", version = \"0.9\" }\n",
    );
    let diretas = dependencias_declaradas_de_texto(alias_direto, raiz).unwrap();
    assert_eq!(violacoes_alias_astro_calculo(&diretas).len(), 1);
    assert_eq!(violacoes_alias_astro_calculo(&declaradas).len(), 1);
}
