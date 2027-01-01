# Architecture Decision Records (ADRs)

| Número | Título | Status | Resumo |
|---|---|---|---|
| [0001](0001-monolito-modular-rust-e-fronteiras-de-contexto.md) | Monólito modular em Rust com três contextos e dois modos de entrada | Aceito | Define Rust (Cargo workspace), 1 binário (`calcli` TUI + `--eval`/`c`), fronteiras `calculo`/`sessao`/`interface`, posse do dado, licença AGPL-3.0-or-later e fitness functions. |
| [0002](0002-motor-numerico-astro-float-atras-de-acl.md) | Isolar `astro-float` atrás de ACL numérica em `calcli-calculo` | Aceito | Usa `astro-float` (puro Rust, MIT) atrás de `crates/calculo/src/acl/numerico/` com gatilho explícito de troca para `rug` se complexos transcendentais ou `gamma`/`erf` entrarem no escopo. |
| [0003](0003-cadeia-de-revisao-e-piso-de-seguranca.md) | Adotar `seguranca-ai-first` e cadeia de revisão após toda geração de código | Aceito | Define provas de efeito de segurança e exige `revisao-de-codigo` → `revisao-engenharia` → `code-audit` em contexto separado ao fim de toda geração de código. |
