use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use calcli_calculo::{AmbienteCalculo, ErroCalculo, Expressao};

/// Prazo máximo de uma avaliação de preview antes de cancelamento cooperativo (ADR-0001).
pub(crate) const PRAZO_PREVIEW: Duration = Duration::from_millis(100);
pub(crate) const LIMITE_CONFIRMACOES_PENDENTES: usize = 64;

pub(crate) struct PedidoPreview {
    pub(crate) geracao: u64,
    pub(crate) texto: String,
    pub(crate) cancelamento: Arc<AtomicBool>,
}

struct PedidoConfirmacao {
    texto: String,
}

struct FilaWorker {
    encerrar: bool,
    preview_pendente: Option<PedidoPreview>,
    cancelamento_preview_ativo: Option<Arc<AtomicBool>>,
    confirmacoes: VecDeque<PedidoConfirmacao>,
}

impl FilaWorker {
    fn vazia() -> Self {
        Self {
            encerrar: false,
            preview_pendente: None,
            cancelamento_preview_ativo: None,
            confirmacoes: VecDeque::new(),
        }
    }
}

pub(crate) enum RespostaWorker {
    Previsualizacao {
        geracao: u64,
        resultado: Result<String, ErroCalculo>,
    },
    Confirmacao {
        texto: String,
        resultado: Result<String, ErroCalculo>,
    },
}

enum TarefaWorker {
    Preview(PedidoPreview),
    Confirmacao(PedidoConfirmacao),
}

pub(crate) struct WorkerPreview {
    compartilhado: Arc<(Mutex<FilaWorker>, Condvar)>,
    encerramento: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

fn travar<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|envenenado| envenenado.into_inner())
}

fn cancelar_preview_ativo(fila: &mut FilaWorker) {
    if let Some(flag) = fila.cancelamento_preview_ativo.take() {
        flag.store(true, Ordering::Relaxed);
    }
}

impl WorkerPreview {
    pub(crate) fn iniciar() -> io::Result<(Self, Receiver<RespostaWorker>)> {
        let compartilhado = Arc::new((Mutex::new(FilaWorker::vazia()), Condvar::new()));
        let encerramento = Arc::new(AtomicBool::new(false));
        let (enviar_resposta, receber_resposta) = mpsc::channel();
        let compartilhado_worker = Arc::clone(&compartilhado);
        let encerramento_worker = Arc::clone(&encerramento);
        let handle = thread::Builder::new()
            .name("calcli-preview".to_string())
            .spawn(move || {
                executar_worker(
                    &compartilhado_worker,
                    &encerramento_worker,
                    &enviar_resposta,
                )
            })?;
        let worker = Self {
            compartilhado,
            encerramento,
            handle: Some(handle),
        };
        Ok((worker, receber_resposta))
    }

    pub(crate) fn enviar_preview(&self, pedido: PedidoPreview) {
        let (mutex, condvar) = &*self.compartilhado;
        let mut fila = travar(mutex);
        cancelar_preview_ativo(&mut fila);
        if let Some(anterior) = fila.preview_pendente.replace(pedido) {
            anterior.cancelamento.store(true, Ordering::Relaxed);
        }
        condvar.notify_one();
    }

    pub(crate) fn cancelar_preview(&self) {
        let (mutex, _) = &*self.compartilhado;
        let mut fila = travar(mutex);
        cancelar_preview_ativo(&mut fila);
        if let Some(pendente) = fila.preview_pendente.take() {
            pendente.cancelamento.store(true, Ordering::Relaxed);
        }
    }

