//! Saúde decimal determinística; cada unidade representa 1/10000 de ponto.
/// Escala compartilhada por saúde, absorção e persistência.
pub const SCALE: u32 = 10000;
/// Valor canônico: inteiro arredondado para cima menos o resto.
pub fn units(whole: u8, debt: u16) -> u32 {
    (u32::from(whole) * SCALE).saturating_sub(u32::from(debt))
}
/// Converte unidades limitadas ao intervalo dos mobs legados.
pub fn split(value: u32) -> (u8, u16) {
    let value = value.min(200 * SCALE);
    let whole = value.div_ceil(SCALE);
    (whole as u8, (whole * SCALE - value) as u16)
}
/// Fronteira de entrada: NaN, infinito e valores negativos são recusados.
pub fn quantize(value: f32) -> Option<u32> {
    (value.is_finite() && (0.0..=200.0).contains(&value))
        .then(|| (f64::from(value) * f64::from(SCALE) + 0.5) as u32)
}
/// Representação enviada nos atributos e snapshots da API.
pub fn value(whole: u8, debt: u16) -> f32 {
    units(whole, debt) as f32 / SCALE as f32
}
/// Validade canônica, inclusive morte sem resto pendente.
pub fn valid(whole: u8, debt: u16) -> bool {
    debt < SCALE as u16 && (whole > 0 || debt == 0)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn four_decimal_health_has_no_repeated_hit_drift() {
        let (mut whole, mut debt) = (20, 0);
        for _ in 0..160 {
            (whole, debt) = split(units(whole, debt).saturating_sub(quantize(0.125).unwrap()));
        }
        assert_eq!((whole, debt), (0, 0));
        assert_eq!(quantize(1.25), Some(12500));
        assert_eq!(split(1), (1, 9999));
        assert!(!valid(0, 1));
        assert!(!valid(10, 10000));
    }
}
