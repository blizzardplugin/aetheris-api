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
    /// Resultado principal com quantidade determinada pelo servidor.
    pub output: ItemStack,
    /// Returned containers or additional results, authoritative and bounded.
    pub extra_outputs: Vec<ItemStack>,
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
    /// Resultados propostos, no máximo quatro (incluindo recipientes devolvidos).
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
    if count > 4 {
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
/// Limite combinado de receitas de crafting e fornalha por livro.
pub const MAX_CRAFTING_RECIPES: usize = 1024;
/// Historical furnace entry; None metadata uses entry type two, exact metadata type three.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FurnaceRecipe {
    /// Input numeric ID.
    pub input: u16,
    /// Exact metadata, or any valid variant of this ID.
    pub data: Option<u16>,
    /// Single smelt result.
    pub output: ItemStack,
}
/// Compatibility wrapper for a crafting-only book.
pub fn crafting_data(recipes: &[CraftingRecipe]) -> Result<Vec<u8>, ProtocolError> {
    crafting_data_with_furnaces(recipes, &[])
}
/// Bounded complete book, including the historical furnace entry types.
pub fn crafting_data_with_furnaces(
    recipes: &[CraftingRecipe],
    furnaces: &[FurnaceRecipe],
) -> Result<Vec<u8>, ProtocolError> {
    if recipes.len() + furnaces.len() > MAX_CRAFTING_RECIPES {
        return Err(DecodeError::Limit.into());
    }
    let mut out = vec![0x2f];
    out.extend(((recipes.len() + furnaces.len()) as u32).to_be_bytes());
    for recipe in recipes {
        let shapeless = recipe.width == 0 && recipe.height == 0;
        if recipe.input.is_empty()
            || recipe.input.len() > 9
            || (!shapeless
                && (!(1..=3).contains(&recipe.width)
                    || !(1..=3).contains(&recipe.height)
                    || recipe.input.len()
                        != usize::from(recipe.width) * usize::from(recipe.height)))
            || recipe.extra_outputs.len() > 3
            || recipe
                .extra_outputs
                .iter()
                .any(|i| i.id == 0 || i.id > 511 || !(1..=64).contains(&i.count))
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
        payload.extend((1 + recipe.extra_outputs.len() as u32).to_be_bytes());
        put_item(&mut payload, recipe.output);
        for item in &recipe.extra_outputs {
            put_item(&mut payload, *item);
        }
        payload.extend(recipe.uuid);
        out.extend(u32::from(!shapeless).to_be_bytes());
        out.extend((payload.len() as u32).to_be_bytes());
        out.extend(payload);
    }
    for recipe in furnaces {
        if recipe.input == 0
            || recipe.input > 511
            || recipe.output.id == 0
            || recipe.output.id > 511
            || recipe.output.count != 1
        {
            return Err(DecodeError::Invalid.into());
        }
        let mut payload = Vec::new();
        payload.extend(if let Some(data) = recipe.data {
            ((u32::from(recipe.input) << 16) | u32::from(data)).to_be_bytes()
        } else {
            u32::from(recipe.input).to_be_bytes()
        });
        put_item(&mut payload, recipe.output);
        out.extend(if recipe.data.is_some() { 3u32 } else { 2u32 }.to_be_bytes());
        out.extend((payload.len() as u32).to_be_bytes());
        out.extend(payload);
    }
    if out.len() > crate::MAX_DECOMPRESSED {
        return Err(DecodeError::Limit.into());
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
            extra_outputs: vec![],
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
        assert!(crafting_data(&vec![recipe; MAX_CRAFTING_RECIPES + 1]).is_err());
    }
    #[test]
    fn furnace_entries_use_historical_id_metadata_packing_and_no_uuid() {
        let output = ItemStack {
            id: 263,
            count: 1,
            data: 1,
            ..Default::default()
        };
        let encoded = crafting_data_with_furnaces(
            &[],
            &[
                FurnaceRecipe {
                    input: 17,
                    data: None,
                    output,
                },
                FurnaceRecipe {
                    input: 349,
                    data: Some(1),
                    output: ItemStack {
                        id: 350,
                        data: 1,
                        ..output
                    },
                },
            ],
        )
        .unwrap();
        let mut expected = vec![0x2f];
        expected.extend(2u32.to_be_bytes());
        for (kind, input, id) in [(2u32, 17u32, 263u16), (3, (349u32 << 16) | 1, 350)] {
            expected.extend(kind.to_be_bytes());
            expected.extend(11u32.to_be_bytes());
            expected.extend(input.to_be_bytes());
            expected.extend(id.to_be_bytes());
            expected.extend([1, 0, 1, 0, 0]); // count, BE data, LE empty NBT
        }
        expected.push(1);
        assert_eq!(encoded, expected);
        let bad = FurnaceRecipe {
            input: 0,
            data: None,
            output,
        };
        assert!(crafting_data_with_furnaces(&[], &[bad]).is_err());
        assert!(
            crafting_data_with_furnaces(
                &[],
                &vec![
                    FurnaceRecipe {
                        input: 17,
                        data: None,
                        output
                    };
                    MAX_CRAFTING_RECIPES + 1
                ]
            )
            .is_err()
        );
    }
    #[test]
    fn multiple_results_are_bounded_and_truncation_never_decodes() {
        let primary = ItemStack {
            id: 354,
            count: 1,
            ..Default::default()
        };
        let buckets = ItemStack {
            id: 325,
            count: 3,
            ..Default::default()
        };
        let recipe = CraftingRecipe {
            uuid: [7; 16],
            width: 0,
            height: 0,
            input: vec![ItemStack {
                id: 325,
                count: 1,
                data: 1,
                ..Default::default()
            }],
            output: primary,
            extra_outputs: vec![buckets],
        };
        let book = crafting_data(std::slice::from_ref(&recipe)).unwrap();
        // packet header + entry header + ingredient count + milk slot
        assert_eq!(&book[24..28], &2u32.to_be_bytes());
        let mut event = vec![0x30, 0];
        event.extend(0u32.to_be_bytes());
        event.extend(recipe.uuid);
        event.extend(1u32.to_be_bytes());
        put_item(&mut event, recipe.input[0]);
        event.extend(2u32.to_be_bytes());
        put_item(&mut event, primary);
        put_item(&mut event, buckets);
        let ClientPacket::Craft(decoded) = decode(&event).unwrap() else {
            panic!("craft");
        };
        assert_eq!(decoded.output, vec![primary, buckets]);
        for end in 1..event.len() {
            assert!(decode(&event[..end]).is_err());
        }
        event[33..37].copy_from_slice(&5u32.to_be_bytes());
        assert!(decode(&event).is_err());
        let mut bad = recipe;
        bad.extra_outputs = vec![buckets; 4];
        assert!(crafting_data(&[bad]).is_err());
    }
}
