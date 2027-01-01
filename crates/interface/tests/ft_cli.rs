use std::ffi::OsStr;
use std::io::Write;
use std::process::{Command, Output, Stdio};

fn binario_calcli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_calcli"))
}

fn rodar(argumentos: &[&str]) -> std::io::Result<Output> {
    binario_calcli().args(argumentos).output()
}

#[test]
fn eval_com_string_unica_imprime_resultado_exato() {
    let saida = binario_calcli()
        .args(["--eval", "0.1 + 0.2"])
        .output()
        .unwrap();
    assert!(saida.status.success());
    assert_eq!(String::from_utf8_lossy(&saida.stdout), "0.3\n");
}

#[test]
fn eval_com_argumentos_soltos_soma_expressao() {
    let saida = binario_calcli()
        .args(["--eval", "2", "+", "2"])
        .output()
        .unwrap();
    assert!(saida.status.success());
    assert_eq!(String::from_utf8_lossy(&saida.stdout), "4\n");
}

#[test]
fn pipe_por_stdin_avalia_sem_abrir_tui() {
    let mut filho = binario_calcli()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    filho
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"10 / 4\n")
        .unwrap();
    let saida = filho.wait_with_output().unwrap();
    assert!(saida.status.success());
    assert_eq!(String::from_utf8_lossy(&saida.stdout), "2.5\n");
}

#[test]
fn divisao_por_zero_retorna_erro_no_stderr_e_codigo_nao_zero() {
    let saida = binario_calcli().args(["--eval", "1 / 0"]).output().unwrap();
    assert!(!saida.status.success());
    let stderr = String::from_utf8_lossy(&saida.stderr);
    assert!(stderr.contains("divisão por zero"), "stderr: {stderr}");
}

#[test]
fn stdin_acima_de_64kb_e_recusado_antes_de_avaliar() {
    let mut filho = binario_calcli()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let excesso = vec![b'1'; 64 * 1024 + 1];
    filho.stdin.as_mut().unwrap().write_all(&excesso).unwrap();
    let saida = filho.wait_with_output().unwrap();
    assert!(!saida.status.success());
    let stderr = String::from_utf8_lossy(&saida.stderr);
    assert!(
        stderr.contains("limite") || stderr.contains("excede"),
        "stderr: {stderr}"
    );
    assert!(saida.stdout.is_empty());
}

#[test]
fn escape_ansi_e_osc_na_entrada_nunca_aparece_cru_no_stderr() {
    let mut filho = binario_calcli()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    filho
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"1 \x1b]52;c;dGVzdA==\x07")
        .unwrap();
    let saida = filho.wait_with_output().unwrap();
    assert!(!saida.status.success());
    assert!(
        saida
            .stderr
            .iter()
            .all(|&byte| byte != 0x1b && byte != 0x07)
    );
    let stderr = String::from_utf8_lossy(&saida.stderr);
    assert!(stderr.contains("sintaxe inválida"), "stderr: {stderr}");
}

#[test]
fn eval_com_stateless_depois_da_expressao_avalia() {
    let saida = binario_calcli()
        .args(["--eval", "2 + 2", "--stateless"])
        .output()
        .unwrap();
    assert!(saida.status.success());
    assert_eq!(String::from_utf8_lossy(&saida.stdout), "4\n");
}

#[test]
fn eval_aceita_numero_negativo_sem_aspas() {
    let saida = binario_calcli()
        .args(["--eval", "-5", "+", "2"])
        .output()
        .unwrap();
    assert!(saida.status.success());
    assert_eq!(String::from_utf8_lossy(&saida.stdout), "-3\n");
}

