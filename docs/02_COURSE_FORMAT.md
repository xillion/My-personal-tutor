# 02. Формат курса v1

Две стадии (ADR-03): **исходники** пишет человек, **пакет `.mpt`** собирает `mptc build`.
Приложение принимает только пакеты. Источник истины для структур — типы в `mpt-core::model`;
JSON Schema в `schemas/` генерируется из них (`just gen` → `mptc schema --out schemas/`). При
расхождении документа и кода приоритет у кода, а документ исправляется в том же PR. Все
YAML/JSON-примеры этого документа разбирает тест
`crates/mpt-core/tests/course_format_examples.rs` (round-trip serde): пример, который не
проходит, ломает `just test`.

| Файл | Тип `mpt-core::model` | Схема `schemas/` |
|------|-----------------------|------------------|
| `course.yaml` | `CourseSource` | `course.schema.json` |
| frontmatter `lesson.md` | `LessonFrontmatter` | `lesson-frontmatter.schema.json` |
| `lexicon/*.yaml`, кроме `rules.yaml` | `Vec<LexiconEntry>` | `lexicon.schema.json` |
| `lexicon/rules.yaml` | `Vec<Rule>` | `rules.schema.json` |
| `quiz.yaml` | `Vec<QuizItem>` | `quiz.schema.json` |
| `exams/*.yaml` | `ExamSpec` | `exam.schema.json` |
| `timings.override.yaml` | `TimingsOverride` | `timings-override.schema.json` |
| `manifest.json` | `Manifest` | `package-manifest.schema.json` |
| `lexicon.json` | `CompiledLexicon` | `package-lexicon.schema.json` |
| `lessons/<id>.json` | `CompiledLesson` | `package-lesson.schema.json` |
| `exams/<id>.json` | `CompiledExam` | `package-exam.schema.json` |

**Строгость (ADR-25).** Все типы — и исходников, и пакета — отвергают неизвестные поля
(`deny_unknown_fields`) и неизвестные значения `kind`, `type` и перечислений: опечатка автора
ловится при сборке, а недоверенный пакет (ADR-18) не проносит данные мимо модели. Последствия
для версионирования — §4. Имена полей — snake_case. Необязательные поля, равные значению по
умолчанию, компилятор не пишет. Тексты для людей (`title`, `prompt`…) — словарь «тег BCP-47 →
строка» (`LocalizedText`), переводы слов — «тег → список строк» (`LocalizedList`).

---

## 1. Исходники курса

```
courses/sample-en/
├─ course.yaml
├─ lexicon/
│  ├─ words.yaml
│  ├─ phrases.yaml
│  └─ rules.yaml               # правила чтения / грамматики, переиспользуемые
├─ lessons/
│  └─ 01-knight/
│     ├─ lesson.md
│     ├─ quiz.yaml
│     ├─ timings.override.yaml # необязательно, ручные правки таймкодов
│     ├─ audio/story.wav       # любой формат, компилятор перекодирует
│     └─ images/castle.png
├─ exams/unit-1.yaml
├─ templates/                  # шаблоны распознавателя (Фаза 5)
└─ games/robot/                # собранный бандл мини-игры (Фаза 7)
```

### 1.1 `course.yaml`

```yaml
format_version: 1
id: org.example.english-a1        # reverse-DNS, глобально уникален, не меняется никогда
version: 1.0.0                    # semver; обновление = тот же id, большая версия
title: { ru: "Английский A1: первые истории" }
subject: english                  # english | math | physics | ...
content_lang: en                  # основной язык контента (BCP-47)
ui_lang: ru                       # язык пояснений
age: [8, 11]
authors: ["Имя Автора"]
license: CC-BY-4.0
lessons:
  - lessons/01-knight
  - lessons/02-castle
exams:
  - exams/unit-1.yaml
```

Необязательные поля: `authors`, `exams` (по умолчанию пусты). `age` — ровно два числа.

### 1.2 `lesson.md`

YAML frontmatter + CommonMark/GFM + атрибуты + блоки-контейнеры.

