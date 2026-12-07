//! Run with cargo run --release -p ffcrate-storage --example benchmark.
use ffcrate_storage::{Durability, Options, Store, Value};
use std::{
    hint::black_box,
    time::{Instant, SystemTime},
};

fn main() -> std::io::Result<()> {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = std::env::temp_dir().join(format!("ffcrate-kv-benchmark-{stamp}"));
    std::fs::create_dir(&directory)?;
    let result = run(&directory);
    std::fs::remove_dir_all(directory)?;
    result
}

fn run(directory: &std::path::Path) -> std::io::Result<()> {
    let path = directory.join("buffered.ffkv");
    let keys: Vec<_> = (0..1000)
        .map(|index| format!("machine/{index}/revision"))
        .collect();
    let mut store = Store::open(&path)?;
    let writes = 100_000;
    let start = Instant::now();
    for index in 0..writes {
        store.set(&keys[index % keys.len()], Value::Integer(index as i64))?;
    }
    println!(
        "Buffered integer writes: {:.1} ns/op ({writes} writes)",
        start.elapsed().as_nanos() as f64 / writes as f64
    );
    store.sync()?;
    let reads = 1_000_000;
    let start = Instant::now();
    for index in 0..reads {
        black_box(store.get(black_box(&keys[index % keys.len()])));
    }
    println!(
        "Hot integer reads: {:.1} ns/op ({reads} reads)",
        start.elapsed().as_nanos() as f64 / reads as f64
    );
    drop(store);
    let start = Instant::now();
    let mut store = Store::open(&path)?;
    println!(
        "Reopen 1000 keys / 100k records: {:.2} ms",
        start.elapsed().as_secs_f64() * 1000.0
    );
    store.compact()?;
    drop(store);
    let start = Instant::now();
    let store = Store::open(&path)?;
    println!(
        "Reopen after compaction: {:.2} ms ({} keys)",
        start.elapsed().as_secs_f64() * 1000.0,
        store.len()
    );
    let mut durable = Store::open_with(
        directory.join("durable.ffkv"),
        Options {
            durability: Durability::Sync,
            ..Options::default()
        },
    )?;
    let mut samples = Vec::with_capacity(300);
    for index in 0..300 {
        let start = Instant::now();
        durable.set("revision", Value::Integer(index))?;
        samples.push(start.elapsed().as_micros());
    }
    samples.sort_unstable();
    println!(
        "Durable integer writes: p50 {} μs, p95 {} μs (300 writes)",
        samples[150], samples[285]
    );
    Ok(())
}
