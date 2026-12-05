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
│     ├─ audio/story.wav       # записанное аудио: в формате есть, до T-105 не собирается (ADR-29)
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
tts:                              # синтез речи при сборке (ADR-29)
  voices: { en: en_GB-alba-medium, ru: ru_RU-dmitri-medium }
  rate_percent: 90                # темп, % от обычного (50–200), по умолчанию 100
```

Необязательные поля: `authors`, `exams` (по умолчанию пусты), `tts`. `age` — ровно два числа.

#### Озвучка синтезом (`tts`, ADR-29)

Компилятор озвучивает голосом Piper (на машине автора, §2.3) каждый блок `reading` без
`audio` и каждое слово/фразу словаря (`word`, `phrase`) без `audio`. Голос выбирается по языку
текста (`lang` блока или элемента): сначала точный ключ `voices`, затем первичный подтег
(`en-GB` → `en`). Таймкоды слов берутся из выравнивания фонем Piper, поэтому у озвученного
`reading` есть караоке. Нет голоса для языка — текст не озвучивается (предупреждение), кроме
элемента из `prompt_audio`: ему звук обязателен (ошибка).

Разрешённые голоса (`mpt_core::model::TTS_VOICES`; голос не из списка — ошибка):

| Голос | Язык | Лицензия | Атрибуция |
|-------|------|----------|-----------|
| `en_GB-alba-medium` | en-GB | CC-BY-4.0 | обязательна, пишется в `manifest.json` |
| `ru_RU-dmitri-medium` | ru-RU | CC0-1.0 | не требуется |

Не допускаются: `en_US-lessac` (лицензия Blizzard 2013), `ru_RU-irina` (лицензия неизвестна) и
любые голоса с неизвестной или некоммерческой лицензией. Список расширяется правкой
`TTS_VOICES` после проверки `MODEL_CARD` голоса.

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

::: reading {lang=en}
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
| `say` | что произносит синтез вместо написанного (слова спана делят его звучание) | `{say="Mister"}` |
| `note` | всплывающая заметка автора | `{note="ударение на 1-й слог"}` |

Правила: ключ `w|p|t|f` — не больше одного на спан; вложенные спаны допустимы (фраза внутри
предложения, слово внутри фразы); неразмеченные слова в блоке `reading` всё равно становятся
кликабельными токенами. Поиск по lexicon идёт по нормализованной форме, затем — «нет в словаре».

#### Блоки-контейнеры `::: kind {attrs}`

| Блок | Атрибуты | Назначение |
|------|----------|-----------|
| `reading` | `audio`, `lang`, `shadowing=true\|false` | текст для чтения; токенизация по предложениям; без `audio` — озвучка синтезом при сборке и караоке (ADR-29); `audio` (записанное) до T-105 — ошибка `reading.recorded_audio` |
| `theory` | — | объяснение |
| `callout` | `tone=info\|tip\|warn` | выделенный блок |
| `practice` | `quiz`, `items=q1,q2` | встраивание упражнений урока |
| `game` | `id`, `params` | запуск мини-игры — Фаза 7, в формат v1 не входит |

#### Ограничения разметки v1 (ADR-27)

- Markdown: заголовки, абзацы, списки, таблицы GFM, картинки, ссылки, `` `код` ``, `*курсив*`,
  `**жирный**`, `~~зачёркнутый~~` (становятся `span` со `style`), `$…$`, `$$…$$`. Цитаты, блоки
  кода, `---` и HTML — ошибка. Медиа — только относительные пути от каталога урока; `..`
  допустим, пока путь не выходит за корень курса (ADR-28).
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
  audio: audio/words/knight.wav       # необязательно; иначе синтез при сборке (ADR-29); путь от корня курса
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
(ADR-07); нет поля — набор по умолчанию для `kind`: `word`, `phrase` — `recognize, recall,
listen`; `term`, `definition`, `law`, `constant` — `recognize, recall`; `formula` —
`formula_meaning, meaning_formula`. Применимость шаблонов к видам — ADR-33 п. 5 (`listen` —
только слова и фразы; формульные шаблоны — `formula` и `law` с `latex`). `cloze` и другие шаблоны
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
**`answer`**, `tolerance` (по умолчанию 0 — точное равенство), `unit`, `form`, `reduced` (одно
поле) или **`answers`** — список полей `{ answer, tolerance?, unit?, label?, form?, reduced? }`
(1–8) и `ordered` (по умолчанию `true`).

**Числа `numeric`** (ADR-33 п. 3, грамматика — спецификация T-401.4). `answer` и `tolerance` —
число YAML (`25`, `0.5`, `1e3`) или строка: дробь `1/2`, смешанное число `1 1/2`, десятичная
`0,5`/`0.5`, периодическая `0,(3)`, экспонента `1,5e-3`, `1,5·10^-3`, `1,5×10³`. Сравнение точное
(рациональные числа), `tolerance` — абсолютный допуск. Ребёнок вводит те же записи; пробелы —
только разделители тысяч по 3 цифры (`10 000 000`, `42 000,56`) и между целой частью и дробью
смешанного числа. `form` — какой записью принимается ответ: `any` (по умолчанию: любое равное
значение, `1/2` = `2/4` = `0,5`), `fraction` (дробь или смешанное число), `decimal` (целое,
десятичная, периодическая, экспонента; `0,33` для 1/3 — только в пределах `tolerance`).
`reduced: true` (только с `form: fraction`) — дробь несократима. Несколько чисел — несколько
полей, без разделителя в строке; `ordered: false` — поля сравниваются как мультимножество (корни
уравнения), у таких полей одинаковые `unit`, `form`, `reduced`. Краткая запись и `answers`
вместе — ошибка разбора (`yaml.invalid`).

```yaml
- id: half
  type: numeric
  prompt: { ru: "Какая часть пиццы осталась? Запиши несократимой дробью." }
  answer: 2/4
  form: fraction
  reduced: true                       # 1/2 — верно, 2/4 — нет
  targets: []

