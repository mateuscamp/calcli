# 0001 — Adotar monólito modular em Rust com três contextos e binário único

**Status:** Aceito
**Data:** 2026-12-30
**Driver ★:** Performance (cold start e avaliação ao vivo no terminal)

## Contexto

O `calcli` é uma calculadora científica estilo SpeedCrunch para terminal, mantida com apoio de agentes de IA, em Linux (NixOS/Wayland) com portabilidade prevista para macOS (`nix-darwin`). O usuário exige dois modos de uso — comando rápido `c <expressão>` (CLI one-shot/pipe) e TUI interativa `calcli` com avaliação a cada tecla — sem dependência de toolkit GUI (Qt), com 50 dígitos significativos e licença `AGPL-3.0-or-later`.

Quantum atual: 1 unidade deployável (binário único `calcli`), dono exclusivo de `~/.local/share/calcli/` (histórico e sessões) e `~/.config/calcli/config.toml` (preferências). Sem banco compartilhado, rede ou processo daemon.

## Alternativas consideradas

| Opção | Ganha | Perde | Por que não |
|---|---|---|---|
| Python (`uv` + `textual` + `decimal`/`mpmath`) | Motor de 50+ dígitos e especiais prontos no dia 1; `uv` já disponível | Cold start típico de 150–400 ms (acima do alvo para utilitário chamado dezenas de vezes/dia); fronteiras verificadas em teste, não no compilador | Perde no driver ★ Performance e exige runtime Python na distribuição |
| Python (`uv` + `prompt_toolkit`) | Startup menor que `textual` | Não entrega painéis toggleáveis estilo SpeedCrunch sem reimplementar engine TUI; ainda acima de 50 ms | Descarta parte central da UX pedida sem bater o alvo de latência |
| Cliente Rust + daemon Python | Tenta combinar abertura rápida com `mpmath` | 2 quanta, IPC/socket, ciclo de vida de processo órfão e falhas parciais | Sem driver de modularidade com evidência para distribuir |
| Rust (Cargo workspace, monólito modular) — escolhida | Cold start nativo, binário único, fronteiras impostas pelo compilador, TUI headless via `TestBackend` | Exige `flake.nix` + `.envrc` no host e compilação incremental no TDD | — |

## Decisão

Construir o `calcli` como **monólito modular em Rust** (Cargo workspace, `edition = "2024"`, `resolver = "3"`, licença `AGPL-3.0-or-later`), compilando um único binário `calcli` que despacha para CLI one-shot (`--eval`, args posicionais ou `stdin` não-TTY) ou TUI interativa (`ratatui` + `crossterm`).

Dividir o código em três contextos delimitados com fronteiras impostas pelo Cargo:
- `crates/calculo/` (**Núcleo** + catálogo): parser, AST, avaliador, variáveis/`ans`, unidades e ACL numérica (`ADR-0002`), puro e sem I/O de disco, rede ou terminal.
- `crates/sessao/` (**Suporte**): único dono de leitura/escrita em `~/.local/share/calcli/` e `~/.config/calcli/config.toml`; não depende de `calculo` nem `interface` (persiste expressões canônicas e preferências).
- `crates/interface/` (**Interação**): `estado` puro separado dos adaptadores `tui` e `cli`, consumindo `calculo` e `sessao` apenas via API pública (OHS).

Identificadores no código seguem o glossário em português (`Expressao`, `Grandeza`, `AmbienteCalculo`, `ErroCalculo`, `HistoricoSessao`, `Preferencias`, `EstadoTela`, `PainelLateral`).

Alvos provisórios: cold start p95 `≤ 50 ms`, avaliação típica `≤ 10 ms`, cancelamento de expressão explosiva `≤ 100 ms`, suíte `make check` `≤ 15 s` (incremental), exibição de `50` dígitos significativos.

Nota provisória de UX: planeja-se que o modo `c` compartilhe histórico/`ans`/variáveis com a sessão padrão, com flag `--stateless` para scripts. Confirmar antes de implementar a persistência em `crates/sessao/`.

## Consequências

**Ganha:** Abertura instantânea nos modos `c` e `calcli`, binário único reproduzível offline via Nix, fronteiras de módulo verificadas em tempo de compilação, testes de TUI headless determinísticos (`TestBackend`) e compatibilidade de licença `AGPL-3.0-or-later`.

**Perde:** Toolchain Rust (`cargo`, `rustc`) isolada por projeto via `flake.nix` + `.envrc`; ciclo de TDD paga compilação incremental.

**Aceito conscientemente:**
- *Atacante degrau 1/2 (piso obrigatório):* arquivos de sessão com permissão `0600` (diretório `0700`), recusa antes de ler se `> 5 MB`, parser próprio sem `eval`/shell, limites de profundidade de AST (128) e tempo (`≤ 100 ms`).
- *Atacante degrau 3 (código malicioso rodando com o mesmo UID):* fora do escopo; o `calcli` não armazena segredos nem credenciais.
- *Atacante degrau 4 (root ou acesso físico à máquina ligada):* fora do alcance de qualquer aplicação local.
- Gatilho de revisão: se o cold start release passar de `50 ms`, ou se a complexidade de funções especiais inviabilizar `astro-float` (ver `ADR-0002`).

## Governança

| O que verifica | Mecanismo | Onde roda | Falha quando |
|---|---|---|---|
| Pureza de `calculo` e independência de `sessao` | `calculo_nao_depende_de_outros_contextos_nem_io`, `sessao_nao_depende_de_calculo_nem_interface` | `make check` / CI | Dependência proibida em `Cargo.toml` ou `std::fs`/`std::net` em `calculo` |
| Legibilidade por agente (tamanho, nomes, glossário) | `arquivos_cabem_em_uma_leitura`, `funcoes_dentro_do_teto`, `nomes_publicos_sao_grepaveis`, `nomes_usam_glossario_do_contexto` | `make check` / CI | Arquivo `> 500` linhas, função `> 40` linhas, nome genérico ou sinônimo proibido |
| Sem escapes silenciosos | `clippy -D warnings` + `sem_allow_silencioso` | `make check` / CI | `unwrap`/`expect`/`panic`/`dbg!` em produção ou `#[allow(...)]` sem `motivo:` + `ADR-` |
| Advisories e licenças | `cargo deny check` | `make check` / CI | CVE conhecida ou licença fora de `deny.toml` |
| Cold start p95 | `make bench-smoke` (`hyperfine`) | Local / CI | Binário release `--eval "0.1 + 0.2"` acima de `50 ms` ou saída `!= 0.3` |

Regra derivada no `AGENTS.md`: fronteiras de `crates/`, glossário, proibições de `unwrap`/`#[allow]` silencioso e uso de `make check` antes de concluir tarefas.

## Notas

Autor: Mateus / agente · Criado em: 2026-12-30 · Aprovado em: 2026-12-30
