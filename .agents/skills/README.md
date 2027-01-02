# Skill del progetto

Copie delle skill richieste dal progetto, con le loro dipendenze. I file sono identici alla fonte. Quando usarle e cosa prevale è scritto in [`AGENTS.md`](../../AGENTS.md).

| Origine | Commit | Licenza | Skill |
|---|---|---|---|
| [DietrichGebert/ponytail](https://github.com/DietrichGebert/ponytail) | `ebd8654c2c627f721eb8f9c0d1bd4090a29f9e10` | MIT, `_licenses/ponytail-LICENSE` | `ponytail`, `ponytail-review` |
| [mattpocock/skills](https://github.com/mattpocock/skills) | `6634aff3416b6cd9cc6ac825ab68349096ff35eb` | MIT, `_licenses/mattpocock-LICENSE` | `grill-me`, `grilling`, `tdd`, `codebase-design`, `to-tickets`, `setup-matt-pocock-skills` |
| [obra/superpowers](https://github.com/obra/superpowers) | `522986dabe61efd8bee711a6ffe30df679cf6195` | MIT, `_licenses/superpowers-LICENSE` | `brainstorming`, `writing-plans`, `subagent-driven-development`, `executing-plans`, `using-git-worktrees`, `finishing-a-development-branch`, `requesting-code-review`, `systematic-debugging`, `test-driven-development`, `verification-before-completion` |

`modifica-interfaccia` non è di terzi: l'originale è in [vincenzojrs/SleepGuardian](https://github.com/vincenzojrs/SleepGuardian) e questa è una copia identica, portata da `node tools/design.js copia` con il design system. Non si modifica qui: `app/ui-tests/design.test.js` fallisce se cambia.

`.claude/skills/` contiene collegamenti simbolici a queste cartelle, così Claude Code usa gli stessi file.

## Richiami non inclusi

Alcuni testi citano skill che qui non ci sono: `using-superpowers`, `writing-skills`, `code-review`, `triage`, `domain-modeling`, `grill-with-docs`, `improve-codebase-architecture`, `pr`, `wayfinder`, `to-spec`. Si prosegue senza. Per l'etichetta che `triage` gestirebbe vedi `AGENTS.md`.

## Aggiornare

Solo tramite PR: copiare i file da un commit preciso, leggere il diff, aggiornare la tabella.

## Provenienza di queste copie

Copiate da [vincenzojrs/SleepGuardian](https://github.com/vincenzojrs/SleepGuardian), commit `10d8ea2d0c3a9278f92107954dc665b498d0e9ed`, che le aveva prese dalle origini in tabella.
