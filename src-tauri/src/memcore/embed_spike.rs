//! Plan 210 P3, step 3.1: a MEASUREMENT of whether a small sentence-embedding model would make memory search better, and
//! at what cost. This module is test-only (`#[cfg(test)]`): nothing here ships, and the model is not part of the app.
//!
//! Run (needs the model folder, see `NEXUS_EMBED_MODEL_DIR`; add `NEXUS_RECALL_SET` for the owner's blind set):
//! `cargo test --release --lib --features custom-protocol,admin-brain -- embedding_spike --ignored --nocapture`
//!
//! It compares three searches on the same facts and questions: today's (full-text + synonyms), the embedding alone, and
//! the two fused by reciprocal rank (k = 60). It also reports load time, query time and memory with the model loaded and
//! after it is dropped. The verdict (plan 210, 3.1) is made on the owner's blind set, not on the repository's own sets.

use std::path::{Path, PathBuf};
use std::time::Instant;

use super::recall_baseline::{FACTS, HELD_OUT, QUESTIONS};

const MAX_TOKENS: usize = 128;
const RRF_K: f32 = 60.0;

struct Embedder {
    tok: tokenizers::Tokenizer,
    session: ort::session::Session,
}

impl Embedder {
    fn load(dir: &Path) -> Result<Embedder, String> {
        let mut tok = tokenizers::Tokenizer::from_file(dir.join("tokenizer.json")).map_err(|e| format!("tokenizer: {e}"))?;
        tok.with_padding(None);
        tok.with_truncation(Some(tokenizers::TruncationParams { max_length: MAX_TOKENS, ..Default::default() }))
            .map_err(|e| format!("truncation: {e}"))?;
        let mut builder = ort::session::Session::builder().map_err(|e| format!("session builder: {e}"))?.with_intra_threads(2).map_err(|e| format!("threads: {e}"))?;
        // NEXUS_EMBED_LEAN=1: no memory arena and no memory pattern, so what a run takes is given back when it ends
        if std::env::var("NEXUS_EMBED_LEAN").as_deref() == Ok("1") {
            builder = builder
                .with_memory_pattern(false)
                .map_err(|e| format!("pattern: {e}"))?
                .with_execution_providers([ort::ep::CPU::default().with_arena_allocator(false).build()])
                .map_err(|e| format!("providers: {e}"))?;
        }
        let session = builder.commit_from_file(dir.join("model_quantized.onnx")).map_err(|e| format!("model: {e}"))?;
        Ok(Embedder { tok, session })
    }

    /// Unit-length mean-pooled embedding.
    fn embed(&mut self, text: &str) -> Vec<f32> {
        let enc = self.tok.encode(text, true).expect("encode");
        let n = enc.get_ids().len();
        let ids: Vec<i64> = enc.get_ids().iter().map(|v| *v as i64).collect();
        let mask: Vec<i64> = enc.get_attention_mask().iter().map(|v| *v as i64).collect();
        let types: Vec<i64> = enc.get_type_ids().iter().map(|v| *v as i64).collect();
        let t = |v: Vec<i64>| ort::value::Tensor::<i64>::from_array(([1usize, n], v.into_boxed_slice())).expect("tensor");
        let outputs = self
            .session
            .run(ort::inputs!["input_ids" => t(ids), "attention_mask" => t(mask.clone()), "token_type_ids" => t(types)])
            .expect("run");
        let (shape, data) = outputs[0].try_extract_tensor::<f32>().expect("output");
        let dim = *shape.last().expect("shape") as usize;
        let mut pooled = vec![0f32; dim];
        let mut count = 0f32;
        for (i, m) in mask.iter().enumerate() {
            if *m == 1 {
                count += 1.0;
                for d in 0..dim {
                    pooled[d] += data[i * dim + d];
                }
            }
        }
        let norm = pooled.iter().map(|v| (v / count) * (v / count)).sum::<f32>().sqrt().max(1e-9);
        pooled.iter().map(|v| (v / count) / norm).collect()
    }
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn fact_text(key: &str, value: &str) -> String {
    format!("{}: {}", key.replace('_', " "), value)
}

fn rss_mb() -> f64 {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let pid = Pid::from_u32(std::process::id());
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    sys.process(pid).map(|p| p.memory() as f64 / 1_048_576.0).unwrap_or(0.0)
}

fn pct(sorted: &[u128], p: usize) -> u128 {
    sorted.get((sorted.len() * p / 100).min(sorted.len().saturating_sub(1))).copied().unwrap_or(0)
}

/// Fact keys ranked by reciprocal-rank fusion of two ranked lists.
fn fuse(lists: &[&[String]]) -> Vec<String> {
    let mut score: std::collections::HashMap<&str, f32> = std::collections::HashMap::new();
    for list in lists {
        for (rank, key) in list.iter().enumerate() {
            *score.entry(key.as_str()).or_insert(0.0) += 1.0 / (RRF_K + rank as f32 + 1.0);
        }
    }
    let mut out: Vec<(&str, f32)> = score.into_iter().collect();
    out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then(a.0.cmp(b.0)));
    out.into_iter().map(|(k, _)| k.to_string()).collect()
}

