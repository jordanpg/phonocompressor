//! English letter-to-sound for arbitrary (pseudo-)words: a joint-sequence "graphone" model.
//!
//! A graphone unit pairs 1–2 letters with 0–2 phones (`ph`→F, `x`→K S, `e`→∅). Words are
//! aligned into unit sequences offline (see the builder), and an n-gram over units scores
//! segmentations (Bisani & Ney 2008). The n-gram is smoothed with interpolated modified
//! Kneser-Ney and its order is tuned on held-out words, following the pair n-gram recipe of
//! Novak et al. (Phonetisaurus) as used by wikipron-modeling. Order 5 cut word error on
//! wikipron-modeling's CMUdict split from 34.0% (our old Witten-Bell trigram) to about 26.5%.
//!
//! Probabilities are precomputed in backoff form: every seen n-gram stores its interpolated
//! probability and every seen context its backoff weight γ, so a lookup usually stops at the
//! longest matching context.
//!
//! The same units read backwards give phone→spelling options ([`G2p::spellings`]), which
//! the search uses to propose spellings for target phones.

use crate::fasthash::FastMap;
use crate::phone::Phone;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Mutex;

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Unit {
    pub letters: String,
    pub phones: Vec<Phone>,
}

/// Unit id 0 is the word-boundary sentinel.
pub const BOUNDARY: u32 = 0;

/// Default n-gram order (best accuracy for its size and speed on the CMUdict benchmark).
pub const DEFAULT_ORDER: usize = 5;

/// Default bits per stored log-prob and backoff weight ([`G2pModel::quantize`]): the fewest
/// that left `phono eval`'s answers about as good as the unquantized model's.
pub const DEFAULT_QUANT_BITS: u32 = 10;

/// Decoder beam: states kept per letter position. Order-5 histories make many distinct
/// states, so this bounds the cost of a word.
const BEAM: usize = 48;

/// Memoized pronunciations. A search re-reads the same pseudo-words across hundreds of
/// candidates (one search: 1,430 calls, 372 distinct words); cleared when it grows past this.
const CACHE_MAX: usize = 100_000;

type Pronunciations = Vec<(Vec<Phone>, f64)>;

/// Serialized as a `ModelFile`: the n-gram tables are stored as a context trie, not as the
/// `(key, value)` lists below.
#[derive(Default)]
pub struct G2pModel {
    pub units: Vec<Unit>,
    /// Raw unit counts (phone→spelling costs).
    pub uni: Vec<u32>,
    /// N-gram order (context of `order - 1` units).
    pub order: u32,
    /// ln P(w) for every unit (lowest order, interpolated with uniform).
    pub unigram: Vec<f32>,
    /// `grams[k - 1]`: n-grams with k context units, as (packed key, ln P(w | h)), sorted.
    pub grams: Vec<Vec<(u64, f32)>>,
    /// `backoff[k - 1]`: contexts of k units, as (packed h, ln γ(h)), sorted.
    pub backoff: Vec<Vec<(u64, f32)>>,
    /// Bits per stored log-prob and backoff weight, or 0 to store them as f32. With `n` bits,
    /// every table holds at most 2^n distinct values ([`G2pModel::quantize`] makes it so) and
    /// is stored as a codebook and codes.
    pub quant_bits: u32,
}

/// Bits per unit id in packed keys. Ids are packed oldest first, so the newest unit sits in
/// the low bits and the last k units of a history are `hist & mask(k)`.
fn id_bits(num_units: usize) -> u32 {
    (usize::BITS - num_units.saturating_sub(1).leading_zeros()).max(1)
}

/// Fast hasher for packed u64 keys (Fx-style multiply).
#[derive(Default)]
struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(b as u64);
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

type KeyMap<V> = HashMap<u64, V, BuildHasherDefault<KeyHasher>>;

/// Modified Kneser-Ney discounts (Chen & Goodman 1998) for counts 1, 2 and ≥3, from the
/// number of n-grams seen exactly 1–4 times. Falls back to one absolute discount when the
/// counts are too sparse (toy models).
fn discounts(n: [f64; 5]) -> [f64; 3] {
    if n[1..].iter().all(|&x| x > 0.0) {
        let y = n[1] / (n[1] + 2.0 * n[2]);
        let d = [
            1.0 - 2.0 * y * n[2] / n[1],
            2.0 - 3.0 * y * n[3] / n[2],
            3.0 - 4.0 * y * n[4] / n[3],
        ];
        if d.iter()
            .enumerate()
            .all(|(i, &x)| x > 0.0 && x < (i + 1) as f64)
        {
            return d;
        }
    }
    let d = if n[1] > 0.0 && n[2] > 0.0 {
        n[1] / (n[1] + 2.0 * n[2])
    } else {
        0.5
    };
    [d; 3]
}

