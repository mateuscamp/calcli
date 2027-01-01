use std::io;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Frame;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};

use crate::estado::EstadoTela;

/// Guarda RAII para restaurar raw mode e alternate screen mesmo em erro.
struct RestauradorTerminal;

impl Drop for RestauradorTerminal {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
    }
}

/// Renderiza o layout estilo SpeedCrunch: histórico, preview ao vivo e barra de entrada.
pub fn renderizar_tela(frame: &mut Frame<'_>, estado: &EstadoTela) {
    let blocos = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(3),
            Constraint::Length(3),
            Constraint::Length(3),
        ])
        .split(frame.area());
    renderizar_historico(frame, estado, blocos[0]);
    renderizar_preview(frame, estado, blocos[1]);
    renderizar_entrada(frame, estado, blocos[2]);
}

/// Executa o loop interativo da TUI até o usuário solicitar saída.
pub fn executar_tui(estado: &mut EstadoTela) -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let _restaurador = RestauradorTerminal;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    while !estado.encerrar {
        terminal.draw(|frame| renderizar_tela(frame, estado))?;
        if event::poll(Duration::from_millis(50))?
            && let Event::Key(tecla) = event::read()?
            && tecla.kind == KeyEventKind::Press
        {
            aplicar_tecla(estado, tecla);
        }
    }
    Ok(())
}

fn aplicar_tecla(estado: &mut EstadoTela, tecla: KeyEvent) {
    if tecla.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(tecla.code, KeyCode::Char('c' | 'q'))
    {
        estado.solicitar_saida();
        return;
    }
    match tecla.code {
        KeyCode::Esc => estado.solicitar_saida(),
        KeyCode::Enter => estado.confirmar_expressao(),
        KeyCode::Backspace => estado.apagar_caractere(),
        KeyCode::Char(ch) => estado.inserir_caractere(ch),
        _ => {}
    }
}

fn renderizar_historico(frame: &mut Frame<'_>, estado: &EstadoTela, area: Rect) {
    let linhas: Vec<ListItem<'_>> = estado
        .historico
        .registros()
        .iter()
        .map(|reg| ListItem::new(format!("{} = {}", reg.expressao, reg.resultado)))
        .collect();
    let lista = List::new(linhas).block(
        Block::default()
            .borders(Borders::ALL)
            .title("calcli — Histórico (Esc/Ctrl+Q para sair)"),
    );
    frame.render_widget(lista, area);
}

fn renderizar_preview(frame: &mut Frame<'_>, estado: &EstadoTela, area: Rect) {
    let (texto, cor) = match &estado.preview {
        Ok(valor) => (valor.as_str().to_string(), Color::Green),
        Err(erro) => (format!("erro: {erro}"), Color::Red),
    };
    let bloco = Paragraph::new(texto)
        .style(Style::default().fg(cor))
        .block(Block::default().borders(Borders::ALL).title("Resultado"));
    frame.render_widget(bloco, area);
}

fn renderizar_entrada(frame: &mut Frame<'_>, estado: &EstadoTela, area: Rect) {
    let bloco = Paragraph::new(estado.entrada.as_str())
        .block(Block::default().borders(Borders::ALL).title("Expressão"));
    frame.render_widget(bloco, area);
}
