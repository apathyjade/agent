use agent_core::error::Result;
use agent_features::persona::{
    CreatePersonaParams, PersonaInfo, PersonaResolution, UpdatePersonaParams,
};

use crate::state::AppState;

#[derive(serde::Deserialize)]
#[serde(untagged)]
pub enum PersonaTarget {
    Id(String),
    Name { name: String },
}

pub async fn create_persona(state: &AppState, params: CreatePersonaParams) -> Result<PersonaInfo> {
    state.persona.create(params).await
}

pub async fn list_personas(state: &AppState) -> Result<Vec<PersonaInfo>> {
    state.persona.list().await
}

pub async fn get_persona(state: &AppState, id: String) -> Result<PersonaInfo> {
    state.persona.get(&id).await
}

pub async fn update_persona(
    state: &AppState,
    id: String,
    params: UpdatePersonaParams,
) -> Result<PersonaInfo> {
    state.persona.update(&id, params).await
}

pub async fn delete_persona(state: &AppState, id: String) -> Result<()> {
    state.persona.delete(&id).await
}

pub async fn resolve_persona(
    state: &AppState,
    message: String,
    project_path: Option<String>,
    active_persona_id: Option<String>,
) -> Result<ResolveResult> {
    let path = project_path.as_deref();
    let active = active_persona_id.as_deref();
    match state.persona.resolve(&message, path, active).await {
        PersonaResolution::Manual(p) => Ok(ResolveResult {
            persona: p,
            mode: "manual".to_string(),
        }),
        PersonaResolution::Auto(p) => Ok(ResolveResult {
            persona: p,
            mode: "auto".to_string(),
        }),
        PersonaResolution::Default(p) => Ok(ResolveResult {
            persona: p,
            mode: "default".to_string(),
        }),
        PersonaResolution::None => Err(agent_core::error::AppError::NotFound(
            "No persona available".to_string(),
        )),
    }
}

#[derive(serde::Serialize)]
pub struct ResolveResult {
    pub persona: PersonaInfo,
    pub mode: String,
}

pub async fn bind_persona_project(
    state: &AppState,
    persona_id: String,
    project_path: String,
    auto_select: Option<bool>,
) -> Result<()> {
    state
        .persona
        .bind_project(&persona_id, &project_path, auto_select.unwrap_or(false))
        .await
}

pub async fn unbind_persona_project(
    state: &AppState,
    persona_id: String,
    project_path: String,
) -> Result<()> {
    state
        .persona
        .unbind_project(&persona_id, &project_path)
        .await
}

pub async fn list_persona_project_bindings(
    state: &AppState,
    persona_id: String,
) -> Result<Vec<agent_core::db::models::PersonaProjectBinding>> {
    state.persona.list_project_bindings(&persona_id).await
}