impl G2pModel {
    /// Train an order-`order` Kneser-Ney model over aligned words.
    pub fn train<'a>(
        words: impl IntoIterator<Item = &'a [Unit]>,
        order: usize,
    ) -> Result<Self, String> {
        if order < 2 {
            return Err(format!("g2p order must be ≥ 2, got {order}"));
        }
        let mut units = vec![Unit {
            letters: String::new(),
            phones: vec![],
        }];
        let mut uni = vec![0u32];
        let mut ids: HashMap<Unit, u32> = HashMap::new();
        let mut seqs: Vec<Vec<u32>> = Vec::new();
        for word in words {
            let mut seq = vec![BOUNDARY; order - 1];
            for u in word {
                let id = *ids.entry(u.clone()).or_insert_with(|| {
                    units.push(u.clone());
                    uni.push(0);
                    (units.len() - 1) as u32
                });
                seq.push(id);
            }
            seq.push(BOUNDARY);
            for &id in &seq[order - 1..] {
                uni[id as usize] += 1;
            }
            seqs.push(seq);
        }
        let bits = id_bits(units.len());
        if order as u32 * bits > 64 {
            return Err(format!(
                "g2p order {order} with {} units needs {} key bits (> 64)",
                units.len(),
                order as u32 * bits
            ));
        }
        let mask = |k: usize| {
            if k == 0 {
                0
            } else {
                u64::MAX >> (64 - k as u32 * bits)
            }
        };

        // counts[k]: n-grams with k context units. Raw counts at the top order; below it,
        // continuation counts (how many distinct units precede the n-gram).
        let mut counts: Vec<KeyMap<u32>> = (0..order).map(|_| KeyMap::default()).collect();
        for seq in &seqs {
            for i in order - 1..seq.len() {
                let key = seq[i + 1 - order..=i]
                    .iter()
                    .fold(0u64, |k, &id| k << bits | id as u64);
                *counts[order - 1].entry(key).or_default() += 1;
            }
        }
        for k in (1..order).rev() {
            let higher: Vec<u64> = counts[k].keys().copied().collect();
            for key in higher {
                *counts[k - 1].entry(key & mask(k)).or_default() += 1;
            }
        }

        let v = units.len() as f64;
        let mut unigram = vec![0f32; units.len()];
        let mut grams: Vec<KeyMap<f32>> = Vec::new();
        let mut backoff: Vec<KeyMap<f32>> = Vec::new();
        for (k, level) in counts.iter().enumerate() {
            let mut n = [0f64; 5];
            // Per context: (count sum, followers seen once, twice, ≥3 times).
            let mut ctx: KeyMap<(u32, u32, u32, u32)> = KeyMap::default();
            for (&key, &c) in level {
                if (c as usize) < n.len() {
                    n[c as usize] += 1.0;
                }
                let e = ctx.entry(key >> bits).or_default();
                e.0 += c;
                match c {
                    1 => e.1 += 1,
                    2 => e.2 += 1,
                    _ => e.3 += 1,
                }
            }
            let d = discounts(n);
            let gamma = |&(total, n1, n2, n3): &(u32, u32, u32, u32)| {
                (d[0] * n1 as f64 + d[1] * n2 as f64 + d[2] * n3 as f64) / total as f64
            };
            // P(w | h) for the level below, which already holds every suffix of this level's n-grams.
            let lower = |key: u64| -> f64 {
                let w = (key & mask(1)) as usize;
                if k == 0 {
                    1.0 / v
                } else if k == 1 {
                    (unigram[w] as f64).exp()
                } else {
                    let suffix = key & mask(k);
                    (grams[k - 2][&suffix] as f64).exp()
                }
            };
            let mut probs: KeyMap<f32> = KeyMap::default();
            for (&key, &c) in level {
                let stats = &ctx[&(key >> bits)];
                let p = (c as f64 - d[(c as usize).min(3) - 1]) / stats.0 as f64
                    + gamma(stats) * lower(key);
                probs.insert(key, p.ln() as f32);
            }
            if k == 0 {
                // Every unit is seen, but keep unseen ids well defined anyway.
                let floor = ctx.get(&0).map_or(1.0, gamma) / v;
                for (w, slot) in unigram.iter_mut().enumerate() {
                    *slot = probs.get(&(w as u64)).copied().unwrap_or(floor.ln() as f32);
                }
            } else {
                backoff.push(
                    ctx.iter()
                        .map(|(&h, s)| (h, gamma(s).ln() as f32))
                        .collect(),
                );
                grams.push(probs);
            }
        }
        let sorted = |m: KeyMap<f32>| {
            let mut v: Vec<(u64, f32)> = m.into_iter().collect();
            v.sort_unstable_by_key(|e| e.0);
            v
        };
        Ok(G2pModel {
            units,
            uni,
            order: order as u32,
            unigram,
            grams: grams.into_iter().map(sorted).collect(),
            backoff: backoff.into_iter().map(sorted).collect(),
            quant_bits: 0,
        })
    }

    /// Snap every n-gram log-prob and backoff weight to a codebook of at most 2^`bits` values,
    /// one codebook per table (each level's log-probs, each level's backoff weights), so the
    /// model is stored with `bits`-bit codes. The model in memory then holds exactly the values
    /// that ship. 0 stores the values as f32 and leaves them as they are.
    ///
    /// Each codebook minimizes squared error: Lloyd's algorithm in one dimension, started from
    /// equal-population bins. It runs a fixed number of iterations, so it's deterministic. On
    /// the CMUdict model at 8 bits, equal-population bins alone lost 0.4 points of held-out
    /// word accuracy (66.0% to 65.6%); Lloyd's codebooks lost none (66.2%).
    pub fn quantize(&mut self, bits: u32) -> Result<(), String> {
        if bits > 16 {
            return Err(format!("g2p: quantize to {bits} bits: at most 16"));
        }
        self.quant_bits = bits;
        if bits == 0 {
            return Ok(());
        }
        for table in self.grams.iter_mut().chain(self.backoff.iter_mut()) {
            let values: Vec<f32> = table.iter().map(|e| e.1).collect();
            let book = lloyd_codebook(&values, 1 << bits);
            for entry in table.iter_mut() {
                entry.1 = nearest(&book, entry.1);
            }
        }
        Ok(())
    }

    pub fn num_ngrams(&self) -> usize {
        self.unigram.len() + self.grams.iter().map(Vec::len).sum::<usize>()
    }

    /// Serialized size of the stored n-gram tables by column, summed over the levels:
    /// `contexts` (follower counts and orphan contexts), `backoff`, `followers`, `logp`.
    /// With the fields before them they make up the whole model, except for the level count.
    /// A quantized column's size includes its codebooks.
    pub(crate) fn table_sizes(&self) -> Result<Vec<(&'static str, usize)>, String> {
        let mut sizes = [
            ("contexts", 0),
            ("backoff", 0),
            ("followers", 0),
            ("logp", 0),
        ];
        for level in encode_levels(self)? {
            sizes[0].1 += crate::data::serialized_size(&level.counts)?
                + crate::data::serialized_size(&level.orphans)?;
            sizes[1].1 += crate::data::serialized_size(&level.backoff)?;
            sizes[2].1 += crate::data::serialized_size(&level.followers)?;
            sizes[3].1 += crate::data::serialized_size(&level.logp)?;
        }
        Ok(sizes.into())
    }
}

