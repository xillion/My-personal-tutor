//! Выравнивание слов по фонемам синтеза (ADR-29 п. 4, `docs/02_COURSE_FORMAT.md` §2.3).
//!
//! Вход — фонемы каждого слова-токена (Piper `phonemize` по слову) и поток фонем предложения с
//! длительностями в сэмплах (выравнивания Piper). Выход — интервал каждого слова в сэмплах от
//! начала предложения. Перевод в секунды, правки `timings.override.yaml` и покрытие урока —
//! у вызывающего (`mptc`, T-108.4). Чистые функции без IO; на любом входе без паники.

/// Минимальная доля слов урока с собственным интервалом (`WordSpan::matched` или ручная правка),
/// ниже которой сборка курса — ошибка (ADR-29 п. 4).
pub const MIN_COVERAGE: f64 = 0.95;

/// Интервал слова в сэмплах от начала предложения: `start <= end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WordSpan {
    /// Начало, сэмпл.
    pub start: u64,
    /// Конец (не включая), сэмпл.
    pub end: u64,
    /// `true` — интервал опирается на звучание самого слова (совпавшие фонемы или отдельная
    /// группа фонем между соседями); `false` — интерполирован по соседям.
    pub matched: bool,
}

/// Предел числа ячеек таблицы LCS (`1 << 22`); больше — совпадения не ищутся.
const MAX_LCS_CELLS: usize = 1 << 22;

/// Символы, не влияющие на сравнение фонем: ударение и границы/паузы Piper.
const STRIP: [char; 5] = ['ˈ', 'ˌ', '^', '$', '_'];

/// Символы, которые сами по себе означают ударение, а не паузу.
const STRESS: [char; 2] = ['ˈ', 'ˌ'];

/// Класс элемента потока фонем.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    /// Есть ключ: элемент участвует в LCS.
    Phoneme,
    /// Только метки ударения — не пауза, но и не фонема для сравнения.
    Stress,
    /// Пробел, граница, знак препинания или пустая строка.
    Pause,
}

/// Ключ сравнения: фонема без служебных символов; `None`, если букв не осталось.
fn key(p: &str) -> Option<String> {
    let stripped: String = p.chars().filter(|c| !STRIP.contains(c)).collect();
    stripped
        .chars()
        .any(char::is_alphabetic)
        .then_some(stripped)
}

/// Элемент состоит только из меток ударения.
fn is_stress(p: &str) -> bool {
    !p.is_empty() && p.chars().all(|c| STRESS.contains(&c))
}

/// Ячейка таблицы LCS; за пределами таблицы — 0.
fn dp_cell(dp: &[u32], width: usize, i: usize, j: usize) -> u32 {
    dp.get(i.saturating_mul(width).saturating_add(j))
        .copied()
        .unwrap_or(0)
}

/// Максимальные отрезки ещё не заполненных слов (`k..r`, `k < r`).
fn collect_unset_runs(out: &[Option<WordSpan>]) -> Vec<(usize, usize)> {
    let n = out.len();
    let mut runs = Vec::new();
    let mut w = 0;
    while w < n {
        if matches!(out.get(w), Some(None)) {
            let k = w;
            while w < n && matches!(out.get(w), Some(None)) {
                w += 1;
            }
            runs.push((k, w));
        } else {
            w += 1;
        }
    }
    runs
}

/// Максимальные отрезки не-пауз в `classes[g0..g1]`, содержащие хотя бы одну фонему.
fn phoneme_groups(classes: &[Class], g0: usize, g1: usize) -> Vec<(usize, usize)> {
    let mut groups = Vec::new();
    let mut idx = g0;
    while idx < g1 {
        if matches!(classes.get(idx), Some(Class::Pause) | None) {
            idx += 1;
        } else {
            let first = idx;
            let mut has_phoneme = false;
            while idx < g1 && !matches!(classes.get(idx), Some(Class::Pause) | None) {
                if matches!(classes.get(idx), Some(Class::Phoneme)) {
                    has_phoneme = true;
                }
                idx += 1;
            }
            if has_phoneme {
                groups.push((first, idx - 1));
            }
        }
    }
    groups
}

