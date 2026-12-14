//! phono-build: compile Phoible + CMUdict + the transliteration table into one data file.
//!
//! Also trains the G2P model: EM many-to-many alignment of CMUdict letters to phones
//! (Jiampojamarn et al. 2007, simplified), then a Kneser-Ney unit n-gram (phono_core::g2p). 2% of words
//! are held out to report accuracy; they stay in the lexicon, so nothing is lost at runtime.

mod align;
mod translit;

use clap::Parser;
use phono_core::chunks::{ChunkKind, ChunkSet, Translit};
use phono_core::data::{Data, FORMAT_VERSION};
use phono_core::features::{FeatureSpace, FeatureTable, PhoneDistance};
use phono_core::g2p::{G2p, G2pModel};
use phono_core::lexicon::Lexicon;
use phono_core::phone::Phone;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Parser)]
#[command(about = "Build the phonocompressor data file")]
struct Args {
    #[arg(
        long,
        default_value = "phoible/raw-data/FEATURES/phoible-segments-features.tsv"
    )]
    phoible: PathBuf,
    #[arg(long, default_value = "cmudict/cmudict.dict")]
    cmudict: PathBuf,
    /// Read the transliteration table from this TSV instead of building it from `deunicode`
    /// (for comparing sources; the shipped table never comes from here).
    #[arg(long)]
    translit: Option<PathBuf>,
    /// Also write the transliteration table actually used to this TSV.
    #[arg(long)]
    dump_translit: Option<PathBuf>,
    #[arg(long, default_value = "data/generated/phono.bin")]
    out: PathBuf,
    /// EM iterations for the letter–phone aligner.
    #[arg(long, default_value_t = 6)]
    em_iters: usize,
    /// N-gram order of the G2P model.
    #[arg(long, default_value_t = phono_core::g2p::DEFAULT_ORDER)]
    g2p_order: usize,
    /// Bits per stored G2P log-prob and backoff weight (1–16; a codebook per table), or 0 to
    /// store them as f32. The held-out accuracy below is the quantized model's. 10 bits halves
    /// the gzipped tables and changed 4 of 298 `phono eval` answers, all about as good. 8 bits
    /// changed 22, each slightly worse by the unquantized model (track shrink-data_20261128).
    #[arg(long, default_value_t = phono_core::g2p::DEFAULT_QUANT_BITS)]
    g2p_quant_bits: u32,
    /// Print the data format version (`FORMAT_VERSION`) and exit without building. A data
    /// release's major version must equal it.
    #[arg(long)]
    format_version: bool,
}

