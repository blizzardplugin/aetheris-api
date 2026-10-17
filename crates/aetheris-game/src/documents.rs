//! Livros pelo chat histórico e mapas nativos; todos os commits pertencem ao proprietário da simulação.
use super::*;
use aetheris_storage::{BookDocument, MAX_BOOKS, MAX_MAPS, MapDocument};
fn plain(id: u16, count: u8) -> ItemStack {
    ItemStack {
        id,
        count,
        ..Default::default()
    }
}
fn take_plain(slots: &mut [ItemStack; 36], id: u16, mut count: u8) -> bool {
    for slot in slots {
        if slot.identity() == plain(id, 1).identity() {
            let take = count.min(slot.count);
            slot.count -= take;
            count -= take;
            if slot.count == 0 {
                *slot = ItemStack::default();
            }
            if count == 0 {
                return true;
            }
        }
    }
    false
}
impl Game {
    // UUIDs long positivos evitam reutilizar a textura em cache ao trocar de mundo.
    fn document_id(&self) -> Result<u64, String> {
        for _ in 0..64 {
            let id = random::next() & i64::MAX as u64;
            if id != 0
                && !self.dynamics.documents.books.iter().any(|b| b.id == id)
                && !self.dynamics.documents.maps.iter().any(|m| m.id == id)
            {
                return Ok(id);
            }
        }
        Err("não foi possível reservar UUID do documento".into())
    }
    fn document_player(&self, id: ConnectionId) -> Result<(&Player, usize), String> {
        let p = self.players.get(&id).ok_or("jogador ausente")?;
        if p.phase != Phase::Spawned
            || p.vitals.health == 0
            || p.container.is_some()
            || p.transfer.is_some()
        {
            return Err("feche a interface e aguarde o inventário".into());
        }
        let slot = p.hotbar[p.selected].ok_or("segure o item na mão")? as usize;
        Ok((p, slot))
    }
    fn document_commit(&mut self, id: ConnectionId, next: [ItemStack; 36]) -> Result<(), String> {
        let changes = transactions::differences(&self.players[&id].inventory, &next);
        if next.iter().any(|i| !catalog::allowed(*i)) {
            return Err("item inválido".into());
        }
        for batch in changes.chunks(aetheris_plugin_api::MAX_INVENTORY_CHANGES) {
            if !self.authorize_inventory(
                id,
                aetheris_plugin_api::InventoryAction::Administrative,
                batch,
            ) {
                return Err("alteração cancelada por plugin".into());
            }
        }
        self.players.get_mut(&id).expect("validado").inventory = next;
        self.checkpoint_inventory(id);
        self.resync_inventory(id);
        let p = &self.players[&id];
        self.broadcast_others(
            id,
            game::equipment(id.0, p.held_item(), p.hotbar[p.selected], p.selected as u8),
        );
        Ok(())
    }
}
impl Game {
    pub(super) fn item_info(&self, id: ConnectionId) -> Result<String, String> {
        let (p, slot) = self.document_player(id)?;
        let item = p.inventory[slot];
        let props = item.properties;
        Ok(format!(
            "Item {}:{} ×{} | cor {:?} | inquebrável {} | mapa {} | livro {} revisão {} | lore: {} | CanDestroy {:?} | CanPlaceOn {:?}",
            item.id,
            item.data,
            item.count,
            props.color,
            props.unbreakable,
            props.map_id,
            props.book_id,
            props.book_revision,
            props.lore_text().unwrap_or(""),
            props.can_destroy,
            props.can_place_on
        ))
    }
    pub(super) fn item_property(
        &mut self,
        id: ConnectionId,
        args: &[String],
    ) -> Result<String, String> {
        let (p, slot) = self.document_player(id)?;
        let mut next = p.inventory;
        let props = &mut next[slot].properties;
        match args.first().map(String::as_str){
            Some("lore")=>{if !props.set_lore(&args[1..].join(" ").replace("\\n","\n")){return Err("lore inválido: 256 bytes e 16 linhas".into());}},
            Some("color") if args.len()==2=>{props.color=if args[1]=="clear"{None}else{Some(u32::from_str_radix(args[1].trim_start_matches('#'),16).map_err(|_|"use RRGGBB")?)};},
            Some("unbreakable") if args.len()==2=>{props.unbreakable=args[1].parse::<bool>().map_err(|_|"use true ou false")?;},
            Some("can-destroy"|"can-place-on") if args.len()<=9=>{let mut list=[0;8];for (i,name) in args[1..].iter().enumerate(){list[i]=aetheris_items::block_id(name).ok_or("bloco desconhecido")?;}list[..args.len()-1].sort_unstable();if args[0]=="can-destroy"{props.can_destroy=list;}else{props.can_place_on=list;}},
            _=>return Err("/itemproperty lore texto|color RRGGBB/clear|unbreakable true/false|can-destroy blocos|can-place-on blocos".into()),
        }
        self.document_commit(id, next)?;
        Ok("Propriedade salva".into())
    }
}

mod books;
mod frames;
mod maps;
pub use books::BookEdit;
pub(super) use frames::frame_support;
#[cfg(test)]
mod tests;