/// The stored form of a [`G2pModel`] (data format 3). Each level of the n-gram tables is a
/// [`Level`]; the other fields are as in the model.
#[derive(Serialize, Deserialize)]
struct ModelFile {
    units: Vec<Unit>,
    uni: Vec<u32>,
    order: u32,
    unigram: Vec<f32>,
    quant_bits: u32,
    levels: Vec<Level>,
}

/// One level of the n-gram tables: the contexts of k units, with their backoff weights and the
/// n-grams that extend them. A context of k units is almost always an n-gram of the level below
/// (k units, the last one predicted), so contexts are stored as follower counts against that
/// level rather than as keys: a trie, as in KenLM. Stored column by column, so gzip finds like
/// values together.
#[derive(Serialize, Deserialize)]
struct Level {
    /// Per n-gram of the level below, in key order (for 1-unit contexts, per unit id): how many
    /// followers it has as a context, or 0 if it isn't a context.
    counts: Vec<u32>,
    /// Contexts that aren't n-grams of the level below (histories of word boundaries), as
    /// (packed context, follower count), sorted.
    orphans: Vec<(u64, u32)>,
    /// ln γ(h) per context, in key order.
    backoff: Values,
    /// Follower unit ids, context by context in key order; each is stored as the difference from
    /// the previous follower of its context (ids ascend within a context).
    followers: Vec<u32>,
    /// ln P(w | h) per follower.
    logp: Values,
}

/// A stored column of log-probs or backoff weights.
#[derive(Serialize, Deserialize)]
enum Values {
    /// Unquantized (`quant_bits` 0).
    F32(Vec<f32>),
    /// Codebook (the column's distinct values, ascending) and one code per value, for 1–8 bits.
    Q8(Vec<f32>, Vec<u8>),
    /// The same for 9–16 bits.
    Q16(Vec<f32>, Vec<u16>),
}

impl Values {
    /// Store `values` with `bits`-bit codes (0: as f32). The codebook is the distinct values, so
    /// decoding gives back exactly `values`. Fails if there are more than 2^`bits` of them.
    fn encode(values: Vec<f32>, bits: u32) -> Result<Self, String> {
        if bits == 0 {
            return Ok(Values::F32(values));
        }
        let mut book = values.clone();
        book.sort_by(f32::total_cmp);
        book.dedup_by(|a, b| a.to_bits() == b.to_bits());
        if bits > 16 || book.len() > 1 << bits {
            return Err(format!(
                "g2p: {} distinct values don't fit {bits}-bit codes; quantize the model first",
                book.len()
            ));
        }
        let code = |v: &f32| book.binary_search_by(|b| b.total_cmp(v)).unwrap_or(0);
        Ok(if bits <= 8 {
            let codes = values.iter().map(|v| code(v) as u8).collect();
            Values::Q8(book, codes)
        } else {
            let codes = values.iter().map(|v| code(v) as u16).collect();
            Values::Q16(book, codes)
        })
    }

    /// The stored values, checking that the column matches `bits` (as [`Values::encode`] would
    /// write it) and that every code is in its codebook.
    fn decode(self, bits: u32) -> Result<Vec<f32>, String> {
        fn lookup<C: Copy + Into<usize>>(book: &[f32], codes: &[C]) -> Result<Vec<f32>, String> {
            if book.windows(2).any(|w| w[0].total_cmp(&w[1]).is_ge()) {
                return Err("codebook not ascending".into());
            }
            codes
                .iter()
                .map(|&c| book.get(c.into()).copied())
                .collect::<Option<_>>()
                .ok_or_else(|| "code outside its codebook".into())
        }
        let fits = |book: &[f32]| book.len() <= 1 << bits;
        match self {
            Values::F32(values) if bits == 0 => Ok(values),
            Values::Q8(book, codes) if (1..=8).contains(&bits) && fits(&book) => {
                lookup(&book, &codes)
            }
            Values::Q16(book, codes) if (9..=16).contains(&bits) && fits(&book) => {
                lookup(&book, &codes)
            }
            _ => Err(format!("column doesn't match {bits}-bit quantization")),
        }
    }
}

/// Lloyd iterations per codebook.
const LLOYD_ITERATIONS: usize = 30;

/// An ascending codebook of at most `size` values minimizing the squared error of snapping
/// `values` to their nearest entry: Lloyd's algorithm (1-D k-means) from equal-population bins.
fn lloyd_codebook(values: &[f32], size: usize) -> Vec<f32> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    let n = sorted.len();
    let mean = |s: &[f32]| (s.iter().map(|&v| v as f64).sum::<f64>() / s.len() as f64) as f32;
    // Start: bins of equal size by rank; equal values stay in one bin.
    let mut book = Vec::with_capacity(size.min(n));
    let mut start = 0;
    for b in 0..size.min(n) {
        if start >= n {
            break;
        }
        let mut end = ((b + 1) * n / size.min(n)).max(start + 1);
        while end < n && sorted[end] == sorted[end - 1] {
            end += 1;
        }
        book.push(mean(&sorted[start..end]));
        start = end;
    }
    for _ in 0..LLOYD_ITERATIONS {
        // Entries and values are both ascending, so each value's nearest entry is found by
        // walking forward.
        let mut sums = vec![(0f64, 0usize); book.len()];
        let mut c = 0;
        for &v in &sorted {
            while c + 1 < book.len() && (v - book[c + 1]).abs() < (v - book[c]).abs() {
                c += 1;
            }
            sums[c].0 += v as f64;
            sums[c].1 += 1;
        }
        for (entry, &(sum, count)) in book.iter_mut().zip(&sums) {
            if count > 0 {
                *entry = (sum / count as f64) as f32;
            }
        }
        book.sort_by(f32::total_cmp);
        book.dedup_by(|a, b| a.to_bits() == b.to_bits());
    }
    book
}

