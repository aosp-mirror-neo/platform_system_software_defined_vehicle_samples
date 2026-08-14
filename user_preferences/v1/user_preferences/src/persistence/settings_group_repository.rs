// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use rusqlite::Connection;
use sdv_status_rs::{SdvResult, SdvStatus, SdvStatusCode};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::{Arc, Mutex};
use user_preferences_api::settings_group::SettingsGroupId as SettingsGroupIdProto;

use super::error::convert_rusqlite_error;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SettingsGroup {
    // Should not be set in store operations, this ID is auto generated
    pub id: i64,
    pub name: String,
    pub service_fqin: String,
    pub version: String,
}

impl fmt::Display for SettingsGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.service_fqin, self.name)
    }
}

impl From<SettingsGroup> for SettingsGroupIdProto {
    fn from(value: SettingsGroup) -> Self {
        SettingsGroupIdProto {
            service_fqin: value.service_fqin,
            name: value.name,
            ..Default::default()
        }
    }
}

pub struct SettingsGroupRepository {
    connection: Arc<Mutex<Connection>>,
}

/// Provides access to list of Setting Groups stored in a SQLite database
impl SettingsGroupRepository {
    pub fn new(connection: Arc<Mutex<Connection>>) -> SdvResult<Self> {
        // Create the table if it doesn't exist
        connection
            .lock()
            .unwrap()
            .execute(
                "CREATE TABLE IF NOT EXISTS settings_groups (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT,
                service_fqin TEXT,
                version TEXT,
                UNIQUE(name, service_fqin)
            )",
                [],
            )
            .map_err(convert_rusqlite_error)?;
        Ok(SettingsGroupRepository { connection })
    }

    pub fn get(&self, name: &str, service_fqin: &str) -> SdvResult<SettingsGroup> {
        let connection = self.connection.lock().unwrap();
        let mut stmt = connection
            .prepare("SELECT id, name, service_fqin, version FROM settings_groups WHERE name = ? AND service_fqin = ?")
            .map_err(convert_rusqlite_error)?;
        let mut rows = stmt.query((&name, &service_fqin)).map_err(convert_rusqlite_error)?;

        if let Some(row) = rows.next().map_err(convert_rusqlite_error)? {
            let id = row.get(0).map_err(convert_rusqlite_error)?;
            let name = row.get(1).map_err(convert_rusqlite_error)?;
            let service_fqin = row.get(2).map_err(convert_rusqlite_error)?;
            let version = row.get(3).map_err(convert_rusqlite_error)?;
            Ok(SettingsGroup { id, name, service_fqin, version })
        } else {
            Err(SdvStatus::new(SdvStatusCode::NotFound))
        }
    }

    pub fn list(&self) -> SdvResult<Vec<SettingsGroup>> {
        let connection = self.connection.lock().unwrap();
        let mut stmt = connection
            .prepare("SELECT id, name, service_fqin, version FROM settings_groups")
            .map_err(convert_rusqlite_error)?;
        let mut rows = stmt.query([]).map_err(convert_rusqlite_error)?;

        let mut settings_groups = Vec::new();
        while let Some(row) = rows.next().map_err(convert_rusqlite_error)? {
            let id = row.get(0).map_err(convert_rusqlite_error)?;
            let name = row.get(1).map_err(convert_rusqlite_error)?;
            let service_fqin = row.get(2).map_err(convert_rusqlite_error)?;
            let version = row.get(3).map_err(convert_rusqlite_error)?;
            settings_groups.push(SettingsGroup { id, name, service_fqin, version });
        }
        Ok(settings_groups)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use googletest::assert_that;
    use googletest::prelude::*;

    fn insert_test_group(connection: &Arc<Mutex<Connection>>, group: &SettingsGroup) -> i64 {
        let conn = connection.lock().unwrap();
        conn.execute(
            "INSERT INTO settings_groups (name, service_fqin, version) VALUES (?, ?, ?)",
            (&group.name, &group.service_fqin, &group.version),
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    #[test]
    fn get_existing_settings_group() {
        let connection = Arc::new(Mutex::new(Connection::open_in_memory().unwrap()));
        let settings_group_repository = SettingsGroupRepository::new(connection.clone()).unwrap();

        let settings_group = SettingsGroup {
            name: "test_group".to_string(),
            service_fqin: "com.example.test_service".to_string(),
            version: "1".to_string(),
            id: 0,
        };
        let settings_group_id = insert_test_group(&connection, &settings_group);

        // Retrieve the settings group
        let retrieved_settings_group = settings_group_repository
            .get(&settings_group.name, &settings_group.service_fqin)
            .unwrap();

        assert_eq!(retrieved_settings_group.id, settings_group_id);
        assert_eq!(retrieved_settings_group.name, settings_group.name);
        assert_eq!(retrieved_settings_group.service_fqin, settings_group.service_fqin);
    }

    #[test]
    fn get_non_existing_settings_group_should_return_not_found_error() {
        let connection = Arc::new(Mutex::new(Connection::open_in_memory().unwrap()));
        let settings_group_repository = SettingsGroupRepository::new(connection).unwrap();

        let name = "non_existing_group";
        let service_fqin = "com.example.non_existing_service";

        // Retrieve the settings group (should return None)
        let result = settings_group_repository.get(name, service_fqin);

        assert_that!(result, err(anything()));
        assert_eq!(result.unwrap_err().status_code(), SdvStatusCode::NotFound);
    }

    #[test]
    fn list_existing_settings_groups() {
        let connection = Arc::new(Mutex::new(Connection::open_in_memory().unwrap()));
        let settings_group_repository = SettingsGroupRepository::new(connection.clone()).unwrap();

        let settings_groups = [
            SettingsGroup {
                id: 1,
                name: "group1".to_string(),
                service_fqin: "com.example.group1".to_string(),
                version: "1".to_string(),
            },
            SettingsGroup {
                id: 2,
                name: "group2".to_string(),
                service_fqin: "com.example.group2".to_string(),
                version: "1".to_string(),
            },
        ];

        for settings_group in settings_groups.iter() {
            insert_test_group(&connection, settings_group);
        }

        let retrieved_settings_groups = settings_group_repository.list().unwrap();

        assert_eq!(retrieved_settings_groups.len(), 2);

        // Check the first settings group
        assert_eq!(
            retrieved_settings_groups[0],
            SettingsGroup {
                id: 1,
                name: "group1".to_string(),
                service_fqin: "com.example.group1".to_string(),
                version: "1".to_string(),
            }
        );

        // Check the second settings group
        assert_eq!(
            retrieved_settings_groups[1],
            SettingsGroup {
                id: 2,
                name: "group2".to_string(),
                service_fqin: "com.example.group2".to_string(),
                version: "1".to_string(),
            }
        );
    }
}
