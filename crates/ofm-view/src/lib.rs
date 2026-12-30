//! What a person sees of the world, without any graphics: texts, and screens described as data.

pub mod continental;
pub mod film;
pub mod international;
pub mod life;
pub mod market;
pub mod matches;
pub mod news;
pub mod person;
mod screens;
mod text;
pub mod view;

pub use screens::{day_cell, menu, openings, short, takeable, view};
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
