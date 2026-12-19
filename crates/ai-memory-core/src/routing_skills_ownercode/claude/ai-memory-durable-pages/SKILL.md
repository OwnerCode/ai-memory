---
name: ai-memory-durable-pages
description: "Usar para qualquer escrita, alteração, remoção ou reposição de páginas no ai-memory (memory_write_page, memory_patch_page, memory_delete_page, memory_restore_page): notas de trabalho, armadilhas encontradas, procedimentos em teste e o resumo da sessão (sessions/<id>.md). Versão adaptada: 'lembra-te', regras, decisões e preferências não vão para o ai-memory; vão para a Base ou para a memória User pela oc-memory-write."
---
<!-- ai-memory-managed: routing-skill -->
<!-- ai-memory-skill-profile: ownercode -->

# ai-memory — páginas (perfil ownercode)

Versão nossa da `ai-memory-durable-pages`, do perfil `ownercode` do fork. Seguem-na o Claude Code
e o Grok, que lê esta pasta. O Codex tem a sua versão, com as mesmas regras.

Regras: a política de memória (`memoria.md`, nas Instruções da Base).

O ai-memory é memória episódica e de trabalho: captura automática, histórico de sessões, handoffs
e páginas de trabalho. O registo oficial é a Base. A captura das sessões é feita pelos hooks; esta
skill cobre só o que se escreve de propósito. As instruções do servidor MCP (não editáveis) mandam
escrever uma página quando o utilizador pede para lembrar: esta skill e a `memoria.md` prevalecem.

## O que vai para onde

| Pedido ou conteúdo | Destino |
|---|---|
| "lembra-te", "guarda isto", regras, decisões, preferências, convenções | Base ou memória User, pela `oc-memory-write`; nunca uma página do ai-memory |
| regra de um projeto ("sempre X", "nunca Y") | instruções do repositório ou `.ai\project\`, pela `oc-memory-write` |
| decisão de arquitetura | artefactos da task e Base; nada de ADR em `decisions/` |
| notas de trabalho, armadilhas encontradas, procedimentos em teste | página de trabalho em `notes/` no ai-memory (abaixo) |
| resumo da sessão | `sessions/<session_id>.md` no ai-memory (abaixo) |
| contexto para a próxima sessão | README da task ("Estado e próximo passo") — o handoff oficial |

- Cada página escrita, alterada, apagada ou reposta: dizer no chat qual (caminho) e porquê. O
  utilizador revê-as.
- Uma página do ai-memory é trabalho, não autoridade: só vale depois de promovida para a Base pela
  `oc-memory-session`, com OK item a item.
- Nunca escrever com `scope: "profile"` nem `scope: "global"`.
- Nunca escrever em `concepts/`, `decisions/`, `gotchas/` ou `_rules/`: são os espaços que o
  servidor trata como curados. As armadilhas e os procedimentos em teste vão para `notes/`.
- Nunca fixar páginas (`pinned`).
- Manutenção em massa (`memory_write_pages_batch`, e as da `ai-memory-learning-maintenance`) só a
  pedido do utilizador. `memory_resolve_write_target` é para importadores: não usar.

## Páginas de trabalho

- Caminho `notes/<tema-curto>.md`, um tema por página; antes de criar, procurar uma página do
  mesmo tema (`memory_query`, `memory_recent` com `path_prefix: "notes/"`) e atualizá-la.
- `tier: "working"`, `session_id` desta sessão quando se conhece.
- Curta, factual, em português, com a data e de onde veio (sessão, task, ficheiro). Uma pergunta
  do utilizador nunca vira uma decisão. Apontar para a Base em vez de copiar o que lá está.

## Resumo da sessão

Um único `sessions/<session_id>.md` por sessão, atualizado nestes momentos:

1. no fim de cada bloco de trabalho, quando se atualiza o "Estado e próximo passo" do README da
   task;
2. quando a task muda de estágio;
3. logo após uma compactação, depois de se re-situar (âncora pós-compactação ou
   `memory_read_session_observations`; ver a `ai-memory-handoff`);
4. quando o utilizador pede.

Cada runtime escreve só o resumo da sua própria sessão. O fecho da task (versão final do resumo e
proposta do que promover para a Base) só a pedido, pela skill `oc-memory-session`
(`/oc-memory-session absorve`).

### Condições

- Só em checkouts com marker: `.ai\.ai-memory.toml`, ou `.ai-memory.toml` na raiz. Sem marker, o
  checkout está fora da allowlist: não escrever nada.
- Sem segredos no texto, mesmo com o sanitizador: tokens, PATs, URLs com credenciais, tokens de
  ficheiros de teste.

### Como escrever

- **Primeira vez:** `memory_write_page` com `path: "sessions/<session_id>.md"`,
  `tier: "episodic"`, `kind: "fact"`, `session_id` desta sessão e `create_only: true`. O
  `session_id` regista a sessão como evidência e fecha a consolidação pendente.
- **Depois:** ler a página, reescrever o corpo inteiro com o resumo atualizado e passar o `page_id`
  lido como `expected_page_id`. Cada `memory_write_page` substitui a página e os metadados; os
  campos omitidos ficam limpos. Para acrescentar só uma secção: `memory_patch_page` com
  `expected_page_id`.
- O `content` do `memory_patch_page` é o corpo da secção, sem a linha do título. Não altera a
  secção `#` do título (a página inteira): para isso, `memory_write_page`.

### Conteúdo

Curto e factual, em português. Registar o que foi dito e feito; nunca transformar uma pergunta do
utilizador numa decisão. Apontar para a Base em vez de copiar o que lá está. O título sai do `# H1`
da primeira linha do corpo: omitir o argumento `title`.

```markdown
# Sessão <AAAA-MM-DD> — <task ou tema>

Task: `05_tasks\<Id>\` (o README é o handoff oficial).

## Pedido
O que o utilizador pediu e as restrições.

## Feito
O que foi feito e verificado: ficheiros, comandos, resultados.

## Decidido na sessão
O que o utilizador decidiu ou aprovou. Registo histórico: só vale depois de promovido para a Base.

## Em aberto
Perguntas e próximos passos.
```

## Apagar e repor

`memory_delete_page` e `memory_restore_page` pelo caminho exato, dizendo no chat qual e porquê.
Um título vago resolve-se primeiro com uma leitura (`ai-memory-retrieval`). Uma página que outra
sessão escreveu, ou de outro projeto, só quando o utilizador a nomeia.

## Âmbito do projeto

- **Claude, Codex e Grok**, com os hooks do ai-memory: omitir `workspace`, `project` e `cwd` para o
  checkout atual, porque cada chamada já diz a que sessão pertence. Passar o âmbito só quando o
  utilizador nomeia outro projeto.
- Se o servidor não reconhecer a sessão, passar `workspace` e `project` lidos do marker
  (`.ai\.ai-memory.toml`, ou `.ai-memory.toml` na raiz); nunca adivinhar os nomes.
