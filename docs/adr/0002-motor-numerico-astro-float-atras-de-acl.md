# 0002 — Isolar `astro-float` atrás de ACL numérica em `calcli-calculo`

**Status:** Aceito
**Data:** 2026-12-30
**Driver ★:** Performance (empata com `rug`; desempate por Portabilidade e Viabilidade de build)

## Contexto

O `calcli` exige aritmética de alta precisão (50 dígitos significativos exibidos, evitando erro binário como `0.1 + 0.2 = 0.30000000000000004`) e funções elementares científicas (trigonométricas, hiperbólicas, inversas, raízes, logaritmos, exponencial). No `ADR-0001` foi definido Rust como runtime. Aritmética multiprecisão é um subdomínio genérico: não deve ser reimplementada do zero, mas também não pode vazar tipos de biblioteca de terceiros para o restante do núcleo.

Quantum atual: 1 unidade deployável (binário único `calcli`), sem dependências externas em runtime além da libc padrão.

## Alternativas consideradas

| Opção | Ganha | Perde | Por que não |
|---|---|---|---|
| `rug` (`gmp-mpfr-sys`: GMP + MPFR + MPC, LGPL-3.0) | Padrão-ouro numérico; `Complex`, `gamma`, `erf` e transcendentais complexas prontos no dia 1 | Build padrão costuma falhar no NixOS sem `use-system-libs` + `gmp`/`mpfr`/`libmpc`/`m4`/`pkg-config` no `flake.nix`; acoplamento a libs C no macOS | Complexidade de build e portabilidade desnecessária para o escopo atual |
| Implementação numérica própria do zero | Zero dependência externa | Alto risco de erro sutil em arredondamento, redução de argumento trigonométrico e cancelamento catastrófico | Subdomínio genérico não se escreve do zero |
| `astro-float` (puro Rust, MIT) atrás de ACL — escolhida | Zero dependência C, build limpo em NixOS/macOS, elementares reais prontas com arredondamento correto | Sem `Complex` nativo nem `gamma`/`erf` prontos | — |

## Decisão

Encapsular `astro-float` (série `0.9`) exclusivamente dentro de `crates/calculo/src/acl/numerico/`, expondo para o restante de `calcli-calculo` apenas o tipo de domínio `NumeroReal`.

Adotar precisão interna de **256 bits** (~77 dígitos decimais significativos) com arredondamento `ToEven` e exibição padrão de **50 dígitos significativos**, removendo zeros decimais à direita e evitando artefatos binários em casos como `0.1 + 0.2`.

Nenhum outro módulo ou crate pode importar `astro_float`. Caso o projeto passe a exigir números complexos com transcendentais ou funções especiais (`gamma`, `erf`, distribuições estatísticas) com custo de implementação/manutenção acima do razoável, a substituição por `rug` ocorre em um único módulo atrás da mesma ACL — sem barreira de licença, pois o `calcli` usa `AGPL-3.0-or-later` (compatível com LGPL-3.0).

## Consequências

**Ganha:** Build 100% Rust puro e rápido no NixOS e macOS, zero dependência de headers/bibliotecas C, licença MIT permissiva na dependência numérica e fronteira trocável caso os requisitos cresçam.

**Perde:** Números complexos e funções especiais (`gamma`, `erf`) não vêm prontos; se forem adicionados mantendo `astro-float`, exigirão código próprio verificado contra oráculo externo (`mpmath`/SpeedCrunch).

**Aceito conscientemente:**
- Limite atual aceito: escopo inicial cobre reais multiprecisão (`+`, `-`, `*`, `/`, parênteses no bootstrap, expandindo para funções elementares suportadas por `astro-float`).
- Gatilho de revisão (inverte para `rug`): necessidade ativa de transcendentais complexas ou `gamma`/`erf` com precisão de 50 dígitos onde a implementação própria deixe de compensar.

## Governança

| O que verifica | Mecanismo | Onde roda | Falha quando |
|---|---|---|---|
| `astro-float` confinado à ACL | `astro_float_so_aparece_na_acl` (`crates/arquitetura`) | `make check` / CI | Qualquer `use`/`astro_float::` fora de `crates/calculo/src/acl/` |
| Exatidão decimal de 50 dígitos | Testes unitários/contrato de `NumeroReal` e vetores dourados | `make check` / CI | Divergência em `0.1 + 0.2 == 0.3`, `1 / 3` (50 dígitos) ou arredondamento |
| Licenças compatíveis com AGPL-3.0 | `cargo deny check licenses` | `make check` / CI | Dependência com licença fora de `deny.toml` |

Regra derivada no `AGENTS.md`: importar `astro-float` apenas em `crates/calculo/src/acl/`.

## Notas

Autor: Mateus / agente · Criado em: 2026-12-30 · Aprovado em: 2026-12-30
