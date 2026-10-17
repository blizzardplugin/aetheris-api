use super::*;
/// Leitura ou edição explícita de páginas, sem interpretar JSON ou links.
#[derive(Clone, Debug)]
pub enum BookEdit {
    /// Substitui página existente (índice zero).
    Page(usize, String),
    /// Acrescenta página ao final.
    Add(String),
    /// Acrescenta texto à última página.
    Append(String),
    /// Remove página, conservando pelo menos uma.
    Delete(usize),
    /// Assina e sela definitivamente o documento.
    Sign(String),
}
impl Game {
    /// Lê o livro em mãos com autorização de posse e cópia imutável para hosts nativos.
    pub fn read_book(&self, id: ConnectionId) -> Result<BookDocument, String> {
        let (p, slot) = self.document_player(id)?;
        let item = p.inventory[slot];
        self.dynamics
            .documents
            .books
            .iter()
            .find(|b| {
                b.id == item.properties.book_id && b.revision == item.properties.book_revision
            })
            .cloned()
            .ok_or("segure um livro escrito neste mundo".into())
    }
    /// Cria um documento consumindo exatamente um livro; não inventa IDs 386/387 ausentes do cliente 84.
    pub fn create_book(&mut self, id: ConnectionId) -> Result<u64, String> {
        let (p, slot) = self.document_player(id)?;
        let held = p.inventory[slot];
        if held.identity() != plain(340, 1).identity() {
            return Err("segure um livro sem propriedades".into());
        }
        if self.dynamics.documents.books.len() >= MAX_BOOKS {
            return Err("cota de livros do mundo atingida".into());
        }
        let doc = BookDocument {
            id: self.document_id()?,
            owner: inventory::key(p.identity.as_ref().ok_or("identidade ausente")?),
            author: p.identity.as_ref().expect("validado").name.clone(),
            title: String::new(),
            pages: vec![String::new()],
            signed: false,
            generation: 0,
            revision: 1,
        };
        if !doc.valid() {
            return Err("autor inválido".into());
        }
        let mut next = p.inventory;
        next[slot] = plain(340, 1);
        next[slot].properties.book_id = doc.id;
        next[slot].properties.book_revision = 1;
        if held.count > 1
            && !containers::insert(
                &mut next,
                ItemStack {
                    count: held.count - 1,
                    ..held
                },
            )
        {
            return Err("sem espaço para separar o livro".into());
        }
        self.document_commit(id, next)?;
        let result = doc.id;
        self.dynamics.documents.books.push(doc);
        self.dynamics.dirty = true;
        Ok(result)
    }
    /// Edita apenas a revisão em mãos, do mesmo autor, antes da assinatura; plugins podem vetar o lote.
    pub fn edit_book(
        &mut self,
        id: ConnectionId,
        expected_revision: u32,
        edit: BookEdit,
    ) -> Result<(), String> {
        let mut doc = self.read_book(id)?;
        let (p, slot) = self.document_player(id)?;
        if doc.signed
            || doc.owner != inventory::key(p.identity.as_ref().ok_or("identidade ausente")?)
            || doc.revision != expected_revision
        {
            return Err("livro assinado, autor diferente ou revisão obsoleta".into());
        }
        match edit {
            BookEdit::Page(page, text) => {
                *doc.pages.get_mut(page).ok_or("página inexistente")? = text;
            }
            BookEdit::Add(text) => doc.pages.push(text),
            BookEdit::Append(text) => doc.pages.last_mut().expect("validado").push_str(&text),
            BookEdit::Delete(page) => {
                if doc.pages.len() == 1 || page >= doc.pages.len() {
                    return Err("conserve ao menos uma página".into());
                }
                doc.pages.remove(page);
            }
            BookEdit::Sign(title) => {
                doc.title = title;
                doc.signed = true;
            }
        }
        doc.revision = doc.revision.checked_add(1).ok_or("revisões esgotadas")?;
        if !doc.valid()
            || self
                .dynamics
                .documents
                .books
                .iter()
                .filter(|b| b.id != doc.id)
                .flat_map(|b| &b.pages)
                .map(String::len)
                .sum::<usize>()
                + doc.pages.iter().map(String::len).sum::<usize>()
                > 4 * 1024 * 1024
        {
            return Err("limite de páginas, texto ou título excedido".into());
        }
        let mut next = p.inventory;
        next[slot].properties.book_revision = doc.revision;
        if doc.signed {
            next[slot].name = [0; 32];
            next[slot].name[..doc.title.len()].copy_from_slice(doc.title.as_bytes());
        }
        self.document_commit(id, next)?;
        let book_id = doc.id;
        *self
            .dynamics
            .documents
            .books
            .iter_mut()
            .find(|b| b.id == book_id)
            .expect("validado") = doc;
        self.dynamics.dirty = true;
        Ok(())
    }
    /// Copia um livro assinado para novo documento, consumindo um livro vazio mesmo em criativo.
    pub fn copy_book(&mut self, id: ConnectionId) -> Result<u64, String> {
        let mut doc = self.read_book(id)?;
        if !doc.signed || doc.generation >= 2 {
            return Err("assine o original; cópia de cópia não pode ser copiada".into());
        }
        if self.dynamics.documents.books.len() >= MAX_BOOKS {
            return Err("cota de livros atingida".into());
        }
        let (p, slot) = self.document_player(id)?;
        let mut next = p.inventory;
        if !take_plain(&mut next, 340, 1) {
            return Err("falta um livro vazio".into());
        }
        doc.id = self.document_id()?;
        doc.generation += 1;
        doc.revision = 1;
        let mut copy = next[slot];
        copy.properties.book_id = doc.id;
        copy.properties.book_revision = 1;
        if !containers::insert(&mut next, copy) {
            return Err("inventário cheio".into());
        }
        // A validação agregada precede qualquer gasto.
        if self
            .dynamics
            .documents
            .books
            .iter()
            .flat_map(|b| &b.pages)
            .map(String::len)
            .sum::<usize>()
            + doc.pages.iter().map(String::len).sum::<usize>()
            > 4 * 1024 * 1024
        {
            return Err("cota de texto atingida".into());
        }
        self.document_commit(id, next)?;
        let result = doc.id;
        self.dynamics.documents.books.push(doc);
        self.dynamics.dirty = true;
        Ok(result)
    }
    pub(crate) fn book_command(
        &mut self,
        id: ConnectionId,
        args: &[String],
    ) -> Result<String, String> {
        let op = args.first().map(String::as_str).unwrap_or("read");
        if op == "new" && args.len() == 1 {
            let id = self.create_book(id)?;
            return Ok(format!(
                "Livro {id} criado; /book page 1 texto; /book sign título"
            ));
        }
        if op == "copy" && args.len() == 1 {
            return self.copy_book(id).map(|id| format!("Cópia {id} criada"));
        }
        let book = self.read_book(id)?;
        if op == "read" && args.len() <= 2 {
            let page = args
                .get(1)
                .map_or(Ok(1), |s| s.parse::<usize>().map_err(|_| "página inválida"))?;
            let text = book
                .pages
                .get(page.checked_sub(1).ok_or("página inválida")?)
                .ok_or("página inexistente")?;
            let header = format!(
                "{} — {} | {}/{} | {}",
                if book.signed {
                    book.title.as_str()
                } else {
                    "Rascunho"
                },
                book.author,
                page,
                book.pages.len(),
                if book.signed { "assinado" } else { "editável" }
            );
            self.document_text(id, text);
            return Ok(header);
        }
        let text = |start| {
            args.get(start..)
                .map(|a| a.join(" "))
                .filter(|s| !s.is_empty())
                .ok_or("informe o texto")
        };
        let edit=match op {
            "page" if args.len()>=3=>BookEdit::Page(args[1].parse::<usize>().ok().and_then(|p|p.checked_sub(1)).ok_or("página inválida")?,text(2)?),
            "add"=>BookEdit::Add(text(1)?),"append"=>BookEdit::Append(text(1)?),
            "delete" if args.len()==2=>BookEdit::Delete(args[1].parse::<usize>().ok().and_then(|p|p.checked_sub(1)).ok_or("página inválida")?),
            "sign"=>BookEdit::Sign(text(1)?),
            _=>return Err("/book new|read [página]|page N texto|add texto|append texto|delete N|sign título|copy".into()),
        };
        self.edit_book(id, book.revision, edit)?;
        Ok("Livro salvo".into())
    }
    pub(super) fn document_text(&mut self, id: ConnectionId, text: &str) {
        // Até quatro pacotes por página; divisão apenas em fronteiras UTF-8 válidas.
        let mut start = 0;
        while start < text.len() {
            let mut end = (start + 300).min(text.len());
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            if let Ok(packet) = game::text(&text[start..end]) {
                self.send_checked(id, packet);
            }
            start = end;
        }
    }
}
