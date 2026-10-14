//! Microbenchmarks de codecs; não medem I/O, clientes ou gameplay.
use aetheris_raknet::{
    frame::{Datagram, decode_ack},
    offline::OfflinePacket,
};
use criterion::{Criterion, criterion_group, criterion_main};
use std::{hint::black_box, time::Duration};
fn codecs(c: &mut Criterion) {
    let reliable = [0x84, 2, 0, 0, 0x60, 0, 16, 5, 0, 0, 8, 0, 0, 0, 0xfe, 1];
    let ack = [0xc0, 0, 1, 0, 0, 0, 0, 20, 0, 0];
    let ping = [
        1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 255, 255, 0, 254, 254, 254, 254, 253, 253, 253, 253, 18, 52,
        86, 120,
    ];
    c.bench_function("raknet6/reliable_ordered_decode", |b| {
        b.iter(|| black_box(Datagram::decode(black_box(&reliable)).unwrap()))
    });
    c.bench_function("raknet6/ack_range_decode", |b| {
        b.iter(|| black_box(decode_ack(black_box(&ack)).unwrap()))
    });
    c.bench_function("raknet6/discovery_ping_decode", |b| {
        b.iter(|| black_box(OfflinePacket::decode(black_box(&ping)).unwrap()))
    });
}
criterion_group! {name=benches;config=Criterion::default().sample_size(50).warm_up_time(Duration::from_secs(1)).measurement_time(Duration::from_secs(3));targets=codecs}
criterion_main!(benches);
