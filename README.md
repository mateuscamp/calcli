# calcli

Calculadora científica estilo **SpeedCrunch** para o terminal, escrita em Rust (`AGPL-3.0-or-later`), com dois modos no mesmo binário:

- **`calcli`**: abre a TUI interativa com histórico e avaliação ao vivo.
- **`calcli --eval "<expressão>"`** (ou alias `c`, ou `stdin` por pipe): avalia uma expressão, imprime o resultado no `stdout` e encerra em poucos milissegundos.

## Arquitetura (monólito modular)

```text
                ┌────────────────────────┐
                │   crates/interface/    │
                │ estado (puro)          │
                │ tui (ratatui) │ cli    │
                └──────┬──────────┬──────┘
                       │          │
              OHS      ▼          ▼      OHS
      ┌────────────────────┐  ┌────────────────────┐
      │  crates/calculo/   │  │   crates/sessao/   │
      │ Expressao, AST,    │  │ HistoricoSessao,   │
      │ AmbienteCalculo    │  │ Preferencias       │
      │   └── acl/         │  │ (dono do disco)    │
      │      astro-float   │  └────────────────────┘
      └────────────────────┘
```

Decisões registradas em [docs/adr/](docs/adr/README.md). Regras para agentes em [AGENTS.md](AGENTS.md).

## Uso

```sh
direnv allow                        # ativa o devShell Nix
make check                          # fmt + clippy + testes + fronteiras + cargo deny
make bench-smoke                    # compila release e mede cold start com hyperfine
cargo run --bin calcli              # abre a TUI
cargo run --bin calcli -- --eval "0.1 + 0.2"
echo "10 / 4" | cargo run --quiet --bin calcli
```

Dica para o `zsh` (após instalar o binário no `PATH`), evitando expansão de `*` e `^` sem aspas:

```sh
alias c='noglob calcli --eval --'
```

*(Expressões com parênteses como `c '(2 + 3) * 4'` continuam precisando de aspas porque `(` e `)` são operadores da gramática do shell.)*

## Licença

[GNU AGPL-3.0-or-later](LICENSE).
