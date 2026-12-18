---
name: ai-memory-learning-maintenance
description: "Usar para rever o estado do conhecimento no ai-memory: auditoria do wiki (lint em dry-run), contradições, páginas assinaladas, o que o servidor consolidou. A leitura serve de entrada à oc-memory-session, que propõe o que sobe para a Base com OK item a item. Manutenção em massa (consolidar, podar, melhorias automáticas) só a pedido do utilizador."
---
<!-- ai-memory-managed: routing-skill -->
<!-- ai-memory-skill-profile: ownercode -->

# ai-memory — revisão do conhecimento (perfil ownercode)

O registo oficial é a Base. O que o ai-memory consolidou é histórico: só vale depois de promovido
pela `oc-memory-session`, com OK do utilizador item a item. Seguem esta skill o Claude e o Grok;
o Codex segue as regras da sua `ai-memory-durable-pages`.

## Leitura

- `memory_lint` sempre com `dry_run: true` (sem ele, escreve `_lint/report.md`).
- Páginas assinaladas como `stale`/`wrong` e o que o servidor consolidou: ler com as ferramentas da
  `ai-memory-retrieval` (`memory_recent`, `memory_query`, `memory_read_page`).
- Entregar o resultado como lista de candidatos para a `oc-memory-session`.
- Corrigir uma página de trabalho concreta (`notes/`, `sessions/`) segue a
  `ai-memory-durable-pages`: uma página de cada vez, dizendo no chat qual e porquê.

## Manutenção em massa: só a pedido explícito do utilizador

Mexem em muitas páginas de uma vez:

- `memory_consolidate` e `memory_forget_sweep`: primeiro com `dry_run: true`, mostrar o resultado,
  e só com OK correr de verdade.
- `memory_auto_improve`: com `[auto_improve] require_approval = false`, aplica as propostas sem
  aprovação. Antes de o correr, confirmar o valor na config e dizê-lo ao utilizador.
- `memory_write_pages_batch`: só para uma importação que o utilizador pediu.
- `memory_feedback`: só com observação direta, como na `ai-memory-retrieval`.

## Nunca

- Transformar em páginas regras de routing, instruções de instalação ou texto de prompts.
- Os workers do Onetho/Alethe não usam esta skill.
