//! Workspace, koleksiyon, klasör ve istekler.

use client_core::language::text;
use client_core::library::{
    Collection, Folder, NodeKind, NodeRef, Placement, RequestItem, SavedRequest, Tree, Workspace,
    WorkspaceContent,
};
use client_core::request::RequestSpec;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use uuid::Uuid;

use crate::database::now_ms;
use crate::spec;
use crate::{Database, StorageError};

const ACTIVE_WORKSPACE: &str = "active_workspace";
/// İlk açılışta oluşturulan workspace'in adı: Türkçe, İngilizce.
pub(crate) const DEFAULT_WORKSPACES: [&str; 2] = ["Varsayılan", "Default"];

fn default_workspace() -> &'static str {
    let [turkish, english] = DEFAULT_WORKSPACES;
    text(turkish, english)
}

pub(crate) fn new_id() -> String {
    Uuid::now_v7().to_string()
}

pub(crate) fn clean_name(name: &str) -> Result<String, StorageError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(StorageError::EmptyName);
    }
    Ok(name.to_owned())
}

impl Database {
    pub fn workspaces(&self) -> Result<Vec<Workspace>, StorageError> {
        self.read(|connection| {
            collect(
                connection,
                "SELECT id, name FROM workspaces ORDER BY sort_order, id",
                [],
                |row| {
                    Ok(Workspace {
                        id: row.get(0)?,
                        name: row.get(1)?,
                    })
                },
            )
        })
    }

    pub fn create_workspace(&self, name: &str) -> Result<Workspace, StorageError> {
        let name = clean_name(name)?;
        self.write(move |connection| insert_workspace(connection, &name))
    }

    pub fn rename_workspace(&self, id: &str, name: &str) -> Result<(), StorageError> {
        let (id, name) = (id.to_owned(), clean_name(name)?);
        self.write(move |connection| {
            changed(
                connection.execute("UPDATE workspaces SET name = ?2 WHERE id = ?1", (id, name))?,
            )
        })
    }

    /// Workspace'i içindeki her şeyle, geçmiş dosyaları dahil siler.
    pub fn delete_workspace(&self, id: &str) -> Result<(), StorageError> {
        let id = id.to_owned();
        self.write(move |connection| {
            let transaction = connection.transaction()?;
            changed(transaction.execute("DELETE FROM workspaces WHERE id = ?1", [id])?)?;
            spec::delete_orphan_secrets(&transaction)?;
            Ok(transaction.commit()?)
        })?;
        self.delete_orphan_bodies()
    }

    /// Son kullanılan workspace; hiç yoksa bir tane oluşturur.
    pub fn active_workspace(&self) -> Result<String, StorageError> {
        let workspaces = self.workspaces()?;
        let stored = self.setting(ACTIVE_WORKSPACE)?;
        if let Some(id) = stored.filter(|id| workspaces.iter().any(|item| item.id == *id)) {
            return Ok(id);
        }
        match workspaces.into_iter().next() {
            Some(first) => Ok(first.id),
            None => Ok(self.create_workspace(default_workspace())?.id),
        }
    }

    /// Workspace'i seçili yapar ve ağacıyla sekmelerini döndürür.
    pub fn open_workspace(&self, id: &str) -> Result<WorkspaceContent, StorageError> {
        let workspace = self
            .workspaces()?
            .into_iter()
            .find(|workspace| workspace.id == id)
            .ok_or(StorageError::NotFound)?;
        let content = WorkspaceContent {
            environment_id: self.active_environment(id)?,
            tree: self.tree(id)?,
            tabs: self.tabs(id)?,
            workspace,
        };
        self.set_setting(ACTIVE_WORKSPACE, id)?;
        Ok(content)
    }

