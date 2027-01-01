# 0003 — Adotar `seguranca-ai-first` e cadeia de revisão após toda geração de código

**Status:** Aceito
**Data:** 2026-12-30
**Driver ★:** Confiabilidade e segurança (evitar regressões silenciosas e atalhos medidos entre sessões de agente)

## Contexto

No `ADR-0001`, o `calcli` previu revisão apenas com `code-audit` antes de PR e listou o piso básico de segurança. O usuário determinou que a implementação siga formalmente as skills `seguranca-ai-first`, `revisao-de-codigo`, `revisao-engenharia` e `code-audit`, executando as três últimas ao final de toda geração de código (em alinhamento ao contrato do `AGENTS.md` de `arquitetura-ai-first`).

Quantum atual: 1 unidade deployável (binário único `calcli`), dono exclusivo de `~/.local/share/calcli/` e `~/.config/calcli/config.toml`. Sem rede, sem navegador e sem armazenamento de segredos ou credenciais.

## Alternativas consideradas

| Opção | Ganha | Perde | Por que não |
|---|---|---|---|
| Apenas `code-audit` antes do PR | Menor custo de tokens e latência por ciclo | Deixa bugs de lógica e riscos de segurança/bordas acumularem entre gerações sem triagem em contexto separado | Não atende à exigência explícita de revisar após toda geração de código |
| Autorrevisão na mesma janela de contexto | Custo mínimo | Herda o raciocínio que gerou o erro (viés de confirmação) | Quebra a independência exigida por `revisao-de-codigo`, `revisao-engenharia` e `code-audit` |
| `seguranca-ai-first` + cadeia `revisao-de-codigo` → `revisao-engenharia` → `code-audit` — escolhida | Separa bugs/regras (`RC-*`), segurança/desempenho/bordas (`RE-*`) e provas executáveis (`code-audit`), fechando os atalhos medidos | Custo extra de tokens e tempo de parede ao fim de cada geração de código | — |

## Decisão

Adotar **`seguranca-ai-first`** (skill `seguranca-ai-first`) como piso obrigatório de segurança durante o design e a implementação:
- Modelo de ameaça explícito mantido no `ADR-0001` (degraus 1 e 2 obrigatórios; degraus 3 e 4 registrados como fora do escopo / aceitos conscientemente).
- Provas verificando o **efeito real**, não a intenção: arquivos de sessão criados com `0600` (diretório `0700`) e arquivo pré-existente com permissão aberta (ex.: `0644`) corrigido ou recusado; teto `> 5 MB` recusado antes de ler/parsear; limites de AST/tempo testados contra entradas hostis; zero `eval`/shell, zero rede e zero segredo em CLI ou documentação.
- Proibido desligar permissão, limite ou proteção para fazer teste ou execução passar.

Executar, ao final de **toda geração de código**, a cadeia obrigatória em modo **somente leitura** e em **contexto separado** (subagentes sem herdar o raciocínio de quem escreveu e sem rebaixar modelo/esforço), nesta ordem:
1. **`revisao-de-codigo`** (skill `revisao-de-codigo`): bugs óbvios, lógica, contratos e violações literais de `AGENTS.md`/ADRs (`RC-*`, confiança `≥ 80`).
2. **`revisao-engenharia`** (skill `revisao-engenharia`): segurança (incluindo lente `seguranca-ai-first`), desempenho/recursos, bordas/concorrência e manutenibilidade de alto impacto (`RE-*`).
3. **`code-audit`** (skill `code-audit`): conferência executável de cada alegação (`RC-*`, `RE-*` e claims do diff), validação do vermelho dos testes novos em cópia descartável e checagem de riscos de cadeia (lockfile, permissões, symlinks).

Nenhum achado da cadeia é corrigido automaticamente: toda edição depende de aprovação explícita do humano.

## Consequências

**Ganha:** Independência de viés a cada ciclo de código, rastreabilidade formal entre achados (`RC-*`, `RE-*`) e provas executáveis (`code-audit`), e proteção contra atalhos de segurança que revisões comuns não capturam.

**Perde:** Aumento significativo no consumo de tokens e na latência ao final de cada geração de código (múltiplos subagentes somente leitura em sequência).

**Aceito conscientemente:**
- *Atacante degrau 3/4:* permanece fora do escopo conforme `ADR-0001`.
- *Atraso de entrega:* aceito em troca de confiabilidade no código gerado por agente.
- Gatilho de revisão: se a medição em uso real mostrar que alguma passada não agrega achados além das demais em três ciclos consecutivos, propor revisão em novo ADR.

## Governança

| O que verifica | Mecanismo | Onde roda | Falha quando |
|---|---|---|---|
| Regras de revisão pós-geração acessíveis ao agente | Seção `Revisão após toda geração de código` no `AGENTS.md` | Revisão manual / `revisao-de-codigo` | Diff entregue sem execução registrada da cadeia |
| Provas de efeito de segurança (permissão, teto `5 MB`, limites AST/tempo) | Testes automatizados em `calcli-sessao` e `calcli-calculo` | `make check` / CI | Arquivo aberto não é recusado/corrigido, arquivo `> 5 MB` é lido ou entrada explosiva não falha no teto |
| Conferência de vermelho dos testes novos e cadeia de suprimentos | `code-audit` em cópia descartável + `cargo deny check` | Após cada geração de código | Teste passa na base sem provar mudança ou risco de cadeia não declarado |

Regra derivada no `AGENTS.md`: cadeia obrigatória `revisao-de-codigo` → `revisao-engenharia` → `code-audit` em contexto separado ao fim de toda geração de código, mais provas de efeito da `seguranca-ai-first`.

## Notas

Autor: Mateus / agente · Criado em: 2026-12-30 · Aprovado em: 2026-12-30
Complementa: `ADR-0001` (preservado sem edição conforme regra de imutabilidade).
