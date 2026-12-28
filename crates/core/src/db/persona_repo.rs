use rusqlite::{params, OptionalExtension};

use crate::db::models::PersonaRecord;
use crate::db::repository::Database;
use crate::error::Result;

impl Database {
    fn map_persona_row(row: &rusqlite::Row) -> rusqlite::Result<PersonaRecord> {
        Ok(PersonaRecord {
            id: row.get(0)?,
            name: row.get(1)?,
            title: row.get(2)?,
            emoji: row.get(3)?,
            description: row.get(4)?,
            system_prompt: row.get(5)?,
            temperature: row.get(6)?,
            response_style: row.get(7)?,
            model_provider: row.get(8)?,
            model_name: row.get(9)?,
            is_default: row.get(10)?,
            created_at: row.get(11)?,
            updated_at: row.get(12)?,
        })
    }

    pub fn insert_persona(&self, p: &PersonaRecord) -> Result<()> {
        self.conn.execute(
            "INSERT INTO personas (id, name, title, emoji, description, system_prompt, temperature, response_style, model_provider, model_name, is_default, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![p.id, p.name, p.title, p.emoji, p.description, p.system_prompt, p.temperature, p.response_style, p.model_provider, p.model_name, p.is_default, p.created_at, p.updated_at],
        )?;
        Ok(())
    }

    pub fn list_personas(&self) -> Result<Vec<PersonaRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, title, emoji, description, system_prompt, temperature, response_style, model_provider, model_name, is_default, created_at, updated_at
             FROM personas ORDER BY name ASC"
        )?;
        let personas = stmt
            .query_map([], Self::map_persona_row)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(personas)
    }

    pub fn get_persona(&self, id: &str) -> Result<Option<PersonaRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, title, emoji, description, system_prompt, temperature, response_style, model_provider, model_name, is_default, created_at, updated_at
             FROM personas WHERE id = ?1"
        )?;
        let p = stmt
            .query_row(params![id], Self::map_persona_row)
            .optional()?;
        Ok(p)
    }

    pub fn get_persona_by_name(&self, name: &str) -> Result<Option<PersonaRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, title, emoji, description, system_prompt, temperature, response_style, model_provider, model_name, is_default, created_at, updated_at
             FROM personas WHERE name = ?1"
        )?;
        let p = stmt
            .query_row(params![name], Self::map_persona_row)
            .optional()?;
        Ok(p)
    }

    pub fn get_default_persona(&self) -> Result<Option<PersonaRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, title, emoji, description, system_prompt, temperature, response_style, model_provider, model_name, is_default, created_at, updated_at
             FROM personas WHERE is_default = 1 LIMIT 1"
        )?;
        let p = stmt.query_row([], Self::map_persona_row).optional()?;
        Ok(p)
    }

    pub fn update_persona(&self, p: &PersonaRecord) -> Result<()> {
        self.conn.execute(
            "UPDATE personas SET name=?2, title=?3, emoji=?4, description=?5, system_prompt=?6, temperature=?7, response_style=?8, model_provider=?9, model_name=?10, is_default=?11, updated_at=?12
             WHERE id=?1",
            params![p.id, p.name, p.title, p.emoji, p.description, p.system_prompt, p.temperature, p.response_style, p.model_provider, p.model_name, p.is_default, p.updated_at],
        )?;
        Ok(())
    }

    pub fn delete_persona(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM personas WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn clear_persona_default(&self) -> Result<()> {
        self.conn.execute(
            "UPDATE personas SET is_default = 0 WHERE is_default = 1",
            [],
        )?;
        Ok(())
    }

    pub fn bind_persona_to_project(
        &self,
        persona_id: &str,
        project_path: &str,
        auto_select: bool,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO persona_projects (persona_id, project_path, auto_select) VALUES (?1, ?2, ?3)",
            params![persona_id, project_path, auto_select],
        )?;
        Ok(())
    }

    pub fn unbind_persona_from_project(&self, persona_id: &str, project_path: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM persona_projects WHERE persona_id = ?1 AND project_path = ?2",
            params![persona_id, project_path],
        )?;
        Ok(())
    }

    pub fn get_personas_for_project(&self, project_path: &str) -> Result<Vec<PersonaRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.id, p.name, p.title, p.emoji, p.description, p.system_prompt, p.temperature, p.response_style, p.model_provider, p.model_name, p.is_default, p.created_at, p.updated_at
             FROM personas p
             JOIN persona_projects pp ON p.id = pp.persona_id
             WHERE pp.project_path = ?1
             ORDER BY pp.auto_select DESC, p.name ASC"
        )?;
        let personas = stmt
            .query_map(params![project_path], Self::map_persona_row)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(personas)
    }
}