```markdown
---
id: knight
title: { ru: "Храбрый рыцарь" }
objectives: [silent-kn, future-simple]
---

## Правило: немая K

Буквы [kn]{rule=silent-kn} в начале слова читаются как /n/.

::: reading {audio=audio/story.wav lang=en}
The [knight]{w=knight hl=blue} drew his [sword]{w=sword} and said:
"[I will never give up]{p=never-give-up style=i}!"
:::

| Слово | Перевод |
|-------|---------|
| [knife]{w=knife} | нож |

::: practice {quiz=quiz.yaml}
:::
```

Математика:

```markdown
::: theory
Кинетическая энергия: $E_k = \frac{\htmlData{t=mass}{m}\,\htmlData{t=velocity}{v}^2}{2}$,
где [масса]{t=mass} измеряется в килограммах.
:::

$$
E_k = \frac{m v^2}{2}
$$ {f=kinetic-energy}
```

#### Инлайн-атрибуты `[текст]{...}`

| Ключ | Значение | Пример |
|------|----------|--------|
| `w` | ID слова из lexicon | `{w=knight}` |
| `p` | ID фразы/идиомы (многословная единица) | `{p=give-up}` |
| `t` | ID термина / константы / закона | `{t=mass}` |
| `f` | ID формулы (у блочной формулы — после `$$`) | `{f=kinetic-energy}` |
| `rule` | ID правила (подсветка буквосочетания) | `{rule=silent-kn}` |
| `hl` | цвет палитры: `blue` `green` `orange` `purple` `red` `yellow` | `{hl=blue}` |
| `style` | набор из `b` `i` `u` `s` через запятую | `{style=b,u}` |
| `lang` | язык фрагмента (BCP-47) | `{lang=de}` |
| `say` | текст для TTS, если отличается от написанного | `{say="Mister"}` |
| `note` | всплывающая заметка автора | `{note="ударение на 1-й слог"}` |

Правила: ключ `w|p|t|f` — не больше одного на спан; вложенные спаны допустимы (фраза внутри
предложения, слово внутри фразы); неразмеченные слова в блоке `reading` всё равно становятся
кликабельными токенами. Поиск по lexicon идёт по нормализованной форме, затем — «нет в словаре».

#### Блоки-контейнеры `::: kind {attrs}`

| Блок | Атрибуты | Назначение |
|------|----------|-----------|
| `reading` | `audio`, `lang`, `shadowing=true\|false` | текст для чтения; токенизация по предложениям; караоке при наличии `audio` |
| `theory` | — | объяснение |
| `callout` | `tone=info\|tip\|warn` | выделенный блок |
| `practice` | `quiz`, `items=q1,q2` | встраивание упражнений урока |
| `game` | `id`, `params` | запуск мини-игры — Фаза 7, в формат v1 не входит |

#### Ограничения разметки v1 (ADR-27)

- Markdown: заголовки, абзацы, списки, таблицы GFM, картинки, ссылки, `` `код` ``, `*курсив*`,
  `**жирный**`, `~~зачёркнутый~~` (становятся `span` со `style`), `$…$`, `$$…$$`. Цитаты, блоки
  кода, `---` и HTML — ошибка. Медиа — только относительные пути.
- `$$…$$` — отдельным абзацем (после неё допустим `{f=…}`).
- Контейнеры — с начала строки и только на верхнем уровне (не вкладываются). У `callout` без
  `tone` — `info`; у `practice` без `items` — все упражнения урока, тело пустое.
- В `reading` — только абзацы текста; спан покрывает целые слова (подсветка букв — через
  `rule` на слове: `[knight]{w=knight rule=silent-kn}`). Абзацы сохраняются флагом
  `paragraph` у предложения.
- Правила слов и предложений токенизатора (`don't`, `well-known`, `3.14`, `Mr.`) — ADR-27,
  п. 6–7.

### 1.3 Lexicon

`lexicon/words.yaml`:
```yaml
- id: knight
  kind: word
  lang: en
  headword: knight
  pos: noun
  ipa: /naɪt/
  translations: { ru: [рыцарь] }
  rules: [silent-kn]
  audio: audio/words/knight.wav       # необязательно; иначе TTS
  image: images/knight.png            # необязательно
  examples:
    - { text: "The knight is brave.", tr: { ru: "Рыцарь храбрый." } }
  aliases: []                         # старые ID для миграции прогресса
  cards: [recognize, recall, listen]  # шаблоны карточек; по умолчанию — из kind
```