/// The entry of an ascending, non-empty `book` nearest to `v` (the lower one on a tie).
fn nearest(book: &[f32], v: f32) -> f32 {
    let i = book.partition_point(|&b| b < v);
    match (i.checked_sub(1).map(|j| book[j]), book.get(i)) {
        (Some(lo), Some(&hi)) if (hi - v).abs() < (v - lo).abs() => hi,
        (Some(lo), _) => lo,
        (None, Some(&hi)) => hi,
        (None, None) => v,
    }
}

/// N-gram or backoff lists by level, as in [`G2pModel::grams`].
type Tables = Vec<Vec<(u64, f32)>>;

fn key_mask(k: usize, bits: u32) -> u64 {
    if k == 0 {
        0
    } else {
        u64::MAX >> (64 - k as u32 * bits)
    }
}

/// The model's sorted `grams` / `backoff` lists as [`Level`]s. Every context must have a backoff
/// weight and at least one follower, which training guarantees.
fn encode_levels(model: &G2pModel) -> Result<Vec<Level>, String> {
    if model.grams.len() != model.backoff.len() {
        return Err(format!(
            "g2p: {} n-gram levels but {} backoff levels",
            model.grams.len(),
            model.backoff.len()
        ));
    }
    let bits = id_bits(model.units.len());
    let mut levels = Vec::with_capacity(model.grams.len());
    for (k, (grams, backoff)) in model.grams.iter().zip(&model.backoff).enumerate() {
        let lower: Vec<u64> = if k == 0 {
            (0..model.units.len() as u64).collect()
        } else {
            model.grams[k - 1].iter().map(|e| e.0).collect()
        };
        let mut counts = vec![0; lower.len()];
        let (mut orphans, mut gammas, mut followers, mut logp) = (vec![], vec![], vec![], vec![]);
        let (mut gi, mut li) = (0, 0);
        let mut last: Option<u64> = None;
        for &(h, gamma) in backoff {
            if last.is_some_and(|l| l >= h) {
                return Err(format!("g2p: level {} backoff keys not sorted", k + 1));
            }
            last = Some(h);
            if gi < grams.len() && grams[gi].0 >> bits < h {
                return Err(format!(
                    "g2p: level {} n-gram whose context has no backoff weight",
                    k + 1
                ));
            }
            let (start, mut prev) = (gi, 0);
            while gi < grams.len() && grams[gi].0 >> bits == h {
                let w = (grams[gi].0 & key_mask(1, bits)) as u32;
                let delta = w
                    .checked_sub(prev)
                    .filter(|&d| d > 0 || gi == start)
                    .ok_or_else(|| format!("g2p: level {} n-grams not sorted", k + 1))?;
                followers.push(delta);
                logp.push(grams[gi].1);
                prev = w;
                gi += 1;
            }
            let n = (gi - start) as u32;
            if n == 0 {
                return Err(format!("g2p: level {} context without followers", k + 1));
            }
            gammas.push(gamma);
            while li < lower.len() && lower[li] < h {
                li += 1;
            }
            if lower.get(li) == Some(&h) {
                counts[li] = n;
            } else {
                orphans.push((h, n));
            }
        }
        if gi != grams.len() {
            return Err(format!(
                "g2p: level {} n-gram whose context has no backoff weight",
                k + 1
            ));
        }
        levels.push(Level {
            counts,
            orphans,
            backoff: Values::encode(gammas, model.quant_bits)?,
            followers,
            logp: Values::encode(logp, model.quant_bits)?,
        });
    }
    Ok(levels)
}

/// Rebuild the sorted `grams` / `backoff` lists from stored [`Level`]s, checking them as it
/// goes: a corrupt file is an error, never a panic or a wrong table.
fn decode_levels(
    levels: Vec<Level>,
    num_units: usize,
    order: u32,
    quant_bits: u32,
) -> Result<(Tables, Tables), String> {
    let bits = id_bits(num_units);
    if levels.len() != (order as usize).saturating_sub(1) {
        return Err(format!(
            "g2p: {} table levels for order {order}",
            levels.len()
        ));
    }
    if (levels.len() as u32 + 1) * bits > 64 {
        return Err(format!("g2p: order {order} keys don't fit 64 bits"));
    }
    let mut grams: Tables = Vec::with_capacity(levels.len());
    let mut backoff: Tables = Vec::with_capacity(levels.len());
    for (k, level) in levels.into_iter().enumerate() {
        let bad = |what: &str| format!("g2p: level {} {what}", k + 1);
        let gammas = level.backoff.decode(quant_bits).map_err(|e| bad(&e))?;
        let logp = level.logp.decode(quant_bits).map_err(|e| bad(&e))?;
        let lower_len = if k == 0 {
            num_units
        } else {
            grams[k - 1].len()
        };
        if level.counts.len() != lower_len {
            return Err(bad("follower counts don't match the level below"));
        }
        let lower_key = |i: usize| if k == 0 { i as u64 } else { grams[k - 1][i].0 };
        // Contexts in key order: the counted n-grams below merged with the orphans.
        let mut contexts: Vec<(u64, u32)> = Vec::with_capacity(gammas.len());
        let mut orphans = level.orphans.iter().copied().peekable();
        for (i, &n) in level.counts.iter().enumerate() {
            if n == 0 {
                continue;
            }
            let key = lower_key(i);
            while let Some(o) = orphans.next_if(|o| o.0 < key) {
                contexts.push(o);
            }
            contexts.push((key, n));
        }
        contexts.extend(orphans);
        let ctx_max = key_mask(k + 1, bits);
        if contexts.windows(2).any(|w| w[0].0 >= w[1].0)
            || contexts.iter().any(|&(h, n)| n == 0 || h > ctx_max)
        {
            return Err(bad("contexts out of order or out of range"));
        }
        if contexts.len() != gammas.len() {
            return Err(bad("backoff weights don't match the contexts"));
        }
        let total: u64 = contexts.iter().map(|c| c.1 as u64).sum();
        if total != level.followers.len() as u64 || total != logp.len() as u64 {
            return Err(bad("followers don't match the follower counts"));
        }
        let mut level_grams = Vec::with_capacity(total as usize);
        let mut f = 0;
        for &(h, n) in &contexts {
            let mut w = 0u32;
            for j in 0..n as usize {
                let delta = level.followers[f];
                if j > 0 && delta == 0 {
                    return Err(bad("followers out of order"));
                }
                w = w
                    .checked_add(delta)
                    .filter(|&w| (w as usize) < num_units)
                    .ok_or_else(|| bad("follower unit id out of range"))?;
                level_grams.push((h << bits | w as u64, logp[f]));
                f += 1;
            }
        }
        backoff.push(contexts.iter().map(|c| c.0).zip(gammas).collect());
        grams.push(level_grams);
    }
    Ok((grams, backoff))
}