struct Corpus {
    name: String,
    facts: Vec<(String, String)>,
    /// (question, key that answers it; None = nothing is stored for it)
    questions: Vec<(String, Option<String>)>,
}

/// A few questions with no stored answer, written by the spike's author (not blind): they only show how the floor behaves.
const NOTHING_STORED: &[&str] = &[
    "what is my passport number",
    "who won the cricket match yesterday",
    "what is the capital of France",
    "when is my dentist appointment",
    "what is my bank account balance",
    "how tall is the Eiffel Tower",
    "which flight am I taking next week",
    "what did I eat for dinner last night",
    "who is my landlord",
    "what is the wifi password at the office",
];

fn corpora() -> Vec<Corpus> {
    let facts: Vec<(String, String)> = FACTS.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let mut dev: Vec<(String, Option<String>)> = QUESTIONS.iter().map(|(q, k, _)| (q.to_string(), Some(k.to_string()))).collect();
    dev.extend(NOTHING_STORED.iter().map(|q| (q.to_string(), None)));
    let held: Vec<(String, Option<String>)> = HELD_OUT.iter().map(|(q, k)| (q.to_string(), Some(k.to_string()))).collect();
    let mut out = vec![
        Corpus { name: "repository dev set (written with the search rules; optimistic)".into(), facts: facts.clone(), questions: dev },
        Corpus { name: "repository held-out set (same author; optimistic)".into(), facts, questions: held },
    ];
    if let Ok(path) = std::env::var("NEXUS_RECALL_SET") {
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("read the blind set")).expect("JSON");
        let facts = doc["facts"]
            .as_array()
            .expect("facts")
            .iter()
            .map(|f| (f[0].as_str().expect("key").to_string(), f[1].as_str().expect("value").to_string()))
            .collect();
        let questions = doc["questions"]
            .as_array()
            .expect("questions")
            .iter()
            .map(|q| (q["q"].as_str().expect("q").to_string(), q["expect"].as_str().map(str::to_string)))
            .collect();
        out.push(Corpus { name: "OWNER'S BLIND SET".into(), facts, questions });
    }
    out
}