fn read(path: &PathBuf) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn main() -> Result<(), String> {
    let args = Args::parse();
    if args.format_version {
        println!("{FORMAT_VERSION}");
        return Ok(());
    }
    let t0 = Instant::now();

    let features = FeatureTable::parse_tsv(&read(&args.phoible)?)?;
    PhoneDistance::new(&FeatureSpace::new(features.clone()))?; // every English phone must resolve
    println!(
        "phoible: {} segments × {} features",
        features.segments.len(),
        features.names.len()
    );

    let lexicon = Lexicon::parse_cmudict(&read(&args.cmudict)?)?;
    println!("cmudict: {} words", lexicon.len());

    let translit = match &args.translit {
        Some(path) => Translit::parse_tsv(&read(path)?)?,
        None => translit::from_deunicode(),
    };
    if let Some(path) = &args.dump_translit {
        std::fs::write(path, translit::to_tsv(&translit))
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    // Chunk stats for the default model; the data file itself doesn't depend on the model.
    let profile = phono_core::model::DEFAULT;
    let chunks = ChunkSet::new(&translit, profile, |s| profile.script(s).default_on);
    let spelling = chunks
        .chunks
        .iter()
        .filter(|c| c.kind == ChunkKind::Spelling)
        .count();
    println!(
        "translit: {} codepoints → {} chunks ({} spelling, {} of them joining; {} phonetic), \
         trie {} nodes",
        translit.map.len(),
        chunks.chunks.len(),
        spelling,
        chunks.joining(),
        chunks.chunks.len() - spelling,
        chunks.trie.len()
    );

    // Training data: alphabetic words, first (most common) pronunciation, sorted for determinism.
    let mut words: Vec<(&str, &[Phone])> = lexicon
        .words
        .iter()
        .filter(|(w, _)| w.bytes().all(|b| b.is_ascii_lowercase() || b == b'\''))
        .map(|(w, p)| (w.as_str(), p[0].as_slice()))
        .collect();
    words.sort();
    let (held_out, train): (Vec<_>, Vec<_>) =
        words.iter().enumerate().partition(|(i, _)| i % 50 == 7);
    let train: Vec<(&str, &[Phone])> = train.into_iter().map(|(_, w)| *w).collect();
    let held_out: Vec<(&str, &[Phone])> = held_out.into_iter().map(|(_, w)| *w).collect();

    let t = Instant::now();
    let aligned = align::align(&train, args.em_iters);
    println!(
        "aligned {} / {} training words in {:.1}s",
        aligned.len(),
        train.len(),
        t.elapsed().as_secs_f32()
    );

    let mut model = G2pModel::train(aligned.iter().map(|w| w.as_slice()), args.g2p_order)?;
    let per_order: Vec<String> = model.grams.iter().map(|g| g.len().to_string()).collect();
    println!(
        "g2p: {} units, order-{} Kneser-Ney, {} n-grams ({} by context length)",
        model.units.len(),
        model.order,
        model.num_ngrams(),
        per_order.join("/")
    );

    if args.g2p_quant_bits > 0 {
        let t = Instant::now();
        model.quantize(args.g2p_quant_bits)?;
        println!(
            "g2p: log-probs and backoff weights quantized to {} bits (a codebook per table) in {:.1}s",
            args.g2p_quant_bits,
            t.elapsed().as_secs_f32()
        );
    }

    let g2p = G2p::new(model);
    evaluate(&g2p, &held_out, &lexicon);
    let model = g2p.into_model();

    let data = Data {
        version: FORMAT_VERSION,
        features,
        lexicon,
        g2p: model,
        translit,
    };
    let bytes = data.to_bytes()?;
    if let Some(dir) = args.out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&args.out, &bytes).map_err(|e| format!("{}: {e}", args.out.display()))?;
    println!(
        "wrote {} ({:.1} MB) in {:.1}s",
        args.out.display(),
        bytes.len() as f64 / 1e6,
        t0.elapsed().as_secs_f32()
    );
    println!("size by part:");
    for (part, size) in data.size_breakdown()? {
        println!(
            "  {part:<16} {size:>10} B {:>5.1}%",
            100.0 * size as f64 / bytes.len() as f64
        );
    }
    Ok(())
}

/// Word accuracy (top-1 matches any dictionary pronunciation) and phone error rate.
fn evaluate(g2p: &G2p, held_out: &[(&str, &[Phone])], lexicon: &Lexicon) {
    let t = Instant::now();
    let (mut correct, mut errors, mut ref_len) = (0usize, 0usize, 0usize);
    for &(word, reference) in held_out {
        let hyp = g2p
            .pronounce(word, 1)
            .into_iter()
            .next()
            .map(|(p, _)| p)
            .unwrap_or_default();
        if lexicon.get(word).is_some_and(|prons| prons.contains(&hyp)) {
            correct += 1;
        }
        errors += edit_distance(reference, &hyp);
        ref_len += reference.len();
    }
    println!(
        "g2p held-out ({} words): word accuracy {:.1}%, phone error rate {:.1}% ({:.1}s)",
        held_out.len(),
        100.0 * correct as f64 / held_out.len() as f64,
        100.0 * errors as f64 / ref_len as f64,
        t.elapsed().as_secs_f32()
    );
    for w in [
        "sux",
        "baddream",
        "timeloop",
        "huridakui",
        "gigamax",
        "kutabireru",
        "disis",
    ] {
        let p = g2p
            .pronounce(w, 1)
            .into_iter()
            .next()
            .map(|(p, _)| p)
            .unwrap_or_default();
        println!("  {w:12} {}", phono_core::phone::fmt_phones(&p));
    }
}

fn edit_distance(a: &[Phone], b: &[Phone]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, y) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(x != y))
                .min(prev[j + 1] + 1)
                .min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}