impl Serialize for G2pModel {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ModelFile {
            units: self.units.clone(),
            uni: self.uni.clone(),
            order: self.order,
            unigram: self.unigram.clone(),
            quant_bits: self.quant_bits,
            levels: encode_levels(self).map_err(serde::ser::Error::custom)?,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for G2pModel {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let file = ModelFile::deserialize(deserializer)?;
        if file.uni.len() != file.units.len() || file.unigram.len() != file.units.len() {
            return Err(serde::de::Error::custom(
                "g2p: unit tables differ in length",
            ));
        }
        let (grams, backoff) =
            decode_levels(file.levels, file.units.len(), file.order, file.quant_bits)
                .map_err(serde::de::Error::custom)?;
        Ok(G2pModel {
            units: file.units,
            uni: file.uni,
            order: file.order,
            unigram: file.unigram,
            grams,
            backoff,
            quant_bits: file.quant_bits,
        })
    }
}

/// A spelling option for a phone sequence: unit id, its letters, and cost = −ln P(unit | phones).
#[derive(Clone, Debug)]
pub struct Spelling {
    pub unit: u32,
    pub letters: String,
    pub cost: f32,
}

pub struct G2p {
    /// The model with its n-gram tables moved into `grams` / `backoff` below.
    model: G2pModel,
    by_letters: FastMap<String, Vec<u32>>,
    order: usize,
    bits: u32,
    /// `grams[k - 1]` / `backoff[k - 1]`: lookup tables for contexts of k units.
    grams: Vec<KeyMap<f32>>,
    backoff: Vec<KeyMap<f32>>,
    max_letters: usize,
    /// Stress-collapsed phones → spellings, cheapest first.
    p2g: HashMap<Vec<Phone>, Vec<Spelling>>,
    max_phones: usize,
    cache: Mutex<FastMap<(String, usize), Pronunciations>>,
}

impl G2p {
    pub fn new(mut model: G2pModel) -> Self {
        let mut by_letters: FastMap<String, Vec<u32>> = FastMap::default();
        for (id, u) in model.units.iter().enumerate().skip(1) {
            by_letters
                .entry(u.letters.clone())
                .or_default()
                .push(id as u32);
        }
        let order = (model.order as usize).max(1);
        let bits = id_bits(model.units.len());
        let to_map = |v: Vec<(u64, f32)>| v.into_iter().collect::<KeyMap<f32>>();
        let grams: Vec<KeyMap<f32>> = std::mem::take(&mut model.grams)
            .into_iter()
            .map(to_map)
            .collect();
        let backoff: Vec<KeyMap<f32>> = std::mem::take(&mut model.backoff)
            .into_iter()
            .map(to_map)
            .collect();
        let max_letters = model
            .units
            .iter()
            .map(|u| u.letters.chars().count())
            .max()
            .unwrap_or(1);

        let mut groups: HashMap<Vec<Phone>, Vec<(u32, u32)>> = HashMap::new();
        for (id, u) in model.units.iter().enumerate().skip(1) {
            let key: Vec<Phone> = u.phones.iter().map(|p| p.collapse_stress()).collect();
            groups
                .entry(key)
                .or_default()
                .push((id as u32, model.uni[id]));
        }
        let mut p2g = HashMap::new();
        for (key, members) in groups {
            let sum: f64 = members.iter().map(|&(_, c)| c as f64).sum();
            // Units differing only in vowel stress (o:OW1, o:OW2) collapse to one spelling;
            // keep the most frequent unit id and pool the counts.
            let mut by_letters: HashMap<&str, (u32, u32, u32)> = HashMap::new();
            for (id, c) in members {
                let e = by_letters
                    .entry(model.units[id as usize].letters.as_str())
                    .or_insert((id, 0, 0));
                e.2 += c;
                if c > e.1 {
                    *e = (id, c, e.2);
                }
            }
            let mut spellings: Vec<Spelling> = by_letters
                .into_iter()
                .filter(|&(_, (_, _, total))| total > 0)
                .map(|(letters, (id, _, total))| Spelling {
                    unit: id,
                    letters: letters.to_string(),
                    cost: -((total as f64 / sum).ln()) as f32,
                })
                .collect();
            spellings.sort_by(|a, b| {
                a.cost
                    .total_cmp(&b.cost)
                    .then_with(|| a.letters.cmp(&b.letters))
            });
            p2g.insert(key, spellings);
        }
        let max_phones = model
            .units
            .iter()
            .map(|u| u.phones.len())
            .max()
            .unwrap_or(1);
        G2p {
            model,
            by_letters,
            order,
            bits,
            grams,
            backoff,
            max_letters,
            p2g,
            max_phones,
            cache: Mutex::default(),
        }
    }

