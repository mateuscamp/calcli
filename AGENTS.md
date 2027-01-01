# calcli

Calculadora científica estilo SpeedCrunch no terminal (TUI interativa `calcli` + CLI one-shot `--eval` / `c`).
Arquitetura: monólito modular (Cargo workspace) · Quantum: 1 binário local · Licença: `AGPL-3.0-or-later`. ADRs em `docs/adr/`.

## Comandos

- Ambiente: `direnv allow` (ativa `flake.nix` com toolchain Rust e ferramentas do portão). Sem direnv ativo, prefixar comandos com `nix develop -c`.
- Checagem completa (fmt + clippy `-D warnings` + testes + fronteiras + `cargo deny check`): `make check`.
- Testes rápidos do núcleo: `cargo test -p calcli-calculo`.
- Benchmark de cold start / fumaça: `make bench-smoke`.
- Rodar local: `cargo run --bin calcli`.

Rodar `make check` antes de declarar qualquer tarefa concluída.

## Contextos e fronteiras (ADR-0001, ADR-0002)

| Contexto | Subdomínio | Padrão | Testes |
|---|---|---|---|
| `crates/calculo/` | núcleo + catálogo | modelo de domínio, portas e adaptadores (puro, sem I/O) | pirâmide + vetores dourados |
| `crates/calculo/src/acl/` | genérico (alta precisão) | `astro-float` atrás de ACL | contrato 50 dígitos |
| `crates/sessao/` | suporte (histórico/config) | transaction script, camadas mínimas | integração em tempdir real |
| `crates/interface/` | interação TUI + CLI | estado de tela puro + adaptador `ratatui`/`crossterm` | unitário no estado + FT `TestBackend` + subprocesso CLI |
| `crates/arquitetura/` | fitness functions | testes AST/manifesto | `cargo test -p calcli-arquitetura` |

- `calculo` não importa `sessao`, `interface`, `std::fs`, `std::net`, `ratatui` nem `crossterm`.
- `sessao` não importa `calculo` nem `interface` (persiste expressões canônicas e preferências).
- Outro contexto só entra pela API pública (`lib.rs`) do crate; nunca expor internos por conveniência.
- `astro-float` só pode ser importado em `crates/calculo/src/acl/`.
- `sessao` é o único dono de leitura/escrita em `~/.local/share/calcli/` e `~/.config/calcli/`.
- Regra matemática ou de UX do SpeedCrunch não especificada: perguntar, não inferir.
- Contexto novo ou dependência nova exige ADR antes do código.

## Linguagem

| Contexto | Termo | Não usar |
|---|---|---|
| `calculo` | `Expressao` | `Formula`, `Query`, `Input` |
| `calculo` | `Grandeza` | `Quantity`, `Data`, `NumberInfo` |
| `calculo` | `AmbienteCalculo` | `Context`, `Manager`, `CalcState` |
| `calculo` | `ErroCalculo` | `ErrorInfo`, `CalcException` |
| `sessao` | `HistoricoSessao` | `Log`, `HistoryData` |
| `sessao` | `Preferencias` | `ConfigData`, `SettingsInfo` |
| `interface` | `EstadoTela` | `AppManager`, `UIContext` |
| `interface` | `PainelLateral` | `Sidebar`, `Drawer` |

- Termo novo do domínio: perguntar o nome e registrar aqui antes do código.

## Estilo de código

- Funções: 4–20 linhas (teto duro no CI: 40). Arquivos em `src/`: abaixo de 500 linhas.
- Nomes específicos e grepáveis (`< 5` hits por símbolo público). Proibidos como nome completo: `data`, `info`, `handler`, `manager`, `helper`, `utils`, `process`, `service`, `base`, `common`, `item`, `obj`.
- `match` exaustivo em `enum`; early return (`?`, guard clauses), máximo 2 níveis de indentação.
- Proibido `unsafe`, `unwrap()`, `expect()`, `panic!()` e `dbg!()` em código de produção (permitidos apenas em testes via `clippy.toml`).
- Toda supressão (`#[allow(...)]`) fora de `#[cfg(test)]` exige comentário na mesma linha com `motivo:` e `ADR-`.
- Erros de domínio sempre carregam o valor/trecho recebido e o esperado.

