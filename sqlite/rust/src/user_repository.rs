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

//! A basic UserRepository sample struct for creating and listing users stored in an SQLite
//! database.
//!
//! NOT FOR PRODUCTION USE

use anyhow::Result;
use rusqlite::{Connection, Error};
use std::sync::{Arc, Mutex};

// derive Debug for printing
// derive PartialEq and Clone is for equality checks in tests
#[derive(Debug, PartialEq, Clone)]
pub struct User {
    pub id: i32,
    pub name: String,
}

/// Provides to access to user data stored in a SQLite database
pub struct UserRepository {
    connection: Arc<Mutex<Connection>>,
}

impl UserRepository {
    pub fn new(connection: Arc<Mutex<Connection>>) -> Result<Self, Error> {
        connection.lock().unwrap().execute(
            "CREATE TABLE IF NOT EXISTS users (
                id INTEGER PRIMARY KEY,
                name TEXT
            )",
            [],
        )?;
        Ok(UserRepository { connection })
    }

    /// Adds a new `user` to the database.
    ///
    /// Returns Ok(True) the passed user object was inserted
    /// Returns Ok(False) if a user with the same id already exists, and no insertion took place
    pub fn add_user(&self, user: &User) -> Result<bool, Error> {
        let connection = self.connection.lock().unwrap();
        let changes = connection.execute(
            "INSERT INTO users (id, name) VALUES (?, ?) ON CONFLICT(id) DO NOTHING",
            (&user.id, &user.name),
        )?;

        Ok(changes > 0)
    }

    pub fn list(&self) -> Result<Vec<User>, Error> {
        let connection = self.connection.lock().unwrap();
        let mut stmt = connection.prepare("SELECT id, name FROM users")?;
        let mut rows = stmt.query([])?;

        let mut users = Vec::new();
        while let Some(row) = rows.next()? {
            let id = row.get(0)?;
            let name = row.get(1)?;
            users.push(User { id, name });
        }
        Ok(users)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_empty_user_repository() {
        let user_repository = create_in_memory_user_repository();
        let users = user_repository.list().unwrap();
        assert_eq!(users, vec![]);
    }

    #[test]
    fn user_is_not_added_if_already_exists() {
        let user_repository = create_in_memory_user_repository();

        // Add a user
        let user = User { id: 1, name: "Smith".to_string() };
        let user_inserted = user_repository.add_user(&user).unwrap();
        assert!(user_inserted);
        let users = user_repository.list().unwrap();
        assert_eq!(users, vec![user.clone()]);

        // Attempt to add the same user again
        let user_inserted = user_repository.add_user(&user).unwrap();
        assert!(!user_inserted);
        assert_eq!(users, vec![user.clone()]);
    }

    #[test]
    fn multiple_users_can_be_inserted() {
        let user_repository = create_in_memory_user_repository();

        // Add a user
        let user1 = User { id: 1, name: "Smith".to_string() };
        let user_inserted = user_repository.add_user(&user1).unwrap();
        assert!(user_inserted);
        let users = user_repository.list().unwrap();
        assert_eq!(users, vec![user1.clone()]);

        // Attempt to add the same user again
        let user2 = User { id: 2, name: "Doe".to_string() };
        let user_inserted = user_repository.add_user(&user2).unwrap();
        assert!(user_inserted);
        let mut users = user_repository.list().unwrap();
        users.sort_by_key(|a| a.id);
        assert_eq!(users, vec![user1.clone(), user2.clone()]);
    }

    fn create_in_memory_user_repository() -> UserRepository {
        let connection = Arc::new(Mutex::new(Connection::open_in_memory().unwrap()));
        UserRepository::new(connection).unwrap()
    }
}