    /// Give back the underlying model (e.g. to serialize it).
    pub fn into_model(self) -> G2pModel {
        let sorted = |m: KeyMap<f32>| {
            let mut v: Vec<(u64, f32)> = m.into_iter().collect();
            v.sort_unstable_by_key(|e| e.0);
            v
        };
        let mut model = self.model;
        model.grams = self.grams.into_iter().map(sorted).collect();
        model.backoff = self.backoff.into_iter().map(sorted).collect();
        model
    }

    pub fn order(&self) -> usize {
        self.order
    }

    pub fn unit(&self, id: u32) -> &Unit {
        &self.model.units[id as usize]
    }

    pub fn num_units(&self) -> usize {
        self.model.units.len()
    }

    pub fn max_phones_per_unit(&self) -> usize {
        self.max_phones
    }

    fn mask(&self, k: usize) -> u64 {
        if k == 0 {
            0
        } else {
            u64::MAX >> (64 - k as u32 * self.bits)
        }
    }

    /// History after appending unit `w`: the last `order - 1` units, newest in the low bits.
    fn push(&self, hist: u64, w: u32) -> u64 {
        (hist << self.bits | w as u64) & self.mask(self.order - 1)
    }

    /// The contexts of `hist` that were seen, longest first: (level, the context as the high bits
    /// of an n-gram's key, sum of the backoff weights of the longer ones). Returns the sum of all.
    /// A context that was never seen has neither a backoff weight nor n-grams (training
    /// guarantees it, and the data file can't say otherwise), so it needs no lookups.
    fn contexts(&self, hist: u64, out: &mut Vec<(usize, u64, f32)>) -> f32 {
        out.clear();
        let mut bow = 0f32;
        for k in (1..self.order).rev() {
            let h = hist & self.mask(k);
            if let Some(&g) = self.backoff[k - 1].get(&h) {
                out.push((k - 1, h << self.bits, bow));
                bow += g;
            }
        }
        bow
    }

    /// ln P(w | hist), given the [`G2p::contexts`] of `hist`: the longest seen context's
    /// probability times the backoff weights of the longer contexts that were seen without `w`.
    fn logp(&self, (seen, backoff): (&[(usize, u64, f32)], f32), w: u32) -> f64 {
        for &(level, context, bow) in seen {
            if let Some(&p) = self.grams[level].get(&(context | w as u64)) {
                return (bow + p) as f64;
            }
        }
        (backoff + self.model.unigram[w as usize]) as f64
    }

    /// N-best pronunciations of a lowercase word, with log-probabilities. Letters the model
    /// has never seen are skipped.
    pub fn pronounce(&self, word: &str, nbest: usize) -> Pronunciations {
        let key = (word.to_string(), nbest);
        if let Some(hit) = self.cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
            return hit;
        }
        let out = self.decode(word, nbest);
        if let Ok(mut cache) = self.cache.lock() {
            if cache.len() >= CACHE_MAX {
                cache.clear();
            }
            cache.insert(key, out.clone());
        }
        out
    }

    fn decode(&self, word: &str, nbest: usize) -> Pronunciations {
        let letters: Vec<char> = word
            .chars()
            .flat_map(|c| c.to_lowercase())
            .filter(|c| self.by_letters.contains_key(c.to_string().as_str()))
            .collect();
        if letters.is_empty() {
            return vec![(vec![], 0.0)];
        }
        let n = letters.len();
        // Arena of (parent, unit); index 0 is the root.
        let mut arena: Vec<(usize, u32)> = vec![(usize::MAX, BOUNDARY)];
        // State: the last order-1 units (all BOUNDARY at the start, as in training).
        let mut states: Vec<KeyMap<(f64, usize)>> = vec![KeyMap::default(); n + 1];
        states[0].insert(0, (0.0, 0));
        let mut key = String::new();
        let mut seen = Vec::new();
        for i in 0..n {
            let mut cur: Vec<(u64, (f64, usize))> = states[i].drain().collect();
            cur.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
            cur.truncate(BEAM);
            for (hist, (lp, node)) in cur {
                let backoff = self.contexts(hist, &mut seen);
                for len in 1..=self.max_letters.min(n - i) {
                    key.clear();
                    key.extend(&letters[i..i + len]);
                    let Some(units) = self.by_letters.get(&key) else {
                        continue;
                    };
                    for &w in units {
                        let nlp = lp + self.logp((&seen, backoff), w);
                        let slot = states[i + len]
                            .entry(self.push(hist, w))
                            .or_insert((f64::NEG_INFINITY, 0));
                        if nlp > slot.0 {
                            arena.push((node, w));
                            *slot = (nlp, arena.len() - 1);
                        }
                    }
                }
            }
        }
        let mut finals: Vec<(f64, usize)> = states[n]
            .iter()
            .map(|(&hist, &(lp, node))| {
                let backoff = self.contexts(hist, &mut seen);
                (lp + self.logp((&seen, backoff), BOUNDARY), node)
            })
            .collect();
        finals.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut out: Vec<(Vec<Phone>, f64)> = Vec::new();
        for (lp, mut node) in finals {
            let mut units = Vec::new();
            while node != 0 {
                units.push(arena[node].1);
                node = arena[node].0;
            }
            let phones: Vec<Phone> = units
                .iter()
                .rev()
                .flat_map(|&u| self.model.units[u as usize].phones.iter().copied())
                .collect();
            if !out.iter().any(|(p, _)| *p == phones) {
                out.push((phones, lp));
                if out.len() >= nbest {
                    break;
                }
            }
        }
        out
    }

