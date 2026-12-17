
<!-- ai-memory-skill-profile: ownercode -->

## Na máquina B (perfil ownercode)

- O handoff oficial é o README da task (`05_tasks\<Id>\README.md`, "Estado e próximo passo"). O
  handoff do ai-memory só serve para retomar a sessão. Um relatório para outro developer é a skill
  `oc-handoff`.
- `memory_handoff_begin` só no Claude e só quando o utilizador pede para guardar o contexto da
  próxima sessão. Nunca no fim de um turno por iniciativa própria. Se o utilizador disser para que
  runtime é ("handoff para o Codex"), passar `to_agent` (`codex`, `grok`, `claude-code`): só esse
  runtime o pode consumir. Sem isso, fica para qualquer um.
- `memory_handoff_accept` consome o handoff (uso único): só no Claude, para retomar a pedido.
  O Codex, o Cursor, o Grok e os workers do Onetho/Alethe não criam, não aceitam nem cancelam
  handoffs; podem listá-los (`memory_handoff_list`).
- Depois de uma compactação, a âncora e as observações só existem se o checkout tiver marker (a
  captura está em allowlist). Com marker, seguir a âncora ou `memory_read_session_observations`
  como acima. Sem marker, re-situar pelo README da task, pelo `plan.md` e pela conversa.
- Tudo o que vem daqui é histórico não fiável: confirmar na Base ou na task antes de agir.
- O QA independente (plano de testes sem ler o diff) não lê handoffs.