`lexicon/phrases.yaml`:
```yaml
- id: never-give-up
  kind: phrase
  lang: en
  headword: "I will never give up"
  translations: { ru: ["Я никогда не сдамся"] }
  grammar: { ru: "Future Simple + фразовый глагол give up (сдаваться)" }
```

`lexicon/rules.yaml`:
```yaml
- id: silent-kn
  title: { ru: "Немая K перед N" }
  pattern: "^kn"                      # regex для подсветки букв внутри слова
  explanation: { ru: "Буква k перед n в начале слова не читается." }
  examples: [knight, knife, know]
```

Файл `lexicon/rules.yaml` содержит правила (`Rule`, без `kind`); все остальные
`lexicon/*.yaml` — списки элементов с `kind`. Имя файла, кроме `rules.yaml`, ни на что не
влияет. У правила необязательны `pattern` (у грамматических правил его нет) и `examples`.

Термины, формулы, константы, законы и определения (`sample-math/lexicon/terms.yaml`):
```yaml
- id: mass
  kind: term
  headword: { ru: масса }
  symbol: m
  unit: кг
  definition: { ru: "Мера инертности тела." }
- id: kinetic-energy
  kind: formula
  headword: { ru: "кинетическая энергия" }
  latex: 'E_k = \frac{m v^2}{2}'
  parts: { m: mass, v: velocity, E_k: kinetic-energy-symbol }
  cards: [formula_meaning, meaning_formula]
- id: free-fall-acceleration
  kind: constant
  headword: { ru: "ускорение свободного падения" }
  symbol: g
  value: "9,8"                        # строка: как показывать ребёнку
  unit: м/с²
  definition: { ru: "Ускорение тела, падающего без сопротивления воздуха." }
- id: energy-conservation
  kind: law
  headword: { ru: "закон сохранения энергии" }
  definition: { ru: "Энергия не возникает из ничего и не исчезает." }
  latex: 'E_k + E_p = \text{const}'      # необязательно; parts — как у формулы
- id: body
  kind: definition
  headword: { ru: тело }
  definition: { ru: "Любой предмет, который изучает физика." }
```

Поля по `kind` (обязательные **жирным**; у всех есть необязательные `aliases` и `cards`):

| `kind` | Поля |
|--------|------|
| `word` | **id**, **lang**, **headword** (строка), **translations**, `pos`, `ipa`, `rules`, `audio`, `image`, `examples` |
| `phrase` | **id**, **lang**, **headword** (строка), **translations**, `grammar`, `rules`, `audio`, `image`, `examples` |
| `term` | **id**, **headword** (`LocalizedText`), **definition**, `symbol`, `unit`, `image` |
| `formula` | **id**, **headword**, **latex**, `parts`, `definition` |
| `constant` | **id**, **headword**, **value** (строка), **definition**, `symbol`, `unit` |
| `law` | **id**, **headword**, **definition**, `latex`, `parts` |
| `definition` | **id**, **headword**, **definition** |

`cards` — шаблоны `recognize`, `recall`, `listen`, `formula_meaning`, `meaning_formula`
(ADR-07); нет поля — набор по умолчанию для `kind` (T-401). `cloze` и другие шаблоны
добавляются вместе с генератором карточек.

### 1.4 `quiz.yaml`

```yaml
- id: q1
  type: single_choice
  prompt: { ru: "Как читается слово?" }
  prompt_audio: knight                # озвучить элемент словаря
  options: ["/knaɪt/", "/naɪt/", "/kniːt/"]
  answer: 1
  targets: [knight]
  hint: { ru: "Вспомни правило про kn" }
  explain: { ru: "k перед n не читается" }

- id: q2
  type: type_answer
  prompt: { ru: "Переведи: меч" }
  accept: ["sword", "a sword"]
  normalize: [case, trim, apostrophes, yo]
  targets: [sword]

- id: q3
  type: assemble
  prompt: { ru: "Собери фразу: Я никогда не сдамся" }
  tokens: [I, will, never, give, up]
  distractors: [gave, not]
  targets: [never-give-up]

- id: q4
  type: match_pairs
  pairs: [[knight, рыцарь], [sword, меч], [knife, нож]]
  targets: [knight, sword, knife]

- id: m1
  type: numeric
  prompt: { ru: "Тело массой 2 кг движется со скоростью 5 м/с. Найди E_k." }
  answer: 25
  tolerance: 0.01
  unit: Дж
  targets: [kinetic-energy]

- id: q5
  type: multi_choice
  prompt: { ru: "Где буква k не читается?" }
  options: [knight, kite, knife]
  answers: [0, 2]
  targets: [knight, knife]

- id: q6
  type: listen_choose
  prompt_audio: knife                 # обязательно: что звучит
  options: [knife, knight, night]
  answer: 0
  targets: [knife]
```

