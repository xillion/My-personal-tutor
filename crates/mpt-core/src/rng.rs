//! Детерминированный генератор псевдослучайных чисел для перемешивания упражнений и выбора
//! дистракторов (ADR-33 п. 1).
//!
//! Алгоритм — SplitMix64 (Steele, Lea, Flood, 2014), выбор индекса — умножение со сдвигом с
//! отбраковкой (Lemire, 2019), перемешивание — Фишер–Йетс от конца к началу. Алгоритм
//! **заморожен**: одинаковый seed даёт одинаковый результат на всех ОС и во всех версиях
//! приложения (экзамен с тем же seed воспроизводим). Тест `golden_values_are_frozen` ловит
//! случайную правку. Не для криптографии.

/// Генератор SplitMix64.
#[derive(Debug, Clone)]
pub struct SeededRng {
    state: u64,
}

impl SeededRng {
    /// Генератор с начальным состоянием `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Генератор для элемента сессии: seed сессии, смешанный с FNV-1a 64 от `key` (например,
    /// id упражнения). Разные упражнения одной сессии перемешиваются независимо, порядок
    /// упражнений в сессии на результат не влияет.
    #[must_use]
    pub fn for_key(seed: u64, key: &str) -> Self {
        Self::new(seed ^ fnv1a64(key.as_bytes()))
    }

    /// Следующее 64-битное значение.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Равномерный индекс в `0..n`; при `n == 0` — 0.
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        let n = n as u64;
        // Lemire: m = x * n (128 бит), отбраковка младшей части < (2^64 - n) mod n.
        let threshold = n.wrapping_neg() % n;
        loop {
            let m = u128::from(self.next_u64()) * u128::from(n);
            #[allow(clippy::cast_possible_truncation)] // младшие 64 бита — намеренно
            let low = m as u64;
            if low >= threshold {
                #[allow(clippy::cast_possible_truncation)] // m >> 64 < n ≤ usize::MAX
                return (m >> 64) as usize;
            }
        }
    }

    /// Перемешать срез на месте (Фишер–Йетс: `i` от `len-1` до 1, `j = below(i + 1)`).
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i + 1);
            items.swap(i, j);
        }
    }
}

/// FNV-1a, 64 бита.
#[must_use]
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Эталон SplitMix64 для seed 0 (совпадает с референсной реализацией на C).
    #[test]
    fn golden_values_are_frozen() {
        let mut rng = SeededRng::new(0);
        assert_eq!(rng.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(rng.next_u64(), 0x6E78_9E6A_A1B9_65F4);
        assert_eq!(rng.next_u64(), 0x06C4_5D18_8009_454F);
        assert_eq!(fnv1a64(b""), 0xCBF2_9CE4_8422_2325);
        assert_eq!(fnv1a64(b"a"), 0xAF63_DC4C_8601_EC8C);
        let mut v: Vec<u32> = (0..8).collect();
        SeededRng::new(42).shuffle(&mut v);
        assert_eq!(v, SHUFFLE_42);
    }

    const SHUFFLE_42: [u32; 8] = [4, 3, 2, 0, 7, 6, 1, 5];

    #[test]
    fn below_stays_in_range_and_shuffle_is_a_permutation() {
        let mut rng = SeededRng::for_key(7, "q1");
        for n in 1..50 {
            assert!(rng.below(n) < n);
        }
        let mut v: Vec<u32> = (0..20).collect();
        rng.shuffle(&mut v);
        let mut sorted = v.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..20).collect::<Vec<_>>());
    }

    #[test]
    fn same_seed_and_key_give_same_sequence() {
        let a: Vec<u64> = {
            let mut r = SeededRng::for_key(1, "x");
            (0..4).map(|_| r.next_u64()).collect()
        };
        let mut r = SeededRng::for_key(1, "x");
        let b: Vec<u64> = (0..4).map(|_| r.next_u64()).collect();
        assert_eq!(a, b);
        assert_ne!(SeededRng::for_key(1, "y").next_u64(), a[0]);
    }
}
