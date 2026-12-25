//! Packs the models for the program : see the crate am-packed.

fn main() {
    am_packed::build::pack(&["../am-core/assets/models.json"]);
}
