//! CraftingData 0x2f / CraftingEvent 0x30, campos BE fixos e UUID binário de 16 bytes.
use super::*;

/// Receita sem NBT anunciada pelo servidor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CraftingRecipe {
    /// Identificador estável no livro enviado nesta sessão.
    pub uuid: [u8; 16],
    /// Largura 1..3; zero indica shapeless.
    pub width: u8,
    /// Altura 1..3; zero acompanha shapeless.
    pub height: u8,
    /// Grade compacta row-major ou lista de ingredientes shapeless, máximo nove.
    pub input: Vec<ItemStack>,
    /// Resultado único com quantidade determinada pelo servidor.
    pub output: ItemStack,
}
/// CraftingEvent não aplica mutações durante o parsing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CraftingEvent {
    /// Janela declarada pelo cliente.
    pub window: u8,
    /// Tipo de receita; não concede acesso a bancada/bigorna.
    pub kind: u32,
    /// UUID da receita anunciada.
    pub uuid: [u8; 16],
    /// Grade/lista histórica; até nove slots neste contrato.
    pub input: Vec<ItemStack>,
    /// Resultado proposto, no máximo um.
    pub output: Vec<ItemStack>,
}
pub(super) fn read_event(r: &mut Reader<'_>) -> Result<CraftingEvent, ProtocolError> {
    let window = r.u8()?;
    let kind = r.be32()?;
    let uuid = r.take(16)?.try_into().expect("UUID");
    let count = r.be32()? as usize;
    if count > 9 {
        return Err(DecodeError::Limit.into());
    }
    let mut input = Vec::with_capacity(count);
    for _ in 0..count {
        input.push(read_item(r)?);
    }
    let count = r.be32()? as usize;
    if count > 1 {
        return Err(DecodeError::Limit.into());
    }
    let mut output = Vec::with_capacity(count);
    for _ in 0..count {
        output.push(read_item(r)?);
    }
    Ok(CraftingEvent {
        window,
        kind,
        uuid,
        input,
        output,
    })
}
/// Livro limitado com entradas shaped/shapeless e substituição explícita das receitas do cliente.
pub fn crafting_data(recipes: &[CraftingRecipe]) -> Result<Vec<u8>, ProtocolError> {
    if recipes.len() > 256 {
        return Err(DecodeError::Limit.into());
    }
    let mut out = vec![0x2f];
    out.extend((recipes.len() as u32).to_be_bytes());
    for recipe in recipes {
        let shapeless = recipe.width == 0 && recipe.height == 0;
        if recipe.input.is_empty()
            || recipe.input.len() > 9
            || (!shapeless
                && (!(1..=3).contains(&recipe.width)
                    || !(1..=3).contains(&recipe.height)
                    || recipe.input.len()
                        != usize::from(recipe.width) * usize::from(recipe.height)))
            || recipe.output.id == 0
            || recipe.output.id > 511
            || !(1..=64).contains(&recipe.output.count)
            || recipe
                .input
                .iter()
                .any(|item| item.id > 511 || (item.id != 0 && item.count != 1))
        {
            return Err(DecodeError::Invalid.into());
        }
        let mut payload = Vec::with_capacity(120);
        if shapeless {
            payload.extend((recipe.input.len() as u32).to_be_bytes());
        } else {
            payload.extend(u32::from(recipe.width).to_be_bytes());
            payload.extend(u32::from(recipe.height).to_be_bytes());
        }
        for item in &recipe.input {
            put_item(&mut payload, *item);
        }
        payload.extend(1u32.to_be_bytes());
        put_item(&mut payload, recipe.output);
        payload.extend(recipe.uuid);
        out.extend(u32::from(!shapeless).to_be_bytes());
        out.extend((payload.len() as u32).to_be_bytes());
        out.extend(payload);
    }
    out.push(1);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn historical_fixed_width_fixture_and_truncated_oversized_events() {
        let mut event = vec![0x30, 0];
        event.extend(0u32.to_be_bytes());
        event.extend([0x42; 16]);
        event.extend(1u32.to_be_bytes());
        put_item(
            &mut event,
            ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 17,
                count: 1,
                data: 0,
            },
        );
        event.extend(1u32.to_be_bytes());
        put_item(
            &mut event,
            ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 5,
                count: 4,
                data: 0,
            },
        );
        let ClientPacket::Craft(decoded) = decode(&event).unwrap() else {
            panic!("craft esperado")
        };
        assert_eq!(decoded.uuid, [0x42; 16]);
        assert_eq!(decoded.output[0].count, 4);
        for end in 1..event.len() {
            assert!(decode(&event[..end]).is_err());
        }
        event.push(0);
        assert!(decode(&event).is_err());
        event.pop();
        event[22..26].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(decode(&event).is_err());
    }
    #[test]
    fn book_encodes_lengths_clean_flag_and_bounded_entries() {
        let recipe = CraftingRecipe {
            uuid: [0x42; 16],
            width: 0,
            height: 0,
            input: vec![ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 17,
                count: 1,
                data: 0,
            }],
            output: ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 5,
                count: 4,
                data: 0,
            },
        };
        let bytes = crafting_data(std::slice::from_ref(&recipe)).unwrap();
        assert_eq!(&bytes[..9], &[0x2f, 0, 0, 0, 1, 0, 0, 0, 0]);
        assert_eq!(u32::from_be_bytes(bytes[9..13].try_into().unwrap()), 38);
        assert_eq!(&bytes[bytes.len() - 17..bytes.len() - 1], &[0x42; 16]);
        assert_eq!(bytes.last(), Some(&1));
        assert!(crafting_data(&vec![recipe; 257]).is_err());
    }
}