fn tmpdir(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("nexus_embed_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    let _ = std::fs::create_dir_all(&p);
    p
}

struct Row {
    cos_answer: Option<f32>,
    cos_best: f32,
    fts: Vec<String>,
    emb: Vec<(String, f32)>,
    expect: Option<String>,
}

fn evaluate(c: &Corpus, emb: &mut Embedder) {
    let d = tmpdir("eval");
    for (k, v) in &c.facts {
        super::mirror_core_fact(&d, k, v);
    }
    let vectors: Vec<(String, Vec<f32>)> = c.facts.iter().map(|(k, v)| (k.clone(), emb.embed(&fact_text(k, v)))).collect();
    let rows: Vec<Row> = c
        .questions
        .iter()
        .map(|(q, expect)| {
            let qv = emb.embed(q);
            let mut ranked: Vec<(String, f32)> = vectors.iter().map(|(k, v)| (k.clone(), cosine(&qv, v))).collect();
            ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            let fts: Vec<String> = super::recall(&d, q, 10).unwrap_or_default().into_iter().map(|(k, _)| k).collect();
            Row {
                cos_answer: expect.as_ref().and_then(|e| ranked.iter().find(|(k, _)| k == e).map(|(_, s)| *s)),
                cos_best: ranked.first().map(|(_, s)| *s).unwrap_or(0.0),
                fts,
                emb: ranked,
                expect: expect.clone(),
            }
        })
        .collect();

    let asked: Vec<&Row> = rows.iter().filter(|r| r.expect.is_some()).collect();
    let nothing: Vec<&Row> = rows.iter().filter(|r| r.expect.is_none()).collect();
    let hit = |list: &[String], row: &Row, n: usize| row.expect.as_ref().is_some_and(|e| list.iter().take(n).any(|k| k == e));
    println!("\n=== {} : {} facts, {} questions with an answer, {} with none ===", c.name, c.facts.len(), asked.len(), nothing.len());
    println!("  today (full text + synonyms):  hit@1 {:>2}/{}   hit@3 {:>2}/{}   finds something for {}/{} unanswerable", asked.iter().filter(|r| hit(&r.fts, r, 1)).count(), asked.len(), asked.iter().filter(|r| hit(&r.fts, r, 3)).count(), asked.len(), nothing.iter().filter(|r| !r.fts.is_empty()).count(), nothing.len());
    for floor in [0.0f32, 0.25, 0.30, 0.35, 0.40, 0.45, 0.50] {
        let emb_list = |r: &Row| -> Vec<String> { r.emb.iter().filter(|(_, s)| *s >= floor).map(|(k, _)| k.clone()).collect() };
        let hybrid = |r: &Row| fuse(&[&r.fts, &emb_list(r)]);
        println!(
            "  floor {floor:.2}  embedding alone: hit@1 {:>2} hit@3 {:>2} | hybrid: hit@1 {:>2} hit@3 {:>2} | something for unanswerable: embedding {}/{} hybrid {}/{}",
            asked.iter().filter(|r| hit(&emb_list(r), r, 1)).count(),
            asked.iter().filter(|r| hit(&emb_list(r), r, 3)).count(),
            asked.iter().filter(|r| hit(&hybrid(r), r, 1)).count(),
            asked.iter().filter(|r| hit(&hybrid(r), r, 3)).count(),
            nothing.iter().filter(|r| !emb_list(r).is_empty()).count(),
            nothing.len(),
            nothing.iter().filter(|r| !hybrid(r).is_empty()).count(),
            nothing.len(),
        );
    }
    let mut ans: Vec<f32> = asked.iter().filter_map(|r| r.cos_answer).collect();
    let mut none: Vec<f32> = nothing.iter().map(|r| r.cos_best).collect();
    ans.sort_by(|a, b| a.partial_cmp(b).unwrap());
    none.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |v: &[f32], p: usize| v.get((v.len() * p / 100).min(v.len().saturating_sub(1))).copied().unwrap_or(f32::NAN);
    println!("  similarity of the RIGHT fact: p10 {:.2}  median {:.2}  | best similarity for UNANSWERABLE questions: median {:.2}  p90 {:.2}  max {:.2}", q(&ans, 10), q(&ans, 50), q(&none, 50), q(&none, 90), none.last().copied().unwrap_or(f32::NAN));
    let mut missed: Vec<String> = Vec::new();
    for (r, (qt, _)) in rows.iter().zip(&c.questions) {
        if r.expect.is_some() && !hit(&fuse(&[&r.fts, &r.emb.iter().filter(|(_, s)| *s >= 0.35).map(|(k, _)| k.clone()).collect::<Vec<_>>()]), r, 3) {
            missed.push(format!("{qt} -> {}", r.expect.clone().unwrap_or_default()));
        }
    }
    for m in missed.iter().take(12) {
        println!("  hybrid (floor 0.35) still misses: {m}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
#[ignore = "a measurement; needs the model folder (NEXUS_EMBED_MODEL_DIR)"]
fn embedding_spike() {
    let dir = PathBuf::from(std::env::var("NEXUS_EMBED_MODEL_DIR").expect("set NEXUS_EMBED_MODEL_DIR to the folder with model_quantized.onnx and tokenizer.json"));
    let before = rss_mb();
    let t = Instant::now();
    let mut emb = Embedder::load(&dir).expect("load");
    let load_ms = t.elapsed().as_millis();
    let first = Instant::now();
    let _ = emb.embed("warm up the first run");
    let first_ms = first.elapsed().as_millis();
    let loaded = rss_mb();

    // query time: embed a question and compare it with 100 fact vectors (what a voice turn would pay)
    let texts: Vec<String> = QUESTIONS.iter().map(|(q, _, _)| q.to_string()).chain(HELD_OUT.iter().map(|(q, _)| q.to_string())).collect();
    let vecs: Vec<Vec<f32>> = (0..100).map(|i| emb.embed(&format!("saved detail number {i}"))).collect();
    let mut micros: Vec<u128> = Vec::new();
    for _ in 0..3 {
        for q in &texts {
            let t = Instant::now();
            let qv = emb.embed(q);
            let best = vecs.iter().map(|v| cosine(&qv, v)).fold(f32::MIN, f32::max);
            std::hint::black_box(best);
            micros.push(t.elapsed().as_micros());
        }
    }
    micros.sort_unstable();
    let during = rss_mb();

    println!(
        "\nMODEL: all-MiniLM-L6-v2, int8 ({} bytes on disk), lean memory mode: {}",
        std::fs::metadata(dir.join("model_quantized.onnx")).map(|m| m.len()).unwrap_or(0),
        std::env::var("NEXUS_EMBED_LEAN").as_deref() == Ok("1")
    );
    println!("  load {load_ms} ms, first run {first_ms} ms");
    println!("  one question embedded + compared with 100 facts: p50 {} us, p95 {} us, max {} us ({} samples)", pct(&micros, 50), pct(&micros, 95), micros.last().copied().unwrap_or(0), micros.len());
    println!("  memory (this test process, MB): before load {before:.0}, model loaded {loaded:.0}, after 360 embeddings {during:.0}");

    for c in corpora() {
        evaluate(&c, &mut emb);
    }

    drop(emb);
    std::thread::sleep(std::time::Duration::from_millis(500));
    println!("\nmemory after dropping the model: {:.0} MB (before load: {before:.0})", rss_mb());
}