- id: roots
  type: numeric
  prompt: { ru: "Реши уравнение x² − 5x + 6 = 0." }
  answers:
    - { answer: 2, label: { ru: "x₁ =" } }
    - { answer: 3, label: { ru: "x₂ =" } }
  ordered: false                      # 3 и 2 — тоже верно
  targets: []

- id: wavelength
  type: numeric
  prompt: { ru: "Длина волны 1,5 мм. Запиши в метрах." }
  answer: "1,5·10^-3"
  unit: м
  form: decimal
  targets: []
```

**Ответы не уходят во фронтенд (CLAUDE.md, правило 6).** `QuizItem` — полный тип с ответами,
существует только в Rust. Фронтенд получает `QuizItemView` (`mpt-core::model::quiz`): `id`,
`prompt`, `hasPromptAudio` (флаг, а не id элемента: у `listen_choose` id звучащего элемента
совпадает с верным вариантом; звук по `(session_id, item_id)` воспроизводит Rust — команда
сессии квиза, T-403), `hint` и часть по типу — варианты (`options`), перемешанные плитки
`assemble` (`tiles`), перемешанные колонки `match_pairs` (`left`, `right`), поля `numeric`
(`fields`: `label`, `unit`, `form`, `reduced` — без `answer` и `tolerance`).
Без `answer(s)`, `accept`, порядка `tokens`, `targets` (id элемента часто и есть ответ) и
`explain`. Ответ ребёнка — `Answer` (tag `type` = тип упражнения; числа `numeric` — `values`,
текст на каждое поле, разбор в Rust; плитки и пары — тексты из вида), результат проверки —
`AnswerResult { correct, expected?, explanation?, fields? }` (`fields` — верность каждого поля
`numeric`). Правила проверки, нормализации и разбора
чисел — ADR-33 п. 3.

Формулы в строках упражнения (`prompt`, `hint`, `explain`, `options`, `tokens`,
`distractors`, `pairs`) — инлайн `$…$` (KaTeX без `trust`, без `\htmlData`); `\$` — знак
доллара (ADR-33 п. 5).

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
| `mptc check <dir> [--json]` | парсинг + валидация (§2.1), вывод `file:line:col: severity: code: message` или JSON (§2.2), код выхода ≠ 0 при ошибках |
| `mptc tts <dir>` | синтезирует озвучку (§2.3) в кэш `.mptc-cache/tts`, печатает покрытие таймкодами по урокам (T-108) |
| `mptc tts --say <текст> --voice <id> -o <база>` | отладочный синтез одной фразы: `<база>.m4a` + `<база>.json` (слова и таймкоды); так сделана озвучка стенда проверок (T-004.5) |
| `mptc media <dir>` | перекодирует аудио и изображения в `media/<sha256[0..16]>.<ext>` (ffmpeg), кэш `.mptc-cache/media`, печатает длительность аудио |
| `mptc align <dir> [--aligner whisperx]` | **после MVP (T-105)**, для записанного аудио: для каждого `reading` с `audio` вызывает внешний выравниватель, сопоставляет слова с токенами, пишет `.mptc-cache/timings/*.json`, печатает покрытие |
| `mptc build <dir> -o out.mpt` | check → синтез и таймкоды (`tts`) → перекодирование медиа (ffmpeg) → сборка AST → пакет |
| `mptc watch <dir>` | пересборка при изменениях (для dev-режима приложения) |

Внешние зависимости компилятора (не приложения): `ffmpeg`; для озвучки — Python 3 с
`piper-tts[alignment]` и файлы голосов (§2.3); после MVP для `align` — `whisperx` или
`stable-ts` (команда задаётся флагом или переменной окружения). Тесты компилятора используют фиктивный
выравниватель (скрипт, отдающий заранее записанный JSON).

### 2.1 Проверки `mptc check` (ADR-28)

Проверяет `mpt-core::validate::check_course`; ошибки `lesson.md` — `parse_lesson` (ADR-27,
коды `markup.*`, `yaml.invalid` — у любого YAML-файла). Позиция — `line:col` (с 1, колонка в
символах); у YAML — начало элемента списка или значения поля, у frontmatter урока — `1:1`.
Предупреждения (⚠) код выхода не меняют.

| Код | Правило |
|-----|---------|
| `io.error` | файл не прочитан (права, не UTF-8, глубина > 16, файлов > 10 000) |
| `course.missing_file` | нет `course.yaml`, `lesson.md` урока из `lessons` или файла из `exams` |
| `path.invalid` | путь пустой, абсолютный, со схемой, с `\` или управляющим символом, выходит за корень; в `course.yaml` — с `..` |
| `course.format_version` | `format_version` ≠ 1 |
| `course.invalid_id` | id курса не reverse-DNS (`[a-z0-9-]+` через `.`, ≥ 2 меток, ≤ 128) |
| `course.invalid_version` | `version` не SemVer |
| `course.invalid_age` | `age[0] > age[1]` |
| `id.invalid` | id урока, элемента, псевдонима, правила, упражнения, экзамена не `[a-z0-9-]{1,64}` |
| `id.duplicate` | повтор id: среди уроков; среди элементов, их `aliases` и правил; среди упражнений курса; среди экзаменов |
| `lang.invalid` | `content_lang`, `ui_lang`, `lang` элемента, ключ перевода, атрибут `lang` — не BCP-47 `language[-script][-region]*[-variant]` |
| `i18n.missing_ui_lang` | в тексте для людей нет непустого перевода на `ui_lang` |
| `ref.unknown_entry` | `targets`, `prompt_audio`, `objectives`, `parts` ссылаются на несуществующий элемент (`objectives` — ещё и на правило) |
| `ref.unknown_rule` | `rules` элемента ссылается на несуществующее правило |
| `ref.kind_mismatch` | `prompt_audio` — не `word`/`phrase` |
| `media.missing` | нет файла `audio`/`image` урока (путь от каталога урока) или элемента словаря (от корня курса) |
| `media.unsupported_format` | расширение не из списка: аудио `wav mp3 m4a ogg opus flac`, изображения `png jpg jpeg webp svg` |
| `quiz.answer_out_of_range` | `answer`/`answers` ≥ числа `options` |
| `quiz.too_few_options` | `options` или `pairs` меньше двух |
| `quiz.duplicate_value` | повтор в `options`, `answers`, левых или правых частях `pairs`; дистрактор равен плитке `tokens` |
| `quiz.empty_answer` | пустые `answers`, `accept`, `tokens` или пустая (пробельная) строка в них |
| `value.not_finite` | `.nan`/`.inf` в `pass_ratio`, `start`/`end` правок (в `numeric` их отвергает разбор YAML — `yaml.invalid`) |
| `quiz.negative_tolerance` | `tolerance < 0` |
| `quiz.invalid_number` | `answer`/`tolerance` `numeric` — не число по грамматике (`1,2,3`, `1/2/3`, `1/-2`, `1 3/2`, единица в ответе) или вне диапазона (показатель > 38, переполнение `i128`) |
| `quiz.zero_denominator` | знаменатель дроби в `answer`/`tolerance` равен 0 |
| `quiz.reduced_without_fraction` | `reduced: true` без `form: fraction` |
| `quiz.too_many_fields` | полей `answers` больше 8 (пустой `answers` — `quiz.empty_answer`) |
| `quiz.unordered_fields_differ` | `ordered: false`, а `unit`, `form` или `reduced` полей различаются |
| `exam.pass_ratio` | `pass_ratio` вне `[0, 1]` |
| `exam.time_limit` | `time_limit_min: 0` |
| `exam.pool_no_match` | `from` не совпал ни с одним `quiz.yaml` уроков курса (`*`, `?` — внутри сегмента) |
| `exam.pick_out_of_range` | `pick` = 0 или больше числа подходящих (с учётом `types`) упражнений |
| `timings.invalid` | не `0 ≤ start ≤ end` |
| `timings.unknown_tid` | `tid` правки нет среди слов `reading` урока |
| `timings.duplicate_tid` | `tid` повторяется в `timings.override.yaml` |
| `reading.recorded_audio` | у `reading` есть `audio`: записанное аудио без таймкодов не собирается до T-105 (ADR-29); уберите `audio` — блок озвучит синтез |
| `tts.unknown_voice` | голос в `tts.voices` не из `TTS_VOICES` |
| `tts.voice_lang_mismatch` | первичный подтег ключа `voices` ≠ первичному подтегу языка голоса |
| `tts.invalid_rate` | `rate_percent` вне 50–200 |
| `tts.prompt_audio_silent` | элемент из `prompt_audio` без `audio`, и для его языка нет голоса |
| ⚠ `tts.no_voice` | `reading` без `audio` или `word`/`phrase` без `audio` на языке без голоса — останется без звука (одно на язык) |
| ⚠ `markup.word_not_in_lexicon`, `markup.ambiguous_word` | слово `reading` без записи или с несколькими (ADR-27) |
| ⚠ `lexicon.unused_entry` | на элемент не ссылаются уроки (включая найденные слова `reading`), `targets`, `prompt_audio`, `objectives`, `parts` |

Каскад: при ошибке в `course.yaml` проверка останавливается; при ошибке разбора словаря не
выдаются ошибки ссылок на словарь и предупреждения о словах; при ошибке `quiz.yaml` урока — его
ошибки `practice`; при ошибке любого урока или `quiz.yaml` — `lexicon.unused_entry`.
Коды `reading.*` и `tts.*` добавляет T-108.2. Покрытие таймкодами — `mptc tts`/`build`
(T-108), декодируемость медиа — T-104.

### 2.2 Вывод `mptc check`

`mptc check <dir>` — строка на диагностику в stdout, порядок — по файлу, позиции, коду:

```
courses/sample-en/lessons/01-knight/quiz.yaml:12:3: error: quiz.answer_out_of_range: answer index 3 is out of range, there are 3 options
```

и итог в stderr: `mptc: 1 errors, 0 warnings`. `mptc check <dir> --json` — один JSON-документ
в stdout, stderr пуст:

```json
{
  "format": 1,
  "root": "courses/sample-en",
  "summary": { "errors": 1, "warnings": 0 },
  "diagnostics": [
    {
      "file": "lessons/01-knight/quiz.yaml",
      "line": 12,
      "col": 3,
      "severity": "error",
      "code": "quiz.answer_out_of_range",
      "message": "answer index 3 is out of range, there are 3 options"
    }
  ]
}
```

`format` — версия схемы вывода; `file` — относительно `root`, разделитель `/`. Код выхода:
0 — ошибок нет, 1 — есть ошибки (или `<dir>` не каталог: сообщение в stderr, JSON не
печатается), 2 — ошибка аргументов.

### 2.3 Озвучка синтезом (`mptc tts`, ADR-29)

- **Внешний помощник.** `mptc` запускает Python-помощник `tools/mptc-tts/mptc_tts.py`
  (встроен в бинарь `mptc` и копируется в `.mptc-cache/tts/`) через `std::process::Command`
  без оболочки: `<python> -I <helper> --model <voice.onnx>`; запрос — JSON в stdin, ответ — JSON
  в stdout, WAV — в файлы из запроса. Python — `MPTC_PYTHON` (иначе `python3`, затем `python`
  из `PATH`); каталог голосов (`<id>.onnx` + `<id>.onnx.json`) — `MPTC_TTS_VOICES`. Версия
  `piper-tts` закреплена в `tools/mptc-tts/requirements.txt`, помощник отказывается работать с
  другой. Голоса скачивает автор (`tools/mptc-tts/fetch_voices.py`, SHA-256 из
  `tools/mptc-tts/voices.lock`); компилятор в сеть не ходит.
- **Что озвучивается.** Блок `reading` — одним файлом: предложения по очереди с паузой 400 мс;
  текст предложения — склейка его инлайнов, спан с `say` произносится как `say`. Слово/фраза
  словаря — `headword`. Темп — `length_scale = 100 / rate_percent`.
- **Таймкоды.** Piper отдаёт по каждой фонеме число сэмплов (шаг 256 сэмплов, ~11,6 мс при
  22 050 Гц). Каждое слово-токен (`tid`) фонемизируется отдельно, и последовательность фонем
  слов выравнивается с потоком фонем предложения (`mpt_core::align::align_sentence`):
  1. Фонема — элемент, в котором после удаления `ˈ ˌ ^ $ _` осталась хотя бы одна буква
     (`char::is_alphabetic`); сравниваются эти остатки. Элемент только из `ˈ`/`ˌ` — ударение,
     остальное (пробел, знаки, пустая строка) — пауза.
  2. Наибольшая общая подпоследовательность фонем слов и фонем потока (таблица суффиксов,
     при равенстве — шаг по словам). Слово с хотя бы одной совпавшей фонемой получает интервал
     от первой до последней своей совпавшей фонемы, расширенный до соседних пауз (ударения и
     несовпавшие фонемы вплотную к слову — его), но не заходящий на соседние слова.
  3. Подряд идущие несовпавшие слова между соседями: если в промежутке потока столько же групп
     фонем, разделённых паузами, сколько слов, — слово получает свою группу (так ловятся
     служебные слова, которые отдельно звучат иначе: `a` — `eɪ`/`ɐ`, `в` — `vɛ`/`f`).
  4. Остальные интерполируются: промежуток между соседями делится пропорционально числу фонем
     слов (`split_interval`); у краёв предложения — от первой/до последней непаузы.
  Покрытие урока — доля слов озвученных `reading` с интервалом из шагов 2–3 или из
  `timings.override.yaml`; ниже 95% (`MIN_COVERAGE`) — ошибка сборки. `Sentence.t` — от начала
  первого до конца последнего слова (у предложения без слов — его звучание). Слова спана с
  `say` — одно «слово» помощника с текстом `say`, его интервал делится между словами спана
  пропорционально числу символов. Секунды — `(начало предложения в файле + сэмпл) / sample_rate`,
  округление до миллисекунды. Ручные правки — `timings.override.yaml`.
- **`--say`.** `mptc tts --say <текст> --voice <id> -o <база>` разбирает текст как один блок
  `reading` на языке голоса, озвучивает его (темп 100, кэш `.mptc-cache/` текущего каталога) и
  пишет `<база>.m4a` (рецепт T-104) и `<база>.json` (формат 1):

  ```json
  {
    "format": 1,
    "voice": "en_GB-alba-medium",
    "lang": "en-GB",
    "license": "CC-BY-4.0",
    "attribution": "Synthesized speech: Piper voice en_GB-alba-medium (…), CC BY 4.0",
    "text": "Mr. Brown has a well-known garden.",
    "audio": { "src": "speech.m4a", "duration": 3.02 },
    "coverage": { "matched": 6, "total": 6 },
    "sentences": [
      { "id": "s0", "t": [0.174, 2.71], "inlines": [
        { "type": "word", "tid": "s0.w0", "text": "Mr", "t": [0.174, 0.708] },
        { "type": "punct", "text": "." }, { "type": "space" } ] }
    ]
  }
  ```

  `sentences` — те же `Sentence`, что в AST урока (§3.2); `attribution` нет, если лицензия
  голоса её не требует. Так сделана фикстура стенда `src-tauri/spikes/speech.{m4a,json}`.
- **Кэш.** `.mptc-cache/tts/<sha256>.{wav,json}`, ключ — версия протокола помощника,
  SHA-256 помощника, версия `piper-tts`, id и SHA-256 файла голоса, темп, пауза и тексты.
  Синтез Piper недетерминирован (шум в модели, разные `onnxruntime`), поэтому побайтная
  воспроизводимость сборки (T-106) — при тёплом кэше. Дальше WAV идёт в медиа-конвейер T-104
  (`.m4a`, кэш `.mptc-cache/media`).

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
  "tts_voices": [{ "id": "en_GB-alba-medium", "license": "CC-BY-4.0", "attribution": "Synthesized speech: Piper voice en_GB-alba-medium (…), CC BY 4.0" }],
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
`signature` зарезервировано (ADR-18). `authors`, `exams` и `tts_voices` необязательны.
`tts_voices` — голоса, которыми компилятор озвучил хоть что-то в пакете, с лицензией и
атрибуцией из `TTS_VOICES` (ADR-29); приложение показывает атрибуцию на экране курса.

`content_hash` — SHA-256 от UTF-8 байтов `path + "\n" + hash + "\n"` для каждой пары `files`
в порядке `BTreeMap` (лексикографически по пути); результат — `sha256:<hex>` в нижнем регистре.
Пустая карта даёт SHA-256 от пустого ввода. Пакет — zip: первым `manifest.json`, затем остальные
пути побайтно по возрастанию; у всех записей время 1980-01-01 00:00:00, права `0o644`, Unix,
без extra-полей, комментариев и каталогов; `.json` — Deflate с явным уровнем 6, остальное —
Stored. Поэтому две сборки с тёплым кэшем и одним `SOURCE_DATE_EPOCH` побайтно совпадают.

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
