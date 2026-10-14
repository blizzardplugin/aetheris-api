//! Corpus determinístico de mutações: parsing não pode entrar em panic ou ler fora da entrada.
use aetheris_protocol::{decode_batch, decode_login};
use aetheris_raknet::{
    frame::{Datagram, decode_ack},
    offline::OfflinePacket,
};

#[test]
fn bounded_randomized_parser_corpus() {
    let corpus = [
        vec![0x84, 2, 0, 0, 0x60, 0, 16, 5, 0, 0, 8, 0, 0, 0, 0xfe, 1],
        vec![0xc0, 0, 1, 1, 0, 0, 0],
        vec![
            1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 0, 254, 254, 254, 254, 253, 253, 253, 253, 18,
            52, 86, 120,
        ],
        vec![
            6, 0, 0, 0, 15, 120, 156, 99, 96, 96, 96, 101, 98, 0, 2, 0, 0, 49, 0, 8,
        ],
    ];
    let mut seed = 0x000A_E7E0_1510_u64;
    for i in 0..12000 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let mut bytes = corpus[i % corpus.len()].clone();
        let pos = (seed as usize) % bytes.len();
        bytes[pos] = (seed >> 32) as u8;
        if i % 3 == 0 {
            bytes.truncate(pos);
        }
        if i % 7 == 0 {
            bytes.resize((seed as usize) % 1600, (seed >> 48) as u8);
        }
        let _ = Datagram::decode(&bytes);
        let _ = decode_ack(&bytes);
        let _ = OfflinePacket::decode(&bytes);
        let _ = decode_batch(&bytes);
        let _ = decode_login(&bytes);
    }
}
