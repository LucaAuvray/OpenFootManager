//! What a person sees of the world, without any graphics: texts, and screens described as data.

pub mod continental;
pub mod life;
pub mod market;
pub mod matches;
pub mod person;
mod text;

pub use text::*;

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;

    use ofm_rules::RuleSet;

    pub(crate) fn rules() -> RuleSet {
        RuleSet::load_dir(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../data"
        )))
        .expect("repository rules load")
    }
}
