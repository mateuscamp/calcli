use std::io;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use calcli_calculo::ErroCalculo;
use crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers,
};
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
use crate::tui_worker::{
    PedidoPreview, RespostaWorker, WorkerPreview, erro_fila_confirmacoes_cheia,
};

const ESPERA_EVENTO: Duration = Duration::from_millis(5);
const LIMITE_EVENTOS_POR_RODADA: usize = 256;

/// Guarda RAII para restaurar raw mode e alternate screen mesmo em erro.
struct RestauradorTerminal {
    tela_alternativa: bool,
    colagem_delimitada: bool,
}

impl Drop for RestauradorTerminal {
    fn drop(&mut self) {
        if self.colagem_delimitada {
            let _ = execute!(io::stdout(), DisableBracketedPaste);
        }
        let _ = disable_raw_mode();
        if self.tela_alternativa {
            let _ = execute!(io::stdout(), LeaveAlternateScreen);
        }
    }
}

struct SessaoTui {
    geracao: u64,
    sujo: bool,
    preview_em_voo: bool,
    confirmacoes_em_voo: usize,
}

impl SessaoTui {
    fn nova() -> Self {
        Self {
            geracao: 0,
            sujo: true,
            preview_em_voo: false,
            confirmacoes_em_voo: 0,
        }
    }

