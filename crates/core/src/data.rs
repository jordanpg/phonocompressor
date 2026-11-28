//! The compiled data file (written by `phono-build`, read by the engine).

use crate::chunks::Translit;
use crate::features::FeatureTable;
use crate::g2p::G2pModel;
use crate::lexicon::Lexicon;
use serde::{Deserialize, Serialize, Serializer};
use std::collections::HashMap;
use std::hash::BuildHasher;

/// Bump whenever the layout changes; old files are rejected rather than misread.
pub const FORMAT_VERSION: u32 = 2;

#[derive(Serialize, Deserialize, Default)]
pub struct Data {
    pub version: u32,
    pub features: FeatureTable,
    pub lexicon: Lexicon,
    pub g2p: G2pModel,
    pub translit: Translit,
}

impl Data {
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        postcard::to_allocvec(self).map_err(|e| e.to_string())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let data: Data =
            postcard::from_bytes(bytes).map_err(|e| format!("corrupt data file: {e}"))?;
        if data.version != FORMAT_VERSION {
            return Err(format!(
                "data file version {} != expected {FORMAT_VERSION}; rebuild it",
                data.version
            ));
        }
        Ok(data)
    }

    /// Serialized size of each part, in file order, named `features`, `g2p/grams/2` (n-grams
    /// with 2 context units) and so on. `phono-build` prints it, so layout changes can be
    /// measured. The parts add up to the file except for the level counts of `g2p/grams` and
    /// `g2p/backoff` (a varint byte each).
    pub fn size_breakdown(&self) -> Result<Vec<(String, usize)>, String> {
        fn size<T: Serialize + ?Sized>(value: &T) -> Result<usize, String> {
            postcard::to_allocvec(value)
                .map(|bytes| bytes.len())
                .map_err(|e| e.to_string())
        }
        let g2p = &self.g2p;
        let mut parts = vec![
            ("version".to_string(), size(&self.version)?),
            ("features".to_string(), size(&self.features)?),
            ("lexicon".to_string(), size(&self.lexicon)?),
            ("g2p/units".to_string(), size(&g2p.units)?),
            ("g2p/uni".to_string(), size(&g2p.uni)?),
            ("g2p/order".to_string(), size(&g2p.order)?),
            ("g2p/unigram".to_string(), size(&g2p.unigram)?),
        ];
        for (table, levels) in [("grams", &g2p.grams), ("backoff", &g2p.backoff)] {
            for (k, level) in levels.iter().enumerate() {
                parts.push((format!("g2p/{table}/{}", k + 1), size(level)?));
            }
        }
        parts.push(("translit".to_string(), size(&self.translit)?));
        Ok(parts)
    }
}

/// `serialize_with` for `HashMap` fields: writes the entries in key order, so the same data
/// always gives the same bytes: a release identifies the file by its checksum.
/// The layout is postcard's for any map (length, then entries), so the format is unchanged and
/// the fields still deserialize as plain `HashMap`s.
pub(crate) fn sorted_map<K, V, H, S>(
    map: &HashMap<K, V, H>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    K: Ord + Serialize,
    V: Serialize,
    H: BuildHasher,
    S: Serializer,
{
    let mut entries: Vec<_> = map.iter().collect();
    entries.sort_unstable_by(|a, b| a.0.cmp(b.0));
    serializer.collect_map(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::g2p::{DEFAULT_ORDER, Unit};
    use crate::phone::parse_pron;
    use std::collections::BTreeMap;

    /// Enough entries that two `HashMap`s with different random seeds won't happen to iterate
    /// in the same order.
    const N: u32 = 500;

    fn data(ascending: bool) -> Data {
        let mut keys: Vec<u32> = (0..N).collect();
        if !ascending {
            keys.reverse();
        }
        let mut data = Data {
            version: FORMAT_VERSION,
            ..Data::default()
        };
        for &i in &keys {
            let c = char::from_u32(0x4E00 + i).unwrap();
            data.translit.map.insert(c, format!("Chunk{i} "));
            let pron = parse_pron(if i % 2 == 0 { "K AE1 T" } else { "D AO1 G" }).unwrap();
            data.lexicon.words.insert(format!("word{i}"), vec![pron]);
        }
        data
    }

    #[test]
    fn bytes_do_not_depend_on_insertion_order() {
        let (a, b) = (
            data(true).to_bytes().unwrap(),
            data(false).to_bytes().unwrap(),
        );
        assert!(a == b, "same entries serialized to different bytes");
    }

    #[test]
    fn maps_keep_the_postcard_map_layout() {
        // Sorted output must be exactly what postcard writes for any map (length, then
        // entries), so files built before the change still load and FORMAT_VERSION stays.
        let d = data(false);
        let words: BTreeMap<_, _> = d.lexicon.words.iter().collect();
        let translit: BTreeMap<_, _> = d.translit.map.iter().collect();
        let expected =
            postcard::to_allocvec(&(d.version, &d.features, words, &d.g2p, translit)).unwrap();
        assert!(
            d.to_bytes().unwrap() == expected,
            "bytes differ from a sorted postcard map"
        );
    }

    fn unit(letters: &str, phones: &str) -> Unit {
        Unit {
            letters: letters.into(),
            phones: parse_pron(phones).unwrap(),
        }
    }

    /// `data()` plus a trained G2P model, so every table level is present.
    fn data_with_g2p() -> Data {
        let words = [
            vec![unit("c", "K"), unit("a", "AE1"), unit("t", "T")],
            vec![unit("k", "K"), unit("i", "IH1"), unit("t", "T")],
            vec![unit("s", "S"), unit("a", "AE1"), unit("x", "K S")],
            vec![unit("t", "T"), unit("a", "AE1"), unit("x", "K S")],
        ];
        let mut d = data(true);
        d.g2p = G2pModel::train(words.iter().map(|w| w.as_slice()), DEFAULT_ORDER).unwrap();
        d
    }

    #[test]
    fn size_breakdown_lists_every_part_in_file_order() {
        let d = data_with_g2p();
        let names: Vec<String> = d
            .size_breakdown()
            .unwrap()
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        let mut expected: Vec<String> = [
            "version",
            "features",
            "lexicon",
            "g2p/units",
            "g2p/uni",
            "g2p/order",
            "g2p/unigram",
        ]
        .map(String::from)
        .into();
        for table in ["grams", "backoff"] {
            for k in 1..DEFAULT_ORDER {
                expected.push(format!("g2p/{table}/{k}"));
            }
        }
        expected.push("translit".into());
        assert_eq!(names, expected);
    }

    #[test]
    fn size_breakdown_adds_up_to_the_file() {
        let d = data_with_g2p();
        let sum: usize = d.size_breakdown().unwrap().iter().map(|(_, n)| n).sum();
        // Only the level counts of `grams` and `backoff` (one varint byte each) are in no part.
        assert_eq!(d.to_bytes().unwrap().len() - sum, 2);
    }

    #[test]
    fn sorted_bytes_load_back() {
        let d = data(false);
        let back = Data::from_bytes(&d.to_bytes().unwrap()).unwrap();
        assert_eq!(back.translit.map, d.translit.map);
        assert_eq!(back.lexicon.words, d.lexicon.words);
    }
}
