//! The `EventBindings` component: its registration.
use crate::events::EventBindings;
use crate::schema::docs::closed;
use crate::{
    Result,
    schema::{Authored, ComponentDoc, Scene, SceneEntity},
};
use serde_json::json;

impl Authored for EventBindings {
    const RANK: u16 = 30;
    const ORDER: u16 = 130;
    fn doc() -> ComponentDoc {
        ComponentDoc {
            name: "EventBindings",
            description: "Named native callbacks invoked by bounded next-tick events.",
            requires: &[],
            schema: closed(
                json!({"bindings":{"type":"array","maxItems":64,"items":{"type":"object","properties":{"event":{"type":"string"},"handler":{"type":"string"}},"required":["event","handler"],"additionalProperties":false}}}),
                &["bindings"],
            ),
            example: json!({"bindings":[]}),
        }
    }
    fn check(&self, _: &Scene, _: &SceneEntity) -> Result<()> {
        crate::events::validate_bindings(self)
    }
}