Типы MVP: `single_choice`, `multi_choice`, `type_answer`, `assemble`, `match_pairs`, `numeric`, `listen_choose`.
Фаза 5: `draw_shape`, `trace`, `color_region` (в формат v1 не входят, §4).

У всех типов: **`id`**, **`targets`** (может быть пустым, но поле обязательно), `prompt`,
`prompt_audio` (id элемента словаря), `hint`, `explain`. По типам: `single_choice` и
`listen_choose` — **`options`**, **`answer`** (индекс с 0); `multi_choice` — **`options`**,
**`answers`** (все верные индексы); `type_answer` — **`accept`** (первый показывается как
правильный), `normalize` (по умолчанию все: `case`, `trim`, `apostrophes`, `yo`); `assemble` —
**`tokens`** (правильный порядок), `distractors`; `match_pairs` — **`pairs`**; `numeric` —
**`answer`**, `tolerance` (по умолчанию 0), `unit`.

**Ответы не уходят во фронтенд (CLAUDE.md, правило 6).** `QuizItem` — полный тип с ответами,
существует только в Rust. Фронтенд получает `QuizItemView` (`mpt-core::model::quiz`): `id`,
`prompt`, `hasPromptAudio` (флаг, а не id элемента: у `listen_choose` id звучащего элемента
совпадает с верным вариантом; звук по `(session_id, item_id)` воспроизводит Rust — команда
сессии квиза, T-403), `hint` и часть по типу — варианты (`options`), перемешанные плитки
`assemble` (`tiles`), перемешанные колонки `match_pairs` (`left`, `right`), `unit` у `numeric`.
Без `answer(s)`, `accept`, порядка `tokens`, `targets` (id элемента часто и есть ответ) и
`explain`. Ответ ребёнка — `Answer` (tag `type` = тип упражнения; число — текстом, разбор в
Rust), результат проверки — `AnswerResult { correct, expected?, explanation? }`.

### 1.5 `exams/*.yaml`

```yaml
id: unit-1
kind: minor                       # minor | major
title: { ru: "Проверка: раздел 1" }
pools:
  - { from: "lessons/01-knight/quiz.yaml", pick: 4 }
  - { from: "lessons/02-*/quiz.yaml", pick: 4, types: [type_answer, assemble] }
shuffle: true                     # необязательно, по умолчанию true
pass_ratio: 0.7
time_limit_min: 15                # необязательно
```

`from` — glob по файлам `quiz.yaml`, `types` — необязательный фильтр. `seed` в спецификации
нет: его передаёт `quiz_start` (T-403, ADR-14), чтобы попытки различались и воспроизводились.

### 1.6 `timings.override.yaml`

```yaml
overrides:
  - { tid: s0.w1, start: 0.29, end: 0.74 }
```

`tid` уникален в уроке (предложения нумеруются сквозь все `reading`, ADR-05), поэтому номер
блока не указывается: один файл правит все блоки урока.

---

## 2. Компилятор `mptc`

| Команда | Что делает |
|---------|-----------|
| `mptc check <dir>` | парсинг + валидация, ошибки `file:line:col: code: message`, код выхода ≠ 0 при ошибках |
| `mptc align <dir> [--aligner whisperx]` | для каждого `reading` с `audio` вызывает внешний выравниватель, сопоставляет слова с токенами, пишет `.mptc-cache/timings/*.json`, печатает покрытие |
| `mptc build <dir> -o out.mpt` | check → перекодирование медиа (ffmpeg) → сборка AST → пакет |
| `mptc watch <dir>` | пересборка при изменениях (для dev-режима приложения) |

