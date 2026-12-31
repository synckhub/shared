use std::collections::BTreeMap;

use gpui_kit::*;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeymapSection {
    #[serde(default)]
    context: Option<String>,
    bindings: BTreeMap<String, Option<String>>,
}

fn parse_keymap(
    source: &str,
    default_context: &str,
    action: fn(&str, &App) -> Option<Box<dyn Action>>,
    cx: &App,
) -> Result<Vec<KeyBinding>, String> {
    let sections = serde_json::from_str::<Vec<KeymapSection>>(source).map_err(|e| e.to_string())?;
    let mut keys = Vec::new();
    for section in sections {
        let context = KeyBindingContextPredicate::parse(
            section.context.as_deref().unwrap_or(default_context),
        )
        .map_err(|error| error.to_string())?;
        let context = Some(std::rc::Rc::new(context));
        for (key, name) in section.bindings {
            let action = match name {
                Some(name) => action(&name, cx).ok_or(name)?,
                None => Box::new(NoAction),
            };
            if key.trim().is_empty() {
                return Err(key);
            }
            keys.push(
                KeyBinding::load(&key, action, context.clone(), true, None, cx)
                    .map_err(|error| error.to_string())?,
            );
        }
    }
    Ok(keys)
}

pub struct Keymaps {
    base: Vec<KeyBinding>,
    default_context: &'static str,
    action: fn(&str, &App) -> Option<Box<dyn Action>>,
}

impl Keymaps {
    pub fn new(
        base: Vec<KeyBinding>,
        default_context: &'static str,
        action: fn(&str, &App) -> Option<Box<dyn Action>>,
    ) -> Self {
        Self {
            base,
            default_context,
            action,
        }
    }

    pub fn bindings(
        source: &str,
        default_context: &str,
        action: fn(&str, &App) -> Option<Box<dyn Action>>,
        cx: &App,
    ) -> Result<Vec<KeyBinding>, String> {
        parse_keymap(source, default_context, action, cx)
    }

    pub fn reload(&mut self, source: Option<&str>, cx: &mut App) -> Result<(), String> {
        let user = source
            .map(|source| parse_keymap(source, self.default_context, self.action, cx))
            .transpose()?
            .unwrap_or_default();
        cx.clear_key_bindings();
        cx.bind_keys(self.base.iter().cloned().chain(user));
        Ok(())
    }
}