    /// Spelling options for a phone sequence (stress collapsed), cheapest first.
    pub fn spellings(&self, phones: &[Phone]) -> &[Spelling] {
        let key: Vec<Phone> = phones.iter().map(|p| p.collapse_stress()).collect();
        self.p2g.get(&key).map(|v| v.as_slice()).unwrap_or(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phone::{fmt_phones, parse_pron};

    fn u(letters: &str, phones: &str) -> Unit {
        Unit {
            letters: letters.into(),
            phones: parse_pron(phones).unwrap(),
        }
    }

    fn toy_model() -> G2pModel {
        // "cat" K AE1 T, "kit" K IH1 T, "sax" S AE1 K S, "cake" K EY1 K, "tax" T AE1 K S
        let words = [
            vec![u("c", "K"), u("a", "AE1"), u("t", "T")],
            vec![u("k", "K"), u("i", "IH1"), u("t", "T")],
            vec![u("s", "S"), u("a", "AE1"), u("x", "K S")],
            vec![u("c", "K"), u("a", "EY1"), u("k", "K"), u("e", "")],
            vec![u("t", "T"), u("a", "AE1"), u("x", "K S")],
        ];
        G2pModel::train(words.iter().map(|w| w.as_slice()), DEFAULT_ORDER).unwrap()
    }

    fn toy() -> G2p {
        G2p::new(toy_model())
    }

    /// A model over 300 pseudo-random words (fixed seed), large enough for every level to have
    /// many contexts, and contexts that aren't n-grams of the level below.
    fn random_model() -> G2pModel {
        let inventory = [
            u("a", "AE1"),
            u("b", "B"),
            u("c", "K"),
            u("ch", "CH"),
            u("e", ""),
            u("e", "EH1"),
            u("i", "IH1"),
            u("k", "K"),
            u("o", "OW1"),
            u("s", "S"),
            u("t", "T"),
            u("x", "K S"),
        ];
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n as u64) as usize
        };
        let words: Vec<Vec<Unit>> = (0..300)
            .map(|_| {
                let len = 1 + next(8);
                (0..len)
                    .map(|_| inventory[next(inventory.len())].clone())
                    .collect()
            })
            .collect();
        G2pModel::train(words.iter().map(|w| w.as_slice()), DEFAULT_ORDER).unwrap()
    }

    fn bits_of(table: &[(u64, f32)]) -> Vec<(u64, u32)> {
        table.iter().map(|&(k, v)| (k, v.to_bits())).collect()
    }

    /// Every field equal, floats bit for bit.
    fn assert_same(a: &G2pModel, b: &G2pModel) {
        assert_eq!(a.units, b.units);
        assert_eq!(a.uni, b.uni);
        assert_eq!(a.order, b.order);
        assert_eq!(a.quant_bits, b.quant_bits);
        let unigram = |m: &G2pModel| m.unigram.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert_eq!(unigram(a), unigram(b));
        for (name, x, y) in [
            ("grams", &a.grams, &b.grams),
            ("backoff", &a.backoff, &b.backoff),
        ] {
            assert_eq!(x.len(), y.len(), "{name}: level count");
            for (k, (x, y)) in x.iter().zip(y).enumerate() {
                assert!(bits_of(x) == bits_of(y), "{name}: level {} differs", k + 1);
            }
        }
    }

    fn round_trip(model: &G2pModel) -> G2pModel {
        postcard::from_bytes(&postcard::to_allocvec(model).unwrap()).unwrap()
    }

    #[test]
    fn tables_round_trip_exactly() {
        for model in [toy_model(), random_model()] {
            assert_same(&round_trip(&model), &model);
        }
    }

    #[test]
    fn random_model_has_contexts_outside_the_level_below() {
        // The round trip above only covers the orphan path if there are orphans.
        let levels = encode_levels(&random_model()).unwrap();
        assert!(levels[1..].iter().all(|l| !l.orphans.is_empty()));
        assert!(
            levels[0].orphans.is_empty(),
            "every 1-unit context is a unit"
        );
    }

    #[test]
    fn same_model_gives_the_same_bytes() {
        let (a, b) = (random_model(), random_model());
        assert!(postcard::to_allocvec(&a).unwrap() == postcard::to_allocvec(&b).unwrap());
    }

    #[test]
    fn empty_model_round_trips() {
        assert_same(&round_trip(&G2pModel::default()), &G2pModel::default());
    }

    #[test]
    fn context_without_backoff_weight_is_an_encoding_error() {
        let mut model = toy_model();
        model.backoff[2].remove(0);
        let err = encode_levels(&model).err().unwrap();
        assert!(err.contains("no backoff weight"), "{err}");
        // Postcard keeps only the error's kind, not its message.
        assert!(postcard::to_allocvec(&model).is_err());
    }

    /// Keep only the first stored value of an f32 column.
    fn truncate(values: &mut Values) {
        match values {
            Values::F32(v) => v.truncate(1),
            _ => panic!("expected an f32 column"),
        }
    }

    /// The values of every n-gram and backoff table, by table.
    fn table_values(model: &G2pModel) -> Vec<Vec<f32>> {
        let tables = model.grams.iter().chain(&model.backoff);
        tables.map(|t| t.iter().map(|e| e.1).collect()).collect()
    }

    fn distinct(values: &[f32]) -> Vec<f32> {
        let mut v = values.to_vec();
        v.sort_by(f32::total_cmp);
        v.dedup_by(|a, b| a.to_bits() == b.to_bits());
        v
    }

    #[test]
    fn quantize_limits_distinct_values_per_table() {
        let mut model = random_model();
        model.quantize(3).unwrap();
        assert_eq!(model.quant_bits, 3);
        for (i, values) in table_values(&model).iter().enumerate() {
            assert!(distinct(values).len() <= 8, "table {i}: too many values");
        }
    }

    #[test]
    fn quantized_values_are_the_nearest_codebook_entry() {
        let original = random_model();
        let mut model = random_model();
        model.quantize(4).unwrap();
        for (before, after) in table_values(&original).iter().zip(table_values(&model)) {
            let book = distinct(&after);
            for (&v, &q) in before.iter().zip(&after) {
                let best = book
                    .iter()
                    .map(|&b| (v - b).abs())
                    .fold(f32::INFINITY, f32::min);
                assert!(
                    (v - q).abs() <= best,
                    "{v} snapped to {q}, not the nearest entry"
                );
            }
        }
    }