/// Выравнивает слова предложения по потоку фонем.
///
/// `words[i]` — фонемы `i`-го слова (как отдаёт помощник Piper: символы фонем, метки ударения
/// `ˈ ˌ`, пробел между группами); `phonemes` — поток предложения `(фонема, сэмплов)` в порядке
/// звучания, включая паузы и границы (`^ $ _`, пробел, знаки препинания). Результат — по
/// интервалу на слово, в порядке `words`; интервалы не убывают и не перекрываются
/// (`out[i].end <= out[i + 1].start`) и лежат в `0..=сумма сэмплов`. Алгоритм — §2.3.
///
/// Сложность — `O(a·b)` по времени и памяти (`a`, `b` — число фонем слов и потока); при
/// `a·b` больше 4 194 304 совпадения не ищутся и все слова интерполируются.
#[must_use]
pub fn align_sentence(words: &[Vec<String>], phonemes: &[(String, u32)]) -> Vec<WordSpan> {
    let n = words.len();
    if n == 0 {
        return Vec::new();
    }

    // Смещения и концы элементов потока в сэмплах.
    let mut off = Vec::with_capacity(phonemes.len());
    let mut ends = Vec::with_capacity(phonemes.len());
    let mut total: u64 = 0;
    for (_, samples) in phonemes {
        off.push(total);
        total = total.saturating_add(u64::from(*samples));
        ends.push(total);
    }

    // Ключи и классы потока.
    let stream_keys: Vec<Option<String>> = phonemes.iter().map(|(p, _)| key(p)).collect();
    let stream_class: Vec<Class> = phonemes
        .iter()
        .zip(stream_keys.iter())
        .map(|((p, _), k)| {
            if k.is_some() {
                Class::Phoneme
            } else if is_stress(p) {
                Class::Stress
            } else {
                Class::Pause
            }
        })
        .collect();

    // Шаг 1 (A): фонемы слов; шаг 2 (B): фонемы потока.
    let mut a: Vec<String> = Vec::new();
    let mut owner: Vec<usize> = Vec::new();
    let mut count: Vec<u64> = vec![0; n];
    for (w, elements) in words.iter().enumerate() {
        for element in elements {
            if let Some(k) = key(element) {
                a.push(k);
                owner.push(w);
                if let Some(c) = count.get_mut(w) {
                    *c = c.saturating_add(1);
                }
            }
        }
    }
    let mut b: Vec<String> = Vec::new();
    let mut braw: Vec<usize> = Vec::new();
    for (r, k) in stream_keys.iter().enumerate() {
        if let Some(k) = k {
            b.push(k.clone());
            braw.push(r);
        }
    }

    // Шаг 3: LCS фонем слов и потока, затем traceback в порядке слов.
    let mut matched: Vec<Vec<usize>> = vec![Vec::new(); n];
    let fits = a
        .len()
        .checked_mul(b.len())
        .is_some_and(|cells| cells <= MAX_LCS_CELLS);
    if fits {
        let width = b.len() + 1;
        let mut dp = vec![0u32; (a.len() + 1).saturating_mul(width)];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                let value = if a.get(i) == b.get(j) {
                    dp_cell(&dp, width, i + 1, j + 1).saturating_add(1)
                } else {
                    dp_cell(&dp, width, i + 1, j).max(dp_cell(&dp, width, i, j + 1))
                };
                if let Some(cell) = dp.get_mut(i.saturating_mul(width).saturating_add(j)) {
                    *cell = value;
                }
            }
        }
        let mut i = 0;
        let mut j = 0;
        while i < a.len() && j < b.len() {
            if a.get(i) == b.get(j) {
                if let Some(w) = owner.get(i)
                    && let Some(list) = matched.get_mut(*w)
                {
                    list.push(j);
                }
                i += 1;
                j += 1;
            } else if dp_cell(&dp, width, i + 1, j) >= dp_cell(&dp, width, i, j + 1) {
                i += 1;
            } else {
                j += 1;
            }
        }
    }

    // Шаг 4: слова с совпавшими фонемами — от первой до последней, с расширением до пауз.
    let mut out: Vec<Option<WordSpan>> = vec![None; n];
    let mut ext: Vec<Option<(usize, usize)>> = vec![None; n];
    let anchored: Vec<usize> = (0..n)
        .filter(|w| matched.get(*w).is_some_and(|m| !m.is_empty()))
        .collect();
    let mut prev_end: u64 = 0;
    for (pos, w) in anchored.iter().copied().enumerate() {
        let Some(js) = matched.get(w) else {
            continue;
        };
        let Some(&first_j) = js.first() else {
            continue;
        };
        let Some(&last_j) = js.last() else {
            continue;
        };
        let Some(&rf) = braw.get(first_j) else {
            continue;
        };
        let Some(&rl) = braw.get(last_j) else {
            continue;
        };

        let mut sr = rf;
        while sr > 0 && !matches!(stream_class.get(sr - 1), Some(Class::Pause)) {
            sr -= 1;
        }
        let mut er = rl;
        while er + 1 < phonemes.len() && !matches!(stream_class.get(er + 1), Some(Class::Pause)) {
            er += 1;
        }

        let start = off.get(sr).copied().unwrap_or(0).max(prev_end);
        let mut end = ends.get(er).copied().unwrap_or(total);
        if let Some(next_w) = anchored.get(pos + 1)
            && let Some(next_js) = matched.get(*next_w)
            && let Some(&next_first) = next_js.first()
            && let Some(&next_rf) = braw.get(next_first)
        {
            end = end.min(off.get(next_rf).copied().unwrap_or(total));
        }
        if let Some(slot) = out.get_mut(w) {
            *slot = Some(WordSpan {
                start,
                end,
                matched: true,
            });
        }
        if let Some(slot) = ext.get_mut(w) {
            *slot = Some((sr, er));
        }
        prev_end = end;
    }

    // Шаг 5: группы фонем в промежутках между соседними словами (края — шаг 6).
    let gap_runs = collect_unset_runs(&out);
    for &(k, r) in &gap_runs {
        if k == 0 || r >= n {
            continue;
        }
        let g0 = ext
            .get(k - 1)
            .and_then(|e| *e)
            .map(|(_, er)| er.saturating_add(1))
            .unwrap_or(0)
            .min(phonemes.len());
        let g1 = ext
            .get(r)
            .and_then(|e| *e)
            .map(|(sr, _)| sr)
            .unwrap_or(phonemes.len())
            .min(phonemes.len());
        let groups = phoneme_groups(&stream_class, g0, g1);
        if groups.len() != r - k {
            continue;
        }
        for (i, &(first, last)) in groups.iter().enumerate() {
            let start = off.get(first).copied().unwrap_or(0);
            let end = ends.get(last).copied().unwrap_or(total);
            if let Some(slot) = out.get_mut(k + i) {
                *slot = Some(WordSpan {
                    start,
                    end,
                    matched: true,
                });
            }
        }
    }

    // Шаг 6: интерполяция оставшихся слов по соседям.
    let mut voice_first: Option<usize> = None;
    let mut voice_last: Option<usize> = None;
    for (idx, class) in stream_class.iter().enumerate() {
        if !matches!(class, Class::Pause) {
            voice_first.get_or_insert(idx);
            voice_last = Some(idx);
        }
    }
    let voice_start = voice_first.and_then(|i| off.get(i).copied()).unwrap_or(0);
    let voice_end = voice_last
        .and_then(|i| ends.get(i).copied())
        .unwrap_or(total);

    for &(k, r) in &collect_unset_runs(&out) {
        let lo = if k > 0 {
            out.get(k - 1)
                .and_then(|s| *s)
                .map(|s| s.end)
                .unwrap_or(voice_start)
        } else {
            voice_start
        };
        let hi = if r < n {
            out.get(r)
                .and_then(|s| *s)
                .map(|s| s.start)
                .unwrap_or(voice_end)
        } else {
            voice_end
        };
        let weights: Vec<u64> = (k..r)
            .map(|x| count.get(x).copied().unwrap_or(0).max(1))
            .collect();
        for (i, (start, end)) in split_interval(lo, hi, &weights).into_iter().enumerate() {
            if let Some(slot) = out.get_mut(k + i) {
                *slot = Some(WordSpan {
                    start,
                    end,
                    matched: false,
                });
            }
        }
    }

    out.into_iter()
        .map(|span| {
            span.unwrap_or(WordSpan {
                start: 0,
                end: 0,
                matched: false,
            })
        })
        .collect()
}

