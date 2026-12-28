use std::sync::Arc;

use rig::__core::tool::Touches;
use rig::completion::ToolAnnotations;
use rig::tool::{tool_definition, DynamicTool, Tool, ToolContext};

pub use agent_llm::provider::FootprintFn;

#[derive(Clone)]
pub struct ToolEntry {
    pub tool: DynamicTool,
    pub footprint: Option<FootprintFn>,
}

impl ToolEntry {
    pub fn from_dynamic(tool: DynamicTool) -> Self {
        Self {
            tool,
            footprint: None,
        }
    }

    pub fn footprint_for(&self, args: &serde_json::Value) -> Option<Touches> {
        self.footprint.as_ref().and_then(|f| f(args))
    }

    pub fn name(&self) -> String {
        self.tool.definition().name.as_str().to_string()
    }
}

pub fn into_dynamic<T>(tool: T) -> ToolEntry
where
    T: Tool + Clone + 'static,
{
    let annotations = tool.annotations();

    let footprint_tool = tool.clone();
    let footprint: FootprintFn = Arc::new(move |args: &serde_json::Value| {
        serde_json::from_value::<T::Args>(args.clone())
            .ok()
            .map(|parsed| footprint_tool.footprint(&parsed))
    });

    into_dynamic_with(tool, annotations, Some(footprint))
}

pub fn into_dynamic_with<T>(
    tool: T,
    annotations: ToolAnnotations,
    footprint: Option<FootprintFn>,
) -> ToolEntry
where
    T: Tool + 'static,
{
    let mut definition = tool_definition::<T>(&tool);
    definition.annotations = annotations.clone();

    let footprint = footprint.or_else(|| {
        let annotations = annotations.clone();
        let derived: FootprintFn = Arc::new(move |args: &serde_json::Value| {
            serde_json::from_value::<T::Args>(args.clone())
                .ok()
                .map(|_| Touches::from_annotations(&annotations))
        });
        Some(derived)
    });

    let adapter = Arc::new(rig::__core::serve::adapters::ToolAdapter::new(tool));
    let dynamic = DynamicTool::new_with_context(
        definition.name.clone(),
        definition.description.clone(),
        definition.parameters.clone(),
        move |context: &mut ToolContext, args: serde_json::Value| {
            let adapter = adapter.clone();
            Box::pin(async move { adapter.run_with(context, args).await })
        },
    )
    .with_annotations(definition.annotations.clone());

    ToolEntry {
        tool: dynamic,
        footprint,
    }
}
