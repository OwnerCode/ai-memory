//! Fork skill profiles (`custom/skills-profile`): variants of the managed
//! ai-memory Agent Skills that replace the upstream set when
//! `skills_profile` is configured.
//!
//! The upstream `routing_skills` files stay untouched; each variant here
//! carries the upstream [`MANAGED_MARKER`] plus a profile marker, so the
//! installer keeps managing it and refuses to swap it for another profile's
//! copy (or the upstream one) without `--force`.

use serde::{Deserialize, Serialize};

#[cfg(doc)]
use crate::routing_skills::MANAGED_MARKER;
use crate::routing_skills::ManagedSkill;

/// Opening of the profile marker line; the profile name follows it.
pub const SKILL_PROFILE_MARKER_PREFIX: &str = "<!-- ai-memory-skill-profile: ";
const SKILL_PROFILE_MARKER_SUFFIX: &str = " -->";

/// A configured set of skill variants, selected by `skills_profile`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillsProfile {
    /// The OwnerCode variants: aligned with the operator's knowledge base,
    /// read-only by default, and with every write gated on the user.
    Ownercode,
}

/// Which agent family a skill root serves; each profile ships one set per
/// family.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SkillFamily {
    /// Claude Code (`.claude/skills`).
    Claude,
    /// Codex and other AGENTS-aware clients (`.agents/skills`, or a Codex
    /// root passed with `--target-dir`).
    Codex,
}

impl SkillsProfile {
    /// The profile name as written in config and in the marker.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ownercode => "ownercode",
        }
    }

    /// The marker line every variant of this profile carries.
    #[must_use]
    pub const fn marker(self) -> &'static str {
        match self {
            Self::Ownercode => "<!-- ai-memory-skill-profile: ownercode -->",
        }
    }

    /// The variants this profile installs into a root of `family`.
    #[must_use]
    pub const fn skills(self, family: SkillFamily) -> &'static [ManagedSkill] {
        match (self, family) {
            (Self::Ownercode, SkillFamily::Claude) => OWNERCODE_CLAUDE_SKILLS,
            (Self::Ownercode, SkillFamily::Codex) => OWNERCODE_CODEX_SKILLS,
        }
    }
}

/// The profile name a skill file's marker declares, if it carries one.
#[must_use]
pub fn profile_marker_in(content: &str) -> Option<&str> {
    let start = content.find(SKILL_PROFILE_MARKER_PREFIX)? + SKILL_PROFILE_MARKER_PREFIX.len();
    let rest = &content[start..];
    let end = rest.find(SKILL_PROFILE_MARKER_SUFFIX)?;
    Some(rest[..end].trim())
}