/// Делит `start..end` на смежные части пропорционально `weights`: часть `k` —
/// `start + len·W(k)/W .. start + len·W(k+1)/W`, где `W(k)` — сумма первых `k` весов, `W` — сумма
/// всех, деление целочисленное вниз. Сумма весов 0 — все веса считаются равными 1; `end < start` —
/// как `end = start`; пустые `weights` — пустой результат. Последняя часть кончается ровно в `end`.
///
/// Используется для интерполяции несовпавших слов и для слов спана с `say` (веса — длины слов).
#[must_use]
pub fn split_interval(start: u64, end: u64, weights: &[u64]) -> Vec<(u64, u64)> {
    if weights.is_empty() {
        return Vec::new();
    }

    let end = end.max(start);
    let len = u128::from(end - start);
    let mut normalized = weights.to_vec();
    let mut total: u128 = normalized.iter().map(|w| u128::from(*w)).sum();
    if total == 0 {
        normalized = vec![1; weights.len()];
        total = weights.len() as u128;
    }

    let mut parts = Vec::with_capacity(normalized.len());
    let mut cumulative: u128 = 0;
    for (index, weight) in normalized.iter().enumerate() {
        let part_start = u128::from(start) + len * cumulative / total;
        cumulative += u128::from(*weight);
        let part_end = if index + 1 == normalized.len() {
            u128::from(end)
        } else {
            u128::from(start) + len * cumulative / total
        };
        parts.push((
            u64::try_from(part_start).unwrap_or(u64::MAX),
            u64::try_from(part_end).unwrap_or(u64::MAX),
        ));
    }
    parts
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn w(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|p| (*p).to_string()).collect()
    }

    /// Поток из символов строки: один элемент на символ, по 100 сэмплов.
    fn s(text: &str) -> Vec<(String, u32)> {
        text.chars().map(|c| (c.to_string(), 100)).collect()
    }

    fn span(start: u64, end: u64, matched: bool) -> WordSpan {
        WordSpan {
            start,
            end,
            matched,
        }
    }

    #[test]
    fn exact_phonemes_give_word_intervals() {
        let out = align_sentence(
            &[w(&["k", "æ", "t"]), w(&["s", "ɪ", "t"])],
            &s("^kæt sɪt.$"),
        );
        assert_eq!(out, vec![span(100, 400, true), span(500, 800, true)]);
    }

    #[test]
    fn stress_marks_are_ignored_in_matching() {
        let out = align_sentence(&[w(&["k", "ˈ", "æ", "t"])], &s("^kˌæt$"));
        assert_eq!(out, vec![span(100, 500, true)]);
    }

    #[test]
    fn skipped_word_is_interpolated_between_neighbours() {
        let out = align_sentence(
            &[w(&["k", "æ", "t"]), w(&["ð", "ə"]), w(&["s", "ɪ", "t"])],
            &s("^kæt sɪt$"),
        );
        assert_eq!(
            out,
            vec![
                span(100, 400, true),
                span(400, 500, false),
                span(500, 800, true),
            ]
        );
    }

    #[test]
    fn extra_stream_phoneme_extends_span_to_pause() {
        let out = align_sentence(&[w(&["k", "æ", "t"])], &s("^kæzt$"));
        assert_eq!(out, vec![span(100, 500, true)]);
    }

    #[test]
    fn reduced_u_long_still_matches_by_consonants() {
        let out = align_sentence(&[w(&["t", "u", "ː"]), w(&["ð", "ə"])], &s("^tə ðə$"));
        assert_eq!(out, vec![span(100, 300, true), span(400, 600, true)]);
    }

    #[test]
    fn reduced_i_still_matches_consonants_before() {
        let out = align_sentence(&[w(&["h", "ˈ", "æ", "p", "i"])], &s("^hˈæpɪ$"));
        assert_eq!(out, vec![span(100, 600, true)]);
    }

    #[test]
    fn function_word_takes_its_own_phoneme_group() {
        let out = align_sentence(
            &[
                w(&["k", "æ", "t"]),
                w(&["ˈ", "e", "ɪ"]),
                w(&["s", "ɪ", "t"]),
            ],
            &s("^kæt ɐ sɪt$"),
        );
        assert_eq!(
            out,
            vec![
                span(100, 400, true),
                span(500, 600, true),
                span(700, 1000, true),
            ]
        );
    }

    #[test]
    fn unmatched_words_are_interpolated_without_matched_flag() {
        assert_eq!(
            align_sentence(&[w(&["z", "z"])], &s("^kæt$")),
            vec![span(100, 400, false)]
        );
        assert_eq!(
            align_sentence(&[w(&["a"]), w(&["b", "c"])], &[]),
            vec![span(0, 0, false), span(0, 0, false)]
        );
        assert!(align_sentence(&[], &s("^kæt$")).is_empty());
    }

    #[test]
    fn split_interval_proportions_and_degenerate_cases() {
        assert_eq!(
            split_interval(0, 1000, &[1, 2, 1]),
            vec![(0, 250), (250, 750), (750, 1000)]
        );
        assert_eq!(split_interval(10, 10, &[3, 3]), vec![(10, 10), (10, 10)]);
        assert_eq!(split_interval(0, 7, &[0, 0]), vec![(0, 3), (3, 7)]);
        assert_eq!(split_interval(5, 2, &[1]), vec![(5, 5)]);
        assert_eq!(
            split_interval(0, u64::MAX, &[1, 1]),
            vec![(0, u64::MAX / 2), (u64::MAX / 2, u64::MAX)]
        );
        assert!(split_interval(0, 10, &[]).is_empty());
    }

    fn word_phoneme() -> impl Strategy<Value = String> {
        proptest::sample::select(vec!["a", "b", "aɪ", "ˈ", " ", "ː"]).prop_map(|p| p.to_string())
    }

    fn stream_element() -> impl Strategy<Value = (String, u32)> {
        let phoneme = proptest::sample::select(vec!["a", "b", "aɪ", "ˈ", " ", "ː", "^", ".", ""]);
        (phoneme, 0u32..2000).prop_map(|(p, samples)| (p.to_string(), samples))
    }

    proptest! {
        #[test]
        fn any_input_keeps_length_and_span_invariants(
            words in proptest::collection::vec(
                proptest::collection::vec(word_phoneme(), 0..6),
                0..12,
            ),
            phonemes in proptest::collection::vec(stream_element(), 0..40),
        ) {
            let out = align_sentence(&words, &phonemes);
            prop_assert_eq!(out.len(), words.len());
            let total: u64 = phonemes.iter().map(|(_, samples)| u64::from(*samples)).sum();
            for (i, span) in out.iter().enumerate() {
                prop_assert!(span.start <= span.end);
                prop_assert!(span.end <= total);
                if let Some(next) = out.get(i + 1) {
                    prop_assert!(span.end <= next.start);
                }
            }
        }
    }
}
