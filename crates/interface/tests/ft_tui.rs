use calcli_interface::estado::EstadoTela;
use calcli_interface::tui::renderizar_tela;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

fn conteudo_buffer(terminal: &Terminal<TestBackend>) -> String {
    let buffer = terminal.backend().buffer();
    let mut linhas = Vec::new();
    for y in 0..buffer.area.height {
        let mut linha = String::new();
        for x in 0..buffer.area.width {
            linha.push_str(buffer[(x, y)].symbol());
        }
        linhas.push(linha);
    }
    linhas.join("\n")
}

#[test]
fn digitar_expressao_exibe_preview_exato_na_tui_headless() {
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut estado = EstadoTela::novo();
    estado.inserir_texto("0.1 + 0.2");

    terminal
        .draw(|frame| renderizar_tela(frame, &estado))
        .unwrap();
    let tela = conteudo_buffer(&terminal);

    assert!(
        tela.contains("0.1 + 0.2"),
        "esperava expressão visível na tela:\n{tela}"
    );
    assert!(
        tela.contains("0.3"),
        "esperava preview '0.3' visível na tela:\n{tela}"
    );
}

#[test]
fn historico_mostra_ultimo_resultado_apos_vinte_confirmacoes() {
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).unwrap();
    let mut estado = EstadoTela::novo();
    for indice in 1..=20 {
        estado.inserir_texto(&format!("{indice} + 1000"));
        estado.confirmar_expressao();
    }

    terminal
        .draw(|frame| renderizar_tela(frame, &estado))
        .unwrap();
    let tela = conteudo_buffer(&terminal);

    assert!(
        tela.contains("20 + 1000 = 1020"),
        "esperava último resultado visível no viewport:\n{tela}"
    );
}
