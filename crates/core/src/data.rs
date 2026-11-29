//! The compiled data file (written by `phono-build`, read by the engine).

use crate::chunks::Translit;
use crate::features::FeatureTable;
use crate::g2p::G2pModel;
use crate::lexicon::Lexicon;
use serde::{Deserialize, Serialize, Serializer};
use std::collections::HashMap;
use std::hash::BuildHasher;

/// Bump whenever the layout changes; old files are rejected rather than misread.
pub const FORMAT_VERSION: u32 = 3;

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
        // The version comes first, so a file of another format gets "rebuild it" rather than
        // failing to decode as this one.
        let (version, _) = postcard::take_from_bytes::<u32>(bytes)
            .map_err(|e| format!("corrupt data file: {e}"))?;
        if version != FORMAT_VERSION {
            return Err(format!(
                "data file version {version} != expected {FORMAT_VERSION}; rebuild it"
            ));
        }
        postcard::from_bytes(bytes).map_err(|e| format!("corrupt data file: {e}"))
    }

    /// Serialized size of each part, in file order, named `features`, `g2p/logp` and so on.
    /// `phono-build` prints it, so layout changes can be measured. The G2P tables are split by
    /// column (see `G2pModel::table_sizes`). The parts add up to the file except for the G2P
    /// level count (a varint byte).
    pub fn size_breakdown(&self) -> Result<Vec<(String, usize)>, String> {
        let g2p = &self.g2p;
        let mut parts = vec![
            ("version".to_string(), serialized_size(&self.version)?),
            ("features".to_string(), serialized_size(&self.features)?),
            ("lexicon".to_string(), serialized_size(&self.lexicon)?),
            ("g2p/units".to_string(), serialized_size(&g2p.units)?),
            ("g2p/uni".to_string(), serialized_size(&g2p.uni)?),
            ("g2p/order".to_string(), serialized_size(&g2p.order)?),
            ("g2p/unigram".to_string(), serialized_size(&g2p.unigram)?),
            (
                "g2p/quant_bits".to_string(),
                serialized_size(&g2p.quant_bits)?,
            ),
        ];
        for (column, size) in g2p.table_sizes()? {
            parts.push((format!("g2p/{column}"), size));
        }
        parts.push(("translit".to_string(), serialized_size(&self.translit)?));
        Ok(parts)
    }
}

/// Postcard-serialized length of `value`.
pub(crate) fn serialized_size<T: Serialize + ?Sized>(value: &T) -> Result<usize, String> {
    postcard::to_allocvec(value)
        .map(|bytes| bytes.len())
        .map_err(|e| e.to_string())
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
            "g2p/quant_bits",
        ]
        .map(String::from)
        .into();
        for column in ["contexts", "backoff", "followers", "logp"] {
            expected.push(format!("g2p/{column}"));
        }
        expected.push("translit".into());
        assert_eq!(names, expected);
    }

    #[test]
    fn size_breakdown_adds_up_to_the_file() {
        let d = data_with_g2p();
        let sum: usize = d.size_breakdown().unwrap().iter().map(|(_, n)| n).sum();
        // Only the G2P level count (one varint byte) is in no part.
        assert_eq!(d.to_bytes().unwrap().len() - sum, 1);
    }

    #[test]
    fn other_format_versions_are_rejected_before_decoding() {
        // A file of another format can't be decoded as this one, so the version is checked
        // first: the error should say to rebuild it, not that it is corrupt.
        let old = postcard::to_allocvec(&(FORMAT_VERSION - 1, [7u8; 16])).unwrap();
        let err = Data::from_bytes(&old).err().unwrap();
        assert!(err.contains("rebuild it"), "{err}");
        assert!(Data::from_bytes(&[]).err().unwrap().contains("corrupt"));
    }

    #[test]
    fn sorted_bytes_load_back() {
        let d = data(false);
        let back = Data::from_bytes(&d.to_bytes().unwrap()).unwrap();
        assert_eq!(back.translit.map, d.translit.map);
        assert_eq!(back.lexicon.words, d.lexicon.words);
    }
}