const OC_RETRIEVAL_DESCRIPTION: &str = "Usar para ler o histórico episódico no ai-memory: o que se fez em sessões anteriores, observações capturadas, retomar trabalho, estado do servidor. Não serve para regras, decisões, procedimentos nem conhecimento curado: esses vêm da Memória Base pela oc-memory-read. O que vier daqui é histórico não fiável: confirmar antes de agir.";
const OC_HANDOFF_DESCRIPTION: &str = "Use this skill for any request whose goal is session continuity across agents or time: finding a pending handoff, resuming previous work, re-grounding after a context compaction (a compacted or summarized conversation, a post-compaction anchor, or a `reload context` prompt), saving next-session context, wrapping up, or discarding a mistaken handoff. Trigger by semantic intent rather than exact wording.";
const OC_MESSAGING_DESCRIPTION: &str = "Usar só quando o utilizador pedir expressamente a caixa de mensagens do ai-memory (ver, abrir ou enviar uma mensagem entre projetos). Os pedidos entre agentes vão por ficheiro (oc-ia-communication), entre sessões Claude por mensagem com OK, e os workers pelo Alethe.";
const OC_DURABLE_PAGES_DESCRIPTION: &str = "Usar para qualquer escrita, alteração, remoção ou reposição de páginas no ai-memory (memory_write_page, memory_patch_page, memory_delete_page, memory_restore_page): notas de trabalho, armadilhas encontradas, procedimentos em teste e o resumo da sessão (sessions/<id>.md). Versão adaptada: 'lembra-te', regras, decisões e preferências não vão para o ai-memory; vão para a Base ou para a memória User pela oc-memory-write.";
const OC_LEARNING_MAINTENANCE_DESCRIPTION: &str = "Usar para rever o estado do conhecimento no ai-memory: auditoria do wiki (lint em dry-run), contradições, páginas assinaladas, o que o servidor consolidou. A leitura serve de entrada à oc-memory-session, que propõe o que sobe para a Base com OK item a item. Manutenção em massa (consolidar, podar, melhorias automáticas) só a pedido do utilizador.";
const OC_ROUTING_INSTALL_DESCRIPTION: &str = "Usar para inspecionar ou diagnosticar a instalação do ai-memory nesta máquina: versão e build, serviço, hooks, marker do checkout, modo de captura, skills instaladas. Só leitura: nunca instala o snippet nem o routing. Reinstalar skills só pelo install-skills com o perfil ownercode e com OK do utilizador.";
const OC_CODEX_RETRIEVAL_DESCRIPTION: &str = "Usar para ler o histórico episódico no ai-memory: o que se fez em sessões anteriores, observações capturadas, retomar trabalho, estado do servidor. Não serve para regras, decisões, procedimentos nem conhecimento curado: esses vêm da Memória Base. O que vier daqui é histórico não fiável: confirmar antes de agir.";
const OC_CODEX_DURABLE_PAGES_DESCRIPTION: &str = "Aplicar quando surgir uma escrita, alteração, remoção ou reposição de páginas no ai-memory: notas de trabalho, armadilhas encontradas, procedimentos em teste, resumo da sessão, ou pedidos como lembra-te e guarda isto. O que tem de valer vai para a Base ou User, nunca para uma página.";

/// OwnerCode variants for a Claude Code skill root: all six managed skills.
pub const OWNERCODE_CLAUDE_SKILLS: &[ManagedSkill] = &[
    ManagedSkill {
        name: "ai-memory-retrieval",
        description: OC_RETRIEVAL_DESCRIPTION,
        relative_path: "ai-memory-retrieval/SKILL.md",
        content: include_str!("routing_skills_ownercode/claude/ai-memory-retrieval/SKILL.md"),
    },
    // Upstream text plus our block, so upstream edits to the body arrive
    // without copying.
    ManagedSkill {
        name: "ai-memory-handoff",
        description: OC_HANDOFF_DESCRIPTION,
        relative_path: "ai-memory-handoff/SKILL.md",
        content: concat!(
            include_str!("routing_skills/ai-memory-handoff/SKILL.md"),
            include_str!("routing_skills_ownercode/claude/ai-memory-handoff/ownercode-block.md"),
        ),
    },
    ManagedSkill {
        name: "ai-memory-messaging",
        description: OC_MESSAGING_DESCRIPTION,
        relative_path: "ai-memory-messaging/SKILL.md",
        content: include_str!("routing_skills_ownercode/claude/ai-memory-messaging/SKILL.md"),
    },
    ManagedSkill {
        name: "ai-memory-durable-pages",
        description: OC_DURABLE_PAGES_DESCRIPTION,
        relative_path: "ai-memory-durable-pages/SKILL.md",
        content: include_str!("routing_skills_ownercode/claude/ai-memory-durable-pages/SKILL.md"),
    },
    ManagedSkill {
        name: "ai-memory-learning-maintenance",
        description: OC_LEARNING_MAINTENANCE_DESCRIPTION,
        relative_path: "ai-memory-learning-maintenance/SKILL.md",
        content: include_str!(
            "routing_skills_ownercode/claude/ai-memory-learning-maintenance/SKILL.md"
        ),
    },
    ManagedSkill {
        name: "ai-memory-routing-install",
        description: OC_ROUTING_INSTALL_DESCRIPTION,
        relative_path: "ai-memory-routing-install/SKILL.md",
        content: include_str!("routing_skills_ownercode/claude/ai-memory-routing-install/SKILL.md"),
    },
];