## Comentários

- Não apagar comentários de proveniência em refatoração.
- Escrever o PORQUÊ (bug, regra do SpeedCrunch, limitação upstream, nº de ADR), nunca o QUÊ.

## Ciclo de mudança (TDD)

1. Vermelho: escrever 1 teste nomeado pelo comportamento e vê-lo falhar NA ASSERÇÃO (erro de compilação não conta).
2. Verde: mínimo de código para passar sem editar o teste; rodar a suíte inteira.
3. Refatorar no verde (commit `refactor:` separado, sem alterar asserções). Depois `make check`.
4. Antes do commit, erro deliberado: trocar a implementação por uma versão errada plausível e confirmar que algum teste falha.
5. Histórias de UI/CLI seguem ciclo duplo: FT headless primeiro (vermelho), depois unitários internos.
- Relatório da tarefa deve mostrar a falha do vermelho e o resumo do verde.
- Proibido `#[ignore]` sem motivo + issue, enfraquecer asserção ou mockar o sujeito sob teste.

## Revisão após toda geração de código (ADR-0003)

- Ao final de **toda** geração de código, executar a cadeia somente leitura em contexto separado (subagentes sem herdar o raciocínio do autor e sem rebaixar modelo/esforço), nesta ordem:
  1. `revisao-de-codigo` (skill `revisao-de-codigo`): bugs óbvios, lógica, contratos e aderência a `AGENTS.md`/ADRs (`RC-*`, confiança `≥ 80`).
  2. `revisao-engenharia` (skill `revisao-engenharia`): segurança (com lente `seguranca-ai-first`), desempenho/recursos, bordas/concorrência e manutenibilidade de alto impacto (`RE-*`).
  3. `code-audit` (skill `code-audit`): conferência executável das alegações (`RC-*`, `RE-*` e claims do diff), prova do vermelho dos testes novos em cópia descartável e riscos de cadeia.
- Achados não são corrigidos sem confirmação explícita do humano.

## Código defensivo obrigatório (`seguranca-ai-first`, ADR-0001, ADR-0003)

- Seguir o piso da skill `seguranca-ai-first` (provar o **efeito real**, não a intenção; proibido desligar proteção, permissão ou limite para fazer funcionar).
- Avaliador impõe teto explícito de profundidade de AST (128), expoente/fatorial e cancelamento cooperativo/timeout (`≤ 100 ms` no live preview).
- Live preview nunca pode bloquear a thread de eventos da TUI.
- Arquivos de sessão criados com permissão `0600` (diretório `0700`); arquivo pré-existente com permissão aberta (ex.: `0644`) deve ser corrigido ou recusado (nunca usado em silêncio) e testado via `stat`. Recusar carga de arquivo `> 5 MB` antes de parsear.
- Proibido avaliar código dinâmico/shell; apenas parser próprio de gramática fechada. Nenhuma chamada de rede; nenhum segredo em argumento de linha de comando ou exemplo na documentação.

## Estrutura

```text
calcli/
├── flake.nix                  # Toolchain Rust + ferramentas do portão (devShell Nix)
├── Makefile                   # Portão único: make check, make bench-smoke
├── AGENTS.md
├── docs/adr/                  # ADRs numerados + README índice
└── crates/
    ├── calculo/src/           # Núcleo puro (erro, lib, acl/numerico)
    ├── sessao/src/            # Suporte (tipos de sessão e validação de teto)
    ├── interface/src/         # estado (puro), tui (ratatui), cli (one-shot)
    └── arquitetura/tests/     # Fitness functions (fronteiras, tamanho, glossário, allow)
```