    #[test]
    fn quantize_keeps_tables_that_already_fit() {
        // The toy model has fewer distinct values per table than 16 bits allow.
        let mut model = toy_model();
        model.quantize(16).unwrap();
        assert_eq!(table_values(&model), table_values(&toy_model()));
    }

    #[test]
    fn quantize_to_zero_bits_changes_nothing() {
        let mut model = random_model();
        model.quantize(0).unwrap();
        assert_same(&model, &random_model());
        assert!(random_model().quantize(17).is_err());
    }

    #[test]
    fn quantization_is_deterministic() {
        let (mut a, mut b) = (random_model(), random_model());
        a.quantize(5).unwrap();
        b.quantize(5).unwrap();
        assert!(postcard::to_allocvec(&a).unwrap() == postcard::to_allocvec(&b).unwrap());
    }

    #[test]
    fn quantized_model_round_trips_exactly_and_is_smaller() {
        for bits in [6, 12] {
            let mut model = random_model();
            model.quantize(bits).unwrap();
            assert_same(&round_trip(&model), &model);
            let size = |m: &G2pModel| postcard::to_allocvec(m).unwrap().len();
            assert!(
                size(&model) < size(&random_model()),
                "{bits} bits: not smaller"
            );
        }
    }

    #[test]
    fn too_many_values_for_the_bits_is_an_encoding_error() {
        let mut model = random_model();
        model.quant_bits = 2; // set without snapping the values
        let err = encode_levels(&model).err().unwrap();
        assert!(err.contains("quantize"), "{err}");
    }

    #[test]
    fn corrupt_quantized_tables_are_errors() {
        let mut model = random_model();
        model.quantize(4).unwrap();
        assert!(
            decode_edited(&model, |_| {}).is_ok(),
            "unedited tables decode"
        );
        type Edit = Box<dyn FnOnce(&mut ModelFile)>;
        let cases: [(&str, Edit); 3] = [
            (
                "code out of range",
                Box::new(|f| match &mut f.levels[0].logp {
                    Values::Q8(_, codes) => codes[0] = 255,
                    _ => panic!("expected 8-bit codes"),
                }),
            ),
            (
                "bits don't match the columns",
                Box::new(|f| f.quant_bits = 0),
            ),
            (
                "unsorted codebook",
                Box::new(|f| match &mut f.levels[1].backoff {
                    Values::Q8(book, _) => book.reverse(),
                    _ => panic!("expected 8-bit codes"),
                }),
            ),
        ];
        for (what, edit) in cases {
            assert!(decode_edited(&model, edit).is_err(), "{what}: decoded");
        }
    }

    /// Serialize `model`, change its stored tables with `edit`, and decode the result.
    fn decode_edited(
        model: &G2pModel,
        edit: impl FnOnce(&mut ModelFile),
    ) -> Result<G2pModel, String> {
        let bytes = postcard::to_allocvec(model).unwrap();
        let mut file: ModelFile = postcard::from_bytes(&bytes).unwrap();
        edit(&mut file);
        postcard::from_bytes(&postcard::to_allocvec(&file).unwrap()).map_err(|e| e.to_string())
    }

    #[test]
    fn corrupt_tables_are_errors() {
        let model = random_model();
        assert!(
            decode_edited(&model, |_| {}).is_ok(),
            "unedited tables decode"
        );
        type Edit = Box<dyn FnOnce(&mut ModelFile)>;
        let cases: [(&str, Edit); 6] = [
            ("follower count", Box::new(|f| f.levels[1].counts[0] += 1)),
            (
                "missing backoff",
                Box::new(|f| truncate(&mut f.levels[2].backoff)),
            ),
            (
                "missing log-prob",
                Box::new(|f| truncate(&mut f.levels[3].logp)),
            ),
            (
                "unit id out of range",
                Box::new(|f| f.levels[0].followers[0] = 1_000),
            ),
            ("level count", Box::new(|f| drop(f.levels.pop()))),
            (
                "duplicate follower",
                Box::new(|f| {
                    let level = &mut f.levels[0];
                    let first = level.counts.iter().position(|&n| n >= 2).unwrap();
                    let start: u32 = level.counts[..first].iter().sum();
                    level.followers[start as usize + 1] = 0;
                }),
            ),
        ];
        for (what, edit) in cases {
            assert!(decode_edited(&model, edit).is_err(), "{what}: decoded");
        }
    }

    #[test]
    fn pronounces_seen_and_unseen_words() {
        let g = toy();
        assert_eq!(fmt_phones(&g.pronounce("cat", 1)[0].0), "K AE1 T");
        // Unseen combination: built from units.
        assert_eq!(fmt_phones(&g.pronounce("tat", 1)[0].0), "T AE1 T");
        assert_eq!(fmt_phones(&g.pronounce("kax", 1)[0].0), "K AE1 K S");
        // Unknown letters are skipped rather than failing.
        assert_eq!(fmt_phones(&g.pronounce("c?at", 1)[0].0), "K AE1 T");
    }

    #[test]
    fn spellings_for_phones() {
        let g = toy();
        let k = g.spellings(&parse_pron("K").unwrap());
        let mut letters: Vec<&str> = k.iter().map(|s| s.letters.as_str()).collect();
        letters.sort();
        assert_eq!(letters, ["c", "k"]);
        assert!(
            (k[0].cost - 2f32.ln()).abs() < 1e-6,
            "c and k are equally likely for K"
        );
        assert_eq!(g.spellings(&parse_pron("K S").unwrap())[0].letters, "x");
        // Stress collapses: AE2 finds AE1 spellings.
        assert_eq!(g.spellings(&parse_pron("AE2").unwrap())[0].letters, "a");
    }
}