    pub fn tree(&self, workspace_id: &str) -> Result<Tree, StorageError> {
        self.read(|connection| {
            Ok(Tree {
                collections: collect(
                    connection,
                    "SELECT id, name FROM collections WHERE workspace_id = ?1
                     ORDER BY sort_order, id",
                    [workspace_id],
                    |row| {
                        Ok(Collection {
                            id: row.get(0)?,
                            name: row.get(1)?,
                        })
                    },
                )?,
                folders: collect(
                    connection,
                    "SELECT f.id, f.collection_id, f.parent_id, f.name FROM folders f
                     JOIN collections c ON c.id = f.collection_id WHERE c.workspace_id = ?1
                     ORDER BY f.sort_order, f.id",
                    [workspace_id],
                    |row| {
                        Ok(Folder {
                            id: row.get(0)?,
                            collection_id: row.get(1)?,
                            parent_id: row.get(2)?,
                            name: row.get(3)?,
                        })
                    },
                )?,
                requests: collect(
                    connection,
                    "SELECT r.id, r.collection_id, r.folder_id, r.name, r.method, r.url
                     FROM requests r
                     JOIN collections c ON c.id = r.collection_id WHERE c.workspace_id = ?1
                     ORDER BY r.sort_order, r.id",
                    [workspace_id],
                    |row| {
                        Ok(RequestItem {
                            id: row.get(0)?,
                            collection_id: row.get(1)?,
                            folder_id: row.get(2)?,
                            name: row.get(3)?,
                            method: row.get(4)?,
                            url: row.get(5)?,
                        })
                    },
                )?,
            })
        })
    }

    pub fn create_collection(
        &self,
        workspace_id: &str,
        name: &str,
    ) -> Result<String, StorageError> {
        let (workspace_id, name) = (workspace_id.to_owned(), clean_name(name)?);
        self.write(move |connection| insert_collection(connection, &workspace_id, &name))
    }

    pub fn create_folder(&self, place: &Placement, name: &str) -> Result<String, StorageError> {
        let (place, name) = (place.clone(), clean_name(name)?);
        self.write(move |connection| {
            check_placement(connection, &place)?;
            insert_folder(connection, &place, &name)
        })
    }

    pub fn create_request(
        &self,
        place: &Placement,
        name: &str,
        spec: RequestSpec,
    ) -> Result<String, StorageError> {
        let (place, name) = (place.clone(), clean_name(name)?);
        let prepared = spec::prepare(self.vault(), spec)?;
        self.write(move |connection| {
            let transaction = connection.transaction()?;
            check_placement(&transaction, &place)?;
            let id = insert_request(&transaction, &place, &name, &prepared, None)?;
            transaction.commit()?;
            Ok(id)
        })
    }

    pub fn update_request(&self, id: &str, spec: RequestSpec) -> Result<(), StorageError> {
        let id = id.to_owned();
        let prepared = spec::prepare(self.vault(), spec)?;
        self.write(move |connection| {
            let transaction = connection.transaction()?;
            transaction.execute(
                "DELETE FROM secrets WHERE id =
                     (SELECT json_extract(spec_json, '$.secret_id') FROM requests WHERE id = ?1)",
                [&id],
            )?;
            prepared.insert_secret(&transaction)?;
            changed(transaction.execute(
                "UPDATE requests SET method = ?2, url = ?3, spec_json = ?4, updated_at = ?5
                 WHERE id = ?1",
                params![id, prepared.method, prepared.url, prepared.json, now_ms()],
            )?)?;
            Ok(transaction.commit()?)
        })
    }

