use std::sync::mpsc;

use calcli_calculo::{AmbienteCalculo, ErroCalculo};

use super::*;
use crate::estado::LIMITE_ENTRADA_TELA_BYTES;
use crate::tui_worker::avaliar_com_prazo_explicito;

fn tecla(codigo: KeyCode) -> KeyEvent {
    KeyEvent::new(codigo, KeyModifiers::NONE)
}

fn teclas_de_texto(texto: &str) -> Vec<KeyEvent> {
    texto.chars().map(|ch| tecla(KeyCode::Char(ch))).collect()
}

fn aguardar_respostas(
    estado: &mut EstadoTela,
    receber: &Receiver<RespostaWorker>,
    sessao_tui: &mut SessaoTui,
    quantidade: usize,
) -> Result<(), String> {
    for _ in 0..quantidade {
        let resposta = receber
            .recv_timeout(Duration::from_secs(5))
            .map_err(|erro| format!("worker não respondeu a tempo: {erro}"))?;
        processar_resposta(estado, resposta, sessao_tui);
    }
    Ok(())
}

#[test]
fn rajada_com_enters_registra_ambas_as_confirmacoes() {
    let (worker, receber) = WorkerPreview::iniciar().unwrap();
    let mut estado = EstadoTela::novo();
    let mut sessao_tui = SessaoTui::nova();
    let mut teclas = teclas_de_texto("2+2");
    teclas.push(tecla(KeyCode::Enter));
    teclas.extend(teclas_de_texto("3+3"));
    teclas.push(tecla(KeyCode::Enter));

    processar_lote_teclas(&mut estado, teclas, &worker, &mut sessao_tui);
    assert_eq!(estado.entrada, "");
    assert_eq!(sessao_tui.confirmacoes_em_voo, 2);
    aguardar_respostas(&mut estado, &receber, &mut sessao_tui, 2).unwrap();

    assert_eq!(estado.entrada, "");
    assert_eq!(estado.historico.registros().len(), 2);
    assert_eq!(estado.historico.registros()[0].expressao, "2+2");
    assert_eq!(estado.historico.registros()[0].resultado, "4");
    assert_eq!(estado.historico.registros()[1].expressao, "3+3");
    assert_eq!(estado.historico.registros()[1].resultado, "6");
}

#[test]
fn enter_com_expressao_invalida_restaura_entrada_e_erro() {
    let (worker, receber) = WorkerPreview::iniciar().unwrap();
    let mut estado = EstadoTela::novo();
    let mut sessao_tui = SessaoTui::nova();
    let mut teclas = teclas_de_texto("2+");
    teclas.push(tecla(KeyCode::Enter));

    processar_lote_teclas(&mut estado, teclas, &worker, &mut sessao_tui);
    assert_eq!(estado.entrada, "");
    aguardar_respostas(&mut estado, &receber, &mut sessao_tui, 1).unwrap();

    assert_eq!(estado.entrada, "2+");
    assert!(estado.preview.is_err());
    assert!(estado.historico.registros().is_empty());
}

#[test]
fn resposta_de_geracao_obsoleta_e_descartada_e_recente_prevalece() {
    let (worker, _receber) = WorkerPreview::iniciar().unwrap();
    let mut estado = EstadoTela::novo();
    let mut sessao_tui = SessaoTui::nova();
    processar_lote_teclas(
        &mut estado,
        teclas_de_texto("1+1"),
        &worker,
        &mut sessao_tui,
    );
    let geracao_antiga = sessao_tui.geracao;
    processar_lote_teclas(&mut estado, teclas_de_texto("+1"), &worker, &mut sessao_tui);
    let geracao_recente = sessao_tui.geracao;
    assert!(geracao_recente > geracao_antiga);

    let (enviar, receber_sintetico) = mpsc::channel();
    enviar
        .send(RespostaWorker::Previsualizacao {
            geracao: geracao_antiga,
            resultado: Ok("999".to_string()),
        })
        .unwrap();
    processar_respostas(&mut estado, &receber_sintetico, &mut sessao_tui).unwrap();
    assert_eq!(estado.preview, Ok(String::new()));
    assert!(sessao_tui.preview_em_voo);

    enviar
        .send(RespostaWorker::Previsualizacao {
            geracao: geracao_recente,
            resultado: Ok("3".to_string()),
        })
        .unwrap();
    processar_respostas(&mut estado, &receber_sintetico, &mut sessao_tui).unwrap();
    assert_eq!(estado.preview, Ok("3".to_string()));
    assert!(!sessao_tui.preview_em_voo);

    enviar
        .send(RespostaWorker::Previsualizacao {
            geracao: geracao_antiga,
            resultado: Ok("888".to_string()),
        })
        .unwrap();
    processar_respostas(&mut estado, &receber_sintetico, &mut sessao_tui).unwrap();
    assert_eq!(estado.preview, Ok("3".to_string()));
    assert!(!sessao_tui.preview_em_voo);
}

#[test]
fn avaliar_com_prazo_explicito_respeita_zero_e_cancelamento() {
    let mut ambiente = AmbienteCalculo::novo();
    let sem_cancelar = Arc::new(AtomicBool::new(false));
    let expirado = avaliar_com_prazo_explicito(&mut ambiente, "1+1", &sem_cancelar, Duration::ZERO);
    assert!(matches!(expirado, Err(ErroCalculo::LimiteExcedido { .. })));
    let cancelado = Arc::new(AtomicBool::new(true));
    let resultado =
        avaliar_com_prazo_explicito(&mut ambiente, "1+1", &cancelado, Duration::from_secs(1));
    assert!(matches!(resultado, Err(ErroCalculo::LimiteExcedido { .. })));
}

