use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Memory {
    pub enabled: bool,
    pub max_graph_bytes: usize,
    pub max_entities: usize,
    pub max_relations: usize,
    pub max_observations: usize,
    pub max_names: usize,
    pub max_string_chars: usize,
    pub max_query_chars: usize,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            enabled: false,
            max_graph_bytes: 33554432,
            max_entities: 256,
            max_relations: 256,
            max_observations: 256,
            max_names: 256,
            max_string_chars: 4096,
            max_query_chars: 512,
        }
    }
}