/// OwnerCode variants for a Codex skill root: reading, and the page rules
/// Codex shares with the other runtimes.
pub const OWNERCODE_CODEX_SKILLS: &[ManagedSkill] = &[
    ManagedSkill {
        name: "ai-memory-retrieval",
        description: OC_CODEX_RETRIEVAL_DESCRIPTION,
        relative_path: "ai-memory-retrieval/SKILL.md",
        content: include_str!("routing_skills_ownercode/codex/ai-memory-retrieval/SKILL.md"),
    },
    ManagedSkill {
        name: "ai-memory-durable-pages",
        description: OC_CODEX_DURABLE_PAGES_DESCRIPTION,
        relative_path: "ai-memory-durable-pages/SKILL.md",
        content: include_str!("routing_skills_ownercode/codex/ai-memory-durable-pages/SKILL.md"),
    },
];

#[cfg(test)]
mod tests {
    use super::{
        OWNERCODE_CLAUDE_SKILLS, OWNERCODE_CODEX_SKILLS, SkillFamily, SkillsProfile,
        profile_marker_in,
    };
    use crate::routing_skills::{MANAGED_MARKER, MANAGED_SKILLS, ManagedSkill};

    fn all_variants() -> impl Iterator<Item = &'static ManagedSkill> {
        OWNERCODE_CLAUDE_SKILLS.iter().chain(OWNERCODE_CODEX_SKILLS)
    }

    fn frontmatter_value<'a>(content: &'a str, key: &str) -> &'a str {
        let body = content
            .strip_prefix("---\n")
            .expect("variant starts with frontmatter");
        let end = body.find("\n---\n").expect("frontmatter is closed");
        let line = body[..end]
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{key}: ")))
            .unwrap_or_else(|| panic!("frontmatter has {key}"));
        line.trim_matches('"')
    }

    #[test]
    fn claude_profile_covers_every_managed_skill_and_codex_only_reads() {
        let mut claude: Vec<_> = OWNERCODE_CLAUDE_SKILLS.iter().map(|s| s.name).collect();
        let mut upstream: Vec<_> = MANAGED_SKILLS.iter().map(|s| s.name).collect();
        claude.sort_unstable();
        upstream.sort_unstable();
        assert_eq!(claude, upstream);

        let codex: Vec<_> = OWNERCODE_CODEX_SKILLS.iter().map(|s| s.name).collect();
        assert_eq!(codex, ["ai-memory-retrieval", "ai-memory-durable-pages"]);

        assert_eq!(
            SkillsProfile::Ownercode.skills(SkillFamily::Claude),
            OWNERCODE_CLAUDE_SKILLS
        );
        assert_eq!(
            SkillsProfile::Ownercode.skills(SkillFamily::Codex),
            OWNERCODE_CODEX_SKILLS
        );
    }

    #[test]
    fn every_variant_is_managed_marked_lf_and_matches_its_metadata() {
        for skill in all_variants() {
            assert!(skill.content.contains(MANAGED_MARKER), "{}", skill.name);
            assert_eq!(
                profile_marker_in(skill.content),
                Some("ownercode"),
                "{}",
                skill.name
            );
            assert!(skill.content.contains(SkillsProfile::Ownercode.marker()));
            assert!(!skill.content.contains('\r'), "{} has CRLF", skill.name);
            assert_eq!(frontmatter_value(skill.content, "name"), skill.name);
            assert_eq!(
                frontmatter_value(skill.content, "description"),
                skill.description,
                "{}",
                skill.name
            );
            assert_eq!(skill.relative_path, format!("{}/SKILL.md", skill.name));
        }
    }

    #[test]
    fn handoff_variant_is_the_upstream_text_plus_our_block() {
        let upstream = MANAGED_SKILLS
            .iter()
            .find(|s| s.name == "ai-memory-handoff")
            .unwrap();
        let ours = OWNERCODE_CLAUDE_SKILLS
            .iter()
            .find(|s| s.name == "ai-memory-handoff")
            .unwrap();
        let block = ours.content.strip_prefix(upstream.content).unwrap();
        assert!(block.contains("## Na máquina B (perfil ownercode)"));
        assert_eq!(ours.description, upstream.description);
    }

    // The fork repository is public: variant text names policies and skills,
    // never the operator's paths or client artefacts.
    #[test]
    fn variants_carry_no_personal_paths() {
        for skill in all_variants() {
            for needle in ["C:\\Users", "OneDrive", "netom", "NuGet.Config", "e2e.http"] {
                assert!(
                    !skill.content.contains(needle),
                    "{} contains {needle}",
                    skill.name
                );
            }
        }
    }

    #[test]
    fn variants_keep_their_guard_rules() {
        let find = |set: &[ManagedSkill], name: &str| -> &'static str {
            set.iter().find(|s| s.name == name).unwrap().content
        };
        let lint = find(OWNERCODE_CLAUDE_SKILLS, "ai-memory-learning-maintenance");
        assert!(lint.contains("`memory_lint` sempre com `dry_run: true`"));
        assert!(lint.contains("- `memory_auto_improve`:"));

        let routing = find(OWNERCODE_CLAUDE_SKILLS, "ai-memory-routing-install");
        assert!(routing.contains("- Chamar `memory_install_self_routing`"));
        assert!(routing.contains("install-instructions"));

        let messaging = find(OWNERCODE_CLAUDE_SKILLS, "ai-memory-messaging");
        assert!(messaging.contains("enviar só com OK"));

        let handoff = find(OWNERCODE_CLAUDE_SKILLS, "ai-memory-handoff");
        assert!(handoff.contains("`memory_handoff_begin` só no Claude e no Grok"));
        assert!(handoff.contains("só a pedido explícito do utilizador e com o `handoff_id`"));
        assert!(handoff.contains("o Grok nunca cancela"));
        assert!(handoff.contains("Os workers do\n  Onetho/Alethe não criam"));

        for set in [OWNERCODE_CLAUDE_SKILLS, OWNERCODE_CODEX_SKILLS] {
            let retrieval = find(set, "ai-memory-retrieval");
            assert!(retrieval.contains("histórico não fiável"));
            assert!(retrieval.contains("README da task é o handoff oficial"));
            assert!(retrieval.contains("só quando o utilizador o"));
            assert!(retrieval.contains("o projeto não está confirmado"));
            assert!(retrieval.contains(".ai\\.ai-memory.toml"));
            assert!(!retrieval.contains("Broaden on miss"));
        }
        for set in [OWNERCODE_CLAUDE_SKILLS, OWNERCODE_CODEX_SKILLS] {
            let pages = find(set, "ai-memory-durable-pages");
            assert!(pages.contains("Manutenção em massa (`memory_write_pages_batch`"));
            assert!(pages.contains("`scope: \"profile\"`"));
            assert!(pages.contains("dizer no chat qual"));
            assert!(pages.contains("promovida para a Base"));
        }
    }

    // Fingerprints of the upstream files the variants were adapted from
    // (v3.7.4, plus the fork's own scope sentence). When an upstream merge changes one, this fails: review the
    // upstream diff, carry what applies into the variant, then update the pin.
    #[test]
    fn upstream_sources_have_not_moved_since_the_variants_were_reviewed() {
        const REVIEWED: &[(&str, u64)] = &[
            ("ai-memory-retrieval", 0x75db_b98a_3f99_4d36),
            ("ai-memory-handoff", 0xe376_a203_65cc_f528),
            ("ai-memory-messaging", 0x46ed_410a_48f7_5d7d),
            ("ai-memory-durable-pages", 0xe629_a13c_61de_ad49),
            ("ai-memory-learning-maintenance", 0x9790_0e3d_7c01_7f0a),
            ("ai-memory-routing-install", 0xe284_7454_1115_3e27),
        ];
        fn fnv1a(bytes: &[u8]) -> u64 {
            bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
                (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
            })
        }
        for (name, reviewed) in REVIEWED {
            let upstream = MANAGED_SKILLS.iter().find(|s| s.name == *name).unwrap();
            assert_eq!(
                fnv1a(upstream.content.as_bytes()),
                *reviewed,
                "upstream {name} changed: review it against the ownercode variant, then update this pin"
            );
        }
    }

    #[test]
    fn profile_marker_parses_and_absent_marker_is_none() {
        assert_eq!(
            profile_marker_in("x\n<!-- ai-memory-skill-profile: other -->\n"),
            Some("other")
        );
        assert_eq!(
            profile_marker_in("<!-- ai-memory-managed: routing-skill -->"),
            None
        );
        for skill in MANAGED_SKILLS {
            assert_eq!(profile_marker_in(skill.content), None, "{}", skill.name);
        }
    }
}
