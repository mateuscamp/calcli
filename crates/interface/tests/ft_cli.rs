use std::io::Write;
use std::process::{Command, Stdio};

fn binario_calcli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_calcli"))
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
