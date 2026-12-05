# My Personal Tutor

**An offline-first, privacy-respecting desktop learning app for children — covering languages, math, physics, and more.**

[![License: GPL-3.0-or-later](https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Stack: Tauri 2 + Rust + Svelte 5](https://img.shields.io/badge/Stack-Tauri%202%20%7C%20Rust%20%7C%20Svelte%205-orange.svg)](#tech-stack)
[![Status: Pre-MVP (v0.1)](https://img.shields.io/badge/Status-Active%20Development%20(v0.1%20MVP)-yellow.svg)](#project-status)

[Features](#key-features) • [How Courses Work](#two-stage-course-format) • [Quick Start](#quick-start) • [Architecture](#architecture) • [Contributing](#contributing)

---

## Why My Personal Tutor?

Most modern learning apps require constant internet access, track user behavior, or lock content into a single subject. **My Personal Tutor** is built from the ground up to be:

* **100% Offline-First & Private:** Zero telemetry, zero ads, and zero required accounts. All progress, profiles, and courses live locally in SQLite.
* **Multi-Subject by Design:** Treats words, phrases, scientific terms, formulas, constants, and laws under a unified vocabulary model—so children can learn English, math, and physics in one place.
* **Built for Children, Controlled by Parents:** Features multiple child profiles, age-tiered interfaces, accessibility fonts, and a **Parent Gate** protecting settings, course imports, and optional integrations.

---

## Key Features

### Smart Reader & Karaoke Sync

* Renders Markdown lessons alongside interactive **KaTeX** math formulas (with clickable terms via `\htmlData`).
* **Word-by-Word Karaoke Highlighting:** Plays pre-synthesized **Piper TTS** audio baked into course packages, highlighting each word in sync without requiring heavy AI models on the child's device.

### Student-Owned Vocabulary & FSRS Spaced Repetition

* Children can save any word, term, or formula from a lesson into their personal vocabulary—progress and media persist even if a course is updated or removed.
* Powered by the **FSRS** algorithm (`fsrs` crate) with **automatic rating inference** from exercise performance, eliminating the need for kids to self-grade ("Hard / Good / Easy").

### Quizzes & Exams

* Supports multiple exercise types: `single_choice`, `multi_choice`, `type_answer`, `assemble`, `match_pairs`, `numeric` (with tolerance & units), and `listen_choose`.
* **Secure Answer Checking:** All grading and normalization run strictly in Rust (`mpt-core`); correct answers are never exposed to the frontend.

### Accessibility & Child Safety

* **Age-Tiered UI:** `junior` (6–8), `middle` (9–12), and `senior` (13+) modes with ≥ 48 px touch targets.
* **Reading-Friendly Typography:** Ships locally with **Andika** (default, supporting Latin, Cyrillic, and IPA) and optional **OpenDyslexic**, plus high-contrast and reduced-motion modes.
* **Multilingual:** UI localized via Paraglide (`ru`, `en`, extensible to more locales); courses support any BCP-47 language pair.
* **Parent Gate & Portable Progress:** Protects settings, course management, and Author Mode, with full profile export/import for switching devices.

---

## Two-Stage Course Format

Courses are authored in human-readable Markdown and YAML, then compiled into self-contained, verified `.mpt` packages using the **`mptc`** Rust CLI:

```text
Author Sources (course.yaml, lesson.md, lexicon/*.yaml, quiz.yaml)
 │
 ▼ mptc build (validate → Piper TTS + alignment → ffmpeg → AST)
Compiled Package (.mpt zip: manifest.json, JSON AST, .m4a audio, media)
 │
 ▼ Safe Import (zip-slip/bomb protection, SHA-256 verification)
My Personal Tutor App (Instant offline rendering & playback)
```

Course packages are untrusted data: the importer enforces size and compression limits, a path whitelist and per-file hashes, and installs atomically with rollback. The format is specified in [`docs/02_COURSE_FORMAT.md`](docs/02_COURSE_FORMAT.md).

## Tech Stack

| **Layer**                     | **Technology**                                                                          |
| ----------------------------- | --------------------------------------------------------------------------------------- |
| **Desktop Shell**             | [Tauri 2](https://v2.tauri.app/) (Windows, Linux, macOS; architecture ready for mobile) |
| **Core & Backend**            | Rust Workspace (`mpt-core`, `mpt-storage`, `mpt-importer`, `mpt-services`, `mptc`)      |
| **Frontend**                  | Svelte 5 (Runes), SvelteKit (SPA), TypeScript (strict), Tailwind CSS v4, Bits UI      |
| **Database & IPC**            | SQLite (`rusqlite`), type-safe IPC via `tauri-specta`                                   |
| **Localization & Math**       | Paraglide i18n, KaTeX                                                                   |
| **Course Audio (Build-time)** | Piper TTS + `ffmpeg` (author machine only; not bundled in the app)                      |

## Quick Start

> For detailed platform-specific instructions (Windows, Linux, macOS) and troubleshooting, see [`docs/BUILDING.md`](docs/BUILDING.md).

### Prerequisites

- **Rust** (stable) & `cargo-deny`

- **Node.js 24 LTS** & **pnpm**

- **[just](https://github.com/casey/just)** (`>= 1.59`; on Windows, PowerShell 7+ `pwsh` is also required)

- **Tauri 2 system dependencies** for your OS

- **ffmpeg** (only needed for compiling courses)

### Run in Development Mode

```bash
git clone https://github.com/xillion/My-personal-tutor.git
cd My-personal-tutor
pnpm install --frozen-lockfile

# Launch the Tauri desktop app
just dev
```

### Common Commands

```bash
just check          # Run Rust tests, clippy, cargo-deny, ESLint, svelte-check, Vitest, and schema checks
just gen            # Regenerate TypeScript IPC bindings and JSON Schemas
just build          # Build native installers (.msi/.exe, .deb/.AppImage, .dmg)
just course-sample  # Compile reference courses (sample-en, sample-math)
```

### Testing Without Building (Pre-release & CI Builds)

Once pre-releases are published, you can download ready-to-run installers from [GitHub Releases](https://github.com/xillion/My-personal-tutor/releases) or Windows debug builds from **GitHub Actions** artifacts.

To help test audio, karaoke sync, stylus input, and KaTeX on your hardware:

1. Open **Settings** (behind the Parent Gate) and enable **Author Mode**.

2. Navigate to **For Authors → Platform Check** (`/author/platform`).

3. Run the checks and click **Copy result as JSON** to share a redacted hardware report.

## Architecture

```text
/
├─ crates/
│  ├─ mpt-core/       # Pure domain logic (no IO, no Tauri): parser, tokenizer, validator, aligner, quiz, FSRS
│  ├─ mpt-storage/    # SQLite migrations & repositories
│  ├─ mpt-importer/   # Safe .mpt extraction, verification, atomic install/upgrade
│  ├─ mpt-services/   # Feature-gated providers (audio, future LLM/cloud TTS)
│  └─ mptc/           # CLI course compiler (check, tts, media, build)
├─ src-tauri/         # Thin Tauri 2 adapter: IPC commands, AppState, CSP/capabilities
├─ src/               # Svelte 5 SPA: design system, IPC client, features, routes
├─ courses/           # Reference courses (sample-en, sample-math)
├─ messages/          # Paraglide i18n locale files (ru.json, en.json)
├─ schemas/           # Generated JSON Schemas for the course format
├─ tools/mptc-tts/    # Python helper for Piper TTS synthesis during course builds
└─ docs/              # ADRs, architecture, course format spec, data model, roadmap
```

## Project Status

My Personal Tutor is actively progressing toward its **v0.1 MVP** (end-to-end flow: import course → smart reader with karaoke & KaTeX → student vocabulary → lesson quiz → FSRS review → profile export/import).

- **Completed:** Cargo workspace, Tauri 2 + Svelte 5 shell and design system, SQLite storage, profiles & Parent Gate, Author Mode & Platform Check stand, `mptc` course compiler with Piper TTS alignment, reference courses, course importer, and the student-owned vocabulary storage.

- **Next up:** Library screen, Smart Reader & Karaoke player, answer checking, FSRS engine, Quiz & Review UI, and end-to-end MVP tests.

- **Needs help:** test runs on Windows and macOS hardware (see the Platform Check stand above).

- **Planned Post-MVP:** Handwriting recognition (`$Q`), optional parent-configured LLM quiz generation (OpenAI-compatible / Ollama / Anthropic), sandboxed mini-games (`mptgame://`), StarDict external dictionaries, and mobile builds.

## Contributing

Contributions of all kinds are welcome—code, cross-platform QA, translations, documentation, and sample courses!

Good places to start:

- **Cross-platform QA:** run the Platform Check stand on your OS / pen tablet and share the JSON report in an issue.
- **Translations:** UI strings live in `messages/*.json` (Paraglide); a new locale is mostly translation work plus one line in `project.inlang/settings.json`.
- **Courses:** write a lesson or a small course in Markdown + YAML (`courses/sample-*` are working examples; `cargo run -p mptc -- check <dir>` validates it).
- **Code:** pick an open `T-xxx` task from the roadmap and say in an issue that you are taking it.

Ground rules for code PRs:

- Business logic lives in Rust (`crates/mpt-core`, no IO); Svelte components only render DTOs and send events.
- The frontend talks to Rust only through the generated IPC client (`src/lib/ipc/`); run `just gen` after changing commands.
- Children are the users: touch targets ≥ 48 px, every string through i18n, no telemetry or network calls with personal data.
- New dependencies are listed with a reason in the PR description.
- `just check` must pass locally; commits follow [Conventional Commits](https://www.conventionalcommits.org/) (`feat(reader): …`).

Before opening a PR, please check:

- [`docs/00_DECISIONS.md`](docs/00_DECISIONS.md) — Architectural Decision Records (ADRs)

- [`docs/04_ROADMAP.md`](docs/04_ROADMAP.md) — Open tasks (`T-xxx`) and acceptance criteria

- [`docs/06_PROJECT_STRUCTURE.md`](docs/06_PROJECT_STRUCTURE.md) — Detailed map of the codebase
- [`docs/05_TESTING.md`](docs/05_TESTING.md) — Test strategy and Definition of Done
- [`docs/BUILDING.md`](docs/BUILDING.md) — Machine setup per OS

Most project documentation is currently in Russian; questions and issues in English are welcome.

## License

Code is licensed under the **[GNU General Public License v3.0 or later](LICENSE)** (`GPL-3.0-or-later`).

Bundled fonts (**Andika** and **OpenDyslexic**) are licensed under **OFL-1.1**. Course content licenses are defined independently per course.
