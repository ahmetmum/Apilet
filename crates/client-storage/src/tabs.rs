use client_core::library::{RestoredTab, TabState};
use rusqlite::params;

use crate::library::collect;
use crate::spec;
use crate::{Database, StorageError};

impl Database {
    /// Workspace'in bütün sekmelerini verilen listeyle değiştirir.
    pub fn save_tabs(&self, workspace_id: &str, tabs: Vec<TabState>) -> Result<(), StorageError> {
        let workspace_id = workspace_id.to_owned();
        let tabs = tabs
            .into_iter()
            .map(|tab| {
                let draft = tab
                    .draft
                    .map(|draft| spec::prepare(self.vault(), draft))
                    .transpose()?;
                Ok((tab.id, tab.request_id, tab.active, draft))
            })
            .collect::<Result<Vec<_>, StorageError>>()?;
        self.write(move |connection| {
            let transaction = connection.transaction()?;
            transaction.execute(
                "DELETE FROM secrets WHERE id IN
                     (SELECT json_extract(draft_json, '$.secret_id') FROM tabs
                      WHERE workspace_id = ?1)",
                [&workspace_id],
            )?;
            transaction.execute("DELETE FROM tabs WHERE workspace_id = ?1", [&workspace_id])?;
            for (order, (id, request_id, active, draft)) in tabs.iter().enumerate() {
                if let Some(draft) = draft {
                    draft.insert_secret(&transaction)?;
                }
                // İstek bu arada silinmişse sekme bağsız kalır, taslak kaybolmaz.
                transaction.execute(
                    "INSERT INTO tabs (id, workspace_id, request_id, draft_json, is_active,
                                       sort_order)
                     VALUES (?1, ?2, (SELECT id FROM requests WHERE id = ?3), ?4, ?5, ?6)",
                    params![
                        id,
                        workspace_id,
                        request_id,
                        draft.as_ref().map(|draft| &draft.json),
                        active,
                        order as i64
                    ],
                )?;
            }
            Ok(transaction.commit()?)
        })
    }

    pub(crate) fn tabs(&self, workspace_id: &str) -> Result<Vec<RestoredTab>, StorageError> {
        type Row = (String, Option<String>, Option<String>, bool);
        let rows: Vec<Row> = self.read(|connection| {
            collect(
                connection,
                "SELECT id, request_id, draft_json, is_active FROM tabs WHERE workspace_id = ?1
                 ORDER BY sort_order",
                [workspace_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
        })?;
        let mut tabs = Vec::with_capacity(rows.len());
        for (id, request_id, draft_json, active) in rows {
            let saved = request_id.map(|id| self.request(&id)).transpose()?;
            let draft = draft_json
                .map(|json| self.read(|connection| spec::load(connection, self.vault(), &json)))
                .transpose()?;
            // İsteği silinmiş, taslağı da olmayan sekmede gösterilecek bir şey yoktur.
            if saved.is_none() && draft.is_none() {
                continue;
            }
            let secrets_lost = draft.as_ref().map_or_else(
                || saved.as_ref().is_some_and(|saved| saved.secrets_lost),
                |(_, lost)| *lost,
            );
            tabs.push(RestoredTab {
                id,
                saved,
                draft: draft.map(|(spec, _)| spec),
                active,
                secrets_lost,
            });
        }
        Ok(tabs)
    }
}
