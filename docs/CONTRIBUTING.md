# Contributing

Thank you for looking here. DroneSail GCS was developed to help other pilots, and any help with development and testing is appreciated.

## Ways to help

- **Report a bug:** in the app, **Settings → Report a bug**, or a [new issue](https://github.com/pajikmuzik/dronesail-gcs/issues/new/choose).
- **Test it** on a vehicle, radio or system that isn't in [What was tested](user/tested.md) yet, and send a test report. Follow [Testing on a real drone](DRONE_TESTING.md). A report that everything worked is useful too.
- **Suggest something,** or say what was hard to understand in the [user guide](user/README.md).
- **Write code.** For more than a small fix, open an issue first, so that nobody does work that doesn't fit the [roadmap](ROADMAP.md).

You don't need a drone: most of the work is done with the [simulator](DEVELOPMENT.md#sitl-simulated-vehicles). Report a security problem [privately](../SECURITY.md), not as an issue. In all of these places the [code of conduct](../CODE_OF_CONDUCT.md) applies.

By sending a change you agree that it is published under the project's licence, [GPL-3.0-or-later](../LICENSE). You keep the copyright of your work. Send only what you may publish under it, and name the source of code that isn't yours.

## Before you write code

[`CLAUDE.md`](../CLAUDE.md) is the short version of the rules below, for people and AI assistants alike. How to run the app is in [Development](DEVELOPMENT.md), and how it is built up in [Architecture](ARCHITECTURE.md).

## Workflow
- What comes next is in the [roadmap](ROADMAP.md). One branch per topic (`feature/<topic>`, `fix/<topic>`); never commit to `main` directly.
- Small commits in the imperative mood, scoped by area: `core: add command state machine`, `ui: add hold-to-confirm button`, `docs: record QuadPlane detection`.
- Before you push, run all [checks](#checks) and fix every warning. Lint runs with `--max-warnings 0`.
- Architectural decisions get a short ADR in [`adr/`](adr/), with links to the ArduPilot or MAVLink sources they rely on.

## Checks

```bash
npm run lint && npm run typecheck && npm run test
```

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

After changing Rust types or commands run `npm run bindings`; after changing dependencies run `npm run licences`. CI fails if their output is out of date, or if a package's licence doesn't fit GPL-3.0-or-later ([ADR 0030](adr/0030-gpl-licence.md)). `npm run licences` needs [`cargo-about`](https://github.com/EmbarkStudios/cargo-about).

## Code
- **Units:** SI internally, unit in the name (`alt_rel_m`, `groundspeed_mps`). Convert only for display.
- **Honest UI:** unknown is `null`/`None` and shows as "—", never 0. Stale data is styled as stale.
- **UI strings:** only through vue-i18n keys in `src/i18n/en.json`; ESLint rejects raw text in templates and missing keys.
- **Components** use Pinia stores and composables; they never call `invoke` or listen to Tauri events themselves.
- **One map:** `MapRegion` owns the only MapLibre instance; features add sources and layers through `MAP_KEY`.
- **Touch:** targets at least 44 px (`min-h-hit`), and nothing that only works on hover.
- **Rust:** a pure state machine plus a thin async driver per service; `thiserror` in crates, `anyhow` only in `src-tauri`; `tracing`, never `println!`.
- **Generated code** in `src/bindings/` is never edited by hand; run `npm run bindings`.

## Safety-relevant changes
Anything that affects arming, the emergency stop, failsafes, parameter writes, mission upload, calibration, motor tests or flashing needs the maintainer's agreement before implementation. It must also include tests and a SITL check. See [ADR 0005](adr/0005-emergency-stop.md) and [ADR 0026](adr/0026-e-stop-after-the-hold.md) for the E-stop semantics.

## Tests
- Rust: unit tests with a fake clock and synthetic or recorded frames; `.tlog` fixtures go in `crates/*/tests/fixtures/`.
- Frontend: Vitest specs next to the component (`Tile.spec.ts`). Mount with `mountWithApp` from `src/test/utils.ts`.
- SITL: whatever talks to the vehicle gets a scenario in `crates/gcs-core/tests/sitl.rs`.
- An installer on Windows or Linux: [Testing an installer on a real computer](COMPUTER_TESTING.md).
- Real drone, if you have one: [Testing on a real drone](DRONE_TESTING.md). Its safety rules always apply.

## Working with Claude Code

Most of this project was written with [Claude Code](https://claude.com/claude-code). You can use it too, or another AI assistant, or none: changes are judged the same way.

**You are responsible for what you send.** Before you open a pull request with AI-written code:

- Read all of it, and be able to explain it.
- Run the [checks](#checks) and try the change yourself. Don't pass on "it works" from the assistant without having seen it.
- Check what it says about ArduPilot and MAVLink against [ardupilot.org](https://ardupilot.org), [mavlink.io](https://mavlink.io) or the ArduPilot source. Assistants invent parameter names and message fields.
- Never let it arm, spin motors, write settings, reboot or flash a real vehicle without your go for that step ([safety rules](DRONE_TESTING.md#safety-rules)).
- Keep the `Co-Authored-By` line in the commits it helped to write, and say in the pull request that you used it.

Claude Code reads [`CLAUDE.md`](../CLAUDE.md) by itself. For other assistants, point them to that file.

### Skills

Skills are add-ons that give Claude Code instructions for one kind of work. [`.claude/.skills`](../.claude/.skills) lists the ones used for this project. It is only a list: Claude Code doesn't load or install anything from it. **All of them are optional.**

| Skill | Good for | Where it comes from |
|---|---|---|
| `graphify` | Finding your way in the code: where something is defined, what calls it, what a change affects | [Graphify-Labs/graphify](https://github.com/Graphify-Labs/graphify) |
| `graphify-local-first` | The same, with the code map built and kept on your computer | A variant without a public source that we know of; the one above also works locally |
| `frontend-design` | The look of new or reworked pages | [Anthropic's plugin directory](https://github.com/anthropics/claude-plugins-official/tree/main/plugins/frontend-design) |
| `ui-ux-pro-max` | Layout, colours, accessibility and usability of the UI | [nextlevelbuilder/ui-ux-pro-max-skill](https://github.com/nextlevelbuilder/ui-ux-pro-max-skill) |
| `ecc` | A large collection. Useful here: the Rust, Vue and TypeScript reviews, the security review and test-driven work | [affaan-m/ECC](https://github.com/affaan-m/ECC) |
| `caveman` | Very short answers. The maintainer's own taste, not a rule for contributors | [JuliusBrussee/caveman](https://github.com/JuliusBrussee/caveman) |

Install them as their pages describe; for most of them that is `/plugin` in Claude Code. Then ask for one by name, for example "use ui-ux-pro-max to check this page".

- They are other people's software, not checked or supported by this project. A plugin can run programs on your computer, so look at it before you install it.
- When a skill and [`CLAUDE.md`](../CLAUDE.md) disagree, `CLAUDE.md` wins. Design skills in particular like hover effects, fonts from the web and new colours, which this app doesn't use.