    pub(crate) fn enviar_confirmacao(&self, texto: String) -> Result<(), String> {
        let (mutex, condvar) = &*self.compartilhado;
        let mut fila = travar(mutex);
        if fila.confirmacoes.len() >= LIMITE_CONFIRMACOES_PENDENTES {
            return Err(texto);
        }
        fila.confirmacoes.push_back(PedidoConfirmacao { texto });
        condvar.notify_one();
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn total_pendentes(&self) -> usize {
        let (mutex, _) = &*self.compartilhado;
        let fila = travar(mutex);
        usize::from(fila.preview_pendente.is_some()) + fila.confirmacoes.len()
    }

    #[cfg(test)]
    pub(crate) fn encher_fila_confirmacoes_para_teste(&self) {
        let (mutex, condvar) = &*self.compartilhado;
        let mut fila = travar(mutex);
        fila.encerrar = true;
        while fila.confirmacoes.len() < LIMITE_CONFIRMACOES_PENDENTES {
            fila.confirmacoes.push_back(PedidoConfirmacao {
                texto: String::from("1+1"),
            });
        }
        condvar.notify_all();
    }
}

impl Drop for WorkerPreview {
    fn drop(&mut self) {
        self.encerramento.store(true, Ordering::Relaxed);
        let (mutex, condvar) = &*self.compartilhado;
        let mut fila = travar(mutex);
        fila.encerrar = true;
        cancelar_preview_ativo(&mut fila);
        if let Some(pendente) = fila.preview_pendente.take() {
            pendente.cancelamento.store(true, Ordering::Relaxed);
        }
        fila.confirmacoes.clear();
        condvar.notify_all();
        drop(fila);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn retirar_pronta(fila: &mut FilaWorker) -> Option<TarefaWorker> {
    if let Some(confirmacao) = fila.confirmacoes.pop_front() {
        return Some(TarefaWorker::Confirmacao(confirmacao));
    }
    let preview = fila.preview_pendente.take()?;
    fila.cancelamento_preview_ativo = Some(Arc::clone(&preview.cancelamento));
    Some(TarefaWorker::Preview(preview))
}

fn retirar_tarefa(compartilhado: &Arc<(Mutex<FilaWorker>, Condvar)>) -> Option<TarefaWorker> {
    let (mutex, condvar) = &**compartilhado;
    let mut fila = travar(mutex);
    while !fila.encerrar && fila.confirmacoes.is_empty() && fila.preview_pendente.is_none() {
        fila = condvar
            .wait(fila)
            .unwrap_or_else(|envenenado| envenenado.into_inner());
    }
    if fila.encerrar {
        return None;
    }
    retirar_pronta(&mut fila)
}

fn executar_tarefa(
    ambiente: &mut AmbienteCalculo,
    tarefa: TarefaWorker,
    compartilhado: &Arc<(Mutex<FilaWorker>, Condvar)>,
    encerramento: &Arc<AtomicBool>,
    enviar_resposta: &Sender<RespostaWorker>,
) -> bool {
    match tarefa {
        TarefaWorker::Preview(pedido) => executar_preview(
            ambiente,
            pedido,
            compartilhado,
            encerramento,
            enviar_resposta,
        ),
        TarefaWorker::Confirmacao(pedido) => {
            executar_confirmacao(ambiente, pedido, encerramento, enviar_resposta)
        }
    }
}

fn executar_preview(
    ambiente: &mut AmbienteCalculo,
    pedido: PedidoPreview,
    compartilhado: &Arc<(Mutex<FilaWorker>, Condvar)>,
    encerramento: &Arc<AtomicBool>,
    enviar_resposta: &Sender<RespostaWorker>,
) -> bool {
    let resultado = avaliar_com_flags_e_prazo(
        ambiente,
        &pedido.texto,
        pedido.cancelamento.as_ref(),
        encerramento,
        PRAZO_PREVIEW,
    );
    limpar_cancelamento_ativo(compartilhado, &pedido.cancelamento);
    enviar_resposta
        .send(RespostaWorker::Previsualizacao {
            geracao: pedido.geracao,
            resultado,
        })
        .is_ok()
}

fn limpar_cancelamento_ativo(
    compartilhado: &Arc<(Mutex<FilaWorker>, Condvar)>,
    cancelamento: &Arc<AtomicBool>,
) {
    let (mutex, _) = &**compartilhado;
    let mut fila = travar(mutex);
    let ainda_e_deste = fila
        .cancelamento_preview_ativo
        .as_ref()
        .is_some_and(|flag| Arc::ptr_eq(flag, cancelamento));
    if ainda_e_deste {
        fila.cancelamento_preview_ativo = None;
    }
}

fn executar_confirmacao(
    ambiente: &mut AmbienteCalculo,
    pedido: PedidoConfirmacao,
    encerramento: &Arc<AtomicBool>,
    enviar_resposta: &Sender<RespostaWorker>,
) -> bool {
    let resultado =
        avaliar_com_prazo_explicito(ambiente, &pedido.texto, encerramento, PRAZO_PREVIEW);
    enviar_resposta
        .send(RespostaWorker::Confirmacao {
            texto: pedido.texto,
            resultado,
        })
        .is_ok()
}

fn executar_worker(
    compartilhado: &Arc<(Mutex<FilaWorker>, Condvar)>,
    encerramento: &Arc<AtomicBool>,
    enviar_resposta: &Sender<RespostaWorker>,
) {
    let mut ambiente = AmbienteCalculo::novo();
    let mut tarefa = retirar_tarefa(compartilhado);
    while let Some(atual) = tarefa {
        let continua = executar_tarefa(
            &mut ambiente,
            atual,
            compartilhado,
            encerramento,
            enviar_resposta,
        );
        tarefa = if continua {
            retirar_tarefa(compartilhado)
        } else {
            None
        };
    }
}

fn erro_cancelamento() -> ErroCalculo {
    ErroCalculo::LimiteExcedido {
        recebido: "cancelamento solicitado".to_string(),
        esperado: format!(
            "avaliação concluída em até {} ms",
            PRAZO_PREVIEW.as_millis()
        ),
    }
}

pub(crate) fn erro_fila_confirmacoes_cheia() -> ErroCalculo {
    ErroCalculo::LimiteExcedido {
        recebido: "fila de confirmações cheia".to_string(),
        esperado: format!("até {LIMITE_CONFIRMACOES_PENDENTES} confirmações pendentes"),
    }
}

pub(crate) fn avaliar_com_prazo_explicito(
    ambiente: &mut AmbienteCalculo,
    texto: &str,
    cancelamento: &Arc<AtomicBool>,
    prazo: Duration,
) -> Result<String, ErroCalculo> {
    let sem_encerramento = AtomicBool::new(false);
    avaliar_com_flags_e_prazo(
        ambiente,
        texto,
        cancelamento.as_ref(),
        &sem_encerramento,
        prazo,
    )
}

fn avaliar_com_flags_e_prazo(
    ambiente: &mut AmbienteCalculo,
    texto: &str,
    cancelamento: &AtomicBool,
    encerramento: &AtomicBool,
    prazo: Duration,
) -> Result<String, ErroCalculo> {
    if texto.trim().is_empty() {
        return Ok(String::new());
    }
    if cancelamento.load(Ordering::Relaxed) || encerramento.load(Ordering::Relaxed) {
        return Err(erro_cancelamento());
    }
    let inicio = Instant::now();
    let deve_cancelar = || {
        cancelamento.load(Ordering::Relaxed)
            || encerramento.load(Ordering::Relaxed)
            || inicio.elapsed() >= prazo
    };
    let expressao = Expressao::nova(texto);
    ambiente
        .avaliar_cancelavel(&expressao, &deve_cancelar)
        .map(|grandeza| grandeza.como_str().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worker_sem_thread(fila: FilaWorker, encerramento: Arc<AtomicBool>) -> WorkerPreview {
        WorkerPreview {
            compartilhado: Arc::new((Mutex::new(fila), Condvar::new())),
            encerramento,
            handle: None,
        }
    }

    fn fila_com_preview_pronto(cancelamento: &Arc<AtomicBool>) -> FilaWorker {
        let mut fila = FilaWorker::vazia();
        fila.preview_pendente = Some(PedidoPreview {
            geracao: 1,
            texto: "1+1".to_string(),
            cancelamento: Arc::clone(cancelamento),
        });
        fila
    }

    #[test]
    fn retirar_pronta_registra_cancelamento_preview_ativo() {
        let cancelamento = Arc::new(AtomicBool::new(false));
        let mut fila = fila_com_preview_pronto(&cancelamento);
        let tarefa = retirar_pronta(&mut fila).expect("preview pronto");
        assert!(matches!(tarefa, TarefaWorker::Preview(_)));
        assert!(
            fila.cancelamento_preview_ativo
                .as_ref()
                .is_some_and(|flag| Arc::ptr_eq(flag, &cancelamento)),
            "retirar_pronta deve registrar cancelamento ativo sob o mesmo lock"
        );
        cancelar_preview_ativo(&mut fila);
        assert!(cancelamento.load(Ordering::Relaxed));
    }

    #[test]
    fn cancelar_preview_apos_retirar_pronta_cancela_pedido_ativo() {
        let cancelamento = Arc::new(AtomicBool::new(false));
        let fila = fila_com_preview_pronto(&cancelamento);
        let mut fila = fila;
        assert!(matches!(
            retirar_pronta(&mut fila),
            Some(TarefaWorker::Preview(_))
        ));
        let worker = worker_sem_thread(fila, Arc::new(AtomicBool::new(false)));
        worker.cancelar_preview();
        assert!(cancelamento.load(Ordering::Relaxed));
    }

    #[test]
    fn enviar_preview_apos_retirar_pronta_cancela_pedido_ativo() {
        let cancelamento = Arc::new(AtomicBool::new(false));
        let mut fila = fila_com_preview_pronto(&cancelamento);
        assert!(matches!(
            retirar_pronta(&mut fila),
            Some(TarefaWorker::Preview(_))
        ));
        let worker = worker_sem_thread(fila, Arc::new(AtomicBool::new(false)));
        worker.enviar_preview(PedidoPreview {
            geracao: 2,
            texto: "2+2".to_string(),
            cancelamento: Arc::new(AtomicBool::new(false)),
        });
        assert!(cancelamento.load(Ordering::Relaxed));
    }

    #[test]
    fn drop_com_confirmacao_custosa_cancela_rapidamente() {
        let (worker, receber) = WorkerPreview::iniciar().unwrap();
        let texto = format!("{}1", "(1/3)+".repeat(2700));
        worker.enviar_confirmacao(texto).unwrap();
        let mut tentativas = 0;
        while worker.total_pendentes() > 0 && tentativas < 1000 {
            thread::sleep(Duration::from_millis(1));
            tentativas += 1;
        }
        assert_eq!(
            worker.total_pendentes(),
            0,
            "worker deveria ter retirado a confirmação"
        );
        let inicio = Instant::now();
        drop(worker);
        let decorrido = inicio.elapsed();
        let resposta = receber
            .recv_timeout(Duration::from_secs(2))
            .expect("worker deveria responder confirmação cancelada");
        assert!(decorrido < PRAZO_PREVIEW, "Drop levou {decorrido:?}");
        match resposta {
            RespostaWorker::Confirmacao { resultado, .. } => {
                assert!(
                    matches!(resultado, Err(ErroCalculo::LimiteExcedido { .. })),
                    "esperava cancelamento, recebido {resultado:?}"
                );
            }
            RespostaWorker::Previsualizacao { .. } => {
                panic!("esperava resposta de confirmação");
            }
        }
    }
}