Внешние зависимости компилятора (не приложения): `ffmpeg`; для `align` — `whisperx` или
`stable-ts` (команда задаётся в `mptc.toml` или флагом). Тесты компилятора используют фиктивный
выравниватель (скрипт, отдающий заранее записанный JSON).

Валидация (минимум):
- уникальность ID в курсе (уроки, элементы, вопросы);
- все ссылки `w/p/t/f/rule`, `\htmlData{t=...}`, `targets`, `prompt_audio` разрешаются;
- файлы медиа существуют, форматы поддерживаются;
- `single_choice.answer` в диапазоне, `assemble` собирается из `tokens`, `numeric.tolerance ≥ 0`;
- у `reading` с `audio` покрытие таймкодами ≥ порога;
- `lang` — валидный BCP-47; переводы есть для `ui_lang`;
- предупреждения (не ошибки): слово в `reading` без записи в lexicon, элемент lexicon не используется.

---

## 3. Скомпилированный пакет `.mpt`

```
course.mpt (zip)
├─ manifest.json
├─ lexicon.json
├─ lessons/<lesson_id>.json
├─ exams/<exam_id>.json
├─ media/<sha256[0..16]>.<ext>     # контент-адресуемые: .m4a .webp .png .svg
├─ templates/*.json
└─ games/<game_id>/**
```

### 3.1 `manifest.json`

```json
{
  "format_version": 1,
  "id": "org.example.english-a1",
  "version": "1.0.0",
  "title": { "ru": "Английский A1: первые истории" },
  "subject": "english",
  "content_lang": "en",
  "ui_lang": "ru",
  "age": [8, 11],
  "license": "CC-BY-4.0",
  "lessons": [{ "id": "knight", "title": { "ru": "Храбрый рыцарь" }, "file": "lessons/knight.json" }],
  "exams": [{ "id": "unit-1", "kind": "minor", "file": "exams/unit-1.json" }],
  "compiler": { "name": "mptc", "version": "0.1.0" },
  "min_app_version": "0.1.0",
  "built_at": "2026-11-26T09:00:00Z",
  "files": { "lexicon.json": "sha256:…", "lessons/knight.json": "sha256:…" },
  "content_hash": "sha256:…",
  "signature": null
}
```

`built_at` — RFC 3339 UTC; для побайтно воспроизводимой сборки (T-106) берётся из
`SOURCE_DATE_EPOCH`, а не из часов. `files` — SHA-256 всех файлов пакета, кроме манифеста.
`signature` зарезервировано (ADR-18). `authors` и `exams` необязательны.

### 3.1a `lexicon.json`

Все элементы и правила курса; пути `audio`/`image` заменены на `media/…`.

```json
{
  "entries": [
    {
      "kind": "word",
      "id": "knight",
      "lang": "en",
      "headword": "knight",
      "pos": "noun",
      "ipa": "/naɪt/",
      "translations": { "ru": ["рыцарь"] },
      "rules": ["silent-kn"],
      "audio": "media/9c1d0b7e4a113f2a.m4a"
    }
  ],
  "rules": [
    {
      "id": "silent-kn",
      "title": { "ru": "Немая K перед N" },
      "pattern": "^kn",
      "explanation": { "ru": "Буква k перед n в начале слова не читается." },
      "examples": ["knight", "knife", "know"]
    }
  ]
}
```

### 3.2 `lessons/<id>.json` — AST

```json
{
  "id": "knight",
  "title": { "ru": "Храбрый рыцарь" },
  "objectives": ["silent-kn", "future-simple"],
  "blocks": [
    { "type": "heading", "level": 2, "inlines": [{ "type": "text", "text": "Правило: немая K" }] },
    {
      "type": "reading",
      "lang": "en",
      "audio": { "src": "media/3f2a9c1d0b7e4a11.m4a", "duration": 12.4 },
      "sentences": [
        {
          "id": "s0", "t": [0.12, 4.80],
          "inlines": [
            { "type": "word", "tid": "s0.w0", "text": "The", "t": [0.12, 0.28] },
            { "type": "space" },
            {
              "type": "span",
              "ref": { "kind": "word", "uid": "org.example.english-a1/knight" },
              "hl": "blue",
              "children": [{ "type": "word", "tid": "s0.w1", "text": "knight", "t": [0.29, 0.74] }]
            },
            { "type": "punct", "text": "." }
          ]
        }
      ]
    },
    {
      "type": "math_block",
      "latex": "E_k = \\frac{m v^2}{2}",
      "ref": { "kind": "formula", "uid": "org.example.english-a1/kinetic-energy" }
    },
    { "type": "practice", "items": ["q1"] }
  ],
  "quiz": [
    {
      "type": "single_choice",
      "id": "q1",
      "prompt": { "ru": "Как читается слово?" },
      "options": ["/knaɪt/", "/naɪt/", "/kniːt/"],
      "answer": 1,
      "targets": ["knight"]
    }
  ]
}
```