    pub fn request(&self, id: &str) -> Result<SavedRequest, StorageError> {
        self.read(|connection| {
            let (name, json, docs): (String, String, Option<String>) = connection
                .query_row(
                    "SELECT name, spec_json, docs_json FROM requests WHERE id = ?1",
                    [id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?
                .ok_or(StorageError::NotFound)?;
            let (spec, secrets_lost) = spec::load(connection, self.vault(), &json)?;
            Ok(SavedRequest {
                id: id.to_owned(),
                name,
                spec,
                docs: spec::decode_docs(docs.as_deref()),
                secrets_lost,
            })
        })
    }

    pub fn rename_node(&self, node: &NodeRef, name: &str) -> Result<(), StorageError> {
        let (node, name) = (node.clone(), clean_name(name)?);
        self.write(move |connection| {
            let table = table(node.kind);
            changed(connection.execute(
                &format!("UPDATE {table} SET name = ?2 WHERE id = ?1"),
                (node.id, name),
            )?)
        })
    }

    pub fn delete_node(&self, node: &NodeRef) -> Result<(), StorageError> {
        let node = node.clone();
        self.write(move |connection| {
            let transaction = connection.transaction()?;
            let table = table(node.kind);
            changed(
                transaction.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [node.id])?,
            )?;
            spec::delete_orphan_secrets(&transaction)?;
            Ok(transaction.commit()?)
        })
    }

    /// Koleksiyonu workspace içinde `index` sırasına taşır.
    pub fn move_collection(&self, id: &str, index: usize) -> Result<(), StorageError> {
        let id = id.to_owned();
        self.write(move |connection| {
            let transaction = connection.transaction()?;
            let siblings = ids(
                &transaction,
                "SELECT id FROM collections WHERE id <> ?1 AND workspace_id =
                     (SELECT workspace_id FROM collections WHERE id = ?1)
                 ORDER BY sort_order, id",
                params![id],
            )?;
            reorder(&transaction, NodeKind::Collection, &id, siblings, index)?;
            Ok(transaction.commit()?)
        })
    }

    /// Klasörü veya isteği `place` içinde `index` sırasına taşır.
    ///
    /// `index`, taşınan kayıt çıkarıldıktan sonraki aynı türden kardeşlere göredir.
    pub fn move_node(
        &self,
        node: &NodeRef,
        place: &Placement,
        index: usize,
    ) -> Result<(), StorageError> {
        let (node, place) = (node.clone(), place.clone());
        self.write(move |connection| {
            let transaction = connection.transaction()?;
            check_placement(&transaction, &place)?;
            check_same_workspace(&transaction, &node, &place)?;
            match node.kind {
                NodeKind::Collection => {
                    return Err(StorageError::InvalidMove(text(
                        "Koleksiyon başka bir koleksiyona taşınamaz",
                        "A collection cannot be moved into another collection",
                    )));
                }
                NodeKind::Folder => move_folder(&transaction, &node.id, &place)?,
                NodeKind::Request => {
                    transaction.execute(
                        "UPDATE requests SET collection_id = ?2, folder_id = ?3 WHERE id = ?1",
                        params![node.id, place.collection_id, place.folder_id],
                    )?;
                }
            }
            let (table, parent) = match node.kind {
                NodeKind::Folder => ("folders", "parent_id"),
                _ => ("requests", "folder_id"),
            };
            let siblings = ids(
                &transaction,
                &format!(
                    "SELECT id FROM {table}
                     WHERE id <> ?1 AND collection_id = ?2 AND {parent} IS ?3
                     ORDER BY sort_order, id"
                ),
                params![node.id, place.collection_id, place.folder_id],
            )?;
            reorder(&transaction, node.kind, &node.id, siblings, index)?;
            Ok(transaction.commit()?)
        })
    }
}

fn table(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Collection => "collections",
        NodeKind::Folder => "folders",
        NodeKind::Request => "requests",
    }
}

/// Alt klasörlerin ve isteklerin `collection_id` değerini de günceller.
fn move_folder(
    transaction: &Transaction<'_>,
    id: &str,
    place: &Placement,
) -> Result<(), StorageError> {
    let subtree = ids(
        transaction,
        "WITH RECURSIVE subtree (id) AS (
             SELECT ?1 UNION SELECT f.id FROM folders f JOIN subtree s ON f.parent_id = s.id
         ) SELECT id FROM subtree",
        params![id],
    )?;
    if place
        .folder_id
        .as_ref()
        .is_some_and(|target| subtree.contains(target))
    {
        return Err(StorageError::InvalidMove(text(
            "Klasör kendi içine taşınamaz",
            "A folder cannot be moved into itself",
        )));
    }
    for folder in &subtree {
        transaction.execute(
            "UPDATE folders SET collection_id = ?2 WHERE id = ?1",
            (folder, &place.collection_id),
        )?;
        transaction.execute(
            "UPDATE requests SET collection_id = ?2 WHERE folder_id = ?1",
            (folder, &place.collection_id),
        )?;
    }
    transaction.execute(
        "UPDATE folders SET parent_id = ?2 WHERE id = ?1",
        (id, &place.folder_id),
    )?;
    Ok(())
}

fn reorder(
    transaction: &Transaction<'_>,
    kind: NodeKind,
    id: &str,
    mut siblings: Vec<String>,
    index: usize,
) -> Result<(), StorageError> {
    siblings.insert(index.min(siblings.len()), id.to_owned());
    let sql = format!("UPDATE {} SET sort_order = ?2 WHERE id = ?1", table(kind));
    let mut statement = transaction.prepare(&sql)?;
    for (order, sibling) in siblings.iter().enumerate() {
        changed(statement.execute(params![sibling, order as i64])?)?;
    }
    Ok(())
}