#[test]
fn entrada_cheia_com_teclas_extras_nao_amplia_preview_nem_atualiza() {
    let (worker, _receber) = WorkerPreview::iniciar().unwrap();
    let mut estado = EstadoTela::novo();
    let mut sessao_tui = SessaoTui::nova();
    estado.entrada = "1".repeat(LIMITE_ENTRADA_TELA_BYTES);
    let teclas: Vec<KeyEvent> = (0..100).map(|_| tecla(KeyCode::Char('x'))).collect();

    processar_lote_teclas(&mut estado, teclas, &worker, &mut sessao_tui);

    assert_eq!(estado.entrada.len(), LIMITE_ENTRADA_TELA_BYTES);
    assert!(estado.entrada_excedida);
    assert_eq!(sessao_tui.geracao, 0);
    assert!(estado.preview.is_err());
    assert!(worker.total_pendentes() <= 1);
}

#[test]
fn lote_de_edicao_coalesce_um_unico_pedido_de_preview() {
    let (worker, _receber) = WorkerPreview::iniciar().unwrap();
    let mut estado = EstadoTela::novo();
    let mut sessao_tui = SessaoTui::nova();

    processar_lote_teclas(
        &mut estado,
        teclas_de_texto("2+2"),
        &worker,
        &mut sessao_tui,
    );

    assert_eq!(estado.entrada, "2+2");
    assert_eq!(sessao_tui.geracao, 1);
    assert_eq!(estado.preview, Ok(String::new()));
}

#[test]
fn controle_e_alt_nao_alteram_e_shift_insere_normal() {
    let (worker, _receber) = WorkerPreview::iniciar().unwrap();
    let mut estado = EstadoTela::novo();
    let mut sessao_tui = SessaoTui::nova();
    let teclas = [
        KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL),
        KeyEvent::new(KeyCode::Char('1'), KeyModifiers::ALT),
        KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Char('+'), KeyModifiers::SHIFT),
        KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE),
    ];

    processar_lote_teclas(&mut estado, teclas, &worker, &mut sessao_tui);

    assert_eq!(estado.entrada, "2+2");
    assert_eq!(sessao_tui.geracao, 1);
}

#[test]
fn ctrl_c_encerra_sem_enviar_preview() {
    let (worker, _receber) = WorkerPreview::iniciar().unwrap();
    let mut estado = EstadoTela::novo();
    let mut sessao_tui = SessaoTui::nova();

    processar_lote_teclas(
        &mut estado,
        [KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)],
        &worker,
        &mut sessao_tui,
    );

    assert!(estado.encerrar);
    assert_eq!(sessao_tui.geracao, 0);
}

#[test]
fn lote_com_digitacao_enter_em_fila_cheia_preserva_erro_e_para_lote() {
    let (worker, _receber) = WorkerPreview::iniciar().unwrap();
    worker.encher_fila_confirmacoes_para_teste();
    let mut estado = EstadoTela::novo();
    let mut sessao_tui = SessaoTui::nova();
    let mut teclas = teclas_de_texto("2+2");
    teclas.push(tecla(KeyCode::Enter));
    teclas.extend(teclas_de_texto("3+3"));

    processar_lote_teclas(&mut estado, teclas, &worker, &mut sessao_tui);

    assert_eq!(estado.entrada, "2+2");
    assert_eq!(estado.preview, Err(erro_fila_confirmacoes_cheia()));
    assert!(!sessao_tui.preview_em_voo);
    assert_eq!(sessao_tui.geracao, 0);
}

#[test]
fn caminho_ocioso_coalesce_primeiro_evento_com_fila_imediata() {
    let (worker, _receber) = WorkerPreview::iniciar().unwrap();
    let mut estado = EstadoTela::novo();
    let mut sessao_tui = SessaoTui::nova();
    let mut pendentes = [
        Event::Key(tecla(KeyCode::Char('+'))),
        Event::Key(tecla(KeyCode::Char('2'))),
    ]
    .into_iter();

    drenar_eventos_de(
        Some(Event::Key(tecla(KeyCode::Char('2')))),
        &mut estado,
        &worker,
        &mut sessao_tui,
        || Ok(pendentes.next()),
    )
    .unwrap();

    assert_eq!(estado.entrada, "2+2");
    assert_eq!(sessao_tui.geracao, 1);
}

#[test]
fn evento_paste_normaliza_quebra_de_linha_e_dispara_preview() {
    let (worker, _receber) = WorkerPreview::iniciar().unwrap();
    let mut estado = EstadoTela::novo();
    let mut sessao_tui = SessaoTui::nova();
    sessao_tui.sujo = false;

    drenar_eventos_de(
        Some(Event::Paste("2 +\r\n2".to_string())),
        &mut estado,
        &worker,
        &mut sessao_tui,
        || Ok(None),
    )
    .unwrap();

    assert_eq!(estado.entrada, "2 + 2");
    assert!(sessao_tui.sujo);
    assert_eq!(sessao_tui.geracao, 1);
}

#[test]
fn colagem_que_excede_teto_a_partir_de_quase_cheia_invalida_preview() {
    let (worker, _receber) = WorkerPreview::iniciar().unwrap();
    let mut estado = EstadoTela::novo();
    let mut sessao_tui = SessaoTui::nova();
    estado.entrada = "1".repeat(LIMITE_ENTRADA_TELA_BYTES - 1);
    sessao_tui.preview_em_voo = true;
    sessao_tui.geracao = 1;

    drenar_eventos_de(
        Some(Event::Paste("12".to_string())),
        &mut estado,
        &worker,
        &mut sessao_tui,
        || Ok(None),
    )
    .unwrap();

    assert!(estado.entrada_excedida);
    assert!(!sessao_tui.preview_em_voo);
    assert!(estado.preview.is_err());
}