`quiz` — `QuizItem[]` **с ответами**: читалка (T-301) отдаёт урок фронтенду без этого поля, а
упражнения — через сессию квиза как `QuizItemView` (§1.4).

Типы инлайнов и их поля (обязательные **жирным**):

| `type` | Поля |
|--------|------|
| `text` | **text** — текст вне `reading` (там слова не токенизируются) |
| `space` | — |
| `punct` | **text** |
| `word` | **tid** (`s{N}.w{M}`), **text**, `t`, `ref` — элемент словаря, найденный компилятором для неразмеченного слова |
| `span` | **children**, `ref` (`w/p/t/f`), `rule` (id правила), `hl`, `style` (`b` `i` `u` `s`), `lang`, `say`, `note` |
| `math` | **latex** — `\htmlData{t=<entry_id>}{…}` внутри, UID = `{course_id}/{entry_id}` |
| `code` | **text** |
| `link` | **href**, **children** |
| `image` | **src** (`media/…`), `alt` |
| `break` | — |

Типы блоков:

| `type` | Поля |
|--------|------|
| `heading` | **level** (1–6), **inlines** |
| `paragraph` | **inlines** |
| `list` | **items** (каждый пункт — список блоков), `ordered` |
| `table` | **head** (ячейки → инлайны), **rows** (строки → ячейки → инлайны), `align` (`none` `left` `center` `right` по колонкам) |
| `image` | **src**, `alt` |
| `reading` | **lang**, **sentences** (`{ id, t?, paragraph?, inlines }`; `paragraph: true` — предложение начинает новый абзац, ADR-27), `audio` (`{ src, duration }`), `shadowing` |
| `theory` | **blocks** |
| `callout` | **tone** (`info` `tip` `warn`), **blocks** |
| `math_block` | **latex**, `ref` |
| `practice` | **items** (id упражнений из `quiz`) |

Блок `game` (Фаза 7) в формат v1 не входит: он добавляется вместе с мини-играми (§4).
Имена полей AST — одно слово, поэтому AST можно отдавать в IPC без переименования в camelCase.

### 3.3 `exams/<id>.json`

Пулы развёрнуты компилятором: `from` и `types` применены, остаются ссылки на упражнения уроков.

```json
{
  "id": "unit-1",
  "kind": "minor",
  "title": { "ru": "Проверка: раздел 1" },
  "pools": [
    { "pick": 1, "items": [{ "lesson": "knight", "item": "q1" }, { "lesson": "knight", "item": "q2" }] }
  ],
  "shuffle": true,
  "pass_ratio": 0.7,
  "time_limit_min": 15
}
```

---

## 4. Версионирование формата

- `format_version` — целое (`mpt_core::model::FORMAT_VERSION`); приложение поддерживает
  диапазон `[min, max]`.
- Ломающее изменение = новый `format_version` + конвертер в `mptc` (`mptc upgrade`).
- Новое **необязательное** поле (`#[serde(default)]`) не ломает старые пакеты: новое
  приложение читает их как раньше. Но старое приложение строгий пакет с новым полем отвергнет
  (ADR-25), поэтому компилятор, который пишет новое поле, ставит `min_app_version` не ниже
  версии приложения, научившейся его читать. Тот же порядок — для нового `kind`, `type`,
  блока, инлайна или значения перечисления.
- Чтобы сообщить «нужна новая версия приложения», импортёр (T-201) сначала читает из
  `manifest.json` только `format_version` и `min_app_version` (нестрого), и лишь затем —
  весь манифест строго.
