use std::sync::Arc;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

pub mod seeds;

use agent_core::db::models::{PersonaProjectBinding, PersonaRecord};
use agent_core::db::repository::Database;
use agent_core::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonaInfo {
    pub id: String,
    pub name: String,
    pub title: String,
    pub emoji: String,
    pub description: String,
    pub system_prompt: String,
    pub temperature: f64,
    pub response_style: String,
    pub model_provider: String,
    pub model_name: String,
    pub is_default: bool,
    pub created_at: String,
    pub updated_at: String,
}

impl From<PersonaRecord> for PersonaInfo {
    fn from(r: PersonaRecord) -> Self {
        Self {
            id: r.id,
            name: r.name,
            title: r.title,
            emoji: r.emoji,
            description: r.description,
            system_prompt: r.system_prompt,
            temperature: r.temperature,
            response_style: r.response_style,
            model_provider: r.model_provider,
            model_name: r.model_name,
            is_default: r.is_default,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreatePersonaParams {
    pub name: String,
    pub title: Option<String>,
    pub emoji: Option<String>,
    pub description: Option<String>,
    pub system_prompt: String,
    pub temperature: Option<f64>,
    pub response_style: Option<String>,
    pub model_provider: Option<String>,
    pub model_name: Option<String>,
    pub is_default: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdatePersonaParams {
    pub name: Option<String>,
    pub title: Option<String>,
    pub emoji: Option<String>,
    pub description: Option<String>,
    pub system_prompt: Option<String>,
    pub temperature: Option<f64>,
    pub response_style: Option<String>,
    pub model_provider: Option<String>,
    pub model_name: Option<String>,
    pub is_default: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PersonaResolution {
    Manual(PersonaInfo),
    Auto(PersonaInfo),
    Default(PersonaInfo),
    None,
}

pub struct PersonaManager {
    db: Arc<Mutex<Database>>,
}

impl PersonaManager {
    pub fn new(db: Arc<Mutex<Database>>) -> Self {
        Self { db }
    }

    pub async fn seed_defaults(&self) -> Result<usize> {
        let default_personas = crate::persona::seeds::default_personas();
        let db = self.db.lock().await;
        let existing = db.list_personas()?;
        if !existing.is_empty() {
            return Ok(0);
        }
        let mut count = 0;
        for p in &default_personas {
            match db.insert_persona(p) {
                Ok(()) => count += 1,
                Err(e) => log::warn!("Failed to seed persona '{}': {}", p.name, e),
            }
        }
        if count > 0 {
            log::info!("Seeded {} default personas", count);
        }
        Ok(count)
    }

    pub async fn create(&self, params: CreatePersonaParams) -> Result<PersonaInfo> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();

        if params.name.trim().is_empty() {
            return Err(agent_core::error::AppError::InvalidInput(
                "Persona name cannot be empty".to_string(),
            ));
        }
        if params.system_prompt.trim().is_empty() {
            return Err(agent_core::error::AppError::InvalidInput(
                "Persona system_prompt cannot be empty".to_string(),
            ));
        }

        let valid_styles = ["concise", "verbose", "academic"];
        let style = params.response_style.as_deref().unwrap_or("concise");
        if !valid_styles.contains(&style) {
            return Err(agent_core::error::AppError::InvalidInput(format!(
                "Invalid response_style '{}'. Must be: {:?}",
                style, valid_styles
            )));
        }

        let db = self.db.lock().await;
        let is_default = params.is_default.unwrap_or(false);
        if is_default {
            db.clear_persona_default()?;
        }

        let record = PersonaRecord {
            id: id.clone(),
            name: params.name.trim().to_string(),
            title: params.title.unwrap_or_default(),
            emoji: params
                .emoji
                .unwrap_or_else(|| "\u{1f9d1}\u{200d}\u{1f4bb}".to_string()),
            description: params.description.unwrap_or_default(),
            system_prompt: params.system_prompt,
            temperature: params.temperature.unwrap_or(0.3).clamp(0.0, 2.0),
            response_style: style.to_string(),
            model_provider: params.model_provider.unwrap_or_default(),
            model_name: params.model_name.unwrap_or_default(),
            is_default,
            created_at: now.clone(),
            updated_at: now,
        };

        db.insert_persona(&record)?;
        Ok(PersonaInfo::from(record))
    }

    pub async fn list(&self) -> Result<Vec<PersonaInfo>> {
        let db = self.db.lock().await;
        let records = db.list_personas()?;
        Ok(records.into_iter().map(PersonaInfo::from).collect())
    }

    pub async fn get(&self, id: &str) -> Result<PersonaInfo> {
        let db = self.db.lock().await;
        let record = db.get_persona(id)?.ok_or_else(|| {
            agent_core::error::AppError::NotFound(format!("Persona '{}' not found", id))
        })?;
        Ok(PersonaInfo::from(record))
    }

    pub async fn get_by_name(&self, name: &str) -> Result<Option<PersonaInfo>> {
        let db = self.db.lock().await;
        let record = db.get_persona_by_name(name)?;
        Ok(record.map(PersonaInfo::from))
    }

    pub async fn get_default(&self) -> Result<Option<PersonaInfo>> {
        let db = self.db.lock().await;
        let record = db.get_default_persona()?;
        Ok(record.map(PersonaInfo::from))
    }

    pub async fn update(&self, id: &str, params: UpdatePersonaParams) -> Result<PersonaInfo> {
        let db = self.db.lock().await;
        let mut record = db.get_persona(id)?.ok_or_else(|| {
            agent_core::error::AppError::NotFound(format!("Persona '{}' not found", id))
        })?;

        if let Some(name) = params.name {
            if name.trim().is_empty() {
                return Err(agent_core::error::AppError::InvalidInput(
                    "Persona name cannot be empty".to_string(),
                ));
            }
            record.name = name.trim().to_string();
        }
        if let Some(title) = params.title {
            record.title = title;
        }
        if let Some(emoji) = params.emoji {
            record.emoji = emoji;
        }
        if let Some(desc) = params.description {
            record.description = desc;
        }
        if let Some(sp) = params.system_prompt {
            if sp.trim().is_empty() {
                return Err(agent_core::error::AppError::InvalidInput(
                    "Persona system_prompt cannot be empty".to_string(),
                ));
            }
            record.system_prompt = sp;
        }
        if let Some(temp) = params.temperature {
            record.temperature = temp.clamp(0.0, 2.0);
        }
        if let Some(style) = params.response_style {
            let valid = ["concise", "verbose", "academic"];
            if !valid.contains(&style.as_str()) {
                return Err(agent_core::error::AppError::InvalidInput(format!(
                    "Invalid response_style '{}'",
                    style
                )));
            }
            record.response_style = style;
        }
        if let Some(prov) = params.model_provider {
            record.model_provider = prov;
        }
        if let Some(model) = params.model_name {
            record.model_name = model;
        }
        if let Some(is_default) = params.is_default {
            if is_default {
                db.clear_persona_default()?;
            }
            record.is_default = is_default;
        }

        record.updated_at = Utc::now().to_rfc3339();
        db.update_persona(&record)?;
        Ok(PersonaInfo::from(record))
    }

    pub async fn delete(&self, id: &str) -> Result<()> {
        let db = self.db.lock().await;
        let _ = db.get_persona(id)?.ok_or_else(|| {
            agent_core::error::AppError::NotFound(format!("Persona '{}' not found", id))
        })?;
        db.delete_persona(id)?;
        Ok(())
    }

    pub async fn bind_project(
        &self,
        persona_id: &str,
        project_path: &str,
        auto_select: bool,
    ) -> Result<()> {
        let db = self.db.lock().await;
        db.bind_persona_to_project(persona_id, project_path, auto_select)?;
        Ok(())
    }

    pub async fn unbind_project(&self, persona_id: &str, project_path: &str) -> Result<()> {
        let db = self.db.lock().await;
        db.unbind_persona_from_project(persona_id, project_path)?;
        Ok(())
    }

    pub async fn list_project_bindings(
        &self,
        persona_id: &str,
    ) -> Result<Vec<PersonaProjectBinding>> {
        let db = self.db.lock().await;
        db.list_persona_project_bindings(persona_id)
    }

    pub fn extract_persona_from_message(msg: &str) -> Option<String> {
        let msg = msg.trim();
        if let Some(rest) = msg.strip_prefix("/persona ") {
            let name = rest.split_whitespace().next()?;
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
        for sep in [", ", ": ", "\u{ff0c}", "\u{ff1a}"] {
            if let Some(idx) = msg.find(sep) {
                let candidate = &msg[..idx].trim();
                if !candidate.is_empty()
                    && candidate.len() <= 30
                    && candidate
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_uppercase() || !c.is_ascii())
                {
                    return Some(candidate.to_string());
                }
            }
        }
        None
    }

    fn push_keyword(keywords: &mut Vec<String>, keyword: &str) {
        if !keywords.iter().any(|existing| existing == keyword) {
            keywords.push(keyword.to_string());
        }
    }

    fn detection_keywords(project_path: &str) -> Vec<String> {
        let mut keywords = Vec::new();
        let dir = std::path::Path::new(project_path);
        let cargo_manifest = dir.join("Cargo.toml");
        let package_manifest = dir.join("package.json");
        let has_cargo = cargo_manifest.is_file();
        let has_package = package_manifest.is_file();

        if has_cargo {
            Self::push_keyword(&mut keywords, "rust");
            Self::push_keyword(&mut keywords, "cargo");
        }

        if has_package {
            for keyword in ["frontend", "\u{524d}\u{7aef}", "web"] {
                Self::push_keyword(&mut keywords, keyword);
            }
            if let Ok(text) = std::fs::read_to_string(&package_manifest) {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                    let mut deps: Vec<String> = Vec::new();
                    for section in ["dependencies", "devDependencies", "peerDependencies"] {
                        if let Some(obj) = json.get(section).and_then(|v| v.as_object()) {
                            deps.extend(obj.keys().map(|k| k.to_lowercase()));
                        }
                    }
                    for token in ["typescript", "react", "vue"] {
                        if deps.iter().any(|dep| dep == token) {
                            Self::push_keyword(&mut keywords, token);
                        }
                    }
                }
            }
        }

        let path_lower = project_path.to_lowercase();
        if !has_cargo && path_lower.contains("rust") {
            Self::push_keyword(&mut keywords, "rust");
            Self::push_keyword(&mut keywords, "cargo");
        }
        if !has_package
            && ["node", "js", "ts", "react", "vue"]
                .iter()
                .any(|hint| path_lower.contains(hint))
        {
            for keyword in ["frontend", "\u{524d}\u{7aef}", "web"] {
                Self::push_keyword(&mut keywords, keyword);
            }
            for keyword in ["typescript", "react", "vue"] {
                if path_lower.contains(keyword) {
                    Self::push_keyword(&mut keywords, keyword);
                }
            }
        }

        keywords
    }

    fn score_persona(persona: &PersonaRecord, keywords: &[String]) -> i32 {
        let fields = [
            (persona.name.to_lowercase(), 5),
            (persona.title.to_lowercase(), 10),
            (persona.description.to_lowercase(), 5),
            (persona.system_prompt.to_lowercase(), 5),
        ];
        let mut score = 0;
        for keyword in keywords {
            for (text, weight) in &fields {
                if text.contains(keyword.as_str()) {
                    score += weight;
                }
            }
        }
        score
    }

    pub async fn detect_for_project(&self, project_path: &str) -> Result<Option<PersonaInfo>> {
        let db = self.db.lock().await;

        let bound = db.get_personas_for_project(project_path)?;
        if let Some((p, _)) = bound.into_iter().find(|(_, auto_select)| *auto_select) {
            return Ok(Some(PersonaInfo::from(p)));
        }

        let keywords = Self::detection_keywords(project_path);
        if keywords.is_empty() {
            return Ok(None);
        }

        let all = db.list_personas()?;
        let mut scored: Vec<(i32, PersonaRecord)> = all
            .into_iter()
            .filter_map(|p| {
                let score = Self::score_persona(&p, &keywords);
                if score > 0 {
                    Some((score, p))
                } else {
                    None
                }
            })
            .collect();

        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));

        if scored.len() == 1 {
            return Ok(Some(PersonaInfo::from(scored[0].1.clone())));
        }
        if scored.len() >= 2 {
            let top = scored[0].0;
            let second = scored[1].0;
            if (top - second) * 100 >= top * 20 {
                return Ok(Some(PersonaInfo::from(scored[0].1.clone())));
            }
        }

        Ok(None)
    }

    pub async fn resolve(
        &self,
        message: &str,
        project_path: Option<&str>,
        active_persona_id: Option<&str>,
    ) -> PersonaResolution {
        if let Some(name) = Self::extract_persona_from_message(message) {
            if let Ok(Some(p)) = self.get_by_name(&name).await {
                return PersonaResolution::Manual(p);
            }
        }

        let trimmed = message.trim();
        if let Ok(personas) = self.list().await {
            let mut best: Option<PersonaInfo> = None;
            for p in &personas {
                let pname = p.name.trim();
                if !pname.is_empty() && trimmed.starts_with(pname) {
                    match &best {
                        Some(current) if pname.len() > current.name.len() => best = Some(p.clone()),
                        None => best = Some(p.clone()),
                        _ => {}
                    }
                }
            }
            if let Some(p) = best {
                return PersonaResolution::Manual(p);
            }
        }

        if let Some(active_id) = active_persona_id {
            if let Ok(p) = self.get(active_id).await {
                return PersonaResolution::Auto(p);
            }
        }

        if let Some(path) = project_path {
            if let Ok(Some(p)) = self.detect_for_project(path).await {
                return PersonaResolution::Auto(p);
            }
        }

        if let Ok(Some(p)) = self.get_default().await {
            return PersonaResolution::Default(p);
        }

        if let Ok(Some(p)) = self.most_used().await {
            return PersonaResolution::Auto(p);
        }

        PersonaResolution::None
    }

    pub async fn most_used(&self) -> Result<Option<PersonaInfo>> {
        let db = self.db.lock().await;
        let record = db.get_most_used_persona()?;
        Ok(record.map(PersonaInfo::from))
    }
}