#[test]
fn eval_com_separador_duplo_dash_trata_expressao_como_texto() {
    let negativa = binario_calcli()
        .args(["--eval", "--", "-5 + 2"])
        .output()
        .unwrap();
    assert!(negativa.status.success());
    assert_eq!(String::from_utf8_lossy(&negativa.stdout), "-3\n");

    for token in ["-h", "-e"] {
        let saida = binario_calcli()
            .args(["--eval", "--", token])
            .output()
            .unwrap();
        assert!(
            !saida.status.success(),
            "token {token} não deveria ser interpretado como flag: stdout={}",
            String::from_utf8_lossy(&saida.stdout)
        );
        let stderr = String::from_utf8_lossy(&saida.stderr);
        assert!(stderr.contains("sintaxe inválida"), "stderr: {stderr}");
        assert!(!stderr.contains("Usage:"), "stderr: {stderr}");
    }
}

#[test]
fn eval_aceita_expressoes_negativas_aspas_e_literais() {
    let casos: &[(&[&str], &str)] = &[
        (&["--eval", "-5 + 2"], "-3\n"),
        (&["--eval", "-(2 + 3)"], "-5\n"),
        (&["--eval", "-.5"], "-0.5\n"),
        (&["--eval", "-1e-5"], "-0.00001\n"),
        (&["--eval", "--1"], "1\n"),
        (&["--eval", "-5", "+", "2"], "-3\n"),
    ];
    for (argumentos, esperado) in casos {
        let saida = rodar(argumentos).unwrap();
        assert!(
            saida.status.success(),
            "falhou {argumentos:?}: {}",
            String::from_utf8_lossy(&saida.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&saida.stdout), *esperado);
    }
}

#[test]
fn stateless_funciona_antes_e_depois_da_expressao() {
    let depois = rodar(&["--eval", "2 + 2", "--stateless"]).unwrap();
    assert!(depois.status.success());
    assert_eq!(String::from_utf8_lossy(&depois.stdout), "4\n");

    let antes = rodar(&["--stateless", "--eval", "-5 + 2"]).unwrap();
    assert!(antes.status.success());
    assert_eq!(String::from_utf8_lossy(&antes.stdout), "-3\n");
}

#[test]
fn help_imprime_ajuda_e_flag_desconhecida_falha_com_codigo_dois() {
    for flag in ["--help", "-h"] {
        let saida = rodar(&[flag]).unwrap();
        assert!(saida.status.success(), "flag {flag} deveria retornar 0");
        assert!(
            String::from_utf8_lossy(&saida.stdout).contains("Usage:"),
            "flag {flag} deveria imprimir ajuda"
        );
    }
    let desconhecida = rodar(&["--flag-inexistente"]).unwrap();
    assert_eq!(desconhecida.status.code(), Some(2));
}

#[test]
fn version_curta_e_longa_imprimem_versao_do_workspace() {
    for flag in ["-V", "--version"] {
        let saida = rodar(&[flag]).unwrap();
        assert!(saida.status.success(), "flag {flag} deveria retornar 0");
        assert_eq!(String::from_utf8_lossy(&saida.stdout), "calcli 0.1.0\n");
    }
}

#[test]
fn flags_curtas_combinadas_de_ajuda_e_versao_funcionam() {
    for flag in ["-eh", "-he"] {
        let saida = rodar(&[flag]).unwrap();
        assert!(saida.status.success(), "flag {flag} deveria retornar 0");
        assert!(
            String::from_utf8_lossy(&saida.stdout).contains("Usage:"),
            "flag {flag} deveria imprimir ajuda"
        );
    }
    let versao = rodar(&["-eV"]).unwrap();
    assert!(versao.status.success(), "-eV deveria retornar 0");
    assert_eq!(String::from_utf8_lossy(&versao.stdout), "calcli 0.1.0\n");
    let duplicada = rodar(&["-ee"]).unwrap();
    assert_eq!(duplicada.status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn eval_com_argumento_nao_utf8_retorna_codigo_dois_sem_panic() {
    use std::os::unix::ffi::OsStrExt;

    let saida = binario_calcli()
        .arg("--eval")
        .arg(OsStr::from_bytes(&[0xff]))
        .output()
        .unwrap();
    assert_eq!(saida.status.code(), Some(2));
    assert!(!saida.status.code().is_some_and(|codigo| codigo == 101));
}