    fn tem_trabalho_em_voo(&self) -> bool {
        self.preview_em_voo || self.confirmacoes_em_voo > 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AcaoTecla {
    Nenhuma,
    Editar(bool),
    Confirmar,
    Sair,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EfeitoEvento {
    Nenhum,
    Editou,
    Confirmou,
    FilaConfirmacoesCheia,
}

#[derive(Default)]
struct EstadoLote {
    alterou: bool,
    fila_cheia: bool,
}

impl EstadoLote {
    fn aplicar(&mut self, efeito: EfeitoEvento) {
        match efeito {
            EfeitoEvento::Nenhum => {}
            EfeitoEvento::Editou => self.alterou = true,
            EfeitoEvento::Confirmou => self.alterou = false,
            EfeitoEvento::FilaConfirmacoesCheia => {
                self.alterou = false;
                self.fila_cheia = true;
            }
        }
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
    let mut restaurador = RestauradorTerminal {
        tela_alternativa: false,
        colagem_delimitada: false,
    };
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    restaurador.tela_alternativa = true;
    execute!(stdout, EnableBracketedPaste)?;
    restaurador.colagem_delimitada = true;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let (worker, receber_resposta) = WorkerPreview::iniciar()?;
    let mut sessao_tui = SessaoTui::nova();
    while !estado.encerrar {
        rodar_iteracao_tui(
            &mut terminal,
            estado,
            &worker,
            &receber_resposta,
            &mut sessao_tui,
        )?;
    }
    Ok(())
}

fn rodar_iteracao_tui(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    estado: &mut EstadoTela,
    worker: &WorkerPreview,
    receber_resposta: &Receiver<RespostaWorker>,
    sessao_tui: &mut SessaoTui,
) -> io::Result<()> {
    processar_respostas(estado, receber_resposta, sessao_tui)?;
    desenhar_se_sujo(terminal, estado, sessao_tui)?;
    if !sessao_tui.tem_trabalho_em_voo() {
        let primeiro = event::read()?;
        return drenar_eventos_de(
            Some(primeiro),
            estado,
            worker,
            sessao_tui,
            ler_evento_imediato,
        );
    }
    if event::poll(ESPERA_EVENTO)? {
        return drenar_eventos_de(None, estado, worker, sessao_tui, ler_evento_imediato);
    }
    Ok(())
}

fn desenhar_se_sujo(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    estado: &EstadoTela,
    sessao_tui: &mut SessaoTui,
) -> io::Result<()> {
    if !sessao_tui.sujo {
        return Ok(());
    }
    terminal.draw(|frame| renderizar_tela(frame, estado))?;
    sessao_tui.sujo = false;
    Ok(())
}

fn tentar_receber(receber: &Receiver<RespostaWorker>) -> io::Result<Option<RespostaWorker>> {
    match receber.try_recv() {
        Ok(resposta) => Ok(Some(resposta)),
        Err(TryRecvError::Empty) => Ok(None),
        Err(TryRecvError::Disconnected) => Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "worker de preview desconectado",
        )),
    }
}

fn processar_respostas(
    estado: &mut EstadoTela,
    receber: &Receiver<RespostaWorker>,
    sessao_tui: &mut SessaoTui,
) -> io::Result<()> {
    while let Some(resposta) = tentar_receber(receber)? {
        processar_resposta(estado, resposta, sessao_tui);
    }
    Ok(())
}

fn processar_resposta(
    estado: &mut EstadoTela,
    resposta: RespostaWorker,
    sessao_tui: &mut SessaoTui,
) {
    match resposta {
        RespostaWorker::Previsualizacao { geracao, resultado } => {
            atender_previsualizacao(estado, geracao, resultado, sessao_tui);
        }
        RespostaWorker::Confirmacao { texto, resultado } => {
            atender_confirmacao(estado, texto, resultado, sessao_tui);
        }
    }
}

fn atender_previsualizacao(
    estado: &mut EstadoTela,
    geracao: u64,
    resultado: Result<String, ErroCalculo>,
    sessao_tui: &mut SessaoTui,
) {
    if geracao != sessao_tui.geracao {
        return;
    }
    estado.aplicar_resultado_preview(resultado);
    sessao_tui.preview_em_voo = false;
    sessao_tui.sujo = true;
}

fn atender_confirmacao(
    estado: &mut EstadoTela,
    texto: String,
    resultado: Result<String, ErroCalculo>,
    sessao_tui: &mut SessaoTui,
) {
    sessao_tui.confirmacoes_em_voo = sessao_tui.confirmacoes_em_voo.saturating_sub(1);
    sessao_tui.sujo = true;
    match resultado {
        Ok(valor) => estado.registrar_confirmacao(&texto, valor),
        Err(erro) => estado.restaurar_confirmacao_com_erro(&texto, erro),
    }
}

fn ler_evento_imediato() -> io::Result<Option<Event>> {
    if !event::poll(Duration::ZERO)? {
        return Ok(None);
    }
    Ok(Some(event::read()?))
}

fn drenar_eventos_de<F>(
    primeiro: Option<Event>,
    estado: &mut EstadoTela,
    worker: &WorkerPreview,
    sessao_tui: &mut SessaoTui,
    mut proximo_imediato: F,
) -> io::Result<()>
where
    F: FnMut() -> io::Result<Option<Event>>,
{
    let mut lote = EstadoLote::default();
    let mut quantidade = 0usize;
    if let Some(evento) = primeiro {
        quantidade = 1;
        lote.aplicar(tratar_evento_lido(evento, estado, worker, sessao_tui));
    }
    while quantidade < LIMITE_EVENTOS_POR_RODADA && !estado.encerrar && !lote.fila_cheia {
        let Some(evento) = proximo_imediato()? else {
            break;
        };
        quantidade += 1;
        lote.aplicar(tratar_evento_lido(evento, estado, worker, sessao_tui));
    }
    finalizar_lote_edicao(estado, lote.alterou, worker, sessao_tui);
    Ok(())
}

fn marcar_sujo(sessao_tui: &mut SessaoTui) -> EfeitoEvento {
    sessao_tui.sujo = true;
    EfeitoEvento::Nenhum
}

fn tratar_evento_lido(
    evento: Event,
    estado: &mut EstadoTela,
    worker: &WorkerPreview,
    sessao_tui: &mut SessaoTui,
) -> EfeitoEvento {
    match evento {
        Event::Key(tecla) if aceita_tecla(&tecla) => {
            aplicar_tecla_lote(estado, tecla, worker, sessao_tui)
        }
        Event::Paste(texto) => aplicar_colagem(estado, &texto, sessao_tui),
        Event::Resize(_, _) => marcar_sujo(sessao_tui),
        _ => EfeitoEvento::Nenhum,
    }
}

fn aplicar_colagem(
    estado: &mut EstadoTela,
    texto: &str,
    sessao_tui: &mut SessaoTui,
) -> EfeitoEvento {
    sessao_tui.sujo = true;
    if estado.inserir_texto_sem_preview(texto) {
        EfeitoEvento::Editou
    } else {
        EfeitoEvento::Nenhum
    }
}

fn aceita_tecla(tecla: &KeyEvent) -> bool {
    matches!(tecla.kind, KeyEventKind::Press | KeyEventKind::Repeat)
}

#[cfg(test)]
fn processar_lote_teclas(
    estado: &mut EstadoTela,
    teclas: impl IntoIterator<Item = KeyEvent>,
    worker: &WorkerPreview,
    sessao_tui: &mut SessaoTui,
) {
    let mut iterador = teclas.into_iter();
    let _ = drenar_eventos_de(None, estado, worker, sessao_tui, || {
        Ok(iterador.next().map(Event::Key))
    });
}

fn aplicar_tecla_lote(
    estado: &mut EstadoTela,
    tecla: KeyEvent,
    worker: &WorkerPreview,
    sessao_tui: &mut SessaoTui,
) -> EfeitoEvento {
    sessao_tui.sujo = true;
    let acao = interpretar_tecla(estado, tecla);
    match acao {
        AcaoTecla::Editar(true) => EfeitoEvento::Editou,
        AcaoTecla::Editar(false) | AcaoTecla::Nenhuma | AcaoTecla::Sair => EfeitoEvento::Nenhum,
        AcaoTecla::Confirmar => confirmar_para_worker(estado, worker, sessao_tui),
    }
}

fn pode_confirmar(estado: &EstadoTela) -> bool {
    !estado.entrada_excedida && !estado.entrada.trim().is_empty()
}

fn solicitar_saida(estado: &mut EstadoTela) -> AcaoTecla {
    estado.solicitar_saida();
    AcaoTecla::Sair
}

fn caractere_editavel(tecla: &KeyEvent) -> bool {
    !tecla
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}

fn interpretar_tecla(estado: &mut EstadoTela, tecla: KeyEvent) -> AcaoTecla {
    if tecla.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(tecla.code, KeyCode::Char('c' | 'C' | 'q' | 'Q'))
    {
        return solicitar_saida(estado);
    }
    match tecla.code {
        KeyCode::Esc => solicitar_saida(estado),
        KeyCode::Enter if pode_confirmar(estado) => AcaoTecla::Confirmar,
        KeyCode::Enter => AcaoTecla::Nenhuma,
        KeyCode::Backspace => AcaoTecla::Editar(estado.apagar_caractere_sem_preview()),
        KeyCode::Char(ch) if caractere_editavel(&tecla) => {
            AcaoTecla::Editar(estado.inserir_caractere_sem_preview(ch))
        }
        _ => AcaoTecla::Nenhuma,
    }
}

fn confirmar_para_worker(
    estado: &mut EstadoTela,
    worker: &WorkerPreview,
    sessao_tui: &mut SessaoTui,
) -> EfeitoEvento {
    let texto = std::mem::take(&mut estado.entrada);
    estado.preview = Ok(String::new());
    invalidar_preview(sessao_tui, worker);
    if let Err(texto_devolvido) = worker.enviar_confirmacao(texto) {
        estado.entrada = texto_devolvido;
        estado.preview = Err(erro_fila_confirmacoes_cheia());
        return EfeitoEvento::FilaConfirmacoesCheia;
    }
    sessao_tui.confirmacoes_em_voo += 1;
    EfeitoEvento::Confirmou
}

fn invalidar_preview(sessao_tui: &mut SessaoTui, worker: &WorkerPreview) {
    if !sessao_tui.preview_em_voo {
        return;
    }
    sessao_tui.geracao = sessao_tui.geracao.saturating_add(1);
    sessao_tui.preview_em_voo = false;
    worker.cancelar_preview();
}

fn finalizar_lote_edicao(
    estado: &mut EstadoTela,
    alterou: bool,
    worker: &WorkerPreview,
    sessao_tui: &mut SessaoTui,
) {
    if estado.encerrar || estado.entrada_excedida {
        invalidar_preview(sessao_tui, worker);
        return;
    }
    if !alterou {
        return;
    }
    sessao_tui.sujo = true;
    if estado.entrada.trim().is_empty() {
        estado.preview = Ok(String::new());
        invalidar_preview(sessao_tui, worker);
        return;
    }
    sessao_tui.geracao = sessao_tui.geracao.saturating_add(1);
    sessao_tui.preview_em_voo = true;
    worker.enviar_preview(PedidoPreview {
        geracao: sessao_tui.geracao,
        texto: estado.entrada.clone(),
        cancelamento: Arc::new(AtomicBool::new(false)),
    });
}

fn renderizar_historico(frame: &mut Frame<'_>, estado: &EstadoTela, area: Rect) {
    let altura_visivel = area.height.saturating_sub(2) as usize;
    let registros = estado.historico.registros();
    let inicio = registros.len().saturating_sub(altura_visivel);
    let linhas: Vec<ListItem<'_>> = registros
        .iter()
        .skip(inicio)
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

#[cfg(test)]
#[path = "tui_testes.rs"]
mod testes;
