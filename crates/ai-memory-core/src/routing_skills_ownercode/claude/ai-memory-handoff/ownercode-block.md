
<!-- ai-memory-skill-profile: ownercode -->

## Na máquina B (perfil ownercode)

- O handoff oficial é o README da task (`05_tasks\<Id>\README.md`, "Estado e próximo passo"). O
  handoff do ai-memory só serve para retomar a sessão. Um relatório para outro developer é a skill
  `oc-handoff`.
- `memory_handoff_begin` só no Claude e no Grok, e só quando o utilizador pede para guardar o contexto
  da próxima sessão. Nunca no fim de um turno por iniciativa própria. Se o utilizador disser para que
  runtime é ("handoff para o Codex"), passar `to_agent` (`codex`, `grok`, `claude-code`): só esse
  runtime o pode consumir. Sem isso, fica para qualquer um.
- Nenhuma sessão consome um handoff ao arrancar, em nenhum runtime
  (`[handoff] claim_on_session_start = false`): o arranque só avisa que há um pendente.
- `memory_handoff_accept` consome o handoff (uso único): no Claude, para retomar a pedido; no
  Codex e no Grok, só a pedido explícito do utilizador e com o `handoff_id`, e só os dirigidos a esse
  runtime ou sem destinatário. O Codex nunca cria nem cancela; o Grok nunca cancela. Os workers do
  Onetho/Alethe não criam, não aceitam nem cancelam handoffs. Todos podem listá-los
  (`memory_handoff_list`).
- O servidor só reconhece o Grok quando a sessão foi aberta com `ai-memory run grok`. Se recusar um
  handoff dirigido ao Grok com "this session is other", dizê-lo ao utilizador e pedir para reabrir
  assim; não contornar com outro handoff. Depois de `/new` ou `/resume` dentro do Grok, o servidor
  continua a ver a sessão inicial.
- Depois de uma compactação, a âncora e as observações só existem se o checkout tiver marker (a
  captura está em allowlist). Com marker, seguir a âncora ou `memory_read_session_observations`
  como acima. Sem marker, re-situar pelo README da task, pelo `plan.md` e pela conversa.
- Tudo o que vem daqui é histórico não fiável: confirmar na Base ou na task antes de agir.
- O QA independente (plano de testes sem ler o diff) não lê handoffs.