/// Hedef klasörün gerçekten hedef koleksiyonda olduğunu denetler.
fn check_placement(connection: &Connection, place: &Placement) -> Result<(), StorageError> {
    let found: bool = match &place.folder_id {
        Some(folder) => connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM folders WHERE id = ?1 AND collection_id = ?2)",
            (folder, &place.collection_id),
            |row| row.get(0),
        )?,
        None => connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM collections WHERE id = ?1)",
            [&place.collection_id],
            |row| row.get(0),
        )?,
    };
    if found {
        Ok(())
    } else {
        Err(StorageError::NotFound)
    }
}

fn check_same_workspace(
    connection: &Connection,
    node: &NodeRef,
    place: &Placement,
) -> Result<(), StorageError> {
    let column = match node.kind {
        NodeKind::Collection => "id",
        _ => "collection_id",
    };
    let same: Option<bool> = connection
        .query_row(
            &format!(
                "SELECT source.workspace_id = target.workspace_id
                 FROM {} node
                 JOIN collections source ON source.id = node.{column}
                 JOIN collections target ON target.id = ?2
                 WHERE node.id = ?1",
                table(node.kind)
            ),
            (&node.id, &place.collection_id),
            |row| row.get(0),
        )
        .optional()?;
    match same {
        Some(true) => Ok(()),
        Some(false) => Err(StorageError::InvalidMove(text(
            "Kayıt başka bir workspace'e taşınamaz",
            "A record cannot be moved to another workspace",
        ))),
        None => Err(StorageError::NotFound),
    }
}

pub(crate) fn insert_workspace(
    connection: &Connection,
    name: &str,
) -> Result<Workspace, StorageError> {
    let id = new_id();
    connection.execute(
        "INSERT INTO workspaces (id, name, sort_order)
         VALUES (?1, ?2, (SELECT COALESCE(MAX(sort_order), -1) + 1 FROM workspaces))",
        (&id, name),
    )?;
    Ok(Workspace {
        id,
        name: name.to_owned(),
    })
}

pub(crate) fn insert_collection(
    connection: &Connection,
    workspace_id: &str,
    name: &str,
) -> Result<String, StorageError> {
    let id = new_id();
    connection.execute(
        "INSERT INTO collections (id, workspace_id, name, sort_order) VALUES (?1, ?2, ?3,
             (SELECT COALESCE(MAX(sort_order), -1) + 1 FROM collections WHERE workspace_id = ?2))",
        (&id, workspace_id, name),
    )?;
    Ok(id)
}

pub(crate) fn insert_folder(
    connection: &Connection,
    place: &Placement,
    name: &str,
) -> Result<String, StorageError> {
    let id = new_id();
    connection.execute(
        "INSERT INTO folders (id, collection_id, parent_id, name, sort_order)
         VALUES (?1, ?2, ?3, ?4, (SELECT COALESCE(MAX(sort_order), -1) + 1 FROM folders
             WHERE collection_id = ?2 AND parent_id IS ?3))",
        params![id, place.collection_id, place.folder_id, name],
    )?;
    Ok(id)
}

pub(crate) fn insert_request(
    connection: &Connection,
    place: &Placement,
    name: &str,
    prepared: &spec::PreparedSpec,
    docs_json: Option<&str>,
) -> Result<String, StorageError> {
    let id = new_id();
    prepared.insert_secret(connection)?;
    connection.execute(
        "INSERT INTO requests (id, collection_id, folder_id, name, method, url, spec_json,
                               sort_order, created_at, updated_at, docs_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, (SELECT COALESCE(MAX(sort_order), -1) + 1
             FROM requests WHERE collection_id = ?2 AND folder_id IS ?3), ?8, ?8, ?9)",
        params![
            id,
            place.collection_id,
            place.folder_id,
            name,
            prepared.method,
            prepared.url,
            prepared.json,
            now_ms(),
            docs_json
        ],
    )?;
    Ok(id)
}

pub(crate) fn changed(rows: usize) -> Result<(), StorageError> {
    if rows == 0 {
        Err(StorageError::NotFound)
    } else {
        Ok(())
    }
}

fn ids(
    connection: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<String>, StorageError> {
    collect(connection, sql, params, |row| row.get(0))
}

pub(crate) fn collect<T>(
    connection: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
    map: impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>, StorageError> {
    let mut statement = connection.prepare(sql)?;
    let rows = statement.query_map(params, map)?;
    Ok(rows.collect::<Result<_, _>>()?)
}
